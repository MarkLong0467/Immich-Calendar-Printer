//! JSON API: key dates, calendar projects, uploads, Immich picker, previews, renders.

use crate::auth::{client, ApiError, ApiResult, CurrentUser};
use crate::events::{self, Kind, KeyDate, Region};
use crate::images::{self, Crop};
use crate::immich::Client;
use crate::motifs;
use crate::render::{self, PageInput, Paper, ProjectInput};
use crate::state::{self, AppState};
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::FromRow;

// ---------- key dates ----------

#[derive(Serialize, FromRow)]
pub struct DateRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub month: i64,
    pub day: i64,
    pub start_year: Option<i64>,
    pub colour: Option<String>,
    pub show: bool,
}

#[derive(Deserialize)]
pub struct DateBody {
    pub name: String,
    pub kind: String,
    pub month: u32,
    pub day: u32,
    pub start_year: Option<i32>,
    pub colour: Option<String>,
    pub show: Option<bool>,
}

fn validate_date(b: &DateBody) -> ApiResult<()> {
    let name = b.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::bad("Give the date a name of up to 60 characters"));
    }
    let kind = Kind::parse(&b.kind).ok_or_else(|| ApiError::bad("Unknown type"))?;
    if !(1..=12).contains(&b.month) || b.day < 1 || b.day > events::days_in_month(2024, b.month) {
        return Err(ApiError::bad("That day doesn't exist in that month"));
    }
    if let Some(y) = b.start_year {
        if !(1800..2200).contains(&y) {
            return Err(ApiError::bad("Year should be four digits, like 1987"));
        }
    }
    if kind == Kind::Once && b.start_year.is_none() {
        return Err(ApiError::bad("One-off dates need a year"));
    }
    if let Some(c) = &b.colour {
        if !c.is_empty() && !(c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())) {
            return Err(ApiError::bad("Colour should look like #e4572e"));
        }
    }
    Ok(())
}

pub async fn list_dates(State(st): State<AppState>, _u: CurrentUser) -> ApiResult<Json<Value>> {
    let rows: Vec<DateRow> = sqlx::query_as("SELECT id, name, kind, month, day, start_year, colour, show FROM key_date ORDER BY month, day, name").fetch_all(&st.db).await?;
    let ovs: Vec<(String, i64, Option<String>, bool)> = sqlx::query_as("SELECT key_date_id, year, label, hidden FROM date_override").fetch_all(&st.db).await?;
    let list: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            let o: Vec<Value> = ovs.iter().filter(|o| o.0 == r.id).map(|o| json!({ "year": o.1, "label": o.2, "hidden": o.3 })).collect();
            let mut v = serde_json::to_value(&r).unwrap();
            v["overrides"] = Value::Array(o);
            v
        })
        .collect();
    Ok(Json(Value::Array(list)))
}

