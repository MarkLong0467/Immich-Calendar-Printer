//! First-run setup, sign-in through Immich, sessions, and app settings.

use crate::immich::{self, Auth, Client, ImmichError};
use crate::state::{self, AppState};
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const COOKIE: &str = "fc_session";
const SESSION_DAYS: i64 = 90;

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn bad(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::BAD_REQUEST, msg.into())
    }
    pub fn not_found() -> Self {
        ApiError(StatusCode::NOT_FOUND, "Not found".into())
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!("{e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server. Check the container log.".into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::internal(e)
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError::internal(e)
    }
}

impl From<ImmichError> for ApiError {
    fn from(e: ImmichError) -> Self {
        let code = match e {
            ImmichError::Unreachable(_) => StatusCode::BAD_GATEWAY,
            ImmichError::BadLogin => StatusCode::UNAUTHORIZED,
            ImmichError::Unauthorized => StatusCode::CONFLICT,
            ImmichError::Forbidden(_) => StatusCode::FORBIDDEN,
            ImmichError::NotFound => StatusCode::NOT_FOUND,
            ImmichError::Other(..) => StatusCode::BAD_GATEWAY,
        };
        ApiError(code, e.to_string())
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// The signed-in person, with their decrypted Immich key (if connected).
#[derive(Clone)]
pub struct CurrentUser {
    pub id: String,
    pub name: String,
    pub email: String,
    pub key: Option<String>,
}

impl CurrentUser {
    pub fn key(&self) -> ApiResult<&str> {
        self.key.as_deref().ok_or_else(|| ApiError(StatusCode::CONFLICT, "Your Immich connection has ended; sign in again.".into()))
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar.get(COOKIE).map(|c| c.value().to_string()).ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Please sign in".into()))?;
        let row: Option<(String, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT u.id, u.name, u.email, u.immich_key, s.expires_at FROM session s JOIN user u ON u.id = s.user_id WHERE s.token_hash = ?",
        )
        .bind(state::sha256_hex(token.as_bytes()))
        .fetch_optional(&st.db)
        .await?;
        let (id, name, email, enc, expires) = row.ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Please sign in".into()))?;
        if expires < state::now() {
            return Err(ApiError(StatusCode::UNAUTHORIZED, "Your session has expired; please sign in".into()));
        }
        let key = enc.and_then(|e| state::decrypt(&st.cipher, &e));
        Ok(CurrentUser { id, name, email, key })
    }
}

pub async fn client(st: &AppState) -> ApiResult<Client> {
    let url = state::immich_url(&st.db).await.ok_or_else(|| ApiError(StatusCode::PRECONDITION_FAILED, "Immich isn't connected yet".into()))?;
    Ok(Client::new(&url))
}

/// GET /api/status — what the front end needs to decide which screen to show.
pub async fn status(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let url = state::immich_url(&st.db).await;
    let mut parts = axum::http::Request::new(()).into_parts().0;
    parts.headers = headers;
    let user = CurrentUser::from_request_parts(&mut parts, &st).await.ok();
    let margins = crate::api::margins(&st).await;
    Ok(Json(json!({
        "setup_done": url.is_some(),
        "immich_url": url,
        "prefill_url": st.cfg.immich_url_prefill,
        "auth_mode": st.cfg.auth_mode.as_str(),
        "user": user.as_ref().map(|u| json!({ "id": u.id, "name": u.name, "email": u.email, "connected": u.key.is_some() })),
        "region": crate::events::Region::parse(&state::get_setting(&st.db, "region").await.unwrap_or_default()).as_str(),
        "margins": { "safe_mm": margins.0, "bind_safe_mm": margins.1 },
    })))
}

#[derive(Deserialize)]
pub struct SetupBody {
    pub immich_url: String,
    pub code: Option<String>,
    #[serde(default)]
    pub save: bool,
}

/// Check an Immich address: reachable, really Immich, recent enough.
async fn check_url(url: &str) -> ApiResult<Value> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(ApiError::bad("The address must start with http:// or https://"));
    }
    let c = Client::new(url);
    c.ping().await?;
    let v = c.version().await?;
    if (v.major, v.minor) < immich::MIN_VERSION {
        return Err(ApiError::bad(format!("Immich {}.{}.{} is too old; update Immich to v{}.{} or later", v.major, v.minor, v.patch, immich::MIN_VERSION.0, immich::MIN_VERSION.1)));
    }
    Ok(json!({ "ok": true, "version": format!("{}.{}.{}", v.major, v.minor, v.patch), "v3": v.major >= 3 }))
}

