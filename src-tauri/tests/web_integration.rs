#![cfg(feature = "web")]

//! In-process HTTP/WebSocket integration tests for the SyncForge web backend.
//!
//! Every test drives the real `syncforge_lib::web::routes::build_router`
//! against isolated `tempdir` mount roots (`source`, `dest`, `config`) and
//! verifies observable behavior only: HTTP status codes, JSON bodies,
//! WebSocket frames and filesystem state. External media tools are mocked
//! through the `set_capture_hook` / `set_subprocess_hook` seams, exactly like
//! `tests/media_integration.rs` does.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::body::{to_bytes, Body};
use axum::http::header::{CONTENT_TYPE, COOKIE, SET_COOKIE};
use axum::http::{HeaderValue, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use futures_util::StreamExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tower::ServiceExt;

use syncforge_lib::core::mkv_tools::{clear_metadata_cache, set_capture_hook};
use syncforge_lib::core::processes::CompletedProcess;
use syncforge_lib::core::tasks::{check_cancelled, current_task, TaskError};
use syncforge_lib::core::utils::{ask_directory, set_subprocess_hook};
use syncforge_lib::web::auth::{AuthManager, SESSION_MAX_AGE_SECONDS};
use syncforge_lib::web::queue::{JobStatus, WebEvent};
use syncforge_lib::web::routes::{build_router, AppState};
use syncforge_lib::web::sandbox::{MountRoot, WebConfig};

/// The capture/subprocess hooks and `SYNCFORGE_CONFIG_DIR` are process-wide
/// globals, so every test serializes on this lock and restores state on drop.
static WEB_TEST_LOCK: Mutex<()> = Mutex::new(());

fn web_test_guard() -> MutexGuard<'static, ()> {
    WEB_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// --- mocked external tools ----------------------------------------------------

/// Standard `mkvmerge -J` probe result: video, ita audio (default), ita
/// subtitles, jpn audio.
const STANDARD_TRACKS_JSON: &str = r#"{
    "tracks": [
        {"id": 0, "type": "video", "codec": "AVC"},
        {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "ita", "default_track": true}},
        {"id": 2, "type": "subtitles", "codec": "SubRip/SRT", "properties": {"language": "ita", "codec_id": "S_TEXT/UTF8", "forced_track": false}},
        {"id": 3, "type": "audio", "codec": "AAC", "properties": {"language": "jpn", "default_track": false}}
    ],
    "attachments": [{"id": 1}]
}"#;

/// Second signature used by the multi-group analysis test (`b.mkv`).
const ALT_TRACKS_JSON: &str = r#"{
    "tracks": [
        {"id": 0, "type": "video", "codec": "AVC"},
        {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "eng"}}
    ],
    "attachments": []
}"#;

/// Installs the mocked `mkvmerge -J` capture hook and the external-tool
/// subprocess hook; both are reset when the guard is dropped.
struct MockTools {
    recorded: Arc<Mutex<Vec<Vec<String>>>>,
}

impl MockTools {
    fn install() -> Self {
        clear_metadata_cache();
        set_capture_hook(Some(Arc::new(
            |cmd: &[String], _cwd: Option<&Path>| -> Result<CompletedProcess, TaskError> {
                let probed = cmd.get(2).map(|s| s.as_str()).unwrap_or("");
                let stdout = if probed.ends_with("b.mkv") {
                    ALT_TRACKS_JSON.to_string()
                } else {
                    STANDARD_TRACKS_JSON.to_string()
                };
                Ok(CompletedProcess {
                    cmd: cmd.to_vec(),
                    returncode: 0,
                    stdout,
                    stderr: String::new(),
                })
            },
        )));

        let recorded = Arc::new(Mutex::new(Vec::new()));
        let rec = recorded.clone();
        set_subprocess_hook(Some(Arc::new(move |cmd: &[String], _cwd: Option<&Path>| -> Result<i32, TaskError> {
            rec.lock().unwrap().push(cmd.to_vec());
            let tool = Path::new(&cmd[0])
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();

            if tool == "mkvmerge" {
                if let Some(pos) = cmd.iter().position(|a| a == "-o") {
                    let out_path = Path::new(&cmd[pos + 1]);
                    let _ = fs::write(out_path, b"muxed_data");
                    if out_path
                        .extension()
                        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("mkv"))
                        .unwrap_or(false)
                    {
                        if let Some(p) = current_task() {
                            p.add_output(1);
                        }
                    }
                }
            } else if tool == "mkvextract" {
                if let Some(spec) = cmd.get(3) {
                    if let Some((_, dest)) = spec.split_once(':') {
                        let _ = fs::write(dest, b"extracted_sub");
                    }
                }
            } else if tool == "mkvpropedit" {
                if let Some(p) = current_task() {
                    p.add_output(1);
                }
            } else if tool == "ffmpeg" {
                if let Some(last) = cmd.last() {
                    let _ = fs::write(last, b"converted_media");
                }
            } else if tool == "ffsubsync" {
                if let Some(pos) = cmd.iter().position(|a| a == "-o") {
                    let _ = fs::write(&cmd[pos + 1], b"synced_sub");
                }
            }
            Ok(0)
        })));

        MockTools { recorded }
    }
}

impl Drop for MockTools {
    fn drop(&mut self) {
        set_subprocess_hook(None);
        set_capture_hook(None);
        clear_metadata_cache();
    }
}

