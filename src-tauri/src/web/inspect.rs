//! Pre-flight track analysis and episode pairing for the web backend.
//!
//! [`analyze_media`] probes a single file or a folder of videos, groups them
//! by audio/subtitle track signature, and extracts naming hints.
//! [`preview_episode_match`] pairs target and source files (videos or
//! subtitles) by season/episode key without touching the filesystem output.

use crate::core::config::{SUB_EXT, VIDEO_EXT};
use crate::core::matcher::match_episodes;
use crate::core::mkv_tools::{get_attachments_info, get_tracks_info};
use crate::core::utils::{get_files_recursive, get_track_signature, normalize_path};
use crate::web::naming::{detect_media_metadata, DetectedMediaHints};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// One deterministic group of files sharing the same audio/subtitle signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackGroup {
    pub index: usize,
    pub signature: String,
    pub files: Vec<String>,
    pub tracks: Vec<crate::core::mkv_tools::Track>,
    pub has_attachments: bool,
    pub attachments_count: usize,
}

/// Pre-flight analysis payload for a single file or a folder of videos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeResponse {
    /// `"file"` or `"folder"`.
    pub kind: String,
    pub path: String,
    pub name: String,
    pub total_files: usize,
    pub total_size_bytes: u64,
    /// True when the analyzed media splits into more than one track group.
    pub multi_group: bool,
    pub audio_langs: Vec<String>,
    pub sub_langs: Vec<String>,
    pub groups: Vec<TrackGroup>,
    pub detected: DetectedMediaHints,
}

/// One matched target/source episode pair for the preview response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchPairDto {
    pub target: String,
    pub source: String,
    pub target_name: String,
    pub source_name: String,
    pub episode_key: String,
}

/// Episode-pairing preview between a target and a source path.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchPreviewResponse {
    pub pairs: Vec<MatchPairDto>,
    pub unmatched_targets: Vec<String>,
    pub unmatched_sources: Vec<String>,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

/// Returns one selected file or recursively finds matching files in a folder.
fn discover_files(path: &Path, extensions: &[&str]) -> Result<Vec<String>, String> {
    if path.is_file() {
        return Ok(vec![normalize_path(path).to_string_lossy().to_string()]);
    }
    if !path.is_dir() {
        return Err(format!("File or folder does not exist: {}", path.display()));
    }
    get_files_recursive(&path.to_string_lossy(), extensions).map_err(|e| e.to_string())
}