async fn insert_date(st: &AppState, b: &DateBody) -> ApiResult<String> {
    let id = state::new_id();
    let now = state::now();
    let sy = if b.kind == "event" { None } else { b.start_year };
    sqlx::query("INSERT INTO key_date(id, name, kind, month, day, start_year, colour, show, created_at, updated_at) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(b.name.trim())
        .bind(&b.kind)
        .bind(b.month)
        .bind(b.day)
        .bind(sy)
        .bind(b.colour.as_deref().filter(|c| !c.is_empty()))
        .bind(b.show.unwrap_or(true))
        .bind(&now)
        .bind(&now)
        .execute(&st.db)
        .await?;
    state::mark_changed(&st.db).await?;
    Ok(id)
}

pub async fn create_date(State(st): State<AppState>, _u: CurrentUser, Json(b): Json<DateBody>) -> ApiResult<Json<Value>> {
    validate_date(&b)?;
    let id = insert_date(&st, &b).await?;
    Ok(Json(json!({ "id": id })))
}

pub async fn update_date(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>, Json(b): Json<DateBody>) -> ApiResult<Json<Value>> {
    validate_date(&b)?;
    let sy = if b.kind == "event" { None } else { b.start_year };
    let r = sqlx::query("UPDATE key_date SET name=?, kind=?, month=?, day=?, start_year=?, colour=?, show=?, updated_at=? WHERE id=?")
        .bind(b.name.trim())
        .bind(&b.kind)
        .bind(b.month)
        .bind(b.day)
        .bind(sy)
        .bind(b.colour.as_deref().filter(|c| !c.is_empty()))
        .bind(b.show.unwrap_or(true))
        .bind(state::now())
        .bind(&id)
        .execute(&st.db)
        .await?;
    if r.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    state::mark_changed(&st.db).await?;
    Ok(Json(json!({ "id": id })))
}

pub async fn delete_date(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<StatusCode> {
    sqlx::query("DELETE FROM key_date WHERE id = ?").bind(&id).execute(&st.db).await?;
    state::mark_changed(&st.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct OverrideBody {
    pub label: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

pub async fn put_override(State(st): State<AppState>, _u: CurrentUser, Path((id, year)): Path<(String, i32)>, Json(b): Json<OverrideBody>) -> ApiResult<Json<Value>> {
    let label = b.label.map(|l| l.trim().chars().take(60).collect::<String>()).filter(|l| !l.is_empty());
    if label.is_none() && !b.hidden {
        sqlx::query("DELETE FROM date_override WHERE key_date_id = ? AND year = ?").bind(&id).bind(year).execute(&st.db).await?;
    } else {
        sqlx::query("INSERT INTO date_override(id, key_date_id, year, label, hidden) VALUES(?,?,?,?,?) ON CONFLICT(key_date_id, year) DO UPDATE SET label=excluded.label, hidden=excluded.hidden")
            .bind(state::new_id())
            .bind(&id)
            .bind(year)
            .bind(label)
            .bind(b.hidden)
            .execute(&st.db)
            .await?;
    }
    state::mark_changed(&st.db).await?;
    Ok(Json(json!({ "ok": true })))
}

/// POST /api/dates/import — a JSON object with a `dates` list, a JSON list, or CSV text.
pub async fn import_dates(State(st): State<AppState>, _u: CurrentUser, body: String) -> ApiResult<Json<Value>> {
    let mut incoming: Vec<DateBody> = Vec::new();
    let trimmed = body.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let v: Value = serde_json::from_str(trimmed).map_err(|_| ApiError::bad("That file isn't valid JSON"))?;
        let list = v.get("dates").cloned().unwrap_or(v);
        for d in list.as_array().cloned().unwrap_or_default() {
            let g = |a: &str, b: &str| d.get(a).or_else(|| d.get(b)).cloned().unwrap_or(Value::Null);
            incoming.push(DateBody {
                name: g("name", "name").as_str().unwrap_or("").to_string(),
                kind: g("kind", "type").as_str().unwrap_or("event").to_string(),
                month: g("month", "m").as_u64().unwrap_or(0) as u32,
                day: g("day", "d").as_u64().unwrap_or(0) as u32,
                start_year: g("start_year", "y").as_i64().map(|y| y as i32),
                colour: g("colour", "color").as_str().map(String::from),
                show: g("show", "show").as_bool(),
            });
        }
    } else {
        // CSV: name,type,day,month,year  (header row optional)
        for line in body.lines() {
            let cols: Vec<&str> = line.split(',').map(|c| c.trim().trim_matches('"')).collect();
            if cols.len() < 4 || cols[2].parse::<u32>().is_err() {
                continue;
            }
            incoming.push(DateBody {
                name: cols[0].to_string(),
                kind: cols[1].to_lowercase(),
                day: cols[2].parse().unwrap_or(0),
                month: cols[3].parse().unwrap_or(0),
                start_year: cols.get(4).and_then(|y| y.parse().ok()),
                colour: None,
                show: None,
            });
        }
    }
    let existing: Vec<(String, i64, i64)> = sqlx::query_as("SELECT lower(name), month, day FROM key_date").fetch_all(&st.db).await?;
    let mut seen: std::collections::HashSet<(String, i64, i64)> = existing.into_iter().collect();
    let (mut added, mut skipped) = (0, 0);
    for b in incoming {
        let key = (b.name.trim().to_lowercase(), b.month as i64, b.day as i64);
        if validate_date(&b).is_err() || seen.contains(&key) {
            skipped += 1;
            continue;
        }
        insert_date(&st, &b).await?;
        seen.insert(key);
        added += 1;
    }
    Ok(Json(json!({ "added": added, "skipped": skipped })))
}

pub async fn export_dates(State(st): State<AppState>, _u: CurrentUser) -> ApiResult<Response> {
    let rows: Vec<DateRow> = sqlx::query_as("SELECT id, name, kind, month, day, start_year, colour, show FROM key_date ORDER BY month, day, name").fetch_all(&st.db).await?;
    let body = serde_json::to_string_pretty(&json!({ "dates": rows, "exported_at": state::now() })).map_err(ApiError::internal)?;
    Ok(([(header::CONTENT_TYPE, "application/json"), (header::CONTENT_DISPOSITION, "attachment; filename=\"family-dates.json\"")], body).into_response())
}

async fn key_dates_for(st: &AppState, year: i32) -> ApiResult<Vec<KeyDate>> {
    let rows: Vec<DateRow> = sqlx::query_as("SELECT id, name, kind, month, day, start_year, colour, show FROM key_date").fetch_all(&st.db).await?;
    let ovs: Vec<(String, Option<String>, bool)> = sqlx::query_as("SELECT key_date_id, label, hidden FROM date_override WHERE year = ?").bind(year).fetch_all(&st.db).await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let o = ovs.iter().find(|o| o.0 == r.id);
            Some(KeyDate {
                kind: Kind::parse(&r.kind)?,
                id: r.id,
                name: r.name,
                month: r.month as u32,
                day: r.day as u32,
                start_year: r.start_year.map(|y| y as i32),
                colour: r.colour,
                show: r.show,
                override_label: o.and_then(|o| o.1.clone()),
                override_hidden: o.map(|o| o.2).unwrap_or(false),
            })
        })
        .collect())
}

/// Text margins from Settings: (from the trimmed edges, from the bound edge), in millimetres.
pub async fn margins(st: &AppState) -> (f64, f64) {
    let get = |k: &'static str, d: f64| async move { state::get_setting(&st.db, k).await.and_then(|v| v.parse().ok()).unwrap_or(d) };
    (get("safe_mm", render::SAFE_MM).await, get("bind_safe_mm", render::BIND_SAFE_MM).await)
}

async fn region(st: &AppState) -> Region {
    Region::parse(&state::get_setting(&st.db, "region").await.unwrap_or_default())
}

#[derive(Deserialize)]
pub struct EventsQuery {
    pub holidays: Option<bool>,
    pub extras: Option<bool>,
}

pub async fn year_events(State(st): State<AppState>, _u: CurrentUser, Path(year): Path<i32>, Query(q): Query<EventsQuery>) -> ApiResult<Json<Value>> {
    let dates = key_dates_for(&st, year).await?;
    let ev = events::year_events(year, &dates, q.holidays.unwrap_or(true), region(&st).await, q.extras.unwrap_or(true));
    let list: Vec<Value> = ev.into_iter().flat_map(|((m, d), v)| v.into_iter().map(move |e| json!({ "id": e.id, "month": m, "day": d, "label": e.label, "kind": e.kind, "colour": e.colour }))).collect();
    Ok(Json(Value::Array(list)))
}

// ---------- projects ----------

#[derive(Serialize, FromRow, Clone)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub year: i64,
    pub paper: String,
    pub week_start: i64,
    pub title: String,
    pub theme: String,
    pub theme_strength: String,
    pub background_upload_id: Option<String>,
    pub background_fit: String,
    pub layout: String,
    pub bleed: bool,
    /// Landscape pages; only used with two pages a month.
    pub landscape: bool,
    pub show_holidays: bool,
    pub show_extras: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl ProjectRow {
    /// Two pages a month (photos above the binding, dates below) rather than one.
    pub fn spread(&self) -> bool {
        self.layout == "spread"
    }

    pub fn paper(&self) -> Paper {
        let mut paper = Paper::parse(&self.paper).unwrap_or(Paper::A4);
        // shortcut: one page a month stays portrait; a landscape version needs photos beside the grid, not above it.
        paper.landscape = self.landscape && self.spread();
        paper
    }
}

/// Per-page settings. Pages without a row use the defaults.
#[derive(Serialize, FromRow, Clone)]
pub struct PageRow {
    pub page: i64,
    pub photo_layout: String,
    /// None: the calendar's background.
    pub theme: Option<String>,
    pub background_upload_id: Option<String>,
    /// None: the calendar's.
    pub background_fit: Option<String>,
    pub note: Option<String>,
    /// None: the month name (cover: the calendar's name).
    pub title_text: Option<String>,
    pub title_pos: String,
    pub title_style: String,
    pub title_ink: String,
    pub framed: bool,
}

const PAGE_COLS: &str = "page, photo_layout, theme, background_upload_id, background_fit, note, title_text, title_pos, title_style, title_ink, framed";

/// One photo in one slot of a page's layout.
#[derive(Serialize, FromRow, Clone)]
pub struct PhotoRow {
    pub page: i64,
    pub slot: i64,
    pub source: String,
    pub asset_id: Option<String>,
    pub upload_id: Option<String>,
    pub picked_by: Option<String>,
    pub asset_w: Option<i64>,
    pub asset_h: Option<i64>,
    pub crop_x: f64,
    pub crop_y: f64,
    pub crop_w: f64,
    pub crop_h: f64,
}

impl PhotoRow {
    pub fn crop(&self) -> Crop {
        Crop { x: self.crop_x, y: self.crop_y, w: self.crop_w, h: self.crop_h }
    }
}

/// A page's settings and the photos in its layout's slots (index = slot).
#[derive(Clone)]
pub struct PageData {
    pub row: PageRow,
    pub photos: Vec<Option<PhotoRow>>,
}

const PROJECT_COLS: &str = "id, name, year, paper, week_start, title, theme, theme_strength, background_upload_id, background_fit, layout, bleed, landscape, show_holidays, show_extras, created_at, updated_at";

pub async fn get_project_row(st: &AppState, id: &str) -> ApiResult<ProjectRow> {
    sqlx::query_as(&format!("SELECT {PROJECT_COLS} FROM project WHERE id = ?")).bind(id).fetch_optional(&st.db).await?.ok_or_else(ApiError::not_found)
}

pub async fn get_pages(st: &AppState, id: &str) -> ApiResult<Vec<PageData>> {
    let rows: Vec<PageRow> = sqlx::query_as(&format!("SELECT {PAGE_COLS} FROM project_page WHERE project_id = ?")).bind(id).fetch_all(&st.db).await?;
    let photos: Vec<PhotoRow> = sqlx::query_as("SELECT page, slot, source, asset_id, upload_id, picked_by, asset_w, asset_h, crop_x, crop_y, crop_w, crop_h FROM page_photo WHERE project_id = ?").bind(id).fetch_all(&st.db).await?;
    Ok((0..13)
        .map(|i| {
            let row = rows.iter().find(|r| r.page == i).cloned().unwrap_or(PageRow {
                page: i, photo_layout: "single".into(), theme: None, background_upload_id: None, background_fit: None, note: None,
                title_text: None, title_pos: "standard".into(), title_style: "serif".into(), title_ink: "light".into(), framed: false,
            });
            // Slots past the layout's count are kept (switching back restores them) but not used.
            let n = render::layout(&row.photo_layout).rects.len();
            let photos = (0..n as i64).map(|s| photos.iter().find(|p| p.page == i && p.slot == s).cloned()).collect();
            PageData { row, photos }
        })
        .collect())
}

/// Was a PDF made before the calendar, or anything shared by every calendar, last changed?
fn out_of_date(made: &str, project_changed: &str, shared_changed: &str) -> bool {
    made < project_changed || made < shared_changed
}

pub async fn list_projects(State(st): State<AppState>, _u: CurrentUser) -> ApiResult<Json<Value>> {
    let rows: Vec<ProjectRow> = sqlx::query_as(&format!("SELECT {PROJECT_COLS} FROM project ORDER BY year DESC, created_at DESC")).fetch_all(&st.db).await?;
    let counts: Vec<(String, i64)> = sqlx::query_as("SELECT project_id, count(DISTINCT page) FROM page_photo GROUP BY project_id").fetch_all(&st.db).await?;
    let last: Vec<(String, String, String)> = sqlx::query_as("SELECT project_id, id, created_at FROM render WHERE status = 'done' ORDER BY created_at").fetch_all(&st.db).await?;
    let shared = state::get_setting(&st.db, "print_changed_at").await.unwrap_or_default();
    let list: Vec<Value> = rows
        .into_iter()
        .map(|p| {
            let n = counts.iter().find(|c| c.0 == p.id).map(|c| c.1).unwrap_or(0);
            let r = last.iter().rev().find(|r| r.0 == p.id).map(|r| json!({ "id": r.1, "at": r.2, "stale": out_of_date(&r.2, &p.updated_at, &shared) }));
            let mut v = serde_json::to_value(&p).unwrap();
            v["photos"] = json!(n);
            v["last_render"] = r.unwrap_or(Value::Null);
            v
        })
        .collect();
    Ok(Json(Value::Array(list)))
}

async fn project_json(st: &AppState, id: &str) -> ApiResult<Value> {
    let p = get_project_row(st, id).await?;
    let pages = get_pages(st, id).await?;
    let users: Vec<(String, String)> = sqlx::query_as("SELECT id, name FROM user").fetch_all(&st.db).await?;
    let paper = p.paper();
    let page_list: Vec<Value> = pages
        .iter()
        .enumerate()
        .map(|(i, pd)| {
            let boxes = render::slot_boxes(paper, p.bleed, i, &pd.row.photo_layout, pd.row.framed, p.spread());
            let (pv_w, pv_h) = render::preview_mm(paper, p.bleed, i, p.spread());
            let slots: Vec<Value> = boxes
                .iter()
                .enumerate()
                .map(|(si, bx)| {
                    let mut v = match &pd.photos[si] {
                        Some(ph) => serde_json::to_value(ph).unwrap(),
                        None => json!({ "page": i, "slot": si, "source": null, "crop_x": 0, "crop_y": 0, "crop_w": 1, "crop_h": 1 }),
                    };
                    v["box_mm"] = json!([bx.2, bx.3]);
                    v["rect"] = json!([bx.0 / pv_w, bx.1 / pv_h, bx.2 / pv_w, bx.3 / pv_h]);
                    if let Some(ph) = &pd.photos[si] {
                        if let (Some(w), Some(h)) = (ph.asset_w, ph.asset_h) {
                            v["blurry"] = json!(images::estimate_dpi((w as f64, h as f64), ph.crop(), (bx.2, bx.3)) < images::MIN_DPI);
                        }
                    }
                    if let Some(pb) = pd.photos[si].as_ref().and_then(|r| r.picked_by.clone()) {
                        v["picked_by_name"] = json!(users.iter().find(|u| u.0 == pb).map(|u| u.1.clone()));
                    }
                    v
                })
                .collect();
            let mut v = serde_json::to_value(&pd.row).unwrap();
            v["slots"] = Value::Array(slots);
            v
        })
        .collect();
    let renders: Vec<(String, String, i64, Option<String>, Option<i64>, String, Option<String>)> =
        sqlx::query_as("SELECT id, status, progress, message, bytes, created_at, error FROM render WHERE project_id = ? ORDER BY created_at DESC LIMIT 10").bind(id).fetch_all(&st.db).await?;
    let shared = state::get_setting(&st.db, "print_changed_at").await.unwrap_or_default();
    let mut v = serde_json::to_value(&p).unwrap();
    v["pages"] = Value::Array(page_list);
    v["renders"] = Value::Array(renders.into_iter().map(|r| json!({ "id": r.0, "status": r.1, "progress": r.2, "message": r.3, "bytes": r.4, "created_at": r.5, "error": r.6, "stale": out_of_date(&r.5, &p.updated_at, &shared) })).collect());
    Ok(v)
}

pub async fn get_project(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(project_json(&st, &id).await?))
}