/// POST /api/setup — first-run: needs the code from the log. After setup, signed-in users only.
pub async fn setup(State(st): State<AppState>, headers: HeaderMap, Json(body): Json<SetupBody>) -> ApiResult<Json<Value>> {
    let done = state::immich_url(&st.db).await.is_some();
    if done {
        let mut parts = axum::http::Request::new(()).into_parts().0;
        parts.headers = headers;
        CurrentUser::from_request_parts(&mut parts, &st).await?;
    } else {
        let expected = st.setup_code.lock().unwrap().clone();
        let given = body.code.as_deref().unwrap_or("").trim().to_uppercase();
        if expected.as_deref() != Some(given.as_str()) {
            return Err(ApiError(StatusCode::FORBIDDEN, "That setup code isn't right. Find it with: docker logs kinfolio".into()));
        }
    }
    let url = immich::normalise_base(&body.immich_url);
    let report = check_url(&url).await?;
    if body.save {
        let old = state::immich_url(&st.db).await;
        if old.as_deref() != Some(url.as_str()) && old.is_some() {
            // A different server: stored keys belong to the old one.
            sqlx::query("UPDATE user SET immich_key = NULL, immich_key_id = NULL").execute(&st.db).await?;
        }
        state::set_setting(&st.db, "immich_url", &url).await?;
        *st.setup_code.lock().unwrap() = None;
        tracing::info!("Immich address set to {url}");
    }
    Ok(Json(report))
}

fn rate_limited(st: &AppState, key: &str) -> bool {
    let mut map = st.login_attempts.lock().unwrap();
    let now = Instant::now();
    let v = map.entry(key.to_string()).or_default();
    v.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
    v.push(now);
    v.len() > 5
}

#[derive(Deserialize)]
pub struct LoginBody {
    pub email: Option<String>,
    pub password: Option<String>,
    pub api_key: Option<String>,
}

fn client_ip(headers: &HeaderMap) -> String {
    headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.split(',').next()).unwrap_or("local").trim().to_string()
}

/// POST /api/auth/login — Immich email + password (or a pasted key in apikey mode).
pub async fn login(State(st): State<AppState>, headers: HeaderMap, jar: CookieJar, Json(body): Json<LoginBody>) -> ApiResult<(CookieJar, Json<Value>)> {
    if rate_limited(&st, &client_ip(&headers)) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Too many attempts; wait a minute and try again".into()));
    }
    let c = client(&st).await?;
    // A pasted API key signs in directly (when allowed); otherwise it's the email and password through Immich.
    let (me, key) = match (st.cfg.auth_mode.allows_key(), &body.api_key) {
        (true, Some(k)) if !k.trim().is_empty() => {
            let k = k.trim().to_string();
            let me = c.me(&Auth::Key(&k)).await.map_err(|e| match e {
                ImmichError::Unauthorized => ApiError(StatusCode::UNAUTHORIZED, "Immich didn't accept that key".into()),
                e => e.into(),
            })?;
            (me, immich::CreatedKey { id: String::new(), secret: k })
        }
        _ => {
            if !st.cfg.auth_mode.allows_password() {
                return Err(ApiError::bad("Paste an Immich API key to sign in"));
            }
            let email = body.email.as_deref().unwrap_or("").trim();
            let password = body.password.as_deref().unwrap_or("");
            if email.is_empty() || password.is_empty() {
                return Err(ApiError::bad("Enter your Immich email and password"));
            }
            let token = c.login(email, password).await?;
            let me = c.me(&Auth::Bearer(&token)).await;
            let me = match me {
                Ok(m) => m,
                Err(e) => {
                    c.logout(&token).await;
                    return Err(e.into());
                }
            };
            if !st.cfg.allowed_users.is_empty() && !st.cfg.allowed_users.contains(&me.email.to_lowercase()) {
                c.logout(&token).await;
                return Err(ApiError(StatusCode::FORBIDDEN, "This Immich account isn't allowed to use the calendar".into()));
            }
            // Reuse a stored key if it still works; otherwise make a new one.
            let existing: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT immich_key, immich_key_id FROM user WHERE id = ?").bind(&me.id).fetch_optional(&st.db).await?;
            let reuse = match existing {
                Some((Some(enc), Some(kid))) => match state::decrypt(&st.cipher, &enc) {
                    Some(k) if c.me(&Auth::Key(&k)).await.is_ok() => Some(immich::CreatedKey { id: kid, secret: k }),
                    _ => None,
                },
                _ => None,
            };
            let key = match reuse {
                Some(k) => k,
                None => match {
                    c.delete_old_keys(&token).await;
                    c.create_key(&token).await
                } {
                    Ok(k) => k,
                    Err(e) => {
                        c.logout(&token).await;
                        return Err(match e {
                            ImmichError::Other(400, m) => ApiError::bad(format!("Immich wouldn't create a key for the calendar: {m}")),
                            e => e.into(),
                        });
                    }
                },
            };
            c.logout(&token).await;
            (me, key)
        }
    };
    if !st.cfg.allowed_users.is_empty() && !st.cfg.allowed_users.contains(&me.email.to_lowercase()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "This Immich account isn't allowed to use the calendar".into()));
    }

    let enc = state::encrypt(&st.cipher, &key.secret);
    sqlx::query(
        "INSERT INTO user(id, name, email, immich_key, immich_key_id, connected_at) VALUES(?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, email=excluded.email, immich_key=excluded.immich_key, immich_key_id=excluded.immich_key_id, connected_at=excluded.connected_at",
    )
    .bind(&me.id)
    .bind(&me.name)
    .bind(&me.email)
    .bind(&enc)
    .bind(if key.id.is_empty() { None } else { Some(key.id.clone()) })
    .bind(state::now())
    .execute(&st.db)
    .await?;

    let token = state::random_token(32);
    let expires = (chrono::Utc::now() + chrono::Duration::days(SESSION_DAYS)).to_rfc3339();
    sqlx::query("INSERT INTO session(token_hash, user_id, expires_at) VALUES(?,?,?)").bind(state::sha256_hex(token.as_bytes())).bind(&me.id).bind(&expires).execute(&st.db).await?;
    sqlx::query("DELETE FROM session WHERE expires_at < ?").bind(state::now()).execute(&st.db).await?;

    let cookie = Cookie::build((COOKIE, token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Strict)
        .secure(st.cfg.secure_cookies)
        .max_age(time::Duration::days(SESSION_DAYS))
        .build();
    tracing::info!("{} signed in", me.email);
    Ok((jar.add(cookie), Json(json!({ "id": me.id, "name": me.name, "email": me.email }))))
}