/// Analyzes a single video file or a folder of videos: probes tracks and
/// attachments per file, groups files by audio/subtitle track signature in
/// deterministic (sorted-path, first-occurrence) order, and extracts naming
/// hints from the first discovered file.
pub fn analyze_media(path: &Path) -> Result<AnalyzeResponse, String> {
    let meta = fs::metadata(path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let kind = if meta.is_dir() { "folder" } else { "file" };
    let files = discover_files(path, VIDEO_EXT)?;

    let mut groups: Vec<TrackGroup> = Vec::new();
    let mut group_index: HashMap<String, usize> = HashMap::new();
    let mut audio_langs: Vec<String> = Vec::new();
    let mut sub_langs: Vec<String> = Vec::new();
    let mut total_size_bytes: u64 = 0;

    for file in &files {
        let tracks = get_tracks_info(file).map_err(|e| e.to_string())?;
        let attachments = get_attachments_info(file).map_err(|e| e.to_string())?;
        total_size_bytes += fs::metadata(file)
            .map_err(|e| format!("cannot read {}: {}", file, e))?
            .len();

        let signature = get_track_signature(&tracks);
        let idx = match group_index.get(&signature) {
            Some(&i) => i,
            None => {
                let i = groups.len();
                groups.push(TrackGroup {
                    index: i,
                    signature: signature.clone(),
                    files: Vec::new(),
                    tracks: tracks.clone(),
                    has_attachments: false,
                    attachments_count: 0,
                });
                group_index.insert(signature.clone(), i);
                i
            }
        };
        let group = &mut groups[idx];
        group.files.push(file.clone());
        if !attachments.is_empty() {
            group.has_attachments = true;
            group.attachments_count += attachments.len();
        }

        for t in &tracks {
            let lang = t
                .properties
                .as_ref()
                .and_then(|p| p.language.as_deref())
                .unwrap_or("und")
                .to_string();
            match t.track_type.as_str() {
                "audio" => {
                    if !audio_langs.contains(&lang) {
                        audio_langs.push(lang);
                    }
                }
                "subtitles" => {
                    if !sub_langs.contains(&lang) {
                        sub_langs.push(lang);
                    }
                }
                _ => {}
            }
        }
    }

    audio_langs.sort();
    sub_langs.sort();

    let detected = detect_media_metadata(&files)
        .into_iter()
        .next()
        .unwrap_or_else(|| DetectedMediaHints {
            title: name_of(path),
            year: None,
            season: None,
            episode: None,
            quality_tags: Vec::new(),
            media_kind: "movie".to_string(),
            suggested_category: "Movies".to_string(),
        });

    Ok(AnalyzeResponse {
        kind: kind.to_string(),
        path: path.to_string_lossy().to_string(),
        name: name_of(path),
        total_files: files.len(),
        total_size_bytes,
        multi_group: groups.len() > 1,
        audio_langs,
        sub_langs,
        groups,
        detected,
    })
}

fn format_episode_key(season: Option<u32>, episode: u32) -> String {
    match season {
        Some(s) => format!("S{:02}E{:02}", s, episode),
        None => format!("E{:02}", episode),
    }
}

/// Previews episode pairing between `target_path` (always video files) and
/// `source_path` (subtitle files when `source_kind == "subtitles"`, else
/// video files) without producing any output.
pub fn preview_episode_match(
    target_path: &Path,
    source_path: &Path,
    source_kind: &str,
) -> Result<MatchPreviewResponse, String> {
    let targets = discover_files(target_path, VIDEO_EXT)?;
    let extensions: &[&str] = if source_kind.eq_ignore_ascii_case("subtitles") {
        SUB_EXT
    } else {
        VIDEO_EXT
    };
    let sources = discover_files(source_path, extensions)?;

    let result = match_episodes(&targets, &sources);
    let pairs = result
        .matched_pairs
        .iter()
        .map(|p| MatchPairDto {
            target: p.target.clone(),
            source: p.source.clone(),
            target_name: name_of(Path::new(&p.target)),
            source_name: name_of(Path::new(&p.source)),
            episode_key: format_episode_key(p.season, p.episode),
        })
        .collect();

    Ok(MatchPreviewResponse {
        pairs,
        unmatched_targets: result.unmatched_targets,
        unmatched_sources: result.unmatched_sources,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mkv_tools::{clear_metadata_cache, set_capture_hook};
    use crate::core::processes::CompletedProcess;
    use std::collections::HashMap;
    use std::fs;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;

    /// Serializes tests that mutate the process-global capture hook.
    static HOOK_LOCK: Mutex<()> = Mutex::new(());

    const SINGLE_JSON: &str = r#"{
        "tracks": [
            {"id": 0, "type": "video", "codec": "AVC"},
            {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "ita", "default_track": true}},
            {"id": 2, "type": "subtitles", "codec": "SubRip/SRT", "properties": {"language": "eng"}}
        ],
        "attachments": [{"id": 1, "file_name": "font.ttf"}]
    }"#;

    const UNIFORM_JSON: &str = r#"{
        "tracks": [
            {"id": 0, "type": "video", "codec": "AVC"},
            {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "eng"}}
        ],
        "attachments": []
    }"#;

    const ITA_JSON: &str = r#"{
        "tracks": [
            {"id": 0, "type": "video", "codec": "AVC"},
            {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "ita"}}
        ],
        "attachments": []
    }"#;

    const JPN_JSON: &str = r#"{
        "tracks": [
            {"id": 0, "type": "video", "codec": "AVC"},
            {"id": 1, "type": "audio", "codec": "AAC", "properties": {"language": "jpn"}}
        ],
        "attachments": []
    }"#;

    /// Installs a capture hook that serves mkvmerge JSON keyed by file name.
    fn install_hook(map: HashMap<String, String>) {
        set_capture_hook(Some(Arc::new(move |cmd, _cwd| {
            let name = cmd
                .get(2)
                .map(|p| {
                    Path::new(p)
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            match map.get(&name) {
                Some(stdout) => Ok(CompletedProcess {
                    cmd: cmd.to_vec(),
                    returncode: 0,
                    stdout: stdout.clone(),
                    stderr: String::new(),
                }),
                None => Ok(CompletedProcess {
                    cmd: cmd.to_vec(),
                    returncode: 1,
                    stdout: String::new(),
                    stderr: format!("no fixture for {}", name),
                }),
            }
        })));
    }

    /// Runs `f` with the capture hook installed, then restores global state.
    fn run_with_hook<T>(map: HashMap<String, String>, f: impl FnOnce() -> T) -> T {
        let _guard = HOOK_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        clear_metadata_cache();
        install_hook(map);
        let out = f();
        set_capture_hook(None);
        clear_metadata_cache();
        out
    }

    fn fixture_json(name: &str, json: &str) -> HashMap<String, String> {
        let mut map = HashMap::new();
        map.insert(name.to_string(), json.to_string());
        map
    }

    // --- analyze_media --------------------------------------------------------

    #[test]
    fn analyze_single_mkv_file() {
        let tmp = TempDir::new().unwrap();
        let mkv = tmp.path().join("Inception.2010.1080p.BluRay.x264.mkv");
        fs::write(&mkv, b"mkvbytes").unwrap();
        let size = fs::metadata(&mkv).unwrap().len();

        let resp = run_with_hook(
            fixture_json(mkv.file_name().unwrap().to_str().unwrap(), SINGLE_JSON),
            || analyze_media(&mkv).unwrap(),
        );

        assert_eq!(resp.kind, "file");
        assert_eq!(resp.path, mkv.to_string_lossy());
        assert_eq!(resp.name, "Inception.2010.1080p.BluRay.x264.mkv");
        assert_eq!(resp.total_files, 1);
        assert_eq!(resp.total_size_bytes, size);
        assert!(!resp.multi_group);
        assert_eq!(resp.audio_langs, vec!["ita".to_string()]);
        assert_eq!(resp.sub_langs, vec!["eng".to_string()]);
        assert_eq!(resp.groups.len(), 1);

        let g = &resp.groups[0];
        assert_eq!(g.index, 0);
        assert_eq!(g.signature, "1_audio_ita_AAC|2_subtitles_eng_SubRip/SRT");
        assert_eq!(g.files, vec![mkv.to_string_lossy().to_string()]);
        assert_eq!(g.tracks.len(), 3);
        assert!(g.has_attachments);
        assert_eq!(g.attachments_count, 1);

        assert_eq!(resp.detected.title, "Inception");
        assert_eq!(resp.detected.year.as_deref(), Some("2010"));
        assert_eq!(resp.detected.quality_tags, vec!["1080p", "BluRay", "x264"]);
        assert_eq!(resp.detected.media_kind, "movie");
        assert_eq!(resp.detected.suggested_category, "Movies");
    }

    #[test]
    fn analyze_uniform_batch_folder_is_single_group() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("batch");
        fs::create_dir(&dir).unwrap();
        let b = dir.join("b.mkv");
        let a = dir.join("a.mkv");
        fs::write(&b, b"aaaa").unwrap();
        fs::write(&a, b"cc").unwrap();

        let mut map = HashMap::new();
        map.insert("a.mkv".to_string(), UNIFORM_JSON.to_string());
        map.insert("b.mkv".to_string(), UNIFORM_JSON.to_string());

        let resp = run_with_hook(map, || analyze_media(&dir).unwrap());

        assert_eq!(resp.kind, "folder");
        assert_eq!(resp.name, "batch");
        assert_eq!(resp.total_files, 2);
        assert_eq!(resp.total_size_bytes, 6);
        assert!(!resp.multi_group);
        assert_eq!(resp.groups.len(), 1);
        // Files are discovered in deterministic (sorted) order.
        assert_eq!(
            resp.groups[0].files,
            vec![
                a.to_string_lossy().to_string(),
                b.to_string_lossy().to_string()
            ]
        );
        assert_eq!(resp.audio_langs, vec!["eng".to_string()]);
        assert!(!resp.groups[0].has_attachments);
    }

    #[test]
    fn analyze_mixed_folder_produces_two_groups() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("mixed");
        fs::create_dir(&dir).unwrap();
        let alpha = dir.join("alpha.mkv");
        let beta = dir.join("beta.mkv");
        fs::write(&alpha, b"x").unwrap();
        fs::write(&beta, b"y").unwrap();

        let mut map = HashMap::new();
        map.insert("alpha.mkv".to_string(), ITA_JSON.to_string());
        map.insert("beta.mkv".to_string(), JPN_JSON.to_string());

        let resp = run_with_hook(map, || analyze_media(&dir).unwrap());

        assert!(resp.multi_group);
        assert_eq!(resp.groups.len(), 2);
        // Deterministic first-occurrence order over sorted file paths.
        assert_eq!(resp.groups[0].index, 0);
        assert_eq!(resp.groups[0].signature, "1_audio_ita_AAC");
        assert_eq!(
            resp.groups[0].files,
            vec![alpha.to_string_lossy().to_string()]
        );
        assert_eq!(resp.groups[1].index, 1);
        assert_eq!(resp.groups[1].signature, "1_audio_jpn_AAC");
        assert_eq!(
            resp.groups[1].files,
            vec![beta.to_string_lossy().to_string()]
        );
        assert_eq!(resp.audio_langs, vec!["ita".to_string(), "jpn".to_string()]);
        assert_eq!(resp.total_files, 2);
    }

    #[test]
    fn analyze_empty_folder_returns_empty_groups() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("empty");
        fs::create_dir(&dir).unwrap();

        let resp = run_with_hook(HashMap::new(), || analyze_media(&dir).unwrap());

        assert_eq!(resp.kind, "folder");
        assert_eq!(resp.total_files, 0);
        assert_eq!(resp.total_size_bytes, 0);
        assert!(resp.groups.is_empty());
        assert!(!resp.multi_group);
        assert_eq!(resp.detected.title, "empty");
        assert_eq!(resp.detected.media_kind, "movie");
    }

    #[test]
    fn analyze_missing_path_errors() {
        let err = analyze_media(Path::new("/nonexistent/syncforge-t04")).unwrap_err();
        assert!(!err.is_empty(), "expected an error message");
        assert!(err.contains("/nonexistent/syncforge-t04"), "{}", err);
    }

    // --- preview_episode_match --------------------------------------------------

    #[test]
    fn preview_pairs_episode_files_with_subtitles() {
        let tmp = TempDir::new().unwrap();
        let tdir = tmp.path().join("target");
        let sdir = tmp.path().join("source");
        fs::create_dir(&tdir).unwrap();
        fs::create_dir(&sdir).unwrap();
        fs::write(tdir.join("Show.S01E01.mkv"), b"x").unwrap();
        fs::write(tdir.join("Show.S01E02.mkv"), b"x").unwrap();
        fs::write(sdir.join("Show.S01E01.ita.srt"), b"1\n").unwrap();
        fs::write(sdir.join("Show.S01E03.ita.srt"), b"1\n").unwrap();

        let resp = preview_episode_match(&tdir, &sdir, "subtitles").unwrap();

        assert_eq!(resp.pairs.len(), 1);
        let p = &resp.pairs[0];
        assert_eq!(p.target, tdir.join("Show.S01E01.mkv").to_string_lossy());
        assert_eq!(p.source, sdir.join("Show.S01E01.ita.srt").to_string_lossy());
        assert_eq!(p.target_name, "Show.S01E01.mkv");
        assert_eq!(p.source_name, "Show.S01E01.ita.srt");
        assert_eq!(p.episode_key, "S01E01");
        assert_eq!(
            resp.unmatched_targets,
            vec![tdir.join("Show.S01E02.mkv").to_string_lossy().to_string()]
        );
        assert_eq!(
            resp.unmatched_sources,
            vec![sdir
                .join("Show.S01E03.ita.srt")
                .to_string_lossy()
                .to_string()]
        );
    }

    #[test]
    fn preview_single_file_to_single_file() {
        let tmp = TempDir::new().unwrap();
        let tfile = tmp.path().join("Show.S01E02.mkv");
        let sfile = tmp.path().join("Show.S01E02.ita.srt");
        fs::write(&tfile, b"x").unwrap();
        fs::write(&sfile, b"1\n").unwrap();

        let resp = preview_episode_match(&tfile, &sfile, "subtitles").unwrap();

        assert_eq!(resp.pairs.len(), 1);
        assert_eq!(resp.pairs[0].episode_key, "S01E02");
        assert!(resp.unmatched_targets.is_empty());
        assert!(resp.unmatched_sources.is_empty());
    }

    #[test]
    fn preview_source_kind_video_uses_video_extensions() {
        let tmp = TempDir::new().unwrap();
        let tdir = tmp.path().join("target");
        let sdir = tmp.path().join("source");
        fs::create_dir(&tdir).unwrap();
        fs::create_dir(&sdir).unwrap();
        fs::write(tdir.join("Show.S01E01.mkv"), b"x").unwrap();
        fs::write(sdir.join("Show.S01E01.mp4"), b"x").unwrap();
        // Subtitle files are ignored when source_kind is not "subtitles".
        fs::write(sdir.join("Show.S01E01.ita.srt"), b"1\n").unwrap();

        let resp = preview_episode_match(&tdir, &sdir, "video").unwrap();

        assert_eq!(resp.pairs.len(), 1);
        assert_eq!(resp.pairs[0].source_name, "Show.S01E01.mp4");
        assert!(resp.unmatched_sources.is_empty());
    }

    #[test]
    fn preview_missing_source_errors() {
        let tmp = TempDir::new().unwrap();
        let tfile = tmp.path().join("Show.S01E01.mkv");
        fs::write(&tfile, b"x").unwrap();
        let err =
            preview_episode_match(&tfile, Path::new("/nonexistent/syncforge-t04"), "subtitles")
                .unwrap_err();
        assert!(err.contains("/nonexistent/syncforge-t04"), "{}", err);
    }

    // --- serde contract ----------------------------------------------------------

    #[test]
    fn dtos_serialize_camel_case() {
        let pair = MatchPairDto {
            target: "t".to_string(),
            source: "s".to_string(),
            target_name: "tn".to_string(),
            source_name: "sn".to_string(),
            episode_key: "S01E01".to_string(),
        };
        let v = serde_json::to_value(&pair).unwrap();
        assert_eq!(v["episodeKey"], "S01E01");
        assert_eq!(v["targetName"], "tn");

        let resp = AnalyzeResponse {
            kind: "file".to_string(),
            path: "/m/f.mkv".to_string(),
            name: "f.mkv".to_string(),
            total_files: 1,
            total_size_bytes: 10,
            multi_group: false,
            audio_langs: vec![],
            sub_langs: vec![],
            groups: vec![],
            detected: DetectedMediaHints {
                title: "f".to_string(),
                year: None,
                season: None,
                episode: None,
                quality_tags: vec![],
                media_kind: "movie".to_string(),
                suggested_category: "Movies".to_string(),
            },
        };
        let v = serde_json::to_value(&resp).unwrap();
        assert_eq!(v["totalFiles"], 1);
        assert_eq!(v["totalSizeBytes"], 10);
        assert_eq!(v["multiGroup"], false);
        assert!(v.get("total_files").is_none());
        assert!(v.get("multi_group").is_none());

        let preview = MatchPreviewResponse {
            pairs: vec![pair],
            unmatched_targets: vec![],
            unmatched_sources: vec![],
        };
        let v = serde_json::to_value(&preview).unwrap();
        assert_eq!(v["pairs"][0]["episodeKey"], "S01E01");
    }
}
