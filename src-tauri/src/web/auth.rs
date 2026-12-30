//! Optional single-password authentication for the web backend.
//!
//! When `SYNCFORGE_PASSWORD` is set, every `/api/*` route except
//! `/api/health` and `/api/auth/*` requires a valid `syncforge_session`
//! cookie: an HMAC-SHA256 signed token derived deterministically from the
//! configured password, so sessions survive server restarts without any
//! server-side storage. All secret comparisons are constant-time.

use axum::extract::Request;
use axum::extract::State;
use axum::http::header::{HeaderMap, HeaderName, COOKIE};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::web::routes::AppState;

type HmacSha256 = Hmac<Sha256>;

/// Name of the session cookie set by `POST /api/auth/login`.
pub const SESSION_COOKIE_NAME: &str = "syncforge_session";
/// Session cookie lifetime: 30 days, in seconds.
pub const SESSION_MAX_AGE_SECONDS: u32 = 2_592_000;
/// HMAC context for session tokens; changing it invalidates all sessions.
const SESSION_TOKEN_CONTEXT: &[u8] = b"syncforge-session-token-v1";
/// HMAC context for password verification digests.
const PASSWORD_CONTEXT: &[u8] = b"syncforge-password-check-v1";
/// Prefix mixed into the password-derived signing key.
const KEY_DERIVATION_CONTEXT: &[u8] = b"syncforge-web-auth-v1|";

const FORWARDED_PROTO_HEADER: HeaderName = HeaderName::from_static("x-forwarded-proto");
const FORWARDED_PORT_HEADER: HeaderName = HeaderName::from_static("x-forwarded-port");

/// Password-agnostic auth state plus the deterministic HMAC-SHA256 signing
/// key derived from the configured password.
#[derive(Clone)]
pub struct AuthManager {
    password: Option<String>,
    signing_key: [u8; 32],
}

impl AuthManager {
    /// Builds the manager from the raw `SYNCFORGE_PASSWORD` value. Whitespace
    /// and empty passwords disable authentication entirely.
    pub fn new(password: Option<String>) -> Self {
        let password = password
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        let signing_key = derive_signing_key(password.as_deref());
        Self { password, signing_key }
    }

    /// True when a password is configured and authentication is enforced.
    pub fn is_enabled(&self) -> bool {
        self.password.is_some()
    }

    /// Constant-time password check. Always true when no password is set.
    pub fn verify_password(&self, candidate: &str) -> bool {
        let Some(expected) = self.password.as_deref() else {
            return true;
        };
        let mut mac = HmacSha256::new_from_slice(&self.signing_key)
            .expect("HMAC can take key of any length");
        mac.update(PASSWORD_CONTEXT);
        mac.update(candidate.as_bytes());
        let expected_mac = self.hmac_bytes(PASSWORD_CONTEXT, expected.as_bytes());
        mac.verify_slice(&expected_mac).is_ok()
    }

    /// The session token issued in the session cookie: `<exp_unix>.<hmac>`.
    pub fn session_token(&self) -> String {
        self.session_token_at(now_unix())
    }

    /// Issues a `<exp_unix>.<hmac_hex>` token expiring at
    /// `now_unix + SESSION_MAX_AGE_SECONDS`. Exposed separately so tests can
    /// mint expired or future-dated tokens.
    pub fn session_token_at(&self, now_unix: u64) -> String {
        let exp = now_unix.saturating_add(u64::from(SESSION_MAX_AGE_SECONDS));
        let exp_str = exp.to_string();
        let mac = self.hmac_hex(SESSION_TOKEN_CONTEXT, exp_str.as_bytes());
        format!("{}.{}", exp_str, mac)
    }

    /// Constant-time verification of a presented session token, enforcing
    /// the embedded Unix expiry (`now <= exp_unix`).
    pub fn verify_session_token(&self, token: &str) -> bool {
        let Some((exp_str, mac)) = token.split_once('.') else {
            return false;
        };
        let Ok(exp) = exp_str.parse::<u64>() else {
            return false;
        };
        if now_unix() > exp {
            return false;
        }
        let expected = self.hmac_hex(SESSION_TOKEN_CONTEXT, exp_str.as_bytes());
        constant_time_eq(mac.as_bytes(), expected.as_bytes())
    }

    /// `Set-Cookie` value for a successful login.
    pub fn session_cookie_value(&self, secure: bool) -> String {
        let mut cookie = format!(
            "{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
            SESSION_COOKIE_NAME,
            self.session_token(),
            SESSION_MAX_AGE_SECONDS
        );
        if secure {
            cookie.push_str("; Secure");
        }
        cookie
    }

    /// `Set-Cookie` value that expires the session immediately. Emitted with
    /// `Secure` under the same TLS-aware conditions as the login cookie.
    pub fn logout_cookie_value(&self, secure: bool) -> String {
        let mut cookie = format!(
            "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
            SESSION_COOKIE_NAME
        );
        if secure {
            cookie.push_str("; Secure");
        }
        cookie
    }