/// Saves and restores process environment variables (used to isolate the
/// OpenSubtitles "unconfigured" path). `set_var`/`remove_var` are unsafe in
/// modern Rust; the values here are test-owned and tests are serialized.
struct EnvGuard {
    saved: Vec<(&'static str, Option<String>)>,
}

impl EnvGuard {
    fn set(entries: &[(&'static str, Option<&str>)]) -> Self {
        let mut saved = Vec::new();
        for (key, value) in entries {
            saved.push((*key, std::env::var(key).ok()));
            unsafe {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
        Self { saved }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            for (key, value) in &self.saved {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

// --- fixtures & HTTP helpers ---------------------------------------------------

struct Fixture {
    /// Keeps the mount roots alive; `None` when the fixture borrows another
    /// fixture's temp dir (restart scenarios).
    _tmp: Option<TempDir>,
    state: AppState,
    router: Router,
    source: PathBuf,
    dest: PathBuf,
    config_dir: PathBuf,
}

fn fixture(password: Option<&str>, base_path: &str) -> Fixture {
    let tmp = TempDir::new().unwrap();
    let mut f = fixture_in(&tmp, password, base_path);
    f._tmp = Some(tmp);
    f
}

/// Builds a fixture over an existing temp dir so a second backend instance can
/// restart against the same config/media directories. The returned fixture does
/// not own `tmp`; the caller must keep it alive.
fn fixture_in(tmp: &TempDir, password: Option<&str>, base_path: &str) -> Fixture {
    let source = tmp.path().join("source");
    let dest = tmp.path().join("dest");
    let config_dir = tmp.path().join("config");
    let static_dir = tmp.path().join("static");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::create_dir_all(&config_dir).unwrap();
    fs::create_dir_all(&static_dir).unwrap();
    if !static_dir.join("index.html").exists() {
        fs::write(static_dir.join("index.html"), b"<html>syncforge</html>").unwrap();
    }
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
    let state = AppState::new(config);
    let router = build_router(state.clone());
    Fixture {
        _tmp: None,
        state,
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
    let bytes = to_bytes(response.into_body(), 32 * 1024 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn get_request(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn get_with_cookie(uri: &str, cookie: &str) -> Request<Body> {
    let mut request = get_request(uri);
    request
        .headers_mut()
        .insert(COOKIE, HeaderValue::from_str(cookie).unwrap());
    request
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

// --- job helpers ----------------------------------------------------------------

fn job_spec(
    module: &str,
    video: &Path,
    sub: Option<&Path>,
    output: Option<&Path>,
    dest_category: Option<&Path>,
    options: Value,
) -> Value {
    json!({
        "module": module,
        "video": video.to_string_lossy(),
        "sub": sub.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        "output": output.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        "settings": { "notify_on_finish": false },
        "options": options,
        "destCategory": dest_category.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        "naming": { "enabled": false },
        "collisionPolicy": "suffix",
    })
}

async fn post_job(f: &Fixture, spec: &Value) -> Value {
    let response = call(f, post_json("/api/jobs", spec)).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    body_json(response).await
}

async fn wait_terminal(f: &Fixture, id: &str) -> Value {
    let start = Instant::now();
    loop {
        let response = call(f, get_request(&format!("/api/jobs/{}", id))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let job = body_json(response).await;
        let status = job["status"].as_str().unwrap_or("");
        if matches!(status, "completed" | "failed" | "cancelled" | "interrupted") {
            return job;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "job {} stuck in '{}'",
            id,
            status
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn find_part_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string());
            if name
                .as_deref()
                .map(|s| s.starts_with(".syncforge-part-") && s.ends_with(".mkv"))
                .unwrap_or(false)
            {
                out.push(path);
            } else if path.is_dir() {
                stack.push(path);
            }
        }
    }
    out
}

fn write_video(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"fake_mkv").unwrap();
}

// --- health, mounts & sandbox ----------------------------------------------------

#[tokio::test]
async fn health_and_mounts_report_backend_state() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");

    let response = call(&f, get_request("/api/health")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    for tool in ["mkvmerge", "mkvextract", "mkvpropedit", "ffmpeg", "ffsubsync"] {
        assert!(body["tools"][tool].is_object(), "missing tool {}", tool);
    }

    let response = call(&f, get_request("/api/mounts")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mounts = body_json(response).await["mounts"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(mounts.len(), 2);
    assert_eq!(mounts[0]["id"], "src");
    assert_eq!(mounts[0]["kind"], "source");
    assert_eq!(mounts[1]["id"], "dst");
    assert_eq!(mounts[1]["kind"], "dest");
}

#[tokio::test]
async fn fs_list_and_mkdir_work_inside_the_sandbox() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("movie.mkv"));

    // Root-id listing and explicit default (dest) listing.
    let response = call(&f, get_request("/api/fs/list?path=src")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    let entries = body["entries"].as_array().unwrap();
    assert!(entries.iter().any(|e| e["name"] == "movie.mkv"));

    let response = call(&f, get_request("/api/fs/list")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body_json(response).await["path"]
            .as_str()
            .unwrap(),
        f.dest.to_string_lossy()
    );

    // mkdir into the default (dest) root, then a rejected traversal name.
    let response = call(&f, post_json("/api/fs/mkdir", &json!({"name": "output"}))).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(f.dest.join("output").is_dir());

    let response = call(&f, post_json("/api/fs/mkdir", &json!({"name": ".."}))).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = call(
        &f,
        post_json("/api/fs/mkdir", &json!({"parent": "/etc", "name": "x"})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn sandbox_strictly_rejects_escapes_and_unsafe_deletions() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    let outside = f._tmp.as_ref().unwrap().path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, f.source.join("escape")).unwrap();
    let trash = f.source.join("trash.txt");
    fs::write(&trash, b"x").unwrap();

    // `..` traversal is rejected outright.
    let response = call(
        &f,
        get_request(&format!("/api/fs/list?path={}/../..", f.source.display())),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Absolute paths outside the mount roots.
    let response = call(&f, get_request("/api/fs/list?path=/etc")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Symlink escaping the source root.
    let response = call(
        &f,
        get_request(&format!("/api/fs/list?path={}", f.source.join("escape").display())),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Traversal through inspect/analyze.
    let response = call(
        &f,
        post_json(
            "/api/inspect/analyze",
            &json!({"path": format!("{}/../etc", f.source.display())}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Deletion requires confirmation.
    let response = call(
        &f,
        post_json("/api/fs/delete-source", &json!({"path": trash.to_string_lossy()})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(trash.exists());

    // Mount roots are never deletable.
    let response = call(
        &f,
        post_json(
            "/api/fs/delete-source",
            &json!({"path": f.source.to_string_lossy(), "confirmed": true}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(f.source.is_dir());

    let response = call(
        &f,
        post_json(
            "/api/fs/delete-source",
            &json!({"path": f.dest.to_string_lossy(), "confirmed": true}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(f.dest.is_dir());

    // Confirmed deletion of a source file succeeds.
    let response = call(
        &f,
        post_json(
            "/api/fs/delete-source",
            &json!({"path": trash.to_string_lossy(), "confirmed": true}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!trash.exists());
}

// --- inspect / match -------------------------------------------------------------

#[tokio::test]
async fn inspect_analyze_single_file_and_multi_group() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("analyze").join("video.mkv"));

    let response = call(
        &f,
        post_json(
            "/api/inspect/analyze",
            &json!({"path": f.source.join("analyze/video.mkv").to_string_lossy()}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["kind"], "file");
    assert_eq!(body["totalFiles"], 1);
    assert_eq!(body["multiGroup"], false);
    assert_eq!(body["groups"].as_array().unwrap().len(), 1);
    assert_eq!(body["audioLangs"], json!(["ita", "jpn"]));
    assert_eq!(body["subLangs"], json!(["ita"]));
    assert_eq!(body["detected"]["mediaKind"], "movie");

    // Two files with different track signatures form two groups.
    write_video(&f.source.join("multi").join("a.mkv"));
    write_video(&f.source.join("multi").join("b.mkv"));
    let response = call(
        &f,
        post_json(
            "/api/inspect/analyze",
            &json!({"path": f.source.join("multi").to_string_lossy()}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["kind"], "folder");
    assert_eq!(body["totalFiles"], 2);
    assert_eq!(body["multiGroup"], true);
    assert_eq!(body["groups"].as_array().unwrap().len(), 2);
    assert_eq!(body["audioLangs"], json!(["eng", "ita", "jpn"]));
}

#[tokio::test]
async fn match_preview_pairs_target_and_source_episodes() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");
    let target = f.source.join("target");
    let source = f.source.join("source");
    fs::create_dir_all(&target).unwrap();
    fs::create_dir_all(&source).unwrap();
    fs::write(target.join("Show.S01E01.mkv"), b"x").unwrap();
    fs::write(target.join("Show.S01E02.mkv"), b"x").unwrap();
    fs::write(source.join("Show.S01E01.ita.srt"), b"1\n").unwrap();
    fs::write(source.join("Show.S01E02.ita.srt"), b"1\n").unwrap();

    let response = call(
        &f,
        post_json(
            "/api/match",
            &json!({
                "target": target.to_string_lossy(),
                "source": source.to_string_lossy(),
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    let pairs = body["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 2);
    let mut keys: Vec<String> = pairs
        .iter()
        .map(|p| p["episodeKey"].as_str().unwrap().to_string())
        .collect();
    keys.sort();
    assert_eq!(keys, vec!["S01E01".to_string(), "S01E02".to_string()]);
    assert!(body["unmatchedTargets"].as_array().unwrap().is_empty());
    assert!(body["unmatchedSources"].as_array().unwrap().is_empty());

    // A single-file pairing preview also works.
    let single_target = f.source.join("target_one");
    fs::create_dir_all(&single_target).unwrap();
    fs::write(single_target.join("Show.S01E01.mkv"), b"x").unwrap();
    let response = call(
        &f,
        post_json(
            "/api/match",
            &json!({
                "target": single_target.to_string_lossy(),
                "source": source.join("Show.S01E01.ita.srt").to_string_lossy(),
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["pairs"].as_array().unwrap().len(), 1);
    assert_eq!(body["pairs"][0]["episodeKey"], "S01E01");
}

// --- naming preview ----------------------------------------------------------------

#[tokio::test]
async fn naming_preview_covers_movie_series_dedup_and_collisions() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");
    let naming_dir = f.source.join("naming");
    fs::create_dir_all(&naming_dir).unwrap();
    let inception = naming_dir.join("Inception.2010.1080p.BluRay.x264-GROUP.mkv");
    let episode = naming_dir.join("Show - S01E02 [1080p].mkv");
    let movie_no_year = naming_dir.join("Movie.Title.1080p.mkv");
    for p in [&inception, &episode, &movie_no_year] {
        fs::write(p, b"x").unwrap();
    }
    let dest = f.dest.to_string_lossy().to_string();

    async fn preview(f: &Fixture, body: &Value) -> Value {
        let response = call(f, post_json("/api/naming/preview", body)).await;
        assert_eq!(response.status(), StatusCode::OK);
        body_json(response).await
    }

    // Movie with year + quality tags.
    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": true},
        "collisionPolicy": "overwrite",
    })).await;
    assert_eq!(body["folderPath"], json!(format!("{}/Inception (2010)", dest)));
    assert_eq!(
        body["files"][0]["outName"],
        "Inception (2010) [1080p BluRay x264].mkv"
    );
    assert_eq!(body["files"][0]["collision"], false);
    assert!(body["collisions"].as_array().unwrap().is_empty());

    // Quality-tags toggle off.
    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": false},
    })).await;
    assert_eq!(body["files"][0]["outName"], "Inception (2010).mkv");

    // Movie without a year omits the year part.
    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [movie_no_year.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": false},
    })).await;
    assert_eq!(body["folderPath"], json!(format!("{}/Movie Title", dest)));
    assert_eq!(body["files"][0]["outName"], "Movie Title.mkv");

    // Series lands in `Title/Season XX`.
    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [episode.to_string_lossy()],
        "naming": {"mediaKind": "series", "keepQualityTags": true},
    })).await;
    assert_eq!(body["folderPath"], json!(format!("{}/Show/Season 01", dest)));
    assert_eq!(body["files"][0]["outName"], "Show - S01E02 [1080p].mkv");

    // Season dedup: a destination already inside `Season 01` gets neither a
    // second `Season 01` folder nor a nested title folder.
    let season_dir = f.dest.join("Show").join("Season 01");
    fs::create_dir_all(&season_dir).unwrap();
    let body = preview(&f, &json!({
        "destCategory": season_dir.to_string_lossy(),
        "files": [episode.to_string_lossy()],
        "naming": {"mediaKind": "series", "keepQualityTags": true},
    })).await;
    assert_eq!(
        body["folderPath"],
        json!(season_dir.to_string_lossy())
    );

    // Auto-naming off preserves original file names.
    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"enabled": false},
    })).await;
    assert_eq!(body["folderPath"], json!(dest));
    assert_eq!(
        body["files"][0]["outName"],
        "Inception.2010.1080p.BluRay.x264-GROUP.mkv"
    );

    // Collision flag + policy behavior on an existing target.
    let collision_target = f
        .dest
        .join("Inception (2010)")
        .join("Inception (2010) [1080p BluRay x264].mkv");
    fs::create_dir_all(collision_target.parent().unwrap()).unwrap();
    fs::write(&collision_target, b"existing").unwrap();

    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": true},
        "collisionPolicy": "overwrite",
    })).await;
    assert_eq!(body["files"][0]["collision"], true);
    assert_eq!(body["collisions"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["files"][0]["outName"],
        "Inception (2010) [1080p BluRay x264].mkv"
    );

    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": true},
        "collisionPolicy": "suffix",
    })).await;
    assert_eq!(
        body["files"][0]["outName"],
        "Inception (2010) [1080p BluRay x264] (1).mkv"
    );

    let body = preview(&f, &json!({
        "destCategory": dest,
        "files": [inception.to_string_lossy()],
        "naming": {"mediaKind": "movie", "keepQualityTags": true},
        "collisionPolicy": "skip",
    })).await;
    assert_eq!(body["files"][0]["collision"], true);
    assert_eq!(
        body["files"][0]["outName"],
        "Inception (2010) [1080p BluRay x264].mkv"
    );

    // Paths outside the sandbox are rejected.
    let response = call(
        &f,
        post_json("/api/naming/preview", &json!({"destCategory": "/etc", "files": []})),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn collision_policy_enforced_through_real_job_execution() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("sm").join("video.mkv"));
    f.state.queue.spawn_worker();

    // Staged outputs are mapped back to their de-suffixed source names
    // (`video_mod.mkv` -> `video.mkv`), so collisions are checked against
    // the library name the user actually sees.
    for (policy, expected) in [
        ("overwrite", "muxed_data"),
        ("skip", "existing"),
    ] {
        let policy_dir = f.dest.join(policy);
        fs::create_dir_all(&policy_dir).unwrap();
        fs::write(policy_dir.join("video.mkv"), b"existing").unwrap();

        let spec = json!({
            "module": "stream_manager",
            "video": f.source.join("sm").to_string_lossy(),
            "destCategory": policy_dir.to_string_lossy(),
            "settings": {"notify_on_finish": false},
            "naming": {"enabled": false},
            "collisionPolicy": policy,
        });
        let job = post_job(&f, &spec).await;
        let job = wait_terminal(&f, job["id"].as_str().unwrap()).await;
        assert_eq!(job["status"], "completed", "message: {}", job["message"]);

        let placed = fs::read_to_string(policy_dir.join("video.mkv")).unwrap();
        assert_eq!(placed, expected, "policy {}", policy);
        // The staged `video_mod.mkv` never leaks into the library.
        assert!(!policy_dir.join("video_mod.mkv").exists(), "policy {}", policy);
    }

    // Suffix policy keeps the original and writes a ` (1)` copy.
    let suffix_dir = f.dest.join("suffix");
    fs::create_dir_all(&suffix_dir).unwrap();
    fs::write(suffix_dir.join("video.mkv"), b"existing").unwrap();
    let spec = json!({
        "module": "stream_manager",
        "video": f.source.join("sm").to_string_lossy(),
        "destCategory": suffix_dir.to_string_lossy(),
        "settings": {"notify_on_finish": false},
        "naming": {"enabled": false},
        "collisionPolicy": "suffix",
    });
    let job = post_job(&f, &spec).await;
    let job = wait_terminal(&f, job["id"].as_str().unwrap()).await;
    assert_eq!(job["status"], "completed");
    assert_eq!(fs::read_to_string(suffix_dir.join("video.mkv")).unwrap(), "existing");
    assert_eq!(
        fs::read_to_string(suffix_dir.join("video (1).mkv")).unwrap(),
        "muxed_data"
    );
}

// --- subtitle uploads ----------------------------------------------------------------

#[tokio::test]
async fn subtitle_upload_enforces_extension_and_size_rules() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");

    // Valid .srt lands in the server-managed uploads directory.
    let content = b"1\n00:00:00,000 --> 00:01:00,000\nhi\n";
    let response = call(&f, multipart_request("subs.srt", content)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["status"], "saved");
    assert_eq!(body["name"], "subs.srt");
    assert_eq!(body["extension"], "srt");
    assert_eq!(body["sizeBytes"], json!(content.len()));
    let stored = body["path"].as_str().unwrap().to_string();
    assert!(stored.starts_with(&f.config_dir.join("uploads").to_string_lossy().to_string()));
    assert!(stored.ends_with(".srt"));
    assert!(Path::new(&stored).is_file());

    // Unsupported extensions are rejected.
    for filename in ["movie.mkv", "tool.exe"] {
        let response = call(&f, multipart_request(filename, b"x")).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{}", filename);
        let body = body_json(response).await;
        assert!(body["error"].as_str().unwrap().contains("unsupported file"));
    }

    // Over the 10 MB file cap (but under the multipart body limit).
    let huge = vec![b'a'; (10 * 1024 * 1024) + 512 * 1024];
    let response = call(&f, multipart_request("huge.srt", &huge)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_json(response).await;
    assert!(body["error"].as_str().unwrap().contains("10 MB"));
}

#[tokio::test]
async fn job_uploads_are_cleaned_up_after_completion() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("sm").join("video.mkv"));
    let temp_uploads = f.config_dir.join("temp_uploads");
    fs::create_dir_all(&temp_uploads).unwrap();
    let upload = temp_uploads.join("uploaded.srt");
    fs::write(&upload, b"1\n").unwrap();

    // Upload paths outside the upload directories are rejected.
    let spec = job_spec(
        "stream_manager",
        &f.source.join("sm"),
        None,
        None,
        Some(&f.dest.join("up")),
        json!({}),
    );
    let mut bad = spec.clone();
    bad["uploads"] = json!([f.source.join("sm").join("video.mkv").to_string_lossy()]);
    let response = call(&f, post_json("/api/jobs", &bad)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // A valid job referencing a temp upload completes and removes it.
    let mut spec = spec;
    spec["destCategory"] = json!(f.dest.join("up").to_string_lossy());
    spec["uploads"] = json!([upload.to_string_lossy()]);
    let job = post_job(&f, &spec).await;
    let id = job["id"].as_str().unwrap().to_string();
    f.state.queue.spawn_worker();
    let job = wait_terminal(&f, &id).await;
    assert_eq!(job["status"], "completed", "message: {}", job["message"]);
    assert!(!upload.exists());
}

// --- sequential queue, WebSocket, cancellation, persistence --------------------------

#[tokio::test]
async fn sequential_jobs_run_across_modules() {
    let _lock = web_test_guard();
    let tools = MockTools::install();
    let f = fixture(None, "/");

    write_video(&f.source.join("sm").join("video.mkv"));
    write_video(&f.source.join("sd").join("video.mkv"));
    write_video(&f.source.join("em").join("video.mkv"));
    write_video(&f.source.join("cm_a").join("Show.S01E01.mkv"));
    write_video(&f.source.join("cm_b").join("Show.S01E01.mkv"));
    fs::write(f.source.join("cm_b").join("Show.S01E01.srt"), b"1\n").unwrap();
    write_video(&f.source.join("ss").join("video.mkv"));
    fs::create_dir_all(f.source.join("ss_subs")).unwrap();
    fs::write(f.source.join("ss_subs").join("video.srt"), b"1\n").unwrap();
    fs::create_dir_all(f.dest.join("out")).unwrap();

    let mut ids = Vec::new();

    // 1. stream_manager: muxes the kept tracks into the output folder.
    let job = post_job(
        &f,
        &job_spec(
            "stream_manager",
            &f.source.join("sm"),
            None,
            Some(&f.dest.join("out")),
            None,
            json!({}),
        ),
    )
    .await;
    ids.push(job["id"].as_str().unwrap().to_string());

    // 2. set_default: in-place mkvpropedit flags from pre-configured singles.
    let job = post_job(
        &f,
        &job_spec(
            "set_default",
            &f.source.join("sd"),
            None,
            None,
            None,
            json!({"groupSelections": {"0": {
                "singles": {"default_audio": "1", "default_sub": "2"}
            }}}),
        ),
    )
    .await;
    ids.push(job["id"].as_str().unwrap().to_string());

    // 3. edit_metadata: in-place track metadata edits.
    let job = post_job(
        &f,
        &job_spec(
            "edit_metadata",
            &f.source.join("em"),
            None,
            None,
            None,
            json!({"groupSelections": {"0": {
                "subs": ["2"],
                "metadataEdits": [{"trackId": 2, "language": "eng", "name": "English"}]
            }}}),
        ),
    )
    .await;
    ids.push(job["id"].as_str().unwrap().to_string());

    // 4. custom_merge: direct lossless remux of the two folders.
    let job = post_job(
        &f,
        &job_spec(
            "custom_merge",
            &f.source.join("cm_a"),
            Some(&f.source.join("cm_b")),
            Some(&f.dest.join("out")),
            None,
            json!({}),
        ),
    )
    .await;
    ids.push(job["id"].as_str().unwrap().to_string());

    // 5. sync_subs: ffsubsync alignment + muxed output.
    let mut sync_spec = job_spec(
        "sync_subs",
        &f.source.join("ss"),
        Some(&f.source.join("ss_subs")),
        Some(&f.dest.join("out")),
        None,
        json!({}),
    );
    sync_spec["settings"] = json!({
        "notify_on_finish": false,
        "auto_subs": true,
        "enable_max_offset": true,
        "max_offset": 2,
    });
    let job = post_job(&f, &sync_spec).await;
    ids.push(job["id"].as_str().unwrap().to_string());

    f.state.queue.spawn_worker();
    for id in &ids {
        let job = wait_terminal(&f, id).await;
        assert_eq!(job["status"], "completed", "job {}: {}", id, job["message"]);
    }

    // The queue drains strictly in submission order.
    let jobs = body_json(call(&f, get_request("/api/jobs")).await).await;
    let order: Vec<String> = jobs
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(order, ids);

    assert!(f.dest.join("out").join("video_mod.mkv").is_file());
    assert!(f.dest.join("out").join("Show.S01E01_merged.mkv").is_file());
    assert!(f.dest.join("out").join("video_subbed.mkv").is_file());

    // ffsubsync was invoked with the configured max offset.
    assert!(tools
        .recorded
        .lock()
        .unwrap()
        .iter()
        .any(|c| c[0] == "ffsubsync" && c.contains(&"--max-offset-seconds".to_string())));
}

#[tokio::test]
async fn websocket_streams_queue_snapshot_logs_progress_and_completion() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("sm").join("video.mkv"));
    fs::create_dir_all(f.dest.join("out")).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let ws_router = build_router(f.state.clone());
    tokio::spawn(async move {
        axum::serve(listener, ws_router).await.unwrap();
    });

    let url = format!("ws://127.0.0.1:{}/api/events", port);
    let (mut ws, _resp) = tokio_tungstenite::connect_async(&url).await.unwrap();

    // The initial frame is the queue snapshot.
    let frame = tokio::time::timeout(Duration::from_secs(10), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let event: WebEvent = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert!(matches!(event, WebEvent::QueueSnapshot { .. }));

    // Give the upgrade handler a moment to subscribe before enqueueing.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let job = post_job(
        &f,
        &job_spec(
            "stream_manager",
            &f.source.join("sm"),
            None,
            Some(&f.dest.join("out")),
            None,
            json!({}),
        ),
    )
    .await;
    let job_id = job["id"].as_str().unwrap().to_string();
    f.state.queue.spawn_worker();

    let mut saw_log = false;
    let mut saw_progress = false;
    let mut saw_completed = false;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline && !(saw_log && saw_progress && saw_completed) {
        let msg = match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
            Ok(Some(Ok(msg))) => msg,
            _ => break,
        };
        let Ok(text) = msg.to_text() else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<WebEvent>(text) else {
            continue;
        };
        match event {
            WebEvent::JobLog { job_id: jid, .. } if jid == job_id => saw_log = true,
            WebEvent::JobProgress { job_id: jid, .. } if jid == job_id => saw_progress = true,
            WebEvent::JobUpdated { job }
                if job.id == job_id && job.status == JobStatus::Completed =>
            {
                saw_completed = true
            }
            _ => {}
        }
    }
    assert!(saw_log, "no JobLog frame delivered");
    assert!(saw_progress, "no JobProgress frame delivered");
    assert!(saw_completed, "no completed JobUpdated frame delivered");
}

#[tokio::test]
async fn cooperative_cancel_leaves_no_partial_mux_files() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("sm").join("video.mkv"));
    fs::create_dir_all(f.dest.join("out")).unwrap();

    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    // `Receiver` is Send but not Sync; the override must be Sync.
    let release_gate = Arc::new(Mutex::new(release_rx));
    f.state.api.set_module_override(
        "stream_manager",
        Some(Arc::new(move || -> Result<(), TaskError> {
            let _video = ask_directory("Select Video Folder to process")?;
            let out = ask_directory("Select OUTPUT Folder")?;
            fs::write(Path::new(&out).join(".syncforge-part-canceltest.mkv"), b"partial")?;
            let _ = started_tx.send(());
            let _ = release_gate.lock().unwrap().recv();
            check_cancelled()?;
            Ok(())
        })),
    );

    let job = post_job(
        &f,
        &job_spec(
            "stream_manager",
            &f.source.join("sm"),
            None,
            None,
            Some(&f.dest.join("out")),
            json!({}),
        ),
    )
    .await;
    let job_id = job["id"].as_str().unwrap().to_string();
    f.state.queue.spawn_worker();

    tokio::time::timeout(
        Duration::from_secs(15),
        tokio::task::spawn_blocking(move || started_rx.recv()),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();

    // Cancelling a running job reports it as still running until the worker
    // unwinds through the cooperative `check_cancelled` gate.
    let response = call(
        &f,
        Request::post(format!("/api/jobs/{}/cancel", job_id))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let job = body_json(response).await;
    assert_eq!(job["status"], "running");

    release_tx.send(()).unwrap();
    let job = wait_terminal(&f, &job_id).await;
    assert_eq!(job["status"], "cancelled");

    // The staging directory and every partial mux file are gone.
    assert!(!f
        .dest
        .join("out")
        .join(format!(".syncforge-staging-{}", job_id))
        .exists());
    assert!(find_part_files(&f.dest).is_empty());
    assert!(find_part_files(&f.source).is_empty());
    assert!(find_part_files(&f.config_dir).is_empty());
}

#[tokio::test]
async fn config_persists_across_queue_restart() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f1 = fixture(None, "/");
    write_video(&f1.source.join("sm").join("video.mkv"));
    fs::create_dir_all(f1.dest.join("out")).unwrap();

    let job = post_job(
        &f1,
        &job_spec(
            "stream_manager",
            &f1.source.join("sm"),
            None,
            Some(&f1.dest.join("out")),
            None,
            json!({}),
        ),
    )
    .await;
    let job_id = job["id"].as_str().unwrap().to_string();
    f1.state.queue.spawn_worker();
    let job = wait_terminal(&f1, &job_id).await;
    assert_eq!(job["status"], "completed");
    assert!(f1.dest.join("out").join("video_mod.mkv").is_file());

    // A named preset and a settings update land in the config directory.
    let response = call(
        &f1,
        post_json(
            "/api/presets",
            &json!({"name": "nightly", "spec": {"module": "stream_manager"}}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);

    let response = call(
        &f1,
        Request::put("/api/settings")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"opus_mode": "always"}).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let stored: Value = serde_json::from_str(
        &fs::read_to_string(f1.config_dir.join("config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(stored["opus_mode"], "always");

    // Restart against the same directories: history, presets and settings
    // all survive.
    let f2 = fixture_in(f1._tmp.as_ref().unwrap(), None, "/");
    let jobs = body_json(call(&f2, get_request("/api/jobs")).await).await;
    let jobs = jobs.as_array().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["id"], json!(job_id));
    assert_eq!(jobs[0]["status"], "completed");
    assert_eq!(jobs[0]["spec"]["module"], "stream_manager");

    let presets = body_json(call(&f2, get_request("/api/presets")).await).await;
    assert_eq!(presets.as_array().unwrap().len(), 1);
    assert_eq!(presets[0]["name"], "nightly");

    let settings = body_json(call(&f2, get_request("/api/settings")).await).await;
    assert_eq!(settings["opus_mode"], "always");
}

// --- authentication & base path ------------------------------------------------------

#[tokio::test]
async fn password_login_logout_cookie_flow() {
    let _lock = web_test_guard();
    let f = fixture(Some("secret"), "/");

    // The API is protected; health and auth status stay reachable.
    let response = call(&f, get_request("/api/jobs")).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = call(&f, get_request("/api/health")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = call(&f, get_request("/api/auth/status")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["authRequired"], true);
    assert_eq!(body["authenticated"], false);

    // A wrong password is rejected without a session cookie.
    let response = call(&f, post_json("/api/auth/login", &json!({"password": "wrong"}))).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().get(SET_COOKIE).is_none());

    // The correct password issues the session cookie.
    let response = call(&f, post_json("/api/auth/login", &json!({"password": "secret"}))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    let token = cookie.split(';').next().unwrap().trim();
    let token = token.split_once('=').unwrap().1;

    let response = call(&f, get_with_cookie("/api/jobs", &format!("syncforge_session={}", token))).await;
    assert_eq!(response.status(), StatusCode::OK);

    // Logout expires the cookie; subsequent unauthenticated calls fail.
    let response = call(&f, post_json("/api/auth/logout", &json!({}))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
    assert!(cookie.contains("Max-Age=0"));

    let response = call(&f, get_request("/api/jobs")).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn base_path_nests_the_whole_api() {
    let _lock = web_test_guard();
    let f = fixture(None, "/syncforge");

    let response = call(&f, get_request("/syncforge/api/health")).await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = call(&f, get_request("/api/health")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // The bare base path 308-redirects to the trailing-slash form so the
    // PWA's relative asset URLs resolve correctly.
    let response = call(&f, get_request("/syncforge")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        response.headers().get(axum::http::header::LOCATION).and_then(|v| v.to_str().ok()),
        Some("/syncforge/")
    );

    // The SPA entry point resolves under the base path.
    for uri in ["/syncforge/", "/syncforge/foo"] {
        let response = call(&f, get_request(uri)).await;
        assert_eq!(response.status(), StatusCode::OK, "uri {}", uri);
    }
}

// --- OpenSubtitles --------------------------------------------------------------------

#[tokio::test]
async fn opensubtitles_search_requires_configured_credentials() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");
    let empty_cfg = TempDir::new().unwrap();
    let _env = EnvGuard::set(&[
        ("OPENSUBTITLES_API_KEY", None),
        ("OPENSUBTITLES_TOKEN", None),
        ("SYNCFORGE_CONFIG_DIR", Some(empty_cfg.path().to_str().unwrap())),
    ]);

    let response = call(&f, post_json("/api/opensubtitles/search", &json!({"query": "test"}))).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_json(response).await;
    assert!(
        body["error"].as_str().unwrap().contains("API Key"),
        "{}",
        body["error"]
    );
}

// --- review-fix regression seams ------------------------------------------------

#[tokio::test]
async fn websocket_requires_session_when_password_is_set() {
    let _lock = web_test_guard();
    let f = fixture(Some("secret"), "/");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let ws_router = build_router(f.state.clone());
    tokio::spawn(async move {
        axum::serve(listener, ws_router).await.unwrap();
    });

    // The auth middleware rejects the upgrade before the WebSocket handshake.
    let url = format!("ws://127.0.0.1:{}/api/events", port);
    let result = tokio::time::timeout(Duration::from_secs(10), tokio_tungstenite::connect_async(&url))
        .await;
    match result {
        Ok(Ok(_socket)) => panic!("unauthenticated WebSocket connection should be rejected"),
        Ok(Err(_)) => {}
        Err(_) => panic!("WebSocket connection attempt timed out"),
    }
}

#[tokio::test]
async fn expired_session_token_is_rejected() {
    let _lock = web_test_guard();
    let f = fixture(Some("secret"), "/");

    // Mint an already-expired token with the same password-derived key.
    let auth = AuthManager::new(Some("secret".to_string()));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let expired = auth
        .session_token_at(now - u64::from(SESSION_MAX_AGE_SECONDS) - 10)
        .to_string();
    assert!(!auth.verify_session_token(&expired));

    let response = call(
        &f,
        get_with_cookie("/api/jobs", &format!("syncforge_session={}", expired)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // A freshly issued token for the same password is still accepted.
    let fresh = auth.session_token();
    let response = call(
        &f,
        get_with_cookie("/api/jobs", &format!("syncforge_session={}", fresh)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn job_spec_pairs_and_default_output_dir_are_sandbox_validated() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");
    let video = f.source.join("a.mkv");
    fs::write(&video, b"x").unwrap();
    let outside = f._tmp.as_ref().unwrap().path().join("outside.mkv");
    fs::write(&outside, b"x").unwrap();

    // A matcher pair referencing a host path outside the mount roots is
    // rejected before the job can reach mkvmerge/ffmpeg/ffsubsync.
    let spec = json!({
        "module": "custom_merge",
        "video": video.to_string_lossy(),
        "options": {"pairs": [[video.to_string_lossy(), outside.to_string_lossy()]]},
    });
    let response = call(&f, post_json("/api/jobs", &spec)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // `default_output_dir` never reaches the stored spec.
    let spec = json!({
        "module": "stream_manager",
        "video": video.to_string_lossy(),
        "settings": {"default_output_dir": "/etc", "notify_on_finish": false},
        "destCategory": f.dest.to_string_lossy(),
    });
    let response = call(&f, post_json("/api/jobs", &spec)).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let job = body_json(response).await;
    assert!(job["spec"]["settings"]
        .get("default_output_dir")
        .is_none());

    // Outputs and categories outside the destination root are rejected even
    // when they live inside a source mount (read-only writes, C-14).
    let spec = json!({
        "module": "stream_manager",
        "video": video.to_string_lossy(),
        "output": f.source.join("sneaky").to_string_lossy(),
    });
    let response = call(&f, post_json("/api/jobs", &spec)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn dangling_symlinks_are_rejected() {
    let _lock = web_test_guard();
    let f = fixture(None, "/");
    let nowhere = f._tmp.as_ref().unwrap().path().join("nowhere");
    std::os::unix::fs::symlink(&nowhere, f.source.join("dangle")).unwrap();
    let dangle = f.source.join("dangle");

    // Listing through a dangling symlink is rejected, both for the link and
    // for paths re-joined onto its missing tail.
    let response = call(&f, get_request(&format!("/api/fs/list?path={}", dangle.display()))).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = call(
        &f,
        get_request(&format!("/api/fs/list?path={}/secret.mkv", dangle.display())),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Inspection through the dangling symlink is rejected too.
    let response = call(
        &f,
        post_json(
            "/api/inspect/analyze",
            &json!({"path": dangle.join("movie.mkv").to_string_lossy()}),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn subtitle_upload_flows_through_job_and_is_cleaned_up() {
    let _lock = web_test_guard();
    let _tools = MockTools::install();
    let f = fixture(None, "/");
    write_video(&f.source.join("sync").join("video.mkv"));
    fs::create_dir_all(f.dest.join("sync_out")).unwrap();

    // 1. Upload a subtitle through the real multipart endpoint.
    let response = call(&f, multipart_request("movie.eng.srt", b"1\nhello\n")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let upload_path = body_json(response).await["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(Path::new(&upload_path).is_file());

    // 2. Enqueue a sync_subs job referencing the uploaded subtitle.
    let spec = json!({
        "module": "sync_subs",
        "video": f.source.join("sync").to_string_lossy(),
        "sub": upload_path,
        "uploads": [upload_path],
        "destCategory": f.dest.join("sync_out").to_string_lossy(),
        "settings": {"notify_on_finish": false},
        "naming": {"enabled": false},
        "collisionPolicy": "suffix",
    });
    let job = post_job(&f, &spec).await;
    let id = job["id"].as_str().unwrap().to_string();
    f.state.queue.spawn_worker();
    let job = wait_terminal(&f, &id).await;
    assert_eq!(job["status"], "completed", "message: {}", job["message"]);

    // 3. The upload is removed once the job reaches a terminal state, and the
    // staged `video_subbed.mkv` is placed under its de-suffixed source name.
    assert!(!Path::new(&upload_path).exists());
    assert!(f.dest.join("sync_out").join("video.mkv").is_file());
    assert!(!f.dest.join("sync_out").join("video_subbed.mkv").exists());
}