#[derive(Deserialize, Default)]
pub struct ProjectBody {
    pub name: Option<String>,
    pub year: Option<i32>,
    pub paper: Option<String>,
    pub week_start: Option<i64>,
    pub title: Option<String>,
    pub theme: Option<String>,
    pub theme_strength: Option<String>,
    pub background_upload_id: Option<Option<String>>,
    pub background_fit: Option<String>,
    pub bleed: Option<bool>,
    /// "photo-top" (one page a month) or "spread" (two pages a month).
    pub layout: Option<String>,
    pub landscape: Option<bool>,
    pub show_holidays: Option<bool>,
    pub show_extras: Option<bool>,
}

pub async fn create_project(State(st): State<AppState>, _u: CurrentUser, Json(b): Json<ProjectBody>) -> ApiResult<Json<Value>> {
    let now = chrono::Utc::now();
    let year = b.year.unwrap_or(if chrono::Datelike::month(&now) >= 9 { chrono::Datelike::year(&now) + 1 } else { chrono::Datelike::year(&now) });
    let id = state::new_id();
    let name = b.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("{year} calendar"));
    let ts = state::now();
    // US calendars start the week on Sunday; the UK ones on Monday.
    let week_start: i64 = if region(&st).await == Region::UnitedStates { 0 } else { 1 };
    sqlx::query("INSERT INTO project(id, name, year, title, week_start, created_at, updated_at) VALUES(?,?,?,?,?,?,?)").bind(&id).bind(name.trim()).bind(year).bind("Our family").bind(week_start).bind(&ts).bind(&ts).execute(&st.db).await?;
    Ok(Json(project_json(&st, &id).await?))
}

