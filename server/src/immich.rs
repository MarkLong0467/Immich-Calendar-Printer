//! Minimal Immich v3 client: the dozen calls this app uses.
//! Every call is server-side; the browser never talks to Immich.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// Read-only permissions the calendar's key is created with.
pub const KEY_PERMISSIONS: &[&str] = &["album.read", "asset.read", "asset.view", "asset.download", "person.read"];
pub const KEY_NAME: &str = "Kinfolio";
/// Oldest Immich accepted: v2.5 fixed API-key privilege escalation (CVE-2026-23896).
pub const MIN_VERSION: (u64, u64) = (2, 5);

#[derive(Debug, thiserror::Error)]
pub enum ImmichError {
    #[error("Immich isn't responding at that address")]
    Unreachable(String),
    #[error("Immich rejected the email or password")]
    BadLogin,
    #[error("Immich rejected the calendar's key; sign in again")]
    Unauthorized,
    #[error("Immich refused the request: {0}")]
    Forbidden(String),
    #[error("Not found in Immich")]
    NotFound,
    #[error("Immich error {0}: {1}")]
    Other(u16, String),
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Me {
    pub id: String,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreatedKey {
    pub id: String,
    pub secret: String,
}

/// Credentials for one call.
pub enum Auth<'a> {
    None,
    Bearer(&'a str),
    Key(&'a str),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    #[serde(default, rename(deserialize = "originalFileName"))]
    pub file_name: String,
    #[serde(default, rename(deserialize = "originalMimeType"))]
    pub mime: Option<String>,
    #[serde(default, rename(deserialize = "localDateTime"))]
    pub taken: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub items: Vec<Asset>,
    pub next_page: Option<u32>,
}

pub fn normalise_base(url: &str) -> String {
    let mut u = url.trim().trim_end_matches('/').to_string();
    if u.ends_with("/api") {
        u.truncate(u.len() - 4);
    }
    u
}

impl Client {
    pub fn new(base_url: &str) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .user_agent("kinfolio")
            .build()
            .expect("http client");
        Client { http, base: normalise_base(base_url) }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api{}", self.base, path)
    }

    fn req(&self, method: reqwest::Method, path: &str, auth: &Auth) -> reqwest::RequestBuilder {
        let r = self.http.request(method, self.url(path)).header("Accept", "application/json");
        match auth {
            Auth::None => r,
            Auth::Bearer(t) => r.bearer_auth(t),
            Auth::Key(k) => r.header("x-api-key", *k),
        }
    }

    async fn send(&self, rb: reqwest::RequestBuilder) -> Result<reqwest::Response, ImmichError> {
        let resp = rb.send().await.map_err(|e| ImmichError::Unreachable(e.to_string()))?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let corr = resp.headers().get("x-correlation-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let body = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("message").map(|m| m.to_string().trim_matches('"').to_string())).unwrap_or(body);
        tracing::warn!(status = status.as_u16(), correlation_id = %corr, "immich error: {msg}");
        Err(match status.as_u16() {
            401 => ImmichError::Unauthorized,
            403 => ImmichError::Forbidden(msg),
            404 => ImmichError::NotFound,
            s => ImmichError::Other(s, msg),
        })
    }

    async fn json<T: for<'de> Deserialize<'de>>(&self, rb: reqwest::RequestBuilder) -> Result<T, ImmichError> {
        let resp = self.send(rb).await?;
        resp.json::<T>().await.map_err(|e| ImmichError::Other(0, format!("unexpected response: {e}")))
    }

    pub async fn ping(&self) -> Result<(), ImmichError> {
        let v: Value = self.json(self.req(reqwest::Method::GET, "/server/ping", &Auth::None)).await?;
        if v.get("res").and_then(|r| r.as_str()) == Some("pong") {
            Ok(())
        } else {
            Err(ImmichError::Unreachable("that address didn't answer like Immich".into()))
        }
    }

    pub async fn version(&self) -> Result<Version, ImmichError> {
        let v: Value = self.json(self.req(reqwest::Method::GET, "/server/version", &Auth::None)).await?;
        let n = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
        Ok(Version { major: n("major"), minor: n("minor"), patch: n("patch") })
    }

    /// Log in with email and password; returns a short-lived session token.
    pub async fn login(&self, email: &str, password: &str) -> Result<String, ImmichError> {
        let r = self.req(reqwest::Method::POST, "/auth/login", &Auth::None).json(&json!({ "email": email, "password": password }));
        match self.json::<Value>(r).await {
            Ok(v) => v.get("accessToken").and_then(|t| t.as_str()).map(String::from).ok_or_else(|| ImmichError::Other(0, "no access token".into())),
            Err(ImmichError::Unauthorized) | Err(ImmichError::Other(400, _)) => Err(ImmichError::BadLogin),
            Err(e) => Err(e),
        }
    }

    pub async fn me(&self, auth: &Auth<'_>) -> Result<Me, ImmichError> {
        let v: Value = self.json(self.req(reqwest::Method::GET, "/users/me", auth)).await?;
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        Ok(Me { id: s("id"), name: s("name"), email: s("email") })
    }

    pub async fn create_key(&self, token: &str) -> Result<CreatedKey, ImmichError> {
        let r = self.req(reqwest::Method::POST, "/api-keys", &Auth::Bearer(token)).json(&json!({ "name": KEY_NAME, "permissions": KEY_PERMISSIONS }));
        let v: Value = self.json(r).await?;
        let secret = v.get("secret").and_then(|s| s.as_str()).unwrap_or("").to_string();
        // v3.2+ puts the id at the top level; `apiKey.id` is the deprecated older place.
        let id = v.get("id").or_else(|| v.pointer("/apiKey/id")).and_then(|s| s.as_str()).unwrap_or("").to_string();
        if secret.is_empty() {
            return Err(ImmichError::Other(0, "Immich didn't return a key".into()));
        }
        Ok(CreatedKey { id, secret })
    }

    /// Remove earlier "Kinfolio" keys of this user, so old ones don't pile up.
    pub async fn delete_old_keys(&self, token: &str) {
        let Ok(v) = self.json::<Value>(self.req(reqwest::Method::GET, "/api-keys", &Auth::Bearer(token))).await else { return };
        for k in v.as_array().cloned().unwrap_or_default() {
            if k.get("name").and_then(|n| n.as_str()) == Some(KEY_NAME) {
                if let Some(id) = k.get("id").and_then(|i| i.as_str()) {
                    let _ = self.send(self.req(reqwest::Method::DELETE, &format!("/api-keys/{id}"), &Auth::Bearer(token))).await;
                }
            }
        }
    }

    pub async fn logout(&self, token: &str) {
        let _ = self.send(self.req(reqwest::Method::POST, "/auth/logout", &Auth::Bearer(token))).await;
    }

    pub async fn albums(&self, key: &str) -> Result<Value, ImmichError> {
        let v: Value = self.json(self.req(reqwest::Method::GET, "/albums", &Auth::Key(key))).await?;
        let list = v.as_array().cloned().unwrap_or_default();
        Ok(Value::Array(
            list.into_iter()
                .map(|a| json!({
                    "id": a.get("id"), "name": a.get("albumName"), "count": a.get("assetCount"),
                    "cover": a.get("albumThumbnailAssetId"),
                }))
                .collect(),
        ))
    }

    pub async fn people(&self, key: &str) -> Result<Value, ImmichError> {
        let v: Value = self.json(self.req(reqwest::Method::GET, "/people?withHidden=false&size=500", &Auth::Key(key))).await?;
        let list = v.get("people").and_then(|p| p.as_array()).cloned().unwrap_or_default();
        Ok(Value::Array(
            list.into_iter()
                .filter(|p| p.get("name").and_then(|n| n.as_str()).map(|n| !n.is_empty()).unwrap_or(false))
                .map(|p| json!({ "id": p.get("id"), "name": p.get("name") }))
                .collect(),
        ))
    }

    fn page_of(v: &Value) -> Page {
        let assets = v.get("assets").cloned().unwrap_or(Value::Null);
        let items: Vec<Asset> = assets.get("items").and_then(|i| serde_json::from_value(i.clone()).ok()).unwrap_or_default();
        let next_page = assets.get("nextPage").and_then(|n| n.as_str().and_then(|s| s.parse().ok()).or_else(|| n.as_u64().map(|x| x as u32)));
        Page { items, next_page }
    }

    /// shortcut: uses `page`, deprecated in Immich v3.2 (still works in 3.4); move metadata search to `cursor`/`nextCursor` when Immich drops it.
    /// Metadata search. `filter` carries albumIds / personIds / takenAfter / takenBefore.
    pub async fn search(&self, key: &str, mut filter: serde_json::Map<String, Value>, page: u32) -> Result<Page, ImmichError> {
        filter.insert("type".into(), json!("IMAGE"));
        filter.insert("page".into(), json!(page.max(1)));
        filter.insert("size".into(), json!(60));
        filter.insert("order".into(), json!("desc"));
        let v: Value = self.json(self.req(reqwest::Method::POST, "/search/metadata", &Auth::Key(key)).json(&Value::Object(filter))).await?;
        Ok(Self::page_of(&v))
    }

    pub async fn smart(&self, key: &str, query: &str, page: u32) -> Result<Page, ImmichError> {
        let body = json!({ "query": query, "type": "IMAGE", "page": page.max(1), "size": 60 });
        let v: Value = self.json(self.req(reqwest::Method::POST, "/search/smart", &Auth::Key(key)).json(&body)).await?;
        Ok(Self::page_of(&v))
    }

    pub async fn asset(&self, key: &str, id: &str) -> Result<Asset, ImmichError> {
        self.json(self.req(reqwest::Method::GET, &format!("/assets/{id}"), &Auth::Key(key))).await
    }

    /// size: "thumbnail" | "preview" | "fullsize"
    pub async fn thumbnail(&self, key: &str, id: &str, size: &str) -> Result<(String, Vec<u8>), ImmichError> {
        let resp = self.send(self.req(reqwest::Method::GET, &format!("/assets/{id}/thumbnail?size={size}"), &Auth::Key(key))).await?;
        let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("image/jpeg").to_string();
        let bytes = resp.bytes().await.map_err(|e| ImmichError::Unreachable(e.to_string()))?;
        Ok((ct, bytes.to_vec()))
    }

    pub async fn original(&self, key: &str, id: &str) -> Result<Vec<u8>, ImmichError> {
        let resp = self.send(self.req(reqwest::Method::GET, &format!("/assets/{id}/original"), &Auth::Key(key))).await?;
        Ok(resp.bytes().await.map_err(|e| ImmichError::Unreachable(e.to_string()))?.to_vec())
    }

    /// The best print-quality JPEG/PNG/WebP for an asset: the original when it's a
    /// web format, otherwise Immich's full-size conversion (HEIC, RAW).
    pub async fn print_image(&self, key: &str, id: &str) -> Result<Vec<u8>, ImmichError> {
        let a = self.asset(key, id).await?;
        let mime = a.mime.unwrap_or_default().to_lowercase();
        if matches!(mime.as_str(), "image/jpeg" | "image/jpg" | "image/png" | "image/webp") {
            self.original(key, id).await
        } else {
            Ok(self.thumbnail(key, id, "fullsize").await?.1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base_url() {
        assert_eq!(normalise_base("http://immich:2283/"), "http://immich:2283");
        assert_eq!(normalise_base(" http://immich:2283/api "), "http://immich:2283");
    }
}
