//! Background work: PDF renders (one at a time), nightly backups, cache trimming.

use crate::api;
use crate::images;
use crate::render;
use crate::state::{self, AppState};
use std::time::{Duration, SystemTime};
use tokio::sync::mpsc;

async fn set_progress(st: &AppState, id: &str, progress: i64, message: &str) {
    let _ = sqlx::query("UPDATE render SET status='running', progress=?, message=? WHERE id=?").bind(progress).bind(message).bind(id).execute(&st.db).await;
}

async fn fail(st: &AppState, id: &str, err: &str) {
    tracing::warn!("render {id} failed: {err}");
    let _ = sqlx::query("UPDATE render SET status='failed', error=?, message=NULL, finished_at=? WHERE id=?").bind(err).bind(state::now()).bind(id).execute(&st.db).await;
}

pub async fn render_worker(st: AppState, mut rx: mpsc::UnboundedReceiver<String>) {
    // A PDF cut off part-way isn't retried: if it ran out of memory, trying again would stop the app at every start.
    let cut_off: Vec<String> = sqlx::query_scalar("SELECT id FROM render WHERE status = 'running'").fetch_all(&st.db).await.unwrap_or_default();
    for id in cut_off {
        fail(&st, &id, "Kinfolio stopped while making this PDF. Try again. If it keeps happening, give the container more memory").await;
    }
    let stale: Vec<String> = sqlx::query_scalar("SELECT id FROM render WHERE status = 'queued' ORDER BY created_at").fetch_all(&st.db).await.unwrap_or_default();
    for id in stale {
        let _ = st.render_tx.send(id);
    }
    while let Some(id) = rx.recv().await {
        if let Err(e) = run_render(&st, &id).await {
            fail(&st, &id, &e.to_string()).await;
        }
    }
}

async fn run_render(st: &AppState, id: &str) -> anyhow::Result<()> {
    let project_id: Option<String> = sqlx::query_scalar("SELECT project_id FROM render WHERE id = ? AND status IN ('queued','running')").bind(id).fetch_optional(&st.db).await?;
    let Some(project_id) = project_id else { return Ok(()) };
    let started = std::time::Instant::now();
    set_progress(st, id, 1, "Starting").await;
    let p = api::get_project_row(st, &project_id).await.map_err(|e| anyhow::anyhow!(e.1))?;
    let pages = api::get_pages(st, &project_id).await.map_err(|e| anyhow::anyhow!(e.1))?;
    let paper = p.paper();
    let client = crate::auth::client(st).await.ok();

    let mut photos: Vec<Vec<Option<Vec<u8>>>> = vec![Vec::new(); 13];
    let mut low_dpi: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut empty: Vec<String> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let label = if i == 0 { "the cover".to_string() } else { render::MONTHS[i - 1].to_string() };
        set_progress(st, id, 2 + (i as i64) * 6, &format!("Preparing photos for {label}")).await;
        let boxes = render::slot_boxes(paper, p.bleed, i, &page.row.photo_layout, page.row.framed, p.spread());
        let many = boxes.len() > 1;
        for (si, row) in page.photos.iter().enumerate() {
            let which = if many { format!("{label} (photo {})", si + 1) } else { label.clone() };
            let Some(row) = row else {
                empty.push(which);
                photos[i].push(None);
                continue;
            };
            match api::page_photo_bytes(st, client.as_ref(), row, true, None).await {
                Ok(Some(bytes)) => {
                    let bx = (boxes[si].2, boxes[si].3);
                    let crop = row.crop();
                    let prepared = tokio::task::spawn_blocking(move || images::prepare(&bytes, crop, bx, 300.0, 90)).await??;
                    if prepared.dpi < images::MIN_DPI {
                        low_dpi.push(which);
                    }
                    photos[i].push(Some(prepared.jpeg));
                }
                Ok(None) => {
                    missing.push(which);
                    photos[i].push(None);
                }
                Err(e) => {
                    tracing::warn!("photo for {which} unavailable: {e}");
                    missing.push(which);
                    photos[i].push(None);
                }
            }
        }
    }

    set_progress(st, id, 82, "Laying out 13 pages").await;
    let input = api::build_input(st, &p, &pages, photos, 200.0, None).await.map_err(|e| anyhow::anyhow!(e.1))?;
    let pdf = tokio::task::spawn_blocking(move || render::pdf(&input)).await??;

    set_progress(st, id, 96, "Saving").await;
    let rel = format!("renders/{project_id}/{id}.pdf");
    let path = st.cfg.path(&rel);
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    tokio::fs::write(&path, &pdf).await?;
    let mut notes = Vec::new();
    if !empty.is_empty() {
        notes.push(format!("No photo chosen for {}", empty.join(", ")));
    }
    if !missing.is_empty() {
        notes.push(format!("Couldn't get the photo for {}, so it's blank", missing.join(", ")));
    }
    if !low_dpi.is_empty() {
        notes.push(format!("May print blurry: {}", low_dpi.join(", ")));
    }
    let message = if notes.is_empty() { None } else { Some(notes.join(". ")) };
    sqlx::query("UPDATE render SET status='done', progress=100, message=?, pdf_path=?, pages=13, bytes=?, finished_at=? WHERE id=?")
        .bind(message)
        .bind(&rel)
        .bind(pdf.len() as i64)
        .bind(state::now())
        .bind(id)
        .execute(&st.db)
        .await?;
    tracing::info!("render {id} done: {} KB in {:.1}s", pdf.len() / 1024, started.elapsed().as_secs_f64());
    Ok(())
}

/// Every 24 hours: a consistent copy of the database, keeping 14.
pub async fn backups(st: AppState) {
    let dir = st.cfg.path("backups");
    loop {
        if tokio::fs::create_dir_all(&dir).await.is_ok() {
            let name = format!("calendar-{}.db", chrono::Utc::now().format("%Y-%m-%d"));
            let target = dir.join(&name);
            if tokio::fs::metadata(&target).await.is_err() {
                match sqlx::query("VACUUM INTO ?").bind(target.to_string_lossy().to_string()).execute(&st.db).await {
                    Ok(_) => tracing::info!("backup written: {name}"),
                    Err(e) => tracing::warn!("backup failed: {e}"),
                }
            }
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                let mut files = Vec::new();
                while let Ok(Some(e)) = rd.next_entry().await {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with("calendar-") && n.ends_with(".db") {
                        files.push(n);
                    }
                }
                files.sort();
                while files.len() > 14 {
                    let _ = tokio::fs::remove_file(dir.join(files.remove(0))).await;
                }
            }
        }
        trim_cache(&st).await;
        tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
    }
}

/// Keep the thumbnail and preview caches under the size limit and 7 days old.
async fn trim_cache(st: &AppState) {
    let limit = st.cfg.thumb_cache_mb * 1024 * 1024;
    let week = Duration::from_secs(7 * 24 * 3600);
    let mut files: Vec<(SystemTime, u64, std::path::PathBuf)> = Vec::new();
    let mut stack = vec![st.cfg.path("cache")];
    while let Some(dir) = stack.pop() {
        let Ok(mut rd) = tokio::fs::read_dir(&dir).await else { continue };
        while let Ok(Some(e)) = rd.next_entry().await {
            let Ok(meta) = e.metadata().await else { continue };
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                files.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), e.path()));
            }
        }
    }
    files.sort_by_key(|f| f.0);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    let now = SystemTime::now();
    for (t, len, path) in files {
        let old = now.duration_since(t).map(|d| d > week).unwrap_or(false);
        if old || total > limit {
            if tokio::fs::remove_file(&path).await.is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }
}