pub async fn update_project(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>, Json(b): Json<ProjectBody>) -> ApiResult<Json<Value>> {
    let mut p = get_project_row(&st, &id).await?;
    if let Some(v) = b.name { p.name = v.trim().chars().take(80).collect(); }
    if let Some(v) = b.year {
        if !(1900..2200).contains(&v) { return Err(ApiError::bad("Pick a year between 1900 and 2199")); }
        p.year = v as i64;
    }
    if let Some(v) = b.paper {
        if Paper::parse(&v).is_none() { return Err(ApiError::bad("Paper must be A5, A4 or A3")); }
        p.paper = v;
    }
    if let Some(v) = b.week_start { p.week_start = if v == 0 { 0 } else { 1 }; }
    if let Some(v) = b.title { p.title = v.trim().chars().take(40).collect(); }
    if let Some(v) = b.theme {
        if !motifs::valid_theme(&v) { return Err(ApiError::bad("Unknown background")); }
        p.theme = v;
    }
    if let Some(v) = b.theme_strength { p.theme_strength = if v == "bold" { "bold".into() } else { "soft".into() }; }
    if let Some(v) = b.background_upload_id { p.background_upload_id = v; }
    if let Some(v) = b.background_fit { p.background_fit = check_fit(v)?; }
    if let Some(v) = b.bleed { p.bleed = v; }
    if let Some(v) = b.layout {
        if v != "photo-top" && v != "spread" { return Err(ApiError::bad("Unknown page format")); }
        p.layout = v;
    }
    if let Some(v) = b.landscape { p.landscape = v; }
    if let Some(v) = b.show_holidays { p.show_holidays = v; }
    if let Some(v) = b.show_extras { p.show_extras = v; }
    sqlx::query("UPDATE project SET name=?, year=?, paper=?, week_start=?, title=?, theme=?, theme_strength=?, background_upload_id=?, background_fit=?, bleed=?, layout=?, landscape=?, show_holidays=?, show_extras=?, updated_at=? WHERE id=?")
        .bind(&p.name).bind(p.year).bind(&p.paper).bind(p.week_start).bind(&p.title).bind(&p.theme).bind(&p.theme_strength)
        .bind(&p.background_upload_id).bind(&p.background_fit).bind(p.bleed).bind(&p.layout).bind(p.landscape).bind(p.show_holidays).bind(p.show_extras).bind(state::now()).bind(&id)
        .execute(&st.db).await?;
    Ok(Json(project_json(&st, &id).await?))
}

