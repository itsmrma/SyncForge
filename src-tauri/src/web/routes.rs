//! Axum HTTP/WebSocket router for the headless web backend.
//!
//! [`build_router`] exposes the full `/api/*` surface (health, auth, sandboxed
//! filesystem browsing, media inspection, naming previews, subtitle uploads,
//! OpenSubtitles search/download, the job queue with a WebSocket event stream,
//! settings and presets) plus static PWA serving with SPA fallback. Routes can
//! be nested under `SYNCFORGE_BASE_PATH` and honor `X-Forwarded-*` headers for
//! cookie security detection.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::DefaultBodyLimit;
use axum::extract::Multipart;
use axum::extract::Path as AxumPath;
use axum::extract::Query;
use axum::extract::Request;
use axum::extract::State;
use axum::http::header::{HeaderMap, CONTENT_TYPE, LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Json;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

use crate::core::config::VIDEO_EXT;
use crate::core::opensubtitles::{
    download_subtitle, mask_secret, search_subtitles, DownloadParams, SearchParams,
};
use crate::core::processes::check_all_tools;
use crate::ui::backend::Api;
use crate::web::auth::{
    auth_middleware, extract_session_token, is_secure_request, AuthManager,
};
use crate::web::queue::{JobQueue, JobSpec, Preset, PresetStore, WebEvent};
use crate::web::sandbox::{
    create_directory, delete_source_path, list_directory, resolve_in_roots, MountRoot, WebConfig,
};
use crate::web::{inspect, naming};

/// Maximum accepted size of a single uploaded subtitle file (10 MB).
pub const MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024;
/// Extra room for multipart framing on top of the file cap.
const UPLOAD_BODY_SLACK: u64 = 1024 * 1024;
/// Subtitle extensions accepted by the upload endpoint.
const SUBTITLE_EXTENSIONS: [&str; 4] = ["srt", "ass", "ssa", "vtt"];
/// Shared `config.json` keys holding OpenSubtitles secrets.
const SECRET_SETTING_KEYS: [&str; 2] = ["opensubtitles_api_key", "opensubtitles_token"];

/// Shared state handed to every route handler.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<WebConfig>,
    pub api: Api,
    pub queue: JobQueue,
    pub presets: PresetStore,
    pub auth: AuthManager,
    pub events_tx: broadcast::Sender<WebEvent>,
}

impl AppState {
    /// Builds the full state from the web configuration: an [`Api`] without a
    /// GUI bridge, a fresh [`JobQueue`] and the auth manager derived from
    /// `SYNCFORGE_PASSWORD`.
    pub fn new(config: Arc<WebConfig>) -> Self {
        let api = Api::new();
        let (events_tx, _receiver) = broadcast::channel::<WebEvent>(4096);
        let config_dir = config.config_dir.clone();
        let password = config.password.clone();
        let queue = JobQueue::new(config_dir.clone(), api.clone(), events_tx.clone());
        Self {
            config,
            api,
            queue,
            presets: PresetStore::new(config_dir),
            auth: AuthManager::new(password),
            events_tx,
        }
    }
}

/// Builds the complete router: the protected `/api/*` namespace, static PWA
/// serving with SPA fallback, optionally nested under `SYNCFORGE_BASE_PATH`.
pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/auth/status", get(auth_status))
        .route("/auth/login", post(auth_login))
        .route("/auth/logout", post(auth_logout))
        .route("/mounts", get(list_mounts))
        .route("/fs/list", get(fs_list))
        .route("/fs/mkdir", post(fs_mkdir))
        .route("/fs/delete-source", post(fs_delete_source))
        .route("/inspect/analyze", post(inspect_analyze))
        .route("/match", post(match_preview))
        .route("/naming/preview", post(naming_preview))
        .route(
            "/subtitles/upload",
            post(subtitle_upload).layer(DefaultBodyLimit::max(
                MAX_UPLOAD_BYTES as usize + UPLOAD_BODY_SLACK as usize,
            )),
        )
        .route("/opensubtitles/search", post(os_search))
        .route("/opensubtitles/download", post(os_download))
        .route("/jobs", get(list_jobs).post(create_job))
        .route("/jobs/history", delete(clear_job_history))
        .route("/jobs/{id}", get(get_job))
        .route("/jobs/{id}/cancel", post(cancel_job))
        .route("/events", get(events_ws))
        .route("/settings", get(get_settings).put(put_settings))
        .route("/presets", get(list_presets).post(create_preset))
        .route("/presets/{id}", delete(delete_preset))
        .fallback(api_not_found)
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware));

    let static_service = ServeDir::new(&state.config.static_dir)
        .fallback(ServeFile::new(state.config.static_dir.join("index.html")));

    let base_path = state.config.base_path.clone();
    let app = Router::new()
        .nest("/api", api)
        .fallback_service(static_service);

    let router = if base_path == "/" {
        app
    } else {
        // The nested wildcard fallback cannot match the bare base path with a
        // trailing slash (`/app/`), so an outer catch-all serves the SPA entry
        // point for requests under the base path and 404s everything else.
        // The bare base path itself (`/app`) 308-redirects to `/app/` so the
        // PWA's relative asset URLs (`./assets/...`) resolve correctly.
        Router::new()
            .nest(&base_path, app)
            .fallback(spa_root_or_not_found)
            .layer(middleware::from_fn_with_state(
                state.clone(),
                base_path_redirect,
            ))
    };

    router.with_state(state)
}

/// Redirects a bare base-path request (`/app`) to its trailing-slash form
/// (`/app/`) with `308 Permanent Redirect`, preserving the method.
async fn base_path_redirect(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let base = state.config.base_path.trim_end_matches('/');
    if !base.is_empty() && req.uri().path() == base {
        match HeaderValue::from_str(&format!("{}/", base)) {
            Ok(location) => (
                StatusCode::PERMANENT_REDIRECT,
                [(LOCATION, location)],
            )
                .into_response(),
            Err(_) => next.run(req).await,
        }
    } else {
        next.run(req).await
    }
}