    fn hmac_bytes(&self, context: &[u8], payload: &[u8]) -> [u8; 32] {
        let mut mac = HmacSha256::new_from_slice(&self.signing_key)
            .expect("HMAC can take key of any length");
        mac.update(context);
        mac.update(payload);
        mac.finalize().into_bytes().into()
    }

    fn hmac_hex(&self, context: &[u8], payload: &[u8]) -> String {
        hex::encode(self.hmac_bytes(context, payload))
    }
}

/// Current Unix time in seconds (0 on clock skew).
fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Deterministically derives the signing key from the password so issued
/// sessions remain valid across restarts without server-side storage.
fn derive_signing_key(password: Option<&str>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(KEY_DERIVATION_CONTEXT);
    hasher.update(password.unwrap_or("").as_bytes());
    hasher.finalize().into()
}

/// Constant-time byte comparison (no early exit on mismatching bytes).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Extracts the `syncforge_session` cookie value from request headers.
pub fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(COOKIE)?.to_str().ok()?;
    for pair in raw.split(';') {
        let pair = pair.trim();
        if let Some((name, value)) = pair.split_once('=') {
            if name.trim() == SESSION_COOKIE_NAME {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

/// True when the request arrived over HTTPS, either directly or through a
/// reverse proxy (`X-Forwarded-Proto: https`, `Forwarded: proto=https` or
/// `X-Forwarded-Port: 443`).
pub fn is_secure_request(headers: &HeaderMap) -> bool {
    if let Some(value) = headers.get(FORWARDED_PROTO_HEADER).and_then(|v| v.to_str().ok()) {
        let first = value.split(',').next().unwrap_or("").trim();
        if first.eq_ignore_ascii_case("https") {
            return true;
        }
    }
    if let Some(value) = headers.get(FORWARDED_PORT_HEADER).and_then(|v| v.to_str().ok()) {
        if value.trim() == "443" {
            return true;
        }
    }
    if let Some(value) = headers
        .get(axum::http::header::FORWARDED)
        .and_then(|v| v.to_str().ok())
    {
        for part in value.split(',') {
            for elem in part.split(';') {
                if elem.trim().eq_ignore_ascii_case("proto=https") {
                    return true;
                }
            }
        }
    }
    false
}

/// Health and auth endpoints stay reachable without a session. Mounted inside
/// the `/api` nest, request paths arrive without the `/api` prefix; both
/// forms are accepted for robustness.
fn is_exempt_path(path: &str) -> bool {
    path == "/health"
        || path == "/api/health"
        || path.starts_with("/auth/")
        || path.starts_with("/api/auth/")
}

/// Axum middleware guarding the `/api` namespace: when a password is
/// configured, every non-exempt route requires a valid session cookie.
pub async fn auth_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if !state.auth.is_enabled() || is_exempt_path(req.uri().path()) {
        return next.run(req).await;
    }
    let authenticated = extract_session_token(&req.headers())
        .as_deref()
        .map(|token| state.auth.verify_session_token(token))
        .unwrap_or(false);
    if authenticated {
        next.run(req).await
    } else {
        unauthorized_response()
    }
}

/// The 401 response returned by [`auth_middleware`].
pub fn unauthorized_response() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "status": 401, "error": "authentication required" })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn disabled_manager_accepts_everything() {
        let auth = AuthManager::new(None);
        assert!(!auth.is_enabled());
        assert!(auth.verify_password("anything"));
        assert!(auth.verify_password(""));
    }

    #[test]
    fn blank_password_is_disabled() {
        assert!(!AuthManager::new(Some("   ".to_string())).is_enabled());
        assert!(!AuthManager::new(Some(String::new())).is_enabled());
    }

    #[test]
    fn password_verification_is_exact_and_constant_time() {
        let auth = AuthManager::new(Some("correct horse".to_string()));
        assert!(auth.is_enabled());
        assert!(auth.verify_password("correct horse"));
        assert!(!auth.verify_password("wrong horse"));
        assert!(!auth.verify_password(""));
        assert!(!auth.verify_password("correct horsey"));
        assert!(!auth.verify_password("Correct horse"));
    }

    #[test]
    fn session_tokens_are_deterministic_and_keyed_by_password() {
        let a = AuthManager::new(Some("secret".to_string()));
        let b = AuthManager::new(Some("secret".to_string()));
        let c = AuthManager::new(Some("other".to_string()));
        assert_eq!(a.session_token_at(1000), b.session_token_at(1000));
        assert_ne!(a.session_token_at(1000), c.session_token_at(1000));
        assert!(a.verify_session_token(&a.session_token()));
        assert!(!a.verify_session_token(&c.session_token()));
        assert!(!a.verify_session_token("deadbeef"));
        assert!(!a.verify_session_token(&format!("{}x", a.session_token())));
    }

    #[test]
    fn session_tokens_carry_an_enforced_expiry() {
        let auth = AuthManager::new(Some("secret".to_string()));
        let now = now_unix();

        // A token minted in the past is already expired.
        let expired = auth.session_token_at(now.saturating_sub(
            u64::from(SESSION_MAX_AGE_SECONDS) + 10,
        ));
        assert!(!auth.verify_session_token(&expired));

        // A token minted now is valid, and tampering with the expiry or the
        // HMAC both fail verification.
        let fresh = auth.session_token_at(now);
        assert!(auth.verify_session_token(&fresh));
        let tampered_exp = format!("{}deadbeef", &fresh[..fresh.find('.').unwrap() + 1]);
        assert!(!auth.verify_session_token(&tampered_exp));
        let (_, mac) = fresh.split_once('.').unwrap();
        let tampered_mac = format!("{}.{}", &fresh[..fresh.find('.').unwrap()], "00".repeat(32));
        assert!(!auth.verify_session_token(&tampered_mac));
        assert_ne!(mac.len(), 0);
    }

    #[test]
    fn session_cookie_carries_required_flags() {
        let auth = AuthManager::new(Some("secret".to_string()));
        let insecure = auth.session_cookie_value(false);
        assert!(insecure.starts_with(&format!("{}=", SESSION_COOKIE_NAME)));
        assert!(insecure.contains("Path=/"));
        assert!(insecure.contains("HttpOnly"));
        assert!(insecure.contains("SameSite=Lax"));
        assert!(insecure.contains(&format!("Max-Age={}", SESSION_MAX_AGE_SECONDS)));
        assert!(!insecure.contains("Secure"));

        let secure = auth.session_cookie_value(true);
        assert!(secure.ends_with("; Secure"));
        assert!(HeaderValue::from_str(&secure).is_ok());
    }

    #[test]
    fn logout_cookie_expires_the_session() {
        let auth = AuthManager::new(Some("secret".to_string()));
        let cookie = auth.logout_cookie_value(false);
        assert!(cookie.starts_with(&format!("{}=;", SESSION_COOKIE_NAME)));
        assert!(cookie.contains("Max-Age=0"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(!cookie.contains("Secure"));

        let secure = auth.logout_cookie_value(true);
        assert!(secure.ends_with("; Secure"));
        assert!(HeaderValue::from_str(&secure).is_ok());
    }

    #[test]
    fn extract_session_token_parses_cookie_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("theme=dark; syncforge_session=abc123; other=1"),
        );
        assert_eq!(extract_session_token(&headers).as_deref(), Some("abc123"));

        headers.insert(COOKIE, HeaderValue::from_static("syncforge_session=; theme=dark"));
        assert_eq!(extract_session_token(&headers), None);

        headers.insert(COOKIE, HeaderValue::from_static("syncforge_sessio=abc"));
        assert_eq!(extract_session_token(&headers), None);

        assert_eq!(extract_session_token(&HeaderMap::new()), None);
    }

    #[test]
    fn secure_request_detection_from_forwarded_headers() {
        let mut headers = HeaderMap::new();
        assert!(!is_secure_request(&headers));

        headers.insert(FORWARDED_PROTO_HEADER, HeaderValue::from_static("https"));
        assert!(is_secure_request(&headers));

        headers.insert(FORWARDED_PROTO_HEADER, HeaderValue::from_static("http"));
        assert!(!is_secure_request(&headers));

        headers.insert(FORWARDED_PORT_HEADER, HeaderValue::from_static("443"));
        assert!(is_secure_request(&headers));

        headers.insert(
            axum::http::header::FORWARDED,
            HeaderValue::from_static("for=1.2.3.4;proto=https"),
        );
        assert!(is_secure_request(&headers));
    }

    #[test]
    fn exempt_paths_cover_health_and_auth_endpoints() {
        assert!(is_exempt_path("/health"));
        assert!(is_exempt_path("/api/health"));
        assert!(is_exempt_path("/auth/status"));
        assert!(is_exempt_path("/auth/login"));
        assert!(is_exempt_path("/api/auth/status"));
        assert!(!is_exempt_path("/jobs"));
        assert!(!is_exempt_path("/api/jobs"));
        assert!(!is_exempt_path("/healthz"));
        assert!(!is_exempt_path("/authx/login"));
    }

    #[test]
    fn constant_time_eq_basics() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"ab", b"abc"));
    }

    #[test]
    fn signing_key_is_derived_from_password_only() {
        let a = derive_signing_key(Some("secret"));
        let b = derive_signing_key(Some("secret"));
        let c = derive_signing_key(Some("other"));
        let none = derive_signing_key(None);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(none, a);
    }
}