pub async fn delete_project(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<StatusCode> {
    sqlx::query("DELETE FROM project WHERE id = ?").bind(&id).execute(&st.db).await?;
    let _ = tokio::fs::remove_dir_all(st.cfg.path(&format!("renders/{id}"))).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct CopyBody {
    pub year: Option<i32>,
    pub name: Option<String>,
}

/// POST /api/projects/{id}/copy — next year's calendar: same settings and page layouts, no photos or notes.
pub async fn copy_project(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>, Json(b): Json<CopyBody>) -> ApiResult<Json<Value>> {
    let p = get_project_row(&st, &id).await?;
    let year = b.year.unwrap_or(p.year as i32 + 1);
    let new_id = state::new_id();
    let ts = state::now();
    let name = b.name.unwrap_or_else(|| p.name.replace(&p.year.to_string(), &year.to_string()));
    sqlx::query("INSERT INTO project(id, name, year, paper, week_start, title, theme, theme_strength, background_upload_id, background_fit, layout, bleed, landscape, show_holidays, show_extras, created_at, updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&new_id).bind(&name).bind(year).bind(&p.paper).bind(p.week_start).bind(&p.title).bind(&p.theme).bind(&p.theme_strength)
        .bind(&p.background_upload_id).bind(&p.background_fit).bind(&p.layout).bind(p.bleed).bind(p.landscape).bind(p.show_holidays).bind(p.show_extras).bind(&ts).bind(&ts)
        .execute(&st.db).await?;
    sqlx::query(
        "INSERT INTO project_page(project_id, page, photo_layout, theme, background_upload_id, background_fit, title_pos, title_style, title_ink, framed)
         SELECT ?, page, photo_layout, theme, background_upload_id, background_fit, title_pos, title_style, title_ink, framed FROM project_page WHERE project_id = ?",
    )
        .bind(&new_id).bind(&id).execute(&st.db).await?;
    Ok(Json(project_json(&st, &new_id).await?))
}

#[derive(Deserialize)]
pub struct PageBody {
    pub photo_layout: Option<String>,
    /// Some(None) puts the page back on the calendar's background.
    #[serde(default, deserialize_with = "some_option")]
    pub theme: Option<Option<String>>,
    #[serde(default, deserialize_with = "some_option")]
    pub background_upload_id: Option<Option<String>>,
    pub background_fit: Option<String>,
    pub note: Option<String>,
    /// An empty string goes back to the month name.
    pub title_text: Option<String>,
    pub title_pos: Option<String>,
    pub title_style: Option<String>,
    pub title_ink: Option<String>,
    pub framed: Option<bool>,
}

/// Tells a missing field (None) apart from an explicit null (Some(None)).
fn some_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

fn check_fit(v: String) -> ApiResult<String> {
    if render::BACKGROUND_FIT.contains(&v.as_str()) { Ok(v) } else { Err(ApiError::bad("Unknown background fit")) }
}

fn is_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok()
}

fn check_page(page: i64) -> ApiResult<()> {
    if (0..=12).contains(&page) { Ok(()) } else { Err(ApiError::bad("Page must be 0 to 12")) }
}

async fn touch(st: &AppState, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE project SET updated_at = ? WHERE id = ?").bind(state::now()).bind(id).execute(&st.db).await?;
    Ok(())
}

/// PUT /api/projects/{id}/pages/{page} — the page's photo layout, background and note.
pub async fn put_page(State(st): State<AppState>, _u: CurrentUser, Path((id, page)): Path<(String, i64)>, Json(b): Json<PageBody>) -> ApiResult<Json<Value>> {
    check_page(page)?;
    get_project_row(&st, &id).await?;
    let mut row = get_pages(&st, &id).await?.swap_remove(page as usize).row;
    if let Some(l) = b.photo_layout {
        if !render::valid_layout(&l) {
            return Err(ApiError::bad("Unknown photo layout"));
        }
        row.photo_layout = l;
    }
    if let Some(t) = b.theme {
        if let Some(t) = &t {
            if !motifs::valid_theme(t) {
                return Err(ApiError::bad("Unknown background"));
            }
        }
        row.theme = t;
    }
    if let Some(u) = b.background_upload_id {
        if u.as_deref().is_some_and(|u| !is_uuid(u)) {
            return Err(ApiError::bad("Unknown design"));
        }
        row.background_upload_id = u;
    }
    if let Some(v) = b.background_fit {
        row.background_fit = Some(check_fit(v)?);
    }
    if let Some(n) = b.note {
        row.note = Some(n.trim().chars().take(60).collect::<String>()).filter(|n| !n.is_empty());
    }
    if let Some(t) = b.title_text {
        row.title_text = Some(t.trim().chars().take(40).collect::<String>()).filter(|t| !t.is_empty());
    }
    if let Some(v) = b.title_pos {
        if !render::TITLE_POS.contains(&v.as_str()) {
            return Err(ApiError::bad("Unknown heading position"));
        }
        row.title_pos = v;
    }
    if let Some(v) = b.title_style {
        if !render::TITLE_STYLE.contains(&v.as_str()) {
            return Err(ApiError::bad("Unknown heading style"));
        }
        row.title_style = v;
    }
    if let Some(v) = b.title_ink {
        row.title_ink = if v == "dark" { "dark".into() } else { "light".into() };
    }
    if let Some(v) = b.framed {
        row.framed = v;
    }
    sqlx::query(
        "INSERT INTO project_page(project_id, page, photo_layout, theme, background_upload_id, background_fit, note, title_text, title_pos, title_style, title_ink, framed) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(project_id, page) DO UPDATE SET photo_layout=excluded.photo_layout, theme=excluded.theme, background_upload_id=excluded.background_upload_id, background_fit=excluded.background_fit, note=excluded.note,
           title_text=excluded.title_text, title_pos=excluded.title_pos, title_style=excluded.title_style, title_ink=excluded.title_ink, framed=excluded.framed",
    )
    .bind(&id).bind(page).bind(&row.photo_layout).bind(&row.theme).bind(&row.background_upload_id).bind(&row.background_fit).bind(&row.note)
    .bind(&row.title_text).bind(&row.title_pos).bind(&row.title_style).bind(&row.title_ink).bind(row.framed)
    .execute(&st.db).await?;
    touch(&st, &id).await?;
    Ok(Json(project_json(&st, &id).await?))
}

#[derive(Deserialize)]
pub struct SlotBody {
    /// "immich" or "upload" sets the photo; leave out to change only the crop,
    /// or send neither source nor crop to clear the slot.
    pub source: Option<String>,
    pub asset_id: Option<String>,
    pub upload_id: Option<String>,
    pub asset_w: Option<i64>,
    pub asset_h: Option<i64>,
    pub crop: Option<Crop>,
}

/// PUT /api/projects/{id}/pages/{page}/slots/{slot} — one photo in the page's layout.
pub async fn put_slot(State(st): State<AppState>, user: CurrentUser, Path((id, page, slot)): Path<(String, i64, i64)>, Json(b): Json<SlotBody>) -> ApiResult<Json<Value>> {
    check_page(page)?;
    if !(0..6).contains(&slot) {
        return Err(ApiError::bad("Slot must be 0 to 5"));
    }
    get_project_row(&st, &id).await?;
    let (source, asset, upload, aw, ah) = match b.source.as_deref() {
        Some("immich") => {
            let a = b.asset_id.clone().filter(|a| is_uuid(a)).ok_or_else(|| ApiError::bad("Missing photo id"))?;
            ("immich", Some(a), None, b.asset_w, b.asset_h)
        }
        Some("upload") => {
            let u = b.upload_id.clone().filter(|a| is_uuid(a)).ok_or_else(|| ApiError::bad("Missing upload id"))?;
            let dims: Option<(i64, i64)> = sqlx::query_as("SELECT width, height FROM upload WHERE id = ?").bind(&u).fetch_optional(&st.db).await?;
            let (w, h) = dims.ok_or_else(|| ApiError::bad("Upload not found"))?;
            ("upload", None, Some(u), Some(w), Some(h))
        }
        Some(_) => return Err(ApiError::bad("Unknown photo source")),
        None => {
            match b.crop {
                // Only the crop changes.
                Some(c) => {
                    let c = c.clamped();
                    sqlx::query("UPDATE page_photo SET crop_x=?, crop_y=?, crop_w=?, crop_h=? WHERE project_id=? AND page=? AND slot=?")
                        .bind(c.x).bind(c.y).bind(c.w).bind(c.h).bind(&id).bind(page).bind(slot)
                        .execute(&st.db).await?;
                }
                None => {
                    sqlx::query("DELETE FROM page_photo WHERE project_id=? AND page=? AND slot=?").bind(&id).bind(page).bind(slot).execute(&st.db).await?;
                }
            }
            touch(&st, &id).await?;
            return Ok(Json(project_json(&st, &id).await?));
        }
    };
    let crop = b.crop.map(|c| c.clamped()).unwrap_or(Crop::FULL);
    sqlx::query(
        "INSERT INTO page_photo(project_id, page, slot, source, asset_id, upload_id, picked_by, asset_w, asset_h, crop_x, crop_y, crop_w, crop_h) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(project_id, page, slot) DO UPDATE SET source=excluded.source, asset_id=excluded.asset_id, upload_id=excluded.upload_id, picked_by=excluded.picked_by,
         asset_w=excluded.asset_w, asset_h=excluded.asset_h, crop_x=excluded.crop_x, crop_y=excluded.crop_y, crop_w=excluded.crop_w, crop_h=excluded.crop_h",
    )
    .bind(&id).bind(page).bind(slot).bind(source).bind(asset).bind(upload).bind(&user.id).bind(aw).bind(ah)
    .bind(crop.x).bind(crop.y).bind(crop.w).bind(crop.h)
    .execute(&st.db).await?;
    touch(&st, &id).await?;
    Ok(Json(project_json(&st, &id).await?))
}

// ---------- photos for pages ----------

/// The key to fetch a page's photo with: whoever picked it, else the viewer.
pub async fn key_for(st: &AppState, picked_by: Option<&str>, fallback: Option<&str>) -> Option<String> {
    if let Some(pb) = picked_by {
        let enc: Option<Option<String>> = sqlx::query_scalar("SELECT immich_key FROM user WHERE id = ?").bind(pb).fetch_optional(&st.db).await.ok().flatten();
        if let Some(k) = enc.flatten().and_then(|e| state::decrypt(&st.cipher, &e)) {
            return Some(k);
        }
    }
    fallback.map(String::from)
}

/// Raw bytes for a page photo at preview or print quality.
pub async fn page_photo_bytes(st: &AppState, c: Option<&Client>, row: &PhotoRow, print: bool, fallback_key: Option<&str>) -> anyhow::Result<Option<Vec<u8>>> {
    match row.source.as_str() {
        "upload" => {
            let Some(uid) = &row.upload_id else { return Ok(None) };
            let path = st.cfg.path(&format!("uploads/{uid}.jpg"));
            Ok(Some(tokio::fs::read(path).await?))
        }
        "immich" => {
            let (Some(c), Some(aid)) = (c, &row.asset_id) else { return Ok(None) };
            let key = key_for(st, row.picked_by.as_deref(), fallback_key).await.ok_or_else(|| anyhow::anyhow!("no Immich key for this photo"))?;
            if print {
                Ok(Some(c.print_image(&key, aid).await?))
            } else {
                Ok(Some(cached_thumb(st, c, &key, aid, "preview").await?.1))
            }
        }
        _ => Ok(None),
    }
}

async fn cached_thumb(st: &AppState, c: &Client, key: &str, id: &str, size: &str) -> anyhow::Result<(String, Vec<u8>)> {
    let path = st.cfg.path(&format!("cache/thumbs/{size}/{id}"));
    if let Ok(bytes) = tokio::fs::read(&path).await {
        let ct = image::guess_format(&bytes).map(|f| f.to_mime_type().to_string()).unwrap_or_else(|_| "image/jpeg".into());
        return Ok((ct, bytes));
    }
    let (ct, bytes) = c.thumbnail(key, id, size).await?;
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    tokio::fs::write(&path, &bytes).await?;
    Ok((ct, bytes))
}

/// An uploaded design, scaled for the full page: cropped to its shape, or `whole`.
async fn custom_background(st: &AppState, upload_id: &str, whole: bool, box_mm: (f64, f64), dpi: f64) -> Option<Vec<u8>> {
    let bytes = tokio::fs::read(st.cfg.path(&format!("uploads/{upload_id}.jpg"))).await.ok()?;
    tokio::task::spawn_blocking(move || {
        let box_mm = if whole { images::whole_box(&bytes, box_mm.0).ok()? } else { box_mm };
        images::prepare(&bytes, Crop::FULL, box_mm, dpi, 85).ok().map(|p| p.jpeg)
    })
    .await
    .ok()
    .flatten()
}

/// Renderer input. `photos[page][slot]` holds prepared JPEGs; `only` limits the
/// background work to the pages being drawn (the preview draws one).
pub async fn build_input(st: &AppState, p: &ProjectRow, pages: &[PageData], mut photos: Vec<Vec<Option<Vec<u8>>>>, bg_dpi: f64, only: Option<usize>) -> ApiResult<ProjectInput> {
    let year = p.year as i32;
    let dates = key_dates_for(st, year).await?;
    let events = events::year_events(year, &dates, p.show_holidays, region(st).await, p.show_extras);
    let paper = p.paper();
    let page_box = render::photo_box(paper, p.bleed, 0, false);
    photos.resize(13, Vec::new());
    let mut designs: std::collections::HashMap<(String, bool), Option<Vec<u8>>> = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(13);
    for (i, (pd, ph)) in pages.iter().zip(photos).enumerate() {
        let theme = pd.row.theme.clone().unwrap_or_else(|| p.theme.clone());
        // A page with its own background has its own fit.
        let custom_fit = pd.row.background_fit.clone().filter(|_| pd.row.theme.is_some()).unwrap_or_else(|| p.background_fit.clone());
        let mut custom_bg = None;
        // The cover shows its background only round framed photos.
        if theme == "custom" && (i > 0 || pd.row.framed) && only.is_none_or(|o| o == i) {
            // The page's own design, else the calendar's.
            let upload = if pd.row.theme.is_some() { pd.row.background_upload_id.clone() } else { None }.or_else(|| p.background_upload_id.clone());
            if let Some(u) = upload {
                let key = (u, custom_fit != "cover");
                if !designs.contains_key(&key) {
                    let bytes = custom_background(st, &key.0, key.1, page_box, bg_dpi).await;
                    designs.insert(key.clone(), bytes);
                }
                custom_bg = designs[&key].clone();
            }
        }
        let r = &pd.row;
        out.push(PageInput {
            layout: r.photo_layout.clone(), photos: ph, theme, custom_bg, custom_fit, note: r.note.clone(), framed: r.framed,
            title_text: r.title_text.clone(), title_pos: r.title_pos.clone(), title_style: r.title_style.clone(), title_ink: r.title_ink.clone(),
        });
    }
    let (safe_mm, bind_safe_mm) = margins(st).await;
    Ok(ProjectInput { year, paper, bleed: p.bleed, week_start: p.week_start as u32, spread: p.spread(), safe_mm, bind_safe_mm, title: p.title.clone(), strength: p.theme_strength.clone(), events, pages: out })
}

/// GET /api/projects/{id}/preview/{page} — one page as SVG with preview-size photos.
pub async fn preview(State(st): State<AppState>, user: CurrentUser, Path((id, page)): Path<(String, usize)>) -> ApiResult<Response> {
    if page > 12 {
        return Err(ApiError::bad("Page must be 0 to 12"));
    }
    let p = get_project_row(&st, &id).await?;
    let pages = get_pages(&st, &id).await?;
    let paper = p.paper();
    let c = client(&st).await.ok();
    let mut photos: Vec<Vec<Option<Vec<u8>>>> = vec![Vec::new(); 13];
    let mut warnings = Vec::new();
    let boxes = render::slot_boxes(paper, p.bleed, page, &pages[page].row.photo_layout, pages[page].row.framed, p.spread());
    for (si, row) in pages[page].photos.iter().enumerate() {
        let Some(row) = row else {
            photos[page].push(None);
            continue;
        };
        let bx = (boxes[si].2, boxes[si].3);
        let crop = row.crop();
        let cache = st.cfg.path(&format!("cache/preview/{}.jpg", state::sha256_hex(format!("{:?}{:?}{:?}{:?}", row.asset_id, row.upload_id, crop, bx).as_bytes())));
        let jpeg = match tokio::fs::read(&cache).await {
            Ok(b) => Some(b),
            Err(_) => match page_photo_bytes(&st, c.as_ref(), row, false, user.key.as_deref()).await {
                Ok(Some(bytes)) => {
                    let prepared = tokio::task::spawn_blocking(move || images::prepare(&bytes, crop, bx, 120.0, 80)).await.map_err(ApiError::internal)??;
                    if let Some(dir) = cache.parent() {
                        let _ = tokio::fs::create_dir_all(dir).await;
                    }
                    let _ = tokio::fs::write(&cache, &prepared.jpeg).await;
                    Some(prepared.jpeg)
                }
                Ok(None) => None,
                Err(e) => {
                    warnings.push(format!("Photo {} unavailable: {e}", si + 1));
                    None
                }
            },
        };
        photos[page].push(jpeg);
    }
    let input = build_input(&st, &p, &pages, photos, 60.0, Some(page)).await?;
    let _permit = st.heavy.acquire().await.map_err(ApiError::internal)?;
    let svg = tokio::task::spawn_blocking(move || render::preview_svg(&input, page)).await.map_err(ApiError::internal)??;
    let mut resp = ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "no-store")], svg).into_response();
    if !warnings.is_empty() {
        if let Ok(v) = HeaderValue::from_str(&warnings.join("; ").replace(['\n', '\r'], " ")) {
            resp.headers_mut().insert("x-preview-warning", v);
        }
    }
    Ok(resp)
}

