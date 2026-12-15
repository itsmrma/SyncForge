use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tempfile::Builder;
use url::Url;

use crate::core::config::{get_config_path, load_user_config, save_user_config, RuntimeConfig};
use crate::core::processes::capture_command;
use crate::core::utils::build_ffsubsync_args;

pub const DEFAULT_API_BASE: &str = "https://api.opensubtitles.com/api/v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovieHash {
    pub moviehash: String,
    pub moviebytesize: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchParams {
    pub query: Option<String>,
    pub file_path: Option<String>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<u64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub languages: Option<String>,
    #[serde(rename = "type")]
    pub media_type: Option<String>,
    pub hearing_impaired: Option<String>,
    pub order_by: Option<String>,
    pub page: Option<u32>,
    pub api_key: Option<String>,
    pub user_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubtitleResult {
    pub id: String,
    pub file_id: Option<u64>,
    pub file_name: Option<String>,
    pub language: Option<String>,
    pub format: Option<String>,
    pub download_count: Option<u64>,
    pub ratings: Option<f64>,
    pub fps: Option<f64>,
    pub hearing_impaired: Option<bool>,
    pub release: Option<String>,
    pub movie_name: Option<String>,
    pub year: Option<u32>,
    pub ai_translated: Option<bool>,
    pub machine_translated: Option<bool>,
    pub from_trusted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub total_count: u64,
    pub page: u32,
    pub subtitles: Vec<SubtitleResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadParams {
    pub file_id: u64,
    pub output_path: String,
    pub sub_format: Option<String>,
    pub api_key: Option<String>,
    pub user_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadResponse {
    pub status: String,
    pub output_path: String,
    pub file_id: u64,
    pub file_name: Option<String>,
    pub remaining_quota: Option<i64>,
    pub requests: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoFetchParams {
    pub video_path: String,
    pub output_sub_path: String,
    pub languages: Option<String>,
    pub max_offset_seconds: Option<i64>,
    pub skip_sync: bool,
    pub api_key: Option<String>,
    pub user_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoFetchResponse {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_subtitle: Option<SubtitleResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synchronized_output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_log: Option<String>,
}

/// Mask a secret token or API key for safe display.
pub fn mask_secret(secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.len() >= 8 {
        format!("{}...{}", &trimmed[..4], &trimmed[trimmed.len() - 4..])
    } else {
        "****".to_string()
    }
}

/// Resolve OpenSubtitles API key and optional user token using precedence:
/// CLI override > environment variable > shared user `config.json`.
pub fn resolve_credentials(
    api_key_override: Option<&str>,
    token_override: Option<&str>,
) -> (Option<String>, Option<String>) {
    let normalize = |s: &str| -> Option<String> {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    };

    let cfg = load_user_config();

    let api_key = api_key_override
        .and_then(normalize)
        .or_else(|| {
            std::env::var("OPENSUBTITLES_API_KEY")
                .ok()
                .and_then(|v| normalize(&v))
        })
        .or_else(|| {
            cfg.get("opensubtitles_api_key")
                .and_then(|v| v.as_str())
                .and_then(normalize)
        });

    let user_token = token_override
        .and_then(normalize)
        .or_else(|| {
            std::env::var("OPENSUBTITLES_TOKEN")
                .ok()
                .and_then(|v| normalize(&v))
        })
        .or_else(|| {
            cfg.get("opensubtitles_token")
                .and_then(|v| v.as_str())
                .and_then(normalize)
        });

    (api_key, user_token)
}

/// Save OpenSubtitles credentials into the shared user `config.json`.
pub fn save_credentials(
    api_key: Option<&str>,
    user_token: Option<&str>,
) -> Result<Value, String> {
    let mut cfg = load_user_config();
    if !cfg.is_object() {
        cfg = json!({});
    }
    let obj = cfg.as_object_mut().unwrap();

    if let Some(k) = api_key {
        let trimmed = k.trim();
        if trimmed.is_empty() {
            obj.remove("opensubtitles_api_key");
        } else {
            obj.insert("opensubtitles_api_key".to_string(), json!(trimmed));
        }
    }
    if let Some(t) = user_token {
        let trimmed = t.trim();
        if trimmed.is_empty() {
            obj.remove("opensubtitles_token");
        } else {
            obj.insert("opensubtitles_token".to_string(), json!(trimmed));
        }
    }

    let saved_key = obj
        .get("opensubtitles_api_key")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let has_token = obj
        .get("opensubtitles_token")
        .and_then(|v| v.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    save_user_config(&cfg)?;

    Ok(json!({
        "status": "saved",
        "config_path": get_config_path().map(|p| p.to_string_lossy().to_string()),
        "api_key_configured": saved_key.is_some(),
        "key_preview": saved_key.as_deref().map(mask_secret),
        "user_token_configured": has_token,
    }))
}

/// Return masked credential status without exposing raw secrets.
pub fn get_credentials_status() -> Value {
    let (api_key, user_token) = resolve_credentials(None, None);
    json!({
        "config_path": get_config_path().map(|p| p.to_string_lossy().to_string()),
        "api_key_configured": api_key.is_some(),
        "key_preview": api_key.as_deref().map(mask_secret),
        "user_token_configured": user_token.is_some(),
    })
}

/// Compute the OpenSubtitles 64-bit moviehash from the first and last 64 KB of a file.
pub fn compute_movie_hash(file_path: &Path) -> Result<MovieHash, String> {
    const CHUNK_SIZE: usize = 65_536;
    let mut file = File::open(file_path)
        .map_err(|e| format!("Cannot open file '{}': {}", file_path.display(), e))?;
    let file_size = file
        .metadata()
        .map_err(|e| format!("Cannot stat file '{}': {}", file_path.display(), e))?
        .len();

    if file_size < CHUNK_SIZE as u64 {
        return Err(format!(
            "File is too small ({} bytes) to calculate OpenSubtitles hash.",
            file_size
        ));
    }

    let mut head = vec![0u8; CHUNK_SIZE];
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.read_exact(&mut head))
        .map_err(|e| format!("Failed reading first 64 KB of '{}': {}", file_path.display(), e))?;

    let mut tail = vec![0u8; CHUNK_SIZE];
    file.seek(SeekFrom::Start(file_size - CHUNK_SIZE as u64))
        .and_then(|_| file.read_exact(&mut tail))
        .map_err(|e| format!("Failed reading last 64 KB of '{}': {}", file_path.display(), e))?;

    let mut hash: u64 = file_size;
    for chunk in head.chunks_exact(8).chain(tail.chunks_exact(8)) {
        let val = u64::from_le_bytes(chunk.try_into().unwrap());
        hash = hash.wrapping_add(val);
    }

    Ok(MovieHash {
        moviehash: format!("{:016x}", hash),
        moviebytesize: file_size,
    })
}

/// Clean a video filename into a title search query when moviehash yields no results.
pub fn clean_filename_for_query(file_path: &Path) -> String {
    let stem = file_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let spaced = stem.replace(['.', '_'], " ");
    let re = Regex::new(r"(?i)(?:2160p|1080p|720p|x264|x265|hevc|web-?dl|bluray|aac|ac3).*").unwrap();
    re.replace(&spaced, "").trim().to_string()
}

fn build_http_client() -> Result<reqwest::blocking::Client, String> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::blocking::Client::builder()
        .user_agent(format!("SyncForge v{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {}", e))
}

fn require_api_key(
    api_key_override: Option<&str>,
    token_override: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let (api_key, user_token) = resolve_credentials(api_key_override, token_override);
    let Some(key) = api_key else {
        return Err(
            "OpenSubtitles API Key is required. Set it in SyncForge Settings (GUI), \
             export OPENSUBTITLES_API_KEY, or run `syncforge-cli opensubtitles config --api-key <KEY>`. \
             Obtain a free API key at: https://www.opensubtitles.com/en/consumers"
                .to_string(),
        );
    };
    Ok((key, user_token))
}

fn resolve_api_base(api_base: Option<&str>) -> String {
    api_base
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| {
            std::env::var("OPENSUBTITLES_API_BASE")
                .ok()
                .map(|s| s.trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string())
}

/// Search OpenSubtitles.com REST API v1.
pub fn search_subtitles(
    params: &SearchParams,
    api_base: Option<&str>,
) -> Result<SearchResponse, String> {
    let (key, token) = require_api_key(params.api_key.as_deref(), params.user_token.as_deref())?;
    let base = resolve_api_base(api_base);
    let mut url = Url::parse(&format!("{}/subtitles", base))
        .map_err(|e| format!("Invalid OpenSubtitles API URL: {}", e))?;

    {
        let mut qp = url.query_pairs_mut();
        let langs = params
            .languages
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("it,en")
            .to_lowercase();
        qp.append_pair("languages", &langs);

        if let Some(ref fp) = params.file_path {
            let path = Path::new(fp);
            if path.is_file() {
                if let Ok(hash_info) = compute_movie_hash(path) {
                    qp.append_pair("moviehash", &hash_info.moviehash);
                }
            }
        }

        if let Some(ref q) = params.query {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                qp.append_pair("query", trimmed);
            }
        }
        if let Some(ref imdb) = params.imdb_id {
            let cleaned = imdb.trim().trim_start_matches("tt");
            if !cleaned.is_empty() {
                qp.append_pair("imdb_id", cleaned);
            }
        }
        if let Some(tmdb) = params.tmdb_id {
            qp.append_pair("tmdb_id", &tmdb.to_string());
        }
        if let Some(season) = params.season_number {
            qp.append_pair("season_number", &season.to_string());
        }
        if let Some(episode) = params.episode_number {
            qp.append_pair("episode_number", &episode.to_string());
        }
        if let Some(ref media_type) = params.media_type {
            let trimmed = media_type.trim();
            if !trimmed.is_empty() {
                qp.append_pair("type", trimmed);
            }
        }
        let hi = params
            .hearing_impaired
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("include");
        qp.append_pair("hearing_impaired", hi);

        let order = params
            .order_by
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("download_count");
        qp.append_pair("order_by", order);

        let page = params.page.unwrap_or(1);
        qp.append_pair("page", &page.to_string());
    }

    let client = build_http_client()?;
    let mut req = client
        .get(url)
        .header("Api-Key", key)
        .header("Accept", "application/json");
    if let Some(tok) = token {
        req = req.header("Authorization", format!("Bearer {}", tok));
    }

    let resp = req
        .send()
        .map_err(|e| format!("OpenSubtitles search request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().unwrap_or_default();
        return Err(format!("OpenSubtitles search failed ({}): {}", status, body));
    }

    let data: Value = resp
        .json()
        .map_err(|e| format!("Invalid JSON from OpenSubtitles search: {}", e))?;
    let raw_list = data
        .get("data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let subtitles: Vec<SubtitleResult> = raw_list
        .into_iter()
        .map(|item| {
            let attr = item.get("attributes").cloned().unwrap_or(Value::Null);
            let file = attr
                .get("files")
                .and_then(|f| f.as_array())
                .and_then(|a| a.first())
                .cloned()
                .unwrap_or(Value::Null);
            let feature = attr.get("feature_details").cloned().unwrap_or(Value::Null);

            SubtitleResult {
                id: item
                    .get("id")
                    .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
                    .unwrap_or_default(),
                file_id: file.get("file_id").and_then(|v| v.as_u64()),
                file_name: file
                    .get("file_name")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                language: attr
                    .get("language")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                format: attr
                    .get("format")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                download_count: attr.get("download_count").and_then(|v| v.as_u64()),
                ratings: attr.get("ratings").and_then(|v| v.as_f64()),
                fps: attr.get("fps").and_then(|v| v.as_f64()),
                hearing_impaired: attr.get("hearing_impaired").and_then(|v| v.as_bool()),
                release: attr
                    .get("release")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                movie_name: feature
                    .get("movie_name")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                year: feature
                    .get("year")
                    .and_then(|v| v.as_u64())
                    .and_then(|y| u32::try_from(y).ok()),
                ai_translated: attr.get("ai_translated").and_then(|v| v.as_bool()),
                machine_translated: attr.get("machine_translated").and_then(|v| v.as_bool()),
                from_trusted: attr.get("from_trusted").and_then(|v| v.as_bool()),
            }
        })
        .collect();

    let total_count = data
        .get("total_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(subtitles.len() as u64);
    let page = data
        .get("page")
        .and_then(|v| v.as_u64())
        .and_then(|p| u32::try_from(p).ok())
        .unwrap_or(params.page.unwrap_or(1));

    Ok(SearchResponse {
        total_count,
        page,
        subtitles,
    })
}

/// Download a subtitle by `file_id` from OpenSubtitles.com REST API v1.
pub fn download_subtitle(
    params: &DownloadParams,
    api_base: Option<&str>,
) -> Result<DownloadResponse, String> {
    let (key, token) = require_api_key(params.api_key.as_deref(), params.user_token.as_deref())?;
    let base = resolve_api_base(api_base);
    let client = build_http_client()?;

    let sub_format = params
        .sub_format
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("srt");

    let mut req = client
        .post(format!("{}/download", base))
        .header("Api-Key", key)
        .header("Accept", "application/json")
        .json(&json!({
            "file_id": params.file_id,
            "sub_format": sub_format,
        }));
    if let Some(tok) = token {
        req = req.header("Authorization", format!("Bearer {}", tok));
    }

    let dl_resp = req
        .send()
        .map_err(|e| format!("OpenSubtitles download request failed: {}", e))?;
    let dl_status = dl_resp.status();
    if !dl_status.is_success() {
        let body = dl_resp.text().unwrap_or_default();
        return Err(format!(
            "OpenSubtitles download failed ({}): {}",
            dl_status, body
        ));
    }

    let dl_data: Value = dl_resp
        .json()
        .map_err(|e| format!("Invalid JSON from OpenSubtitles download: {}", e))?;
    let file_url = dl_data
        .get("link")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "OpenSubtitles did not return a valid download link.".to_string())?;

    let content_resp = client
        .get(file_url)
        .send()
        .map_err(|e| format!("Failed to download subtitle content from CDN: {}", e))?;
    let content_status = content_resp.status();
    if !content_status.is_success() {
        return Err(format!(
            "Failed to download subtitle content from CDN ({})",
            content_status
        ));
    }

    let bytes = content_resp
        .bytes()
        .map_err(|e| format!("Failed reading subtitle bytes from CDN: {}", e))?;

    let out_path = Path::new(&params.output_path);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output directory: {}", e))?;
        }
    }
    fs::write(out_path, &bytes)
        .map_err(|e| format!("Failed to write subtitle file '{}': {}", out_path.display(), e))?;

    Ok(DownloadResponse {
        status: "ok".to_string(),
        output_path: params.output_path.clone(),
        file_id: params.file_id,
        file_name: dl_data
            .get("file_name")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        remaining_quota: dl_data.get("remaining").and_then(|v| v.as_i64()),
        requests: dl_data.get("requests").and_then(|v| v.as_i64()),
    })
}

/// Search by video moviehash (with clean-filename fallback), download the best subtitle,
/// and align it to video speech with `ffsubsync` unless `skip_sync` is set.
pub fn auto_fetch_and_sync(
    params: &AutoFetchParams,
    api_base: Option<&str>,
) -> Result<AutoFetchResponse, String> {
    let video_path = Path::new(&params.video_path);
    let langs = params.languages.clone().or_else(|| Some("it,en".to_string()));

    let mut search_res = search_subtitles(
        &SearchParams {
            file_path: Some(params.video_path.clone()),
            languages: langs.clone(),
            api_key: params.api_key.clone(),
            user_token: params.user_token.clone(),
            ..Default::default()
        },
        api_base,
    )?;

    if search_res.subtitles.is_empty() {
        let clean_query = clean_filename_for_query(video_path);
        if !clean_query.is_empty() {
            search_res = search_subtitles(
                &SearchParams {
                    query: Some(clean_query),
                    languages: langs.clone(),
                    api_key: params.api_key.clone(),
                    user_token: params.user_token.clone(),
                    ..Default::default()
                },
                api_base,
            )?;
        }
    }

    let Some(best_sub) = search_res.subtitles.into_iter().next() else {
        let filename = video_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| params.video_path.clone());
        return Ok(AutoFetchResponse {
            status: "not_found".to_string(),
            message: Some(format!(
                "No matching subtitles found on OpenSubtitles for \"{}\" in languages: {}",
                filename,
                langs.unwrap_or_else(|| "it,en".to_string())
            )),
            matched_subtitle: None,
            synchronized_output: None,
            sync_log: None,
        });
    };

    let file_id = best_sub
        .file_id
        .ok_or_else(|| "Matched subtitle entry has no file_id.".to_string())?;

    let temp_dir = Builder::new()
        .prefix("syncforge_autofetch_")
        .tempdir()
        .map_err(|e| format!("Failed to create temp directory: {}", e))?;
    let raw_sub_path = temp_dir
        .path()
        .join(format!("downloaded_{}.srt", file_id));
    let raw_sub_str = raw_sub_path.to_string_lossy().to_string();

    download_subtitle(
        &DownloadParams {
            file_id,
            output_path: raw_sub_str.clone(),
            sub_format: Some("srt".to_string()),
            api_key: params.api_key.clone(),
            user_token: params.user_token.clone(),
        },
        api_base,
    )?;

    let out_path = Path::new(&params.output_sub_path);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output directory: {}", e))?;
        }
    }

    if params.skip_sync {
        fs::copy(&raw_sub_path, out_path).map_err(|e| {
            format!(
                "Failed to copy downloaded subtitle to '{}': {}",
                out_path.display(),
                e
            )
        })?;
        return Ok(AutoFetchResponse {
            status: "ok".to_string(),
            message: None,
            matched_subtitle: Some(best_sub),
            synchronized_output: Some(params.output_sub_path.clone()),
            sync_log: Some("Skipped ffsubsync (--no-sync).".to_string()),
        });
    }

    let max_offset = params.max_offset_seconds.unwrap_or(60);
    let mut cfg = RuntimeConfig::default();
    if max_offset > 0 {
        cfg.enable_max_offset = true;
        cfg.max_offset_seconds = max_offset;
    }

    let cmd = build_ffsubsync_args(
        &params.video_path,
        &raw_sub_str,
        &params.output_sub_path,
        &cfg,
    );
    let completed = capture_command(&cmd, out_path.parent())
        .map_err(|e| format!("ffsubsync failed: {}", e))?;
    if completed.returncode != 0 {
        return Err(format!(
            "ffsubsync exited with status {}: {}{}",
            completed.returncode, completed.stdout, completed.stderr
        ));
    }

    let sync_log = format!("{}\n{}", completed.stdout, completed.stderr)
        .trim()
        .to_string();

    Ok(AutoFetchResponse {
        status: "ok".to_string(),
        message: None,
        matched_subtitle: Some(best_sub),
        synchronized_output: Some(params.output_sub_path.clone()),
        sync_log: Some(sync_log),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn test_mask_secret() {
        assert_eq!(mask_secret("abcdefgh1234"), "abcd...1234");
        assert_eq!(mask_secret("12345678"), "1234...5678");
        assert_eq!(mask_secret("short"), "****");
        assert_eq!(mask_secret("  "), "****");
    }

    #[test]
    fn test_clean_filename_for_query() {
        let p = Path::new("/media/The.Matrix.1999.1080p.BluRay.x264-GROUP.mkv");
        assert_eq!(clean_filename_for_query(p), "The Matrix 1999");

        let p2 = Path::new("Show_S01E02_WEBDL_HEVC.mp4");
        assert_eq!(clean_filename_for_query(p2), "Show S01E02");
    }

    #[test]
    fn test_compute_movie_hash_valid_and_too_small() {
        let dir = tempfile::tempdir().unwrap();

        let small = dir.path().join("tiny.bin");
        fs::write(&small, vec![1u8; 100]).unwrap();
        let err = compute_movie_hash(&small).unwrap_err();
        assert!(err.contains("too small"), "unexpected error: {}", err);

        let valid = dir.path().join("movie.mkv");
        let mut buf = vec![0u8; 131_072];
        buf[0..8].copy_from_slice(&1u64.to_le_bytes());
        buf[131_072 - 8..131_072].copy_from_slice(&2u64.to_le_bytes());
        fs::write(&valid, &buf).unwrap();

        let hash = compute_movie_hash(&valid).unwrap();
        assert_eq!(hash.moviebytesize, 131_072);
        // size + 1 + 2 = 131075 = 0x0000000000020003
        assert_eq!(hash.moviehash, "0000000000020003");
    }

    fn spawn_mock_server<F>(expected_requests: usize, handler: F) -> String
    where
        F: Fn(&str, &str) -> (u16, String, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    let n = stream.read(&mut tmp).unwrap();
                    if n == 0 {
                        break;
                    }
                    req_buf.extend_from_slice(&tmp[..n]);
                    if req_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        let text = String::from_utf8_lossy(&req_buf);
                        let cl = text
                            .lines()
                            .find_map(|l| {
                                let lower = l.to_ascii_lowercase();
                                lower
                                    .strip_prefix("content-length:")
                                    .and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        let header_end = req_buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                        if req_buf.len() >= header_end + cl {
                            break;
                        }
                    }
                }
                let req_str = String::from_utf8_lossy(&req_buf);
                let first_line = req_str.lines().next().unwrap_or("");
                let (status, content_type, body) = handler(first_line, &req_str);
                let resp = format!(
                    "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    content_type,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{}", addr)
    }

    #[test]
    fn test_search_subtitles_mock_http() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("sample.mkv");
        fs::write(&video, vec![0u8; 131_072]).unwrap();

        let base = spawn_mock_server(1, |first_line, full_req| {
            assert!(first_line.starts_with("GET /api/v1/subtitles?"), "got: {}", first_line);
            assert!(first_line.contains("moviehash=0000000000020000"), "missing hash: {}", first_line);
            assert!(first_line.contains("imdb_id=0133093"), "tt prefix not stripped: {}", first_line);
            assert!(full_req.to_ascii_lowercase().contains("api-key: test-key-1234"));
            assert!(full_req.to_ascii_lowercase().contains("authorization: bearer tok-999"));

            let body = json!({
                "total_count": 1,
                "page": 1,
                "data": [{
                    "id": "99",
                    "attributes": {
                        "language": "it",
                        "format": "srt",
                        "download_count": 500,
                        "ratings": 9.5,
                        "fps": 23.976,
                        "hearing_impaired": false,
                        "release": "The.Matrix.1999",
                        "ai_translated": false,
                        "machine_translated": false,
                        "from_trusted": true,
                        "feature_details": { "movie_name": "The Matrix", "year": 1999 },
                        "files": [{ "file_id": 4242, "file_name": "matrix.ita.srt" }]
                    }
                }]
            })
            .to_string();
            (200, "application/json".to_string(), body)
        });

        let res = search_subtitles(
            &SearchParams {
                file_path: Some(video.to_string_lossy().to_string()),
                imdb_id: Some("tt0133093".to_string()),
                languages: Some("it".to_string()),
                api_key: Some("test-key-1234".to_string()),
                user_token: Some("tok-999".to_string()),
                ..Default::default()
            },
            Some(&format!("{}/api/v1", base)),
        )
        .unwrap();

        assert_eq!(res.total_count, 1);
        assert_eq!(res.subtitles.len(), 1);
        assert_eq!(res.subtitles[0].file_id, Some(4242));
        assert_eq!(res.subtitles[0].movie_name.as_deref(), Some("The Matrix"));
        assert_eq!(res.subtitles[0].from_trusted, Some(true));
    }

    #[test]
    fn test_download_subtitle_mock_http() {
        let dir = tempfile::tempdir().unwrap();
        let out_srt = dir.path().join("nested").join("sub.srt");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);
        let cdn_url = format!("{}/cdn/4242.srt", base_url);

        thread::spawn(move || {
            for idx in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let n = stream.read(&mut req_buf).unwrap();
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let (ct, body) = if idx == 0 {
                    assert!(first_line.starts_with("POST /api/v1/download"));
                    (
                        "application/json",
                        json!({
                            "link": cdn_url,
                            "file_name": "matrix.ita.srt",
                            "remaining": 19,
                            "requests": 1
                        })
                        .to_string(),
                    )
                } else {
                    assert!(first_line.starts_with("GET /cdn/4242.srt"));
                    (
                        "text/plain",
                        "1\n00:00:01,000 --> 00:00:02,000\nCiao mondo\n".to_string(),
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    ct,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let dl = download_subtitle(
            &DownloadParams {
                file_id: 4242,
                output_path: out_srt.to_string_lossy().to_string(),
                sub_format: Some("srt".to_string()),
                api_key: Some("test-key-1234".to_string()),
                user_token: None,
            },
            Some(&format!("{}/api/v1", base_url)),
        )
        .unwrap();

        assert_eq!(dl.status, "ok");
        assert_eq!(dl.remaining_quota, Some(19));
        let written = fs::read_to_string(&out_srt).unwrap();
        assert!(written.contains("Ciao mondo"));
    }

    #[test]
    fn test_auto_fetch_fallback_and_not_found_mock_http() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("My.Show.S01E01.1080p.x264.mkv");
        fs::write(&video, vec![0u8; 131_072]).unwrap();
        let out_sub = dir.path().join("out.srt");

        // 1) Hash search returns empty -> fallback query returns 1 match -> download -> skip_sync
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);
        let cdn_url = format!("{}/cdn/77.srt", base_url);

        thread::spawn(move || {
            for idx in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let n = stream.read(&mut req_buf).unwrap();
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let (ct, body) = match idx {
                    0 => {
                        assert!(first_line.contains("moviehash="));
                        ("application/json", json!({ "total_count": 0, "data": [] }).to_string())
                    }
                    1 => {
                        assert!(first_line.contains("query=My+Show+S01E01"));
                        (
                            "application/json",
                            json!({
                                "total_count": 1,
                                "data": [{
                                    "id": "77",
                                    "attributes": {
                                        "language": "it",
                                        "files": [{ "file_id": 77, "file_name": "show.srt" }]
                                    }
                                }]
                            })
                            .to_string(),
                        )
                    }
                    2 => (
                        "application/json",
                        json!({ "link": cdn_url, "file_name": "show.srt", "remaining": 18 }).to_string(),
                    ),
                    _ => ("text/plain", "1\n00:00:01,000 --> 00:00:02,000\nTest\n".to_string()),
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    ct,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let res = auto_fetch_and_sync(
            &AutoFetchParams {
                video_path: video.to_string_lossy().to_string(),
                output_sub_path: out_sub.to_string_lossy().to_string(),
                languages: Some("it".to_string()),
                max_offset_seconds: Some(60),
                skip_sync: true,
                api_key: Some("test-key-1234".to_string()),
                user_token: None,
            },
            Some(&format!("{}/api/v1", base_url)),
        )
        .unwrap();

        assert_eq!(res.status, "ok");
        assert_eq!(res.matched_subtitle.unwrap().file_id, Some(77));
        assert!(fs::read_to_string(&out_sub).unwrap().contains("Test"));

        // 2) Both hash and fallback return empty -> status == "not_found"
        let empty_base = spawn_mock_server(2, |_, _| {
            (200, "application/json".to_string(), json!({ "total_count": 0, "data": [] }).to_string())
        });
        let nf = auto_fetch_and_sync(
            &AutoFetchParams {
                video_path: video.to_string_lossy().to_string(),
                output_sub_path: out_sub.to_string_lossy().to_string(),
                languages: Some("it".to_string()),
                max_offset_seconds: None,
                skip_sync: true,
                api_key: Some("test-key-1234".to_string()),
                user_token: None,
            },
            Some(&format!("{}/api/v1", empty_base)),
        )
        .unwrap();
        assert_eq!(nf.status, "not_found");
    }
}
