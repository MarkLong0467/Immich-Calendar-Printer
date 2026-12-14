//! Shared application state, configuration, settings and key encryption.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL};
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{mpsc, Semaphore};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMode {
    /// Sign in with an Immich email and password only.
    Immich,
    /// Paste an Immich API key only.
    ApiKey,
    /// Both options on the sign-in page (the default).
    Both,
}

impl AuthMode {
    pub fn allows_password(self) -> bool {
        matches!(self, AuthMode::Immich | AuthMode::Both)
    }
    pub fn allows_key(self) -> bool {
        matches!(self, AuthMode::ApiKey | AuthMode::Both)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            AuthMode::Immich => "immich",
            AuthMode::ApiKey => "apikey",
            AuthMode::Both => "both",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub data_dir: PathBuf,
    pub port: u16,
    pub auth_mode: AuthMode,
    pub immich_url_prefill: Option<String>,
    pub allowed_users: Vec<String>,
    pub thumb_cache_mb: u64,
    pub secure_cookies: bool,
}

impl Config {
    pub fn from_env() -> Config {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Config {
            data_dir: PathBuf::from(env("DATA_DIR").unwrap_or_else(|| "/data".into())),
            port: env("PORT").and_then(|p| p.parse().ok()).unwrap_or(8080),
            // AUTH_MODE: "both" (default), "apikey" (key only) or "immich" (email and password only)
            auth_mode: match env("AUTH_MODE").as_deref() {
                Some("apikey") => AuthMode::ApiKey,
                Some("immich") | Some("password") => AuthMode::Immich,
                _ => AuthMode::Both,
            },
            immich_url_prefill: env("IMMICH_URL"),
            allowed_users: env("ALLOWED_IMMICH_USERS")
                .map(|s| s.split(',').map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect())
                .unwrap_or_default(),
            thumb_cache_mb: env("THUMB_CACHE_MB").and_then(|v| v.parse().ok()).unwrap_or(2048),
            secure_cookies: env("APP_BASE_URL").map(|u| u.starts_with("https://")).unwrap_or(false),
        }
    }
    pub fn path(&self, rel: &str) -> PathBuf {
        self.data_dir.join(rel)
    }
}

pub struct Inner {
    pub db: SqlitePool,
    pub cfg: Config,
    pub cipher: Aes256Gcm,
    pub setup_code: Mutex<Option<String>>,
    pub login_attempts: Mutex<HashMap<String, Vec<Instant>>>,
    pub render_tx: mpsc::UnboundedSender<String>,
    /// Limits CPU-heavy page work (previews) running at once.
    pub heavy: Semaphore,
}

pub type AppState = Arc<Inner>;

/// Load the secret from SECRET_KEY, SECRET_KEY_FILE, or a generated file in /data.
pub fn load_secret(cfg: &Config) -> anyhow::Result<Vec<u8>> {
    if let Ok(v) = std::env::var("SECRET_KEY") {
        if v.trim().len() >= 16 {
            return Ok(v.trim().as_bytes().to_vec());
        }
    }
    if let Ok(p) = std::env::var("SECRET_KEY_FILE") {
        let v = std::fs::read_to_string(&p)?;
        if v.trim().len() >= 16 {
            return Ok(v.trim().as_bytes().to_vec());
        }
        anyhow::bail!("SECRET_KEY_FILE {p} holds fewer than 16 characters");
    }
    let path = cfg.path(".secret_key");
    if let Ok(v) = std::fs::read_to_string(&path) {
        return Ok(v.trim().as_bytes().to_vec());
    }
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let v = hex::encode(raw);
    std::fs::write(&path, &v)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    tracing::info!("No SECRET_KEY given; generated one in {}", path.display());
    Ok(v.into_bytes())
}

pub fn cipher_from(secret: &[u8]) -> Aes256Gcm {
    let mut h = Sha256::new();
    h.update(secret);
    // Old app name kept on purpose: changing this salt would make stored keys unreadable.
    h.update(b"family-calendar immich keys v1");
    Aes256Gcm::new_from_slice(&h.finalize()).expect("32-byte key")
}

pub fn encrypt(c: &Aes256Gcm, plain: &str) -> String {
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ct = c.encrypt(Nonce::from_slice(&nonce), plain.as_bytes()).expect("encrypt");
    let mut out = nonce.to_vec();
    out.extend(ct);
    B64.encode(out)
}

pub fn decrypt(c: &Aes256Gcm, enc: &str) -> Option<String> {
    let raw = B64.decode(enc).ok()?;
    if raw.len() < 13 {
        return None;
    }
    let (nonce, ct) = raw.split_at(12);
    String::from_utf8(c.decrypt(Nonce::from_slice(nonce), ct).ok()?).ok()
}

pub fn random_token(bytes: usize) -> String {
    let mut raw = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut raw);
    B64URL.encode(raw)
}

pub fn sha256_hex(s: &[u8]) -> String {
    hex::encode(Sha256::digest(s))
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub async fn get_setting(db: &SqlitePool, key: &str) -> Option<String> {
    sqlx::query_scalar::<_, String>("SELECT value FROM setting WHERE key = ?").bind(key).fetch_optional(db).await.ok().flatten()
}

pub async fn set_setting(db: &SqlitePool, key: &str, value: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO setting(key, value) VALUES(?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(key).bind(value).execute(db).await?;
    Ok(())
}

/// Note that something printed on every calendar (key dates, region, margins) has
/// changed, so PDFs made before now are out of date.
pub async fn mark_changed(db: &SqlitePool) -> sqlx::Result<()> {
    set_setting(db, "print_changed_at", &now()).await
}

pub async fn immich_url(db: &SqlitePool) -> Option<String> {
    get_setting(db, "immich_url").await
}

/// A short code that's easy to read from a log and type: XXXX-XXXX.
pub fn setup_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut raw = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw);
    let s: String = raw.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect();
    format!("{}-{}", &s[..4], &s[4..])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let c = cipher_from(b"0123456789abcdef0123");
        let e = encrypt(&c, "secret-key");
        assert_ne!(e, "secret-key");
        assert_eq!(decrypt(&c, &e).as_deref(), Some("secret-key"));
        let other = cipher_from(b"another-secret-value");
        assert!(decrypt(&other, &e).is_none());
    }
}