// ---------- renders ----------

pub async fn start_render(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    get_project_row(&st, &id).await?;
    let busy: Option<String> = sqlx::query_scalar("SELECT id FROM render WHERE project_id = ? AND status IN ('queued','running')").bind(&id).fetch_optional(&st.db).await?;
    if let Some(r) = busy {
        return Ok(Json(json!({ "id": r })));
    }
    let rid = state::new_id();
    sqlx::query("INSERT INTO render(id, project_id, status, progress, message, created_at) VALUES(?,?, 'queued', 0, 'Waiting to start', ?)").bind(&rid).bind(&id).bind(state::now()).execute(&st.db).await?;
    st.render_tx.send(rid.clone()).map_err(ApiError::internal)?;
    Ok(Json(json!({ "id": rid })))
}

pub async fn get_render(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let r: (String, String, String, i64, Option<String>, Option<i64>, Option<String>, String) =
        sqlx::query_as("SELECT id, project_id, status, progress, message, bytes, error, created_at FROM render WHERE id = ?").bind(&id).fetch_optional(&st.db).await?.ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "id": r.0, "project_id": r.1, "status": r.2, "progress": r.3, "message": r.4, "bytes": r.5, "error": r.6, "created_at": r.7 })))
}

pub async fn render_pdf(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<Response> {
    let r: (Option<String>, String) = sqlx::query_as("SELECT r.pdf_path, p.name FROM render r JOIN project p ON p.id = r.project_id WHERE r.id = ? AND r.status = 'done'")
        .bind(&id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let path = r.0.ok_or_else(ApiError::not_found)?;
    let file = tokio::fs::File::open(st.cfg.path(&path)).await.map_err(|_| ApiError::not_found())?;
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let safe: String = r.1.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == ' ' { c } else { '-' }).collect::<String>().trim().replace(' ', "-");
    let stream = Body::from_stream(tokio_util::io::ReaderStream::with_capacity(file, 256 * 1024));
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(header::CONTENT_LENGTH, len)
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.pdf\"", if safe.is_empty() { "calendar".into() } else { safe }))
        .body(stream)
        .map_err(ApiError::internal)?)
}

