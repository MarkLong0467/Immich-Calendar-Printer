mod api;
mod auth;
mod events;
mod images;
mod immich;
mod jobs;
mod motifs;
mod render;
mod state;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{header, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rust_embed::Embed;
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use state::{AppState, Config, Inner};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, Semaphore};

#[derive(Embed)]
#[folder = "../web/build"]
#[allow_missing = true]
struct Web;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()))
        .with_target(false)
        .init();

    let cfg = Config::from_env();
    std::fs::create_dir_all(&cfg.data_dir)?;
    for d in ["uploads", "renders", "cache", "backups"] {
        std::fs::create_dir_all(cfg.path(d))?;
    }
    let secret = state::load_secret(&cfg)?;

    let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", cfg.path("calendar.db").display()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(10));
    let db = SqlitePoolOptions::new().max_connections(4).connect_with(opts).await?;
    let migrator = sqlx::migrate!("./migrations");
    // Copy the database before an upgrade changes it (none on a fresh install).
    let applied: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success = 1").fetch_all(&db).await.unwrap_or_default();
    if !applied.is_empty() && migrator.iter().any(|m| !applied.contains(&m.version)) {
        let path = cfg.path(&format!("backups/before-upgrade-{}.db", chrono::Utc::now().format("%Y%m%d-%H%M%S")));
        sqlx::query("VACUUM INTO ?").bind(path.display().to_string()).execute(&db).await?;
        tracing::info!("database copied to {} before upgrading", path.display());
    }
    migrator.run(&db).await?;

    let (tx, rx) = mpsc::unbounded_channel();
    let setup_code = if state::immich_url(&db).await.is_none() {
        let code = state::setup_code();
        tracing::info!("────────────────────────────────────────────");
        tracing::info!("  First-time setup code: {code}");
        tracing::info!("  Open the calendar in a browser and enter it.");
        tracing::info!("────────────────────────────────────────────");
        Some(code)
    } else {
        None
    };
    let st: AppState = Arc::new(Inner {
        db,
        cipher: state::cipher_from(&secret),
        setup_code: Mutex::new(setup_code),
        login_attempts: Mutex::new(HashMap::new()),
        render_tx: tx,
        heavy: Semaphore::new(2),
        cfg: cfg.clone(),
    });

    tokio::spawn(jobs::render_worker(st.clone(), rx));
    tokio::spawn(jobs::backups(st.clone()));

    let api = Router::new()
        .route("/health", get(health))
        .route("/status", get(auth::status))
        .route("/setup", post(auth::setup))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/disconnect", post(auth::disconnect))
        .route("/settings", put(auth::put_settings))
        .route("/dates", get(api::list_dates).post(api::create_date))
        .route("/dates/import", post(api::import_dates))
        .route("/dates/export", get(api::export_dates))
        .route("/dates/{id}", put(api::update_date).delete(api::delete_date))
        .route("/dates/{id}/overrides/{year}", put(api::put_override))
        .route("/years/{year}/events", get(api::year_events))
        .route("/projects", get(api::list_projects).post(api::create_project))
        .route("/projects/{id}", get(api::get_project).put(api::update_project).delete(api::delete_project))
        .route("/projects/{id}/copy", post(api::copy_project))
        .route("/projects/{id}/pages/{page}", put(api::put_page))
        .route("/projects/{id}/pages/{page}/slots/{slot}", put(api::put_slot))
        .route("/projects/{id}/preview/{page}", get(api::preview))
        .route("/projects/{id}/render", post(api::start_render))
        .route("/renders/{id}", get(api::get_render))
        .route("/renders/{id}/pdf", get(api::render_pdf))
        .route("/uploads", get(api::list_uploads).post(api::upload).layer(DefaultBodyLimit::max(50 * 1024 * 1024)))
        .route("/uploads/{id}/image", get(api::upload_image))
        .route("/immich/albums", get(api::immich_albums))
        .route("/immich/people", get(api::immich_people))
        .route("/immich/search", post(api::immich_search))
        .route("/immich/thumb/{id}", get(api::immich_thumb))
        .route("/themes", get(api::themes))
        .route("/themes/{key}", get(api::theme_swatch))
        .fallback(|| async { (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))) })
        .layer(middleware::from_fn(csrf));

    let app = Router::new().nest("/api", api).fallback(static_files).with_state(st);

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], cfg.port));
    tracing::info!("Kinfolio listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }))
}

/// Writes must carry a custom header, which browsers won't add cross-site.
async fn csrf(req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe && req.headers().get("x-requested-with").and_then(|v| v.to_str().ok()) != Some("kinfolio") {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Missing request header" }))).into_response();
    }
    next.run(req).await
}

async fn static_files(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (file, cache) = match Web::get(path).filter(|_| !path.is_empty()) {
        Some(f) => (f, path.starts_with("_app/immutable/")),
        None => match Web::get("index.html") {
            Some(f) => (f, false),
            None => return (StatusCode::NOT_FOUND, "Front end not built").into_response(),
        },
    };
    let mime = file.metadata.mimetype().to_string();
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, if cache { "public, max-age=31536000, immutable" } else { "no-cache" })
        .body(Body::from(file.data.into_owned()))
        .unwrap()
}

async fn shutdown() {
    let ctrl_c = async { let _ = tokio::signal::ctrl_c().await; };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("shutting down");
}

async fn healthcheck() -> anyhow::Result<()> {
    let port = std::env::var("PORT").ok().and_then(|p| p.parse::<u16>().ok()).unwrap_or(8080);
    let r = reqwest::Client::new().get(format!("http://127.0.0.1:{port}/api/health")).timeout(std::time::Duration::from_secs(4)).send().await;
    match r {
        Ok(r) if r.status().is_success() => Ok(()),
        _ => std::process::exit(1),
    }
}