/// Catch-all for base-path deployments: serves the SPA entry point for the
/// base-path root (`/app/`) and 404s any request outside the base path.
async fn spa_root_or_not_found(State(state): State<AppState>, uri: Uri) -> Response {
    let base = state.config.base_path.trim_end_matches('/');
    let path = uri.path();
    if path != base && !path.starts_with(&format!("{}/", base)) {
        return not_found("not found");
    }
    match tokio::fs::read(state.config.static_dir.join("index.html")).await {
        Ok(html) => (
            StatusCode::OK,
            [(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"))],
            html,
        )
            .into_response(),
        Err(_) => not_found("not found"),
    }
}

// --- small helpers -----------------------------------------------------------

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn bad_request(message: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "status": 400, "error": message.into() })),
    )
        .into_response()
}

fn not_found(message: impl Into<String>) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "status": 404, "error": message.into() })),
    )
        .into_response()
}

fn internal_error(message: impl Into<String>) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "status": 500, "error": message.into() })),
    )
        .into_response()
}

async fn api_not_found() -> Response {
    not_found("not found")
}

/// Canonicalizes a user-supplied path inside the sandbox roots.
fn sandbox_path(state: &AppState, path: &str) -> Result<PathBuf, String> {
    let roots: Vec<&MountRoot> = state.config.all_roots();
    resolve_in_roots(Path::new(path), &roots)
}

fn optional_trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn default_naming_options() -> naming::NamingOptions {
    naming::NamingOptions {
        enabled: true,
        media_kind: "movie".to_string(),
        title: String::new(),
        year: String::new(),
        season: 1,
        keep_quality_tags: false,
        save_directly: false,
    }
}

fn extension_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default()
}

/// Guesses the OpenSubtitles-style source kind ("subtitles"/"video") used by
/// [`inspect::preview_episode_match`] when the client omits it.
fn infer_source_kind(source: &Path) -> &'static str {
    if source.is_dir() {
        if let Ok(entries) = fs::read_dir(source) {
            let mut has_sub = false;
            let mut has_video = false;
            for entry in entries.flatten() {
                let ext = extension_of(&entry.path().to_string_lossy());
                if SUBTITLE_EXTENSIONS.contains(&ext.as_str()) {
                    has_sub = true;
                }
                if VIDEO_EXT.contains(&ext.as_str()) {
                    has_video = true;
                }
            }
            if has_sub && !has_video {
                return "subtitles";
            }
        }
        return "video";
    }
    let ext = extension_of(&source.to_string_lossy());
    if SUBTITLE_EXTENSIONS.contains(&ext.as_str()) {
        "subtitles"
    } else {
        "video"
    }
}

/// Validates every user-supplied path of a job spec inside the sandbox and
/// replaces each with its canonical form.
///
/// - Read-write paths (`output`, `dest_category`) are restricted to the
///   destination mount root (C-14 / ADR-0007): muxed outputs can never target
///   read-only source mounts.
/// - Read/browse paths (`video`, `sub`) may live in any mount root; for
///   `sync_subs`, `sub` may additionally live in the managed upload directory.
/// - Every matcher pair `(target, source)` is sandbox-validated the same way
///   (`source` may be an uploaded subtitle for `sync_subs`), so arbitrary host
///   paths can never reach `mkvmerge`/`ffmpeg`/`ffsubsync`.
/// - Upload paths must be canonical, existing regular files inside the
///   server-managed upload directories (`uploads`/`temp_uploads`).
/// - The `default_output_dir` settings override is stripped: it would bypass
///   sandbox validation inside `Api::run_module`.
fn validate_job_spec(state: &AppState, spec: &mut JobSpec) -> Result<(), String> {
    let module = crate::cli::normalize_module_id(&spec.module)
        .ok_or_else(|| format!("unknown module: '{}'", spec.module))?;
    spec.module = module.to_string();

    for field in [&mut spec.output, &mut spec.dest_category] {
        let trimmed = field.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resolved =
            resolve_in_roots(Path::new(trimmed), &[&state.config.dest_root])?;
        *field = resolved.to_string_lossy().to_string();
    }

    let video_trimmed = spec.video.trim();
    if !video_trimmed.is_empty() {
        let resolved = sandbox_path(state, video_trimmed)?;
        spec.video = resolved.to_string_lossy().to_string();
    }

    let sub_trimmed = spec.sub.trim();
    if !sub_trimmed.is_empty() {
        match sandbox_path(state, sub_trimmed) {
            Ok(resolved) => spec.sub = resolved.to_string_lossy().to_string(),
            Err(e) => {
                // `sync_subs` subtitles may come from the managed upload dir;
                // an upload is never accepted as the primary video input.
                if module == "sync_subs" && is_managed_upload(state, sub_trimmed) {
                    spec.sub = fs::canonicalize(Path::new(sub_trimmed))
                        .map_err(|_| format!("sub not found: {}", sub_trimmed))?
                        .to_string_lossy()
                        .to_string();
                } else {
                    return Err(e);
                }
            }
        }
    }

    let uploads_dir = managed_uploads_dir(state);
    let temp_dir = canonical_config_dir(state).join("temp_uploads");
    for pair in &mut spec.options.pairs {
        let target = sandbox_path(state, &pair.0)?;
        let source = match sandbox_path(state, &pair.1) {
            Ok(resolved) => resolved,
            Err(e) => {
                if module == "sync_subs" && is_managed_upload(state, &pair.1) {
                    fs::canonicalize(Path::new(&pair.1))
                        .map_err(|_| format!("pair source not found: {}", pair.1))?
                } else {
                    return Err(e);
                }
            }
        };
        pair.0 = target.to_string_lossy().to_string();
        pair.1 = source.to_string_lossy().to_string();
    }

    for upload in &spec.uploads {
        let canonical = fs::canonicalize(Path::new(upload))
            .map_err(|e| format!("upload not found or unreadable: {} ({})", upload, e))?;
        if !canonical.starts_with(&uploads_dir) && !canonical.starts_with(&temp_dir) {
            return Err(format!(
                "upload path is outside the upload directories: {}",
                upload
            ));
        }
        if !canonical.is_file() {
            return Err(format!("upload is not a regular file: {}", upload));
        }
    }

    // The desktop `default_output_dir` override must never reach
    // `Api::run_module` from a web job.
    if let Some(obj) = spec.settings.as_object_mut() {
        obj.remove("default_output_dir");
    }
    Ok(())
}