// ---------- uploads ----------

#[derive(Deserialize)]
pub struct UploadQuery {
    pub kind: Option<String>,
}

pub async fn upload(State(st): State<AppState>, _u: CurrentUser, Query(q): Query<UploadQuery>, mut mp: Multipart) -> ApiResult<Json<Value>> {
    let kind = if q.kind.as_deref() == Some("background") { "background" } else { "photo" };
    let field = mp.next_field().await.map_err(|e| ApiError::bad(e.to_string()))?.ok_or_else(|| ApiError::bad("No file sent"))?;
    let data = field.bytes().await.map_err(|e| ApiError::bad(format!("Upload failed: {e}")))?;
    let raw = data.to_vec();
    let prepared = tokio::task::spawn_blocking(move || images::normalise_upload(&raw))
        .await
        .map_err(ApiError::internal)?
        .map_err(|_| ApiError::bad("That file isn't a JPEG, PNG or WebP image. iPhone HEIC photos: pick them from Immich instead."))?;
    let id = state::new_id();
    let dir = st.cfg.path("uploads");
    tokio::fs::create_dir_all(&dir).await.map_err(ApiError::internal)?;
    tokio::fs::write(dir.join(format!("{id}.jpg")), &prepared.jpeg).await.map_err(ApiError::internal)?;
    // A smaller copy for the crop screen.
    let jpeg = prepared.jpeg.clone();
    if let Ok(Ok(small)) = tokio::task::spawn_blocking(move || {
        let (w, h) = images::dimensions(&jpeg)?;
        let long = 1600.0_f64.min(w.max(h) as f64);
        let bx = if w >= h { (long, long * h as f64 / w as f64) } else { (long * w as f64 / h as f64, long) };
        images::prepare(&jpeg, Crop::FULL, bx, 25.4, 82)
    })
    .await
    {
        let _ = tokio::fs::write(dir.join(format!("{id}.preview.jpg")), &small.jpeg).await;
    }
    sqlx::query("INSERT INTO upload(id, kind, path, width, height, sha256, created_at) VALUES(?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(kind)
        .bind(format!("uploads/{id}.jpg"))
        .bind(prepared.width)
        .bind(prepared.height)
        .bind(state::sha256_hex(&prepared.jpeg))
        .bind(state::now())
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "id": id, "width": prepared.width, "height": prepared.height, "kind": kind })))
}