/// POST /api/auth/logout — ends this device's session; the Immich key stays.
pub async fn logout(State(st): State<AppState>, jar: CookieJar) -> ApiResult<CookieJar> {
    if let Some(c) = jar.get(COOKIE) {
        sqlx::query("DELETE FROM session WHERE token_hash = ?").bind(state::sha256_hex(c.value().as_bytes())).execute(&st.db).await?;
    }
    Ok(jar.remove(Cookie::build(COOKIE).path("/").build()))
}

/// POST /api/auth/disconnect — forgets this person's Immich key and signs them out
/// everywhere. The read-only key can't delete itself; it's removed from Immich at the
/// next sign-in, or by hand under Account Settings → API Keys.
pub async fn disconnect(State(st): State<AppState>, user: CurrentUser, jar: CookieJar) -> ApiResult<CookieJar> {
    sqlx::query("UPDATE user SET immich_key = NULL, immich_key_id = NULL WHERE id = ?").bind(&user.id).execute(&st.db).await?;
    sqlx::query("DELETE FROM session WHERE user_id = ?").bind(&user.id).execute(&st.db).await?;
    Ok(jar.remove(Cookie::build(COOKIE).path("/").build()))
}

#[derive(Deserialize)]
pub struct SettingsBody {
    pub region: Option<String>,
    pub safe_mm: Option<f64>,
    pub bind_safe_mm: Option<f64>,
}

/// PUT /api/settings
pub async fn put_settings(State(st): State<AppState>, _u: CurrentUser, Json(b): Json<SettingsBody>) -> ApiResult<Json<Value>> {
    if let Some(r) = b.region {
        let region = crate::events::Region::parse(&r);
        state::set_setting(&st.db, "region", region.as_str()).await?;
    }
    for (key, v, max) in [("safe_mm", b.safe_mm, 40.0), ("bind_safe_mm", b.bind_safe_mm, 60.0)] {
        if let Some(v) = v {
            if !(0.0..=max).contains(&v) {
                return Err(ApiError::bad(format!("Margins must be between 0 and {max} mm")));
            }
            state::set_setting(&st.db, key, &v.to_string()).await?;
        }
    }
    state::mark_changed(&st.db).await?;
    Ok(Json(json!({ "ok": true })))
}