/// Canonical `<config_dir>` path (falls back to the raw path when the
/// directory does not exist yet), used for managed upload directories.
fn canonical_config_dir(state: &AppState) -> PathBuf {
    fs::canonicalize(&state.config.config_dir)
        .unwrap_or_else(|_| state.config.config_dir.clone())
}

/// Canonical `<config_dir>/uploads` path used for managed uploads.
fn managed_uploads_dir(state: &AppState) -> PathBuf {
    canonical_config_dir(state).join("uploads")
}

/// True when `path` is an existing regular file inside the managed upload
/// directories (`<config_dir>/uploads` and the legacy `temp_uploads`).
fn is_managed_upload(state: &AppState, path: &str) -> bool {
    let Ok(canonical) = fs::canonicalize(Path::new(path)) else {
        return false;
    };
    let uploads_dir = managed_uploads_dir(state);
    let temp_dir = canonical_config_dir(state).join("temp_uploads");
    (canonical.starts_with(&uploads_dir) || canonical.starts_with(&temp_dir))
        && canonical.is_file()
}

// --- health & mounts -----------------------------------------------------------

async fn health(State(state): State<AppState>) -> Response {
    let version = state.api.get_version();
    match tokio::task::spawn_blocking(check_all_tools).await {
        Ok(tools) => Json(json!({
            "status": "ok",
            "version": version,
            "tools": tools,
        }))
        .into_response(),
        Err(e) => internal_error(format!("tool check failed: {}", e)),
    }
}

async fn list_mounts(State(state): State<AppState>) -> Response {
    let mounts: Vec<&MountRoot> = state.config.all_roots();
    Json(json!({ "mounts": mounts })).into_response()
}

// --- auth ------------------------------------------------------------------------

async fn auth_status(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let required = state.auth.is_enabled();
    let authenticated = !required
        || extract_session_token(&headers)
            .as_deref()
            .map(|token| state.auth.verify_session_token(token))
            .unwrap_or(false);
    Json(json!({
        "authRequired": required,
        "authenticated": authenticated,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct LoginRequest {
    password: String,
}

async fn auth_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Response {
    if !state.auth.is_enabled() {
        return Json(json!({ "status": "ok", "authRequired": false }))
            .into_response();
    }
    if !state.auth.verify_password(&body.password) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "status": 401, "error": "invalid password" })),
        )
            .into_response();
    }
    match HeaderValue::from_str(&state.auth.session_cookie_value(is_secure_request(&headers))) {
        Ok(cookie) => (
            StatusCode::OK,
            [(SET_COOKIE, cookie)],
            Json(json!({ "status": "ok", "authRequired": true })),
        )
            .into_response(),
        Err(_) => internal_error("cannot build session cookie"),
    }
}

async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match HeaderValue::from_str(&state.auth.logout_cookie_value(is_secure_request(&headers))) {
        Ok(cookie) => (StatusCode::OK, [(SET_COOKIE, cookie)], Json(json!({ "status": "ok" })))
            .into_response(),
        Err(_) => Json(json!({ "status": "ok" })).into_response(),
    }
}

// --- sandboxed filesystem ----------------------------------------------------------

#[derive(Deserialize)]
struct FsListQuery {
    path: Option<String>,
}

async fn fs_list(State(state): State<AppState>, Query(query): Query<FsListQuery>) -> Response {
    let target = optional_trimmed(query.path)
        .unwrap_or_else(|| state.config.dest_root.path.to_string_lossy().to_string());
    let config = state.config.clone();
    match tokio::task::spawn_blocking(move || list_directory(&config, Path::new(&target))).await {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("listing failed: {}", e)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MkdirRequest {
    parent: Option<String>,
    name: String,
}

async fn fs_mkdir(State(state): State<AppState>, Json(body): Json<MkdirRequest>) -> Response {
    let parent = optional_trimmed(body.parent)
        .unwrap_or_else(|| state.config.dest_root.path.to_string_lossy().to_string());
    let name = body.name;
    let config = state.config.clone();
    match tokio::task::spawn_blocking(move || create_directory(&config, Path::new(&parent), &name))
        .await
    {
        Ok(Ok(path)) => Json(json!({
            "status": "created",
            "path": path.to_string_lossy(),
        }))
        .into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("mkdir failed: {}", e)),
    }
}

#[derive(Deserialize)]
struct DeleteRequest {
    path: String,
    #[serde(default)]
    confirmed: bool,
}

async fn fs_delete_source(State(state): State<AppState>, Json(body): Json<DeleteRequest>) -> Response {
    let path = body.path;
    let response_path = path.clone();
    let confirmed = body.confirmed;
    let config = state.config.clone();
    match tokio::task::spawn_blocking(move || {
        delete_source_path(&config, Path::new(&path), confirmed)
    })
    .await
    {
        Ok(Ok(())) => Json(json!({ "status": "deleted", "path": response_path })).into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("delete failed: {}", e)),
    }
}