pub async fn list_uploads(State(st): State<AppState>, _u: CurrentUser, Query(q): Query<UploadQuery>) -> ApiResult<Json<Value>> {
    let kind = q.kind.unwrap_or_else(|| "background".into());
    let rows: Vec<(String, i64, i64, String)> = sqlx::query_as("SELECT id, width, height, created_at FROM upload WHERE kind = ? ORDER BY created_at DESC").bind(kind).fetch_all(&st.db).await?;
    Ok(Json(Value::Array(rows.into_iter().map(|r| json!({ "id": r.0, "width": r.1, "height": r.2, "created_at": r.3 })).collect())))
}

pub async fn upload_image(State(st): State<AppState>, _u: CurrentUser, Path(id): Path<String>) -> ApiResult<Response> {
    if !is_uuid(&id) {
        return Err(ApiError::not_found());
    }
    let dir = st.cfg.path("uploads");
    let bytes = match tokio::fs::read(dir.join(format!("{id}.preview.jpg"))).await {
        Ok(b) => b,
        Err(_) => tokio::fs::read(dir.join(format!("{id}.jpg"))).await.map_err(|_| ApiError::not_found())?,
    };
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")], bytes).into_response())
}

// ---------- Immich picker ----------

pub async fn immich_albums(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Json<Value>> {
    Ok(Json(client(&st).await?.albums(user.key()?).await?))
}

pub async fn immich_people(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Json<Value>> {
    Ok(Json(client(&st).await?.people(user.key()?).await?))
}

#[derive(Deserialize)]
pub struct SearchBody {
    pub album_id: Option<String>,
    pub person_id: Option<String>,
    pub taken_after: Option<String>,
    pub taken_before: Option<String>,
    pub query: Option<String>,
    pub page: Option<u32>,
}

pub async fn immich_search(State(st): State<AppState>, user: CurrentUser, Json(b): Json<SearchBody>) -> ApiResult<Json<Value>> {
    let c = client(&st).await?;
    let key = user.key()?;
    let page = b.page.unwrap_or(1);
    let result = if let Some(q) = b.query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        c.smart(key, q, page).await?
    } else {
        let mut f = Map::new();
        if let Some(a) = b.album_id.filter(|a| is_uuid(a)) {
            f.insert("albumIds".into(), json!([a]));
        }
        if let Some(p) = b.person_id.filter(|a| is_uuid(a)) {
            f.insert("personIds".into(), json!([p]));
        }
        if let Some(t) = b.taken_after {
            f.insert("takenAfter".into(), json!(t));
        }
        if let Some(t) = b.taken_before {
            f.insert("takenBefore".into(), json!(t));
        }
        c.search(key, f, page).await?
    };
    Ok(Json(json!({ "items": result.items, "next_page": result.next_page })))
}

#[derive(Deserialize)]
pub struct ThumbQuery {
    pub size: Option<String>,
}

pub async fn immich_thumb(State(st): State<AppState>, user: CurrentUser, Path(id): Path<String>, Query(q): Query<ThumbQuery>) -> ApiResult<Response> {
    if !is_uuid(&id) {
        return Err(ApiError::not_found());
    }
    let size = match q.size.as_deref() {
        Some("preview") => "preview",
        _ => "thumbnail",
    };
    let c = client(&st).await?;
    let (ct, bytes) = cached_thumb(&st, &c, user.key()?, &id, size).await.map_err(|e| match e.downcast::<crate::immich::ImmichError>() {
        Ok(ie) => ApiError::from(ie),
        Err(e) => ApiError::internal(e),
    })?;
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "private, max-age=604800".to_string())], bytes).into_response())
}

// ---------- themes ----------

pub async fn themes() -> Json<Value> {
    let mut list = vec![json!({ "key": "plain", "label": "Plain white" }), json!({ "key": "seasonal", "label": "Seasonal" })];
    list.extend(motifs::THEMES.iter().map(|t| json!({ "key": t.key, "label": t.label })));
    list.push(json!({ "key": "custom", "label": "My own design" }));
    let layouts: Vec<Value> = render::LAYOUTS.iter().map(|l| json!({ "key": l.key, "label": l.label, "rects": l.rects })).collect();
    Json(json!({ "themes": list, "seasonal": motifs::SEASON, "layouts": layouts }))
}

#[derive(Deserialize)]
pub struct SwatchQuery {
    pub strength: Option<String>,
}

pub async fn theme_swatch(Path(key): Path<String>, Query(q): Query<SwatchQuery>) -> ApiResult<Response> {
    let key = key.trim_end_matches(".svg");
    let t = motifs::THEMES.iter().find(|t| t.key == key).ok_or_else(ApiError::not_found)?;
    let alpha = if q.strength.as_deref() == Some("bold") { 0.95 } else { 0.6 };
    let svg = motifs::svg(t, 64.0, 48.0, 13.0, 7, alpha);
    Ok(([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "public, max-age=86400")], svg).into_response())
}