// --- inspect / match / naming -----------------------------------------------------

#[derive(Deserialize)]
struct AnalyzeRequest {
    path: String,
}

async fn inspect_analyze(State(state): State<AppState>, Json(body): Json<AnalyzeRequest>) -> Response {
    let resolved = match sandbox_path(&state, &body.path) {
        Ok(path) => path,
        Err(e) => return bad_request(e),
    };
    match tokio::task::spawn_blocking(move || inspect::analyze_media(&resolved)).await {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("analysis failed: {}", e)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatchRequest {
    target: String,
    source: String,
    source_kind: Option<String>,
}

async fn match_preview(State(state): State<AppState>, Json(body): Json<MatchRequest>) -> Response {
    let target = match sandbox_path(&state, &body.target) {
        Ok(path) => path,
        Err(e) => return bad_request(e),
    };
    let source = match sandbox_path(&state, &body.source) {
        Ok(path) => path,
        Err(e) => return bad_request(e),
    };
    let kind = optional_trimmed(body.source_kind)
        .unwrap_or_else(|| infer_source_kind(&source).to_string());
    match tokio::task::spawn_blocking(move || {
        inspect::preview_episode_match(&target, &source, &kind)
    })
    .await
    {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("match preview failed: {}", e)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NamingPreviewRequest {
    dest_category: String,
    files: Vec<String>,
    #[serde(default)]
    naming: Option<naming::NamingOptions>,
    #[serde(default)]
    collision_policy: Option<naming::CollisionPolicy>,
}

async fn naming_preview(
    State(state): State<AppState>,
    Json(body): Json<NamingPreviewRequest>,
) -> Response {
    let dest = match sandbox_path(&state, &body.dest_category) {
        Ok(path) => path,
        Err(e) => return bad_request(e),
    };
    let mut files: Vec<String> = Vec::new();
    for file in &body.files {
        match sandbox_path(&state, file) {
            Ok(path) => files.push(path.to_string_lossy().to_string()),
            Err(e) => return bad_request(e),
        }
    }
    let naming = body.naming.unwrap_or_else(default_naming_options);
    let policy = body.collision_policy.unwrap_or(naming::CollisionPolicy::Suffix);
    match tokio::task::spawn_blocking(move || {
        naming::compute_naming_preview(&dest.to_string_lossy(), &files, &naming, policy)
    })
    .await
    {
        Ok(preview) => Json(preview).into_response(),
        Err(e) => internal_error(format!("naming preview failed: {}", e)),
    }
}

// --- subtitle uploads ---------------------------------------------------------------

async fn subtitle_upload(State(state): State<AppState>, mut multipart: Multipart) -> Response {
    let uploads_dir = state.config.config_dir.join("uploads");
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(e) => return bad_request(format!("invalid multipart body: {}", e)),
        };
        let file_name = field.file_name().unwrap_or_default().to_string();
        let extension = extension_of(&file_name);
        if !SUBTITLE_EXTENSIONS.contains(&extension.as_str()) {
            return bad_request(format!(
                "unsupported file '{}': allowed extensions are srt, ass, ssa, vtt",
                file_name
            ));
        }
        let bytes = match field.bytes().await {
            Ok(bytes) => bytes,
            Err(e) => return bad_request(format!("cannot read upload: {}", e)),
        };
        if bytes.len() as u64 > MAX_UPLOAD_BYTES {
            return bad_request("subtitle file exceeds the 10 MB upload limit");
        }
        let target = uploads_dir.join(format!("{}.{}", Uuid::new_v4(), extension));
        let stored_path = target.to_string_lossy().to_string();
        let size_bytes = bytes.len();
        let write = tokio::task::spawn_blocking(move || -> Result<(), String> {
            fs::create_dir_all(&uploads_dir)
                .map_err(|e| format!("cannot create upload directory: {}", e))?;
            fs::write(&target, &bytes)
                .map_err(|e| format!("cannot store {}: {}", target.display(), e))
        })
        .await;
        match write {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return internal_error(e),
            Err(e) => return internal_error(format!("upload failed: {}", e)),
        }
        return Json(json!({
            "status": "saved",
            "path": stored_path,
            "name": file_name,
            "sizeBytes": size_bytes,
            "extension": extension,
        }))
        .into_response();
    }
    bad_request("no subtitle file found in the upload")
}

// --- OpenSubtitles -------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OsSearchRequest {
    query: Option<String>,
    file_path: Option<String>,
    imdb_id: Option<String>,
    tmdb_id: Option<u64>,
    season_number: Option<u32>,
    episode_number: Option<u32>,
    languages: Option<String>,
    #[serde(alias = "type")]
    media_type: Option<String>,
    hearing_impaired: Option<String>,
    order_by: Option<String>,
    page: Option<u32>,
    api_key: Option<String>,
    user_token: Option<String>,
}

/// Resolves OpenSubtitles credentials for the web backend: explicit request
/// override, then the shared `<config_dir>/config.json` secrets, then the
/// environment variables. Unlike the desktop `resolve_credentials`, this
/// never reads the desktop user config directory.
fn web_credentials(
    config_dir: &Path,
    api_key: Option<&str>,
    token: Option<&str>,
) -> (Option<String>, Option<String>) {
    let normalize = |s: &str| -> Option<String> {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    };
    let cfg = load_settings(config_dir);
    let from_cfg = |key: &str| cfg.get(key).and_then(|v| v.as_str()).and_then(normalize);
    let from_env = |key: &str| std::env::var(key).ok().and_then(|v| normalize(&v));
    let key = api_key
        .and_then(normalize)
        .or_else(|| from_cfg("opensubtitles_api_key"))
        .or_else(|| from_env("OPENSUBTITLES_API_KEY"));
    let user = token
        .and_then(normalize)
        .or_else(|| from_cfg("opensubtitles_token"))
        .or_else(|| from_env("OPENSUBTITLES_TOKEN"));
    (key, user)
}

async fn os_search(State(state): State<AppState>, Json(body): Json<OsSearchRequest>) -> Response {
    // Validate an optional file path inside the sandbox and hand the
    // canonical path to the hash lookup (never the raw user string).
    let mut file_path: Option<String> = None;
    if let Some(raw) = optional_trimmed(body.file_path.clone()) {
        match sandbox_path(&state, &raw) {
            Ok(resolved) => file_path = Some(resolved.to_string_lossy().to_string()),
            Err(e) => return bad_request(e),
        }
    }
    let (api_key, user_token) =
        web_credentials(&state.config.config_dir, body.api_key.as_deref(), body.user_token.as_deref());
    let params = SearchParams {
        query: body.query,
        file_path,
        imdb_id: body.imdb_id,
        tmdb_id: body.tmdb_id,
        season_number: body.season_number,
        episode_number: body.episode_number,
        languages: body.languages,
        media_type: body.media_type,
        hearing_impaired: body.hearing_impaired,
        order_by: body.order_by,
        page: body.page,
        api_key,
        user_token,
    };
    match tokio::task::spawn_blocking(move || search_subtitles(&params, None)).await {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("search failed: {}", e)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OsDownloadRequest {
    file_id: u64,
    sub_format: Option<String>,
    api_key: Option<String>,
    user_token: Option<String>,
}

async fn os_download(State(state): State<AppState>, Json(body): Json<OsDownloadRequest>) -> Response {
    if body.file_id == 0 {
        return bad_request("fileId must be a positive number");
    }
    let extension = optional_trimmed(body.sub_format.clone())
        .map(|v| v.to_lowercase())
        .filter(|v| SUBTITLE_EXTENSIONS.contains(&v.as_str()))
        .unwrap_or_else(|| "srt".to_string());
    let uploads_dir = state.config.config_dir.join("uploads");
    let output_path = uploads_dir.join(format!("{}.{}", Uuid::new_v4(), extension));
    let (api_key, user_token) =
        web_credentials(&state.config.config_dir, body.api_key.as_deref(), body.user_token.as_deref());
    let params = DownloadParams {
        file_id: body.file_id,
        output_path: output_path.to_string_lossy().to_string(),
        sub_format: Some(extension),
        api_key,
        user_token,
    };
    match tokio::task::spawn_blocking(move || download_subtitle(&params, None)).await {
        Ok(Ok(response)) => {
            // Emit both camelCase and snake_case field names so every client
            // generation reads the saved path (`path`/`outputPath`/
            // `output_path`) without a wire-contract mismatch.
            Json(json!({
                "status": response.status,
                "path": response.output_path,
                "outputPath": response.output_path,
                "output_path": response.output_path,
                "fileId": response.file_id,
                "file_id": response.file_id,
                "fileName": response.file_name,
                "file_name": response.file_name,
                "remainingQuota": response.remaining_quota,
                "requests": response.requests,
            }))
            .into_response()
        }
        Ok(Err(e)) => bad_request(e),
        Err(e) => internal_error(format!("download failed: {}", e)),
    }
}

// --- job queue ------------------------------------------------------------------------

async fn list_jobs(State(state): State<AppState>) -> Response {
    Json(state.queue.list()).into_response()
}

async fn get_job(State(state): State<AppState>, AxumPath(id): AxumPath<String>) -> Response {
    match state.queue.get(&id) {
        Some(job) => Json(job).into_response(),
        None => not_found(format!("job not found: {}", id)),
    }
}

async fn create_job(State(state): State<AppState>, Json(mut spec): Json<JobSpec>) -> Response {
    if let Err(e) = validate_job_spec(&state, &mut spec) {
        return bad_request(e);
    }
    match state.queue.enqueue(spec) {
        Ok(record) => (StatusCode::CREATED, Json(record)).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn cancel_job(State(state): State<AppState>, AxumPath(id): AxumPath<String>) -> Response {
    match state.queue.cancel(&id) {
        Ok(job) => Json(job).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn clear_job_history(State(state): State<AppState>) -> Response {
    match state.queue.clear_history() {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(e) => internal_error(format!("failed to clear job history: {}", e)),
    }
}

/// WebSocket event stream: the initial `queue_snapshot` followed by live
/// [`WebEvent`] JSON frames.
async fn events_ws(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let events_tx = state.events_tx.clone();
    let queue = state.queue.clone();
    ws.on_upgrade(move |mut socket| async move {
        let mut rx = events_tx.subscribe();
        if let Ok(snapshot) = serde_json::to_string(&WebEvent::QueueSnapshot {
            jobs: queue.list(),
        }) {
            if socket.send(Message::Text(snapshot.into())).await.is_err() {
                return;
            }
        }
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let Ok(payload) = serde_json::to_string(&event) else {
                        continue;
                    };
                    if socket.send(Message::Text(payload.into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

// --- settings -------------------------------------------------------------------------

fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join("config.json")
}

fn load_settings(config_dir: &Path) -> Value {
    fs::read_to_string(settings_path(config_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}))
}

/// Replaces OpenSubtitles secrets with masked previews so they are never
/// exposed to (or logged by) clients.
fn mask_secrets(settings: &Value) -> Value {
    let mut masked = settings.clone();
    if let Some(obj) = masked.as_object_mut() {
        for key in SECRET_SETTING_KEYS {
            if let Some(secret) = obj.get(key).and_then(|v| v.as_str()) {
                obj.insert(key.to_string(), json!(mask_secret(secret)));
            }
        }
    }
    masked
}

async fn get_settings(State(state): State<AppState>) -> Response {
    let config_dir = state.config.config_dir.clone();
    match tokio::task::spawn_blocking(move || load_settings(&config_dir)).await {
        Ok(settings) => Json(mask_secrets(&settings)).into_response(),
        Err(e) => internal_error(format!("cannot read settings: {}", e)),
    }
}

async fn put_settings(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if !body.is_object() {
        return bad_request("settings body must be a JSON object");
    }
    let config_dir = state.config.config_dir.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let mut settings = load_settings(&config_dir);
        let obj = settings
            .as_object_mut()
            .ok_or_else(|| "settings file is not a JSON object".to_string())?;
        for (key, value) in body.as_object().unwrap() {
            // A masked preview (e.g. `abcd...wxyz` or `****` for secrets
            // shorter than 8 chars) must never overwrite a stored secret when
            // the client echoes settings back unchanged.
            if SECRET_SETTING_KEYS.contains(&key.as_str()) {
                let existing_set = obj
                    .get(key)
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                if existing_set
                    && value
                        .as_str()
                        .is_some_and(|s| s == "****" || s.contains("..."))
                {
                    continue;
                }
            }
            obj.insert(key.clone(), value.clone());
        }
        let path = settings_path(&config_dir);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
        }
        let formatted = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
        fs::write(&path, formatted).map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        Ok(settings)
    })
    .await;
    match result {
        Ok(Ok(settings)) => Json(mask_secrets(&settings)).into_response(),
        Ok(Err(e)) => internal_error(e),
        Err(e) => internal_error(format!("cannot save settings: {}", e)),
    }
}

// --- presets ----------------------------------------------------------------------------

async fn list_presets(State(state): State<AppState>) -> Response {
    Json(state.presets.list()).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PresetCreateRequest {
    name: String,
    spec: JobSpec,
}

async fn create_preset(
    State(state): State<AppState>,
    Json(body): Json<PresetCreateRequest>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return bad_request("preset name must not be empty");
    }
    let preset = Preset {
        name: name.clone(),
        spec: body.spec,
        created_at: now_ms(),
    };
    let store = state.presets.clone();
    match tokio::task::spawn_blocking(move || store.save(preset)).await {
        Ok(Ok(())) => (
            StatusCode::CREATED,
            Json(json!({ "status": "saved", "name": name })),
        )
            .into_response(),
        Ok(Err(e)) => internal_error(e),
        Err(e) => internal_error(format!("cannot save preset: {}", e)),
    }
}

async fn delete_preset(State(state): State<AppState>, AxumPath(id): AxumPath<String>) -> Response {
    let store = state.presets.clone();
    match tokio::task::spawn_blocking(move || store.delete(&id)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => not_found(e),
        Err(e) => internal_error(format!("cannot delete preset: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{CONTENT_TYPE, COOKIE};
    use axum::http::Request;
    use tempfile::TempDir;
    use tower::ServiceExt;

    struct Fixture {
        _tmp: TempDir,
        router: Router,
        source: PathBuf,
        dest: PathBuf,
        config_dir: PathBuf,
    }

    fn fixture(password: Option<&str>, base_path: &str) -> Fixture {
        let tmp = TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let dest = tmp.path().join("dest");
        let config_dir = tmp.path().join("config");
        let static_dir = tmp.path().join("static");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(&config_dir).unwrap();
        fs::create_dir_all(&static_dir).unwrap();
        fs::write(static_dir.join("index.html"), b"<html>syncforge</html>").unwrap();
        let config = Arc::new(WebConfig {
            source_roots: vec![MountRoot {
                id: "src".to_string(),
                label: "Source".to_string(),
                kind: "source".to_string(),
                path: source.clone(),
            }],
            dest_root: MountRoot {
                id: "dst".to_string(),
                label: "Dest".to_string(),
                kind: "dest".to_string(),
                path: dest.clone(),
            },
            config_dir: config_dir.clone(),
            port: 8080,
            base_path: base_path.to_string(),
            password: password.map(str::to_string),
            static_dir,
        });
        let router = build_router(AppState::new(config));
        Fixture {
            _tmp: tmp,
            router,
            source,
            dest,
            config_dir,
        }
    }

    async fn call(fixture: &Fixture, request: Request<Body>) -> Response {
        fixture.router.clone().oneshot(request).await.unwrap()
    }

    async fn body_json(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn get_request(uri: &str) -> Request<Body> {
        Request::get(uri).body(Body::empty()).unwrap()
    }

    fn post_json(uri: &str, value: &Value) -> Request<Body> {
        Request::post(uri)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string()))
            .unwrap()
    }

    fn multipart_request(filename: &str, content: &[u8]) -> Request<Body> {
        let boundary = "syncforge-test-boundary";
        let mut body: Vec<u8> = Vec::new();
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\n",
                filename
            )
            .as_bytes(),
        );
        body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
        Request::post("/api/subtitles/upload")
            .header(CONTENT_TYPE, format!("multipart/form-data; boundary={}", boundary))
            .body(Body::from(body))
            .unwrap()
    }

    // --- health & mounts ---------------------------------------------------------

    #[tokio::test]
    async fn health_is_public_and_reports_tools() {
        let f = fixture(Some("secret"), "/");
        let response = call(&f, get_request("/api/health")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["status"], "ok");
        assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
        for tool in ["mkvmerge", "mkvextract", "mkvpropedit", "ffmpeg", "ffsubsync"] {
            assert!(body["tools"][tool].is_object(), "missing tool {}", tool);
        }
    }

    #[tokio::test]
    async fn mounts_list_sources_and_dest() {
        let f = fixture(None, "/");
        let response = call(&f, get_request("/api/mounts")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        let mounts = body["mounts"].as_array().unwrap();
        assert_eq!(mounts.len(), 2);
        assert_eq!(mounts[0]["id"], "src");
        assert_eq!(mounts[1]["id"], "dst");
    }

    // --- auth --------------------------------------------------------------------

    #[tokio::test]
    async fn api_requires_session_when_password_is_set() {
        let f = fixture(Some("secret"), "/");
        let response = call(&f, get_request("/api/jobs")).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let response = call(&f, get_request("/api/auth/status")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["authRequired"], true);
        assert_eq!(body["authenticated"], false);
    }

    #[tokio::test]
    async fn login_sets_cookie_and_unlocks_api() {
        let f = fixture(Some("secret"), "/");

        let response = call(&f, post_json("/api/auth/login", &json!({"password": "wrong"}))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(response.headers().get(SET_COOKIE).is_none());

        let response = call(&f, post_json("/api/auth/login", &json!({"password": "secret"}))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        let token = cookie.split(';').next().unwrap().trim();
        let token = token.split_once('=').unwrap().1;

        let mut request = get_request("/api/jobs");
        request.headers_mut().insert(
            COOKIE,
            HeaderValue::from_str(&format!("syncforge_session={}", token)).unwrap(),
        );
        let response = call(&f, request).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn api_is_open_without_password() {
        let f = fixture(None, "/");
        let response = call(&f, get_request("/api/jobs")).await;
        assert_eq!(response.status(), StatusCode::OK);

        let response = call(&f, get_request("/api/auth/status")).await;
        let body = body_json(response).await;
        assert_eq!(body["authRequired"], false);
        assert_eq!(body["authenticated"], true);
    }

    #[tokio::test]
    async fn logout_expires_cookie() {
        let f = fixture(Some("secret"), "/");
        let response = call(&f, post_json("/api/auth/logout", &json!({}))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
        assert!(cookie.contains("Max-Age=0"));
    }

    // --- sandboxed filesystem --------------------------------------------------------

    #[tokio::test]
    async fn fs_list_rejects_paths_outside_roots() {
        let f = fixture(None, "/");
        let response = call(&f, get_request("/api/fs/list?path=/etc")).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn fs_list_returns_mount_entries() {
        let f = fixture(None, "/");
        fs::write(f.source.join("movie.mkv"), b"x").unwrap();
        let response = call(&f, get_request("/api/fs/list?path=src")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        let entries = body["entries"].as_array().unwrap();
        assert!(entries.iter().any(|e| e["name"] == "movie.mkv"));
    }

    #[tokio::test]
    async fn mkdir_creates_directory_in_dest() {
        let f = fixture(None, "/");
        let response = call(&f, post_json("/api/fs/mkdir", &json!({"name": "output"}))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(f.dest.join("output").is_dir());
    }

    #[tokio::test]
    async fn delete_source_requires_confirmation() {
        let f = fixture(None, "/");
        let file = f.source.join("trash.txt");
        fs::write(&file, b"x").unwrap();

        let response = call(
            &f,
            post_json("/api/fs/delete-source", &json!({"path": file.to_string_lossy()})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(file.exists());

        let response = call(
            &f,
            post_json(
                "/api/fs/delete-source",
                &json!({"path": file.to_string_lossy(), "confirmed": true}),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(!file.exists());
    }

    // --- inspect / match / naming ------------------------------------------------------

    #[tokio::test]
    async fn inspect_analyze_rejects_traversal() {
        let f = fixture(None, "/");
        let response = call(
            &f,
            post_json(
                "/api/inspect/analyze",
                &json!({"path": format!("{}/../etc", f.source.display())}),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn match_preview_pairs_inside_sandbox() {
        let f = fixture(None, "/");
        let tdir = f.source.join("target");
        let sdir = f.source.join("source");
        fs::create_dir(&tdir).unwrap();
        fs::create_dir(&sdir).unwrap();
        fs::write(tdir.join("Show.S01E01.mkv"), b"x").unwrap();
        fs::write(sdir.join("Show.S01E01.ita.srt"), b"1\n").unwrap();

        let response = call(
            &f,
            post_json(
                "/api/match",
                &json!({
                    "target": tdir.to_string_lossy(),
                    "source": sdir.to_string_lossy(),
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        let pairs = body["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0]["episodeKey"], "S01E01");
    }

    #[tokio::test]
    async fn naming_preview_rejects_outside_dest() {
        let f = fixture(None, "/");
        let response = call(
            &f,
            post_json(
                "/api/naming/preview",
                &json!({"destCategory": "/etc", "files": []}),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    // --- subtitle uploads ---------------------------------------------------------------

    #[tokio::test]
    async fn subtitle_upload_enforces_extension_and_size() {
        let f = fixture(None, "/");

        let response = call(&f, multipart_request("movie.txt", b"x")).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = call(
            &f,
            multipart_request("subs.srt", b"1\n00:00:00,000 --> 00:01:00,000\nhi\n"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        let stored = body["path"].as_str().unwrap().to_string();
        assert!(stored.starts_with(&f.config_dir.join("uploads").to_string_lossy().to_string()));
        assert!(stored.ends_with(".srt"));
        assert!(Path::new(&stored).is_file());

        // 10.5 MB exceeds the 10 MB file cap but stays under the body limit.
        let huge = vec![b'a'; (10 * 1024 * 1024) + 512 * 1024];
        let response = call(&f, multipart_request("huge.srt", &huge)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = body_json(response).await;
        assert!(body["error"].as_str().unwrap().contains("10 MB"));
    }

    // --- job queue ------------------------------------------------------------------------

    #[tokio::test]
    async fn job_enqueue_validates_paths_and_round_trips() {
        let f = fixture(None, "/");

        let response = call(
            &f,
            post_json("/api/jobs", &json!({"module": "stream_manager", "video": "/etc/passwd"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = call(
            &f,
            post_json("/api/jobs", &json!({"module": "nope", "video": "/tmp/x.mkv"})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let video = f.source.join("a.mkv");
        fs::write(&video, b"x").unwrap();
        let response = call(
            &f,
            post_json(
                "/api/jobs",
                &json!({"module": "stream_manager", "video": video.to_string_lossy()}),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let job = body_json(response).await;
        let id = job["id"].as_str().unwrap().to_string();
        assert_eq!(job["status"], "queued");
        assert_eq!(
            job["spec"]["video"],
            json!(fs::canonicalize(&video).unwrap().to_string_lossy())
        );

        let response = call(&f, get_request(&format!("/api/jobs/{}", id))).await;
        assert_eq!(response.status(), StatusCode::OK);

        let response = call(&f, get_request("/api/jobs/missing")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn job_cancel_marks_queued_job_cancelled() {
        let f = fixture(None, "/");
        let video = f.source.join("a.mkv");
        fs::write(&video, b"x").unwrap();
        let response = call(
            &f,
            post_json(
                "/api/jobs",
                &json!({"module": "stream_manager", "video": video.to_string_lossy()}),
            ),
        )
        .await;
        let id = body_json(response).await["id"].as_str().unwrap().to_string();

        let response = call(&f, Request::post(format!("/api/jobs/{}/cancel", id)).body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let job = body_json(response).await;
        assert_eq!(job["status"], "cancelled");
    }

    #[tokio::test]
    async fn clear_job_history_removes_only_terminal_jobs() {
        let f = fixture(None, "/");
        let video = f.source.join("a.mkv");
        fs::write(&video, b"x").unwrap();

        let create_resp = call(
            &f,
            post_json(
                "/api/jobs",
                &json!({"module": "stream_manager", "video": video.to_string_lossy()}),
            ),
        )
        .await;
        let cancelled_id = body_json(create_resp).await["id"].as_str().unwrap().to_string();
        let _ = call(
            &f,
            Request::post(format!("/api/jobs/{}/cancel", cancelled_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        let clear_resp = call(
            &f,
            Request::delete("/api/jobs/history")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(clear_resp.status(), StatusCode::OK);
        let cleared = body_json(clear_resp).await;
        assert_eq!(cleared["removed"], 1);

        let list_resp = call(&f, get_request("/api/jobs")).await;
        let jobs = body_json(list_resp).await;
        assert_eq!(jobs.as_array().unwrap().len(), 0);
        // Source media file must remain untouched.
        assert!(video.exists());
    }

    // --- settings ---------------------------------------------------------------------------

    #[tokio::test]
    async fn settings_mask_secrets_and_merge_updates() {
        let f = fixture(None, "/");
        let secret = "abcdef1234567890";
        fs::write(
            f.config_dir.join("config.json"),
            json!({"opensubtitles_api_key": secret, "opus_mode": "off"}).to_string(),
        )
        .unwrap();

        let response = call(&f, get_request("/api/settings")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["opensubtitles_api_key"], mask_secret(secret));
        assert_ne!(body["opensubtitles_api_key"], secret);

        let response = call(
            &f,
            Request::put("/api/settings")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"opus_mode": "always"}).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["opus_mode"], "always");
        assert_eq!(body["opensubtitles_api_key"], mask_secret(secret));

        // A masked preview echoed back must not clobber the stored secret.
        let response = call(
            &f,
            Request::put("/api/settings")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"opensubtitles_api_key": mask_secret(secret)}).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(f.config_dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(stored["opensubtitles_api_key"], secret);
    }

    // --- presets ------------------------------------------------------------------------------

    #[tokio::test]
    async fn preset_crud() {
        let f = fixture(None, "/");

        let response = call(
            &f,
            post_json(
                "/api/presets",
                &json!({"name": "my-preset", "spec": {"module": "stream_manager"}}),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let response = call(&f, get_request("/api/presets")).await;
        let presets = body_json(response).await;
        assert_eq!(presets.as_array().unwrap().len(), 1);
        assert_eq!(presets[0]["name"], "my-preset");

        let response = call(
            &f,
            Request::delete("/api/presets/my-preset").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);

        let response = call(&f, get_request("/api/presets")).await;
        assert_eq!(body_json(response).await.as_array().unwrap().len(), 0);

        let response = call(
            &f,
            Request::delete("/api/presets/my-preset").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    // --- static PWA & routing --------------------------------------------------------------------

    #[tokio::test]
    async fn static_pwa_fallback_and_api_404() {
        let f = fixture(None, "/");

        let response = call(&f, get_request("/")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(&bytes[..], b"<html>syncforge</html>");

        let response = call(&f, get_request("/spa/route")).await;
        assert_eq!(response.status(), StatusCode::OK);

        let response = call(&f, get_request("/api/nope")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = body_json(response).await;
        assert_eq!(body["error"], "not found");
    }

    #[tokio::test]
    async fn base_path_nests_the_whole_app() {
        let f = fixture(None, "/app");
        let response = call(&f, get_request("/app/api/health")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let response = call(&f, get_request("/api/health")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        // The bare base path 308-redirects to the trailing-slash form so the
        // PWA's relative asset URLs resolve correctly.
        let response = call(&f, get_request("/app")).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            response.headers().get(LOCATION).and_then(|v| v.to_str().ok()),
            Some("/app/")
        );
        // Directory-style PWA requests resolve to the SPA index.
        for uri in ["/app/", "/app/foo"] {
            let response = call(&f, get_request(uri)).await;
            assert_eq!(response.status(), StatusCode::OK, "uri {}", uri);
        }
    }

    #[tokio::test]
    async fn secure_cookie_when_forwarded_proto_is_https() {
        let f = fixture(Some("secret"), "/");
        let response = call(
            &f,
            Request::post("/api/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-proto", "https")
                .body(Body::from(json!({"password": "secret"}).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
        assert!(cookie.contains("Secure"));
    }
}