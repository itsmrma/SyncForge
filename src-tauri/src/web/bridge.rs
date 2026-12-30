//! Non-interactive [`FrontendBridge`] implementation for the web job backend.
//!
//! The bridge answers every module prompt from a pre-configured
//! [`WebJobOptions`] payload so jobs run headlessly and never block: track
//! selections come from per-group [`GroupTrackSelection`]s (resolved through
//! [`crate::cli::resolve_track_spec`]), `edit_metadata` prompts are answered
//! from [`MetadataEditSpec`]s, matchers use explicit `pairs` (falling back to
//! deterministic 1:1 pairing), `sync_preview` prompts are auto-confirmed and
//! Opus prompts follow `opus_mode`. Terminal output and progress are streamed
//! into the owning [`crate::web::queue::JobQueue`] record, which broadcasts
//! them as [`crate::web::queue::WebEvent`]s.

use crate::cli::{resolve_track_spec, resolve_track_spec_filtered};
use crate::ui::backend::{Api, FrontendBridge};
use crate::web::queue::JobQueue;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Per-track metadata edit for `edit_metadata` prompts (`kind == "metadata"`).
///
/// The bridge answers such a prompt with `{"language": ..., "name": ...}`
/// built from the edit bound to the track currently being prompted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataEditSpec {
    /// Track this edit applies to. When absent, the edit is consumed
    /// positionally by successive metadata prompts of its group.
    #[serde(default)]
    pub track_id: Option<i64>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

/// Pre-configured answers for one module group (a signature batch).
///
/// Prompts without a group context (the injection/internal-sync boolean
/// setup prompts carry none) fall back to group `0`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupTrackSelection {
    /// Answer `"s"` to selection prompts that allow skipping.
    #[serde(default)]
    pub skip: bool,
    /// Generic track specs for multiple-selection prompts.
    #[serde(default)]
    pub keep: Vec<String>,
    /// Set when the user explicitly unchecked every audio/subtitle track:
    /// `stream_manager` then removes all tracks (`"n"`) instead of keeping
    /// everything (`""`).
    #[serde(default)]
    pub keep_explicit_empty: bool,
    /// Audio-only track specs for multiple-selection prompts.
    #[serde(default)]
    pub audio: Vec<String>,
    /// Subtitle-only track specs for multiple-selection prompts.
    #[serde(default)]
    pub subs: Vec<String>,
    /// Folder A audio specs (`custom_merge`).
    #[serde(default)]
    pub folder_a_audio: Vec<String>,
    /// Folder A subtitle specs (`custom_merge`).
    #[serde(default)]
    pub folder_a_subs: Vec<String>,
    /// Folder B audio specs (`custom_merge`).
    #[serde(default)]
    pub folder_b_audio: Vec<String>,
    /// Folder B subtitle specs (`custom_merge`).
    #[serde(default)]
    pub folder_b_subs: Vec<String>,
    /// Single-selection answers keyed by semantic key: `default_audio`,
    /// `default_sub`, `forced_sub`, `ref_audio`, `target_audio`, `target_sub`.
    #[serde(default)]
    pub singles: HashMap<String, String>,
    /// Confirm answers keyed by semantic key: `keep_target_audio`,
    /// `keep_target_subs`, `import_audio`, `import_subs`,
    /// `import_attachments`, `sync_audio`, `sync_subs`, `opus`.
    #[serde(default)]
    pub booleans: HashMap<String, bool>,
    /// `edit_metadata` edits, matched to prompts by `track_id` (or consumed
    /// positionally when `track_id` is absent).
    #[serde(default)]
    pub metadata_edits: Vec<MetadataEditSpec>,
}

/// Configure-first options carried by a web job.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebJobOptions {
    /// Per-group answers, keyed by 0-based group index (matching
    /// [`crate::web::inspect::TrackGroup::index`]).
    #[serde(default)]
    pub group_selections: HashMap<usize, GroupTrackSelection>,
    /// Explicit matcher pairs `(target, source)`. When empty, the bridge
    /// pairs targets and sources 1:1 in discovery order.
    #[serde(default)]
    pub pairs: Vec<(String, String)>,
    /// Opus conversion mode (`off`/`always`/`prompt`) driving Opus prompts.
    #[serde(default)]
    pub opus_mode: Option<String>,
}

/// Serializes a job's module prompts into pre-configured answers.
pub struct WebJobBridge {
    api: Api,
    options: WebJobOptions,
    job_id: String,
    queue: JobQueue,
    /// Track ids answered for the most recent multiple-selection prompt;
    /// `edit_metadata` metadata prompts arrive in exactly this order.
    pending_meta_ids: Mutex<VecDeque<i64>>,
    /// Cursor over positional (unbound) metadata edits.
    meta_positional_cursor: Mutex<usize>,
}

impl WebJobBridge {
    pub fn new(api: Api, options: WebJobOptions, job_id: String, queue: JobQueue) -> Self {
        Self {
            api,
            options,
            job_id,
            queue,
            pending_meta_ids: Mutex::new(VecDeque::new()),
            meta_positional_cursor: Mutex::new(0),
        }
    }

    /// Resolves one prompt into the answer string the feature code expects.
    pub(crate) fn resolve_answer(
        &self,
        prompt: &str,
        kind: &str,
        allow_empty: bool,
        allow_skip: bool,
        context: &str,
        tracks: &[Value],
    ) -> String {
        let sel = self.selection_for(context);
        match kind {
            "confirm" => self.answer_confirm(&sel, prompt),
            "single" => self.answer_single(&sel, prompt, allow_empty, allow_skip, tracks),
            "multiple" => self.answer_multiple(&sel, prompt, allow_skip, tracks),
            "metadata" => self.answer_metadata(&sel),
            "sync_preview" => answer_sync_preview(context),
            _ => String::new(),
        }
    }

    fn selection_for(&self, context: &str) -> GroupTrackSelection {
        match parse_group_index(context) {
            Some(idx) => self
                .options
                .group_selections
                .get(&idx)
                .cloned()
                .unwrap_or_default(),
            None => self
                .options
                .group_selections
                .get(&0)
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn answer_confirm(&self, sel: &GroupTrackSelection, prompt: &str) -> String {
        let p = prompt.to_lowercase();
        if p.contains("to opus") {
            if let Some(&v) = sel.booleans.get("opus") {
                return yes_no(v);
            }
            return if self.options.opus_mode.as_deref() == Some("always") {
                "y".to_string()
            } else {
                "n".to_string()
            };
        }
        let key = if p.contains("keep original audio from the target") {
            Some("keep_target_audio")
        } else if p.contains("keep original subtitles from the target") {
            Some("keep_target_subs")
        } else if p.contains("import audio from the source") {
            Some("import_audio")
        } else if p.contains("import subtitles from the source") {
            Some("import_subs")
        } else if p.contains("import attachments") {
            Some("import_attachments")
        } else if p.contains("synchronize an audio track") {
            Some("sync_audio")
        } else if p.contains("synchronize a subtitle track") {
            Some("sync_subs")
        } else {
            None
        };
        match key.and_then(|k| sel.booleans.get(k)) {
            Some(&v) => yes_no(v),
            None => "y".to_string(),
        }
    }

    fn answer_single(
        &self,
        sel: &GroupTrackSelection,
        prompt: &str,
        allow_empty: bool,
        allow_skip: bool,
        tracks: &[Value],
    ) -> String {
        if sel.skip && allow_skip {
            return "s".to_string();
        }
        let p = prompt.to_lowercase();
        let key: Option<&str> = if p.contains("choose the default audio track") {
            Some("default_audio")
        } else if p.contains("choose the default subtitle track") {
            Some("default_sub")
        } else if p.contains("choose the forced subtitle track") {
            Some("forced_sub")
        } else if p.contains("select reference audio track") {
            Some("ref_audio")
        } else if p.contains("select target audio track") {
            Some("target_audio")
        } else if p.contains("select target subtitle track") {
            Some("target_sub")
        } else if p.contains("choose the track to use in this batch") {
            match track_type_of(tracks.first()).as_str() {
                "audio" => Some("target_audio"),
                "subtitles" | "sub" | "subs" => Some("target_sub"),
                _ => None,
            }
        } else {
            None
        };
        let answer = match key.and_then(|k| sel.singles.get(k)) {
            Some(spec) => sanitize_single(&resolve_track_spec(spec, tracks, false), tracks),
            None => {
                if allow_empty {
                    String::new()
                } else {
                    first_track_id(tracks)
                }
            }
        };
        // An unknown/empty single answer must never wedge
        // `select_track_interactive` (which loops on empty answers): fall
        // back to the first available track unless empty is allowed.
        if answer.is_empty() && !allow_empty {
            return first_track_id(tracks);
        }
        answer
    }

    fn answer_multiple(
        &self,
        sel: &GroupTrackSelection,
        prompt: &str,
        allow_skip: bool,
        tracks: &[Value],
    ) -> String {
        if sel.skip && allow_skip {
            return "s".to_string();
        }
        let p = prompt.to_lowercase();
        let answer = if p.contains("choose the audio and subtitle tracks to keep") {
            stream_manager_keep(sel, tracks)
        } else if p.contains("choose audio tracks from folder a") {
            folder_pick(&sel.folder_a_audio, tracks, "audio")
        } else if p.contains("choose subtitle tracks from folder a") {
            folder_pick(&sel.folder_a_subs, tracks, "subtitles")
        } else if p.contains("choose audio tracks from folder b") {
            folder_pick(&sel.folder_b_audio, tracks, "audio")
        } else if p.contains("choose subtitle tracks from folder b") {
            folder_pick(&sel.folder_b_subs, tracks, "subtitles")
        } else {
            generic_multiple(sel, tracks)
        };
        let sanitized = sanitize_multiple(&answer, tracks);
        if p.contains("select audio or subtitle tracks to edit metadata") {
            self.record_pending_meta_ids(&sanitized, tracks);
        }
        sanitized
    }

    /// Remembers which tracks the upcoming metadata prompts will cover, in
    /// the order `parse_track_selection` iterates them.
    fn record_pending_meta_ids(&self, answer: &str, tracks: &[Value]) {
        let mut pending = self
            .pending_meta_ids
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        pending.clear();
        match answer.trim() {
            "" => {
                // Empty means "all tracks" to parse_track_selection.
                for t in tracks {
                    if let Some(id) = t.get("id").and_then(|v| v.as_i64()) {
                        pending.push_back(id);
                    }
                }
            }
            "n" | "s" => {}
            ids => {
                for tok in ids.split(',') {
                    if let Ok(id) = tok.trim().parse::<i64>() {
                        pending.push_back(id);
                    }
                }
            }
        }
    }

    fn answer_metadata(&self, sel: &GroupTrackSelection) -> String {
        let pending_id = self
            .pending_meta_ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front();
        match self.take_metadata_edit(sel, pending_id) {
            Some(edit) => metadata_answer_json(&edit),
            None => String::new(),
        }
    }

    fn take_metadata_edit(
        &self,
        sel: &GroupTrackSelection,
        pending_id: Option<i64>,
    ) -> Option<MetadataEditSpec> {
        if let Some(id) = pending_id {
            if let Some(edit) = sel.metadata_edits.iter().find(|e| e.track_id == Some(id)) {
                return Some(edit.clone());
            }
        }
        let mut cursor = self
            .meta_positional_cursor
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(edit) = sel
            .metadata_edits
            .iter()
            .skip(*cursor)
            .find(|e| e.track_id.is_none())
        {
            *cursor += 1;
            return Some(edit.clone());
        }
        None
    }
}

impl FrontendBridge for WebJobBridge {
    fn append_terminal(&self, text: &str) {
        for line in text.split('\n') {
            let trimmed = line.trim_end();
            if trimmed.trim().is_empty() {
                continue;
            }
            self.queue.append_log(&self.job_id, trimmed);
        }
    }

    fn ask_input(&self, payload: &Value, callback_id: &str) -> bool {
        let prompt = payload.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        let kind = payload
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("text");
        let allow_empty = payload
            .get("allow_empty")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let allow_skip = payload
            .get("allow_skip")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let context = payload
            .get("context")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let tracks = payload
            .get("tracks")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let answer = self.resolve_answer(prompt, kind, allow_empty, allow_skip, context, &tracks);
        self.api.resolve_input(callback_id, Some(answer));
        true
    }

    fn ask_matcher(&self, targets: &[String], sources: &[String], callback_id: &str) -> bool {
        if !self.options.pairs.is_empty() {
            self.api
                .resolve_matcher(callback_id, self.options.pairs.clone(), None);
            return true;
        }
        let count = targets.len().min(sources.len());
        let default_pairs: Vec<(String, String)> = (0..count)
            .map(|i| (targets[i].clone(), sources[i].clone()))
            .collect();
        self.api
            .resolve_matcher(callback_id, default_pairs, Some(sources.to_vec()));
        true
    }

    fn cancel_requests(&self) {}

    fn pick_folder(&self) -> String {
        String::new()
    }

    fn pick_file(&self, _label: &str, _extensions: &[&str]) -> String {
        String::new()
    }

    fn update_progress(
        &self,
        current_file: &str,
        file_index: usize,
        total_files: usize,
        file_percent: f64,
    ) {
        self.queue.update_progress(
            &self.job_id,
            current_file,
            file_index,
            total_files,
            file_percent,
        );
    }
}

// --- resolution helpers -----------------------------------------------------

fn yes_no(v: bool) -> String {
    if v {
        "y".to_string()
    } else {
        "n".to_string()
    }
}

/// Extracts the 0-based group index from prompt contexts such as
/// `Group 2/5 • 3 files`, `Batch 1/2 / 4 pairs` or `Batch 2/3`.
fn parse_group_index(context: &str) -> Option<usize> {
    let trimmed = context.trim();
    let rest = trimmed
        .strip_prefix("Group ")
        .or_else(|| trimmed.strip_prefix("Batch "))?;
    let head = rest
        .split(|c: char| c == '/' || c == ' ' || c == '\u{2022}')
        .next()
        .unwrap_or("");
    head.parse::<usize>().ok().map(|n| n.saturating_sub(1))
}

fn track_type_of(track: Option<&Value>) -> String {
    track
        .and_then(|t| t.get("type"))
        .or_else(|| track.and_then(|t| t.get("track_type")))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn track_ids_of_type(tracks: &[Value], wanted: &str) -> Vec<String> {
    tracks
        .iter()
        .filter(|t| {
            let ttype = track_type_of(Some(*t));
            ttype == wanted || (wanted == "subtitles" && (ttype == "sub" || ttype == "subs"))
        })
        .filter_map(|t| t.get("id").and_then(|v| v.as_i64()).map(|i| i.to_string()))
        .collect()
}

fn push_ids(kept: &mut Vec<String>, resolved: &str) {
    for tok in resolved.split(',') {
        let tok = tok.trim();
        if tok.is_empty() || tok == "n" || tok == "s" {
            continue;
        }
        if !kept.iter().any(|x| x == tok) {
            kept.push(tok.to_string());
        }
    }
}

fn first_track_id(tracks: &[Value]) -> String {
    tracks
        .first()
        .and_then(|t| t.get("id"))
        .and_then(|v| v.as_i64())
        .map(|i| i.to_string())
        .unwrap_or_default()
}

/// `stream_manager` keep resolution: explicitly selected audio/subtitle
/// specs win; when only one side is given the other side keeps everything;
/// `keep` adds extra tracks. Mirrors the CLI semantics.
fn stream_manager_keep(sel: &GroupTrackSelection, tracks: &[Value]) -> String {
    // An explicit empty selection (all tracks unchecked) removes everything;
    // an unspecified selection keeps everything.
    if sel.keep_explicit_empty || sel.keep == vec!["none".to_string()] {
        return "n".to_string();
    }
    let mut kept: Vec<String> = Vec::new();
    let audio_specified = !sel.audio.is_empty();
    let subs_specified = !sel.subs.is_empty();

    if audio_specified {
        push_ids(
            &mut kept,
            &resolve_track_spec_filtered(&sel.audio.join(","), tracks, true, Some("audio")),
        );
    } else if subs_specified {
        // Only subtitle specs given: keep all audio tracks by default.
        push_ids(&mut kept, &track_ids_of_type(tracks, "audio").join(","));
    }
    if subs_specified {
        push_ids(
            &mut kept,
            &resolve_track_spec_filtered(&sel.subs.join(","), tracks, true, Some("subtitles")),
        );
    } else if audio_specified {
        // Only audio specs given: keep all subtitle tracks by default.
        push_ids(&mut kept, &track_ids_of_type(tracks, "subtitles").join(","));
    }
    if !sel.keep.is_empty() {
        push_ids(
            &mut kept,
            &resolve_track_spec(&sel.keep.join(","), tracks, true),
        );
    }

    if kept.is_empty() {
        if audio_specified || subs_specified || !sel.keep.is_empty() {
            "n".to_string()
        } else {
            String::new()
        }
    } else {
        kept.join(",")
    }
}

fn folder_pick(specs: &[String], tracks: &[Value], filter: &str) -> String {
    if specs.is_empty() {
        return String::new();
    }
    resolve_track_spec_filtered(&specs.join(","), tracks, true, Some(filter))
}

fn generic_multiple(sel: &GroupTrackSelection, tracks: &[Value]) -> String {
    let mut kept: Vec<String> = Vec::new();
    if !sel.audio.is_empty() {
        push_ids(
            &mut kept,
            &resolve_track_spec_filtered(&sel.audio.join(","), tracks, true, Some("audio")),
        );
    }
    if !sel.subs.is_empty() {
        push_ids(
            &mut kept,
            &resolve_track_spec_filtered(&sel.subs.join(","), tracks, true, Some("subtitles")),
        );
    }
    if !sel.keep.is_empty() {
        push_ids(
            &mut kept,
            &resolve_track_spec(&sel.keep.join(","), tracks, true),
        );
    }
    kept.join(",")
}

/// Drops tokens that are not ids of tracks present in the payload so a
/// malformed spec degrades to a safe default instead of failing the module.
fn sanitize_multiple(answer: &str, tracks: &[Value]) -> String {
    let trimmed = answer.trim();
    if trimmed.is_empty() || trimmed == "n" || trimmed == "s" {
        return trimmed.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for tok in trimmed.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        let is_known = tok
            .parse::<i64>()
            .ok()
            .map(|id| {
                tracks
                    .iter()
                    .any(|t| t.get("id").and_then(|v| v.as_i64()) == Some(id))
            })
            .unwrap_or(false);
        if is_known && !out.iter().any(|x| x == tok) {
            out.push(tok.to_string());
        }
    }
    if out.is_empty() {
        String::new()
    } else {
        out.join(",")
    }
}

/// Single-selection answers must be empty (no change / first track) or ids
/// of tracks present in the payload; anything else would make the feature
/// code retry or fail.
fn sanitize_single(resolved: &str, tracks: &[Value]) -> String {
    let trimmed = resolved.trim();
    if trimmed.is_empty() || trimmed == "s" {
        return trimmed.to_string();
    }
    let all_known = trimmed.split(',').all(|tok| {
        let tok = tok.trim();
        tok.parse::<i64>()
            .ok()
            .map(|id| {
                tracks
                    .iter()
                    .any(|t| t.get("id").and_then(|v| v.as_i64()) == Some(id))
            })
            .unwrap_or(false)
    });
    if all_known {
        trimmed.to_string()
    } else {
        String::new()
    }
}

fn metadata_answer_json(edit: &MetadataEditSpec) -> String {
    let mut obj = serde_json::Map::new();
    if let Some(ref lang) = edit.language {
        obj.insert("language".to_string(), json!(lang));
    }
    if let Some(ref name) = edit.name {
        obj.insert("name".to_string(), json!(name));
    }
    if obj.is_empty() {
        return String::new();
    }
    json!(Value::Object(obj)).to_string()
}

/// Auto-confirms a sync preview, echoing the already-computed delays from
/// the preview context instead of discarding them.
fn answer_sync_preview(context: &str) -> String {
    let mut audio_delay = 0i64;
    let mut sub_delay = 0i64;
    if let Ok(parsed) = serde_json::from_str::<Value>(context) {
        audio_delay = parsed
            .get("audio_delay_ms")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        sub_delay = parsed
            .get("sub_delay_ms")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
    }
    json!({
        "action": "confirm",
        "audio_delay_ms": audio_delay,
        "sub_delay_ms": sub_delay,
    })
    .to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::core::mkv_tools::{Track, TrackProperties};
    use crate::core::utils::AskOptions;
    use crate::web::queue::{JobQueue, WebEvent};
    use serde_json::json;
    use std::sync::{Arc, MutexGuard};
    use tokio::sync::broadcast;

    /// Global callback registration in `Api` is process-wide; serializing the
    /// tests keeps prompt-resolution assertions deterministic.
    pub(crate) static API_TEST_LOCK: Mutex<()> = Mutex::new(());
    pub(crate) fn api_test_guard() -> MutexGuard<'static, ()> {
        API_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn track(id: i64, ttype: &str, lang: &str) -> Track {
        Track {
            id,
            track_type: ttype.to_string(),
            codec: Some("codec".to_string()),
            properties: Some(TrackProperties {
                language: Some(lang.to_string()),
                ..Default::default()
            }),
        }
    }

    /// The standard probe set: 2 audio tracks (ja/en) + 2 subtitle tracks (it/en).
    fn probe_tracks() -> Vec<Track> {
        vec![
            track(1, "audio", "jpn"),
            track(2, "audio", "eng"),
            track(3, "subtitles", "ita"),
            track(4, "subtitles", "eng"),
        ]
    }

    fn probe_values() -> Vec<Value> {
        probe_tracks()
            .iter()
            .map(|t| serde_json::to_value(t).unwrap())
            .collect()
    }

    fn queue_with_api(api: Api) -> (JobQueue, broadcast::Receiver<WebEvent>) {
        let tmp = tempfile::TempDir::new().unwrap();
        let (tx, rx) = broadcast::channel::<WebEvent>(64);
        let queue = JobQueue::new(tmp.path().to_path_buf(), api, tx);
        // Keep the temp dir alive for the queue lifetime.
        std::mem::forget(tmp);
        (queue, rx)
    }

    fn bridge_for(api: &Api, options: WebJobOptions) -> Arc<WebJobBridge> {
        let (queue, _rx) = queue_with_api(api.clone());
        Arc::new(WebJobBridge::new(
            api.clone(),
            options,
            "test-job".to_string(),
            queue,
        ))
    }

    /// Runs a prompt through the real `Api::request_input` plumbing.
    fn ask_via_api(
        api: &Api,
        bridge: std::sync::Arc<WebJobBridge>,
        prompt: &str,
        options: AskOptions,
    ) -> String {
        api.set_bridge(Some(bridge));
        api.request_input(prompt, options).unwrap()
    }

    // --- parse_group_index ---------------------------------------------------

    #[test]
    fn parses_group_and_batch_contexts() {
        assert_eq!(parse_group_index("Group 1/3 • 2 files"), Some(0));
        assert_eq!(parse_group_index("Group 2/5 • 3 files"), Some(1));
        assert_eq!(parse_group_index("Batch 1/2 / 4 pairs"), Some(0));
        assert_eq!(
            parse_group_index("Batch 3/3 • 1 audio track(s) to merge"),
            Some(2)
        );
        assert_eq!(parse_group_index(""), None);
        assert_eq!(parse_group_index("{\"filename\": \"x\"}"), None);
    }

    // --- stream_manager (multi-group keep selection) --------------------------

    #[test]
    fn stream_manager_resolves_per_group_audio_and_subs() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel0 = GroupTrackSelection::default();
        sel0.audio = vec!["jpn".to_string()];
        sel0.subs = vec!["ita".to_string()];
        let mut sel1 = GroupTrackSelection::default();
        sel1.skip = true;
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel0);
        groups.insert(1, sel1);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );

        let tracks = probe_values();
        let a = bridge.resolve_answer(
            "Choose the audio and subtitle tracks to keep",
            "multiple",
            false,
            true,
            "Group 1/2 • 3 files",
            &tracks,
        );
        assert_eq!(a, "1,3");
        let b = bridge.resolve_answer(
            "Choose the audio and subtitle tracks to keep",
            "multiple",
            false,
            true,
            "Group 2/2 • 1 files",
            &tracks,
        );
        assert_eq!(b, "s");
    }

    #[test]
    fn stream_manager_audio_only_keeps_all_subs() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.audio = vec!["2".to_string()];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();
        let answer = bridge.resolve_answer(
            "Choose the audio and subtitle tracks to keep",
            "multiple",
            false,
            true,
            "Group 1/1 • 1 files",
            &tracks,
        );
        assert_eq!(answer, "2,3,4");
    }

    #[test]
    fn stream_manager_empty_selection_keeps_all() {
        let _lock = api_test_guard();
        let api = Api::new();
        let bridge = bridge_for(&api, WebJobOptions::default());
        let tracks = probe_values();
        let answer = bridge.resolve_answer(
            "Choose the audio and subtitle tracks to keep",
            "multiple",
            false,
            true,
            "Group 1/1 • 1 files",
            &tracks,
        );
        assert_eq!(answer, "");
    }

    // --- set_default -----------------------------------------------------------

    #[test]
    fn set_default_resolves_single_prompts_from_singles() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.singles
            .insert("default_audio".to_string(), "jpn".to_string());
        sel.singles
            .insert("default_sub".to_string(), "3".to_string());
        sel.singles
            .insert("forced_sub".to_string(), "none".to_string());
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();
        let audio_tracks: Vec<Value> = tracks[0..2].to_vec();
        let sub_tracks: Vec<Value> = tracks[2..4].to_vec();

        let a = bridge.resolve_answer(
            "Choose the default audio track",
            "single",
            true,
            true,
            "Group 1/1 • 1 files",
            &audio_tracks,
        );
        assert_eq!(a, "1");
        let d = bridge.resolve_answer(
            "Choose the default subtitle track",
            "single",
            true,
            false,
            "Group 1/1 • 1 files",
            &sub_tracks,
        );
        assert_eq!(d, "3");
        // "none" resolves to empty => leave the flag untouched.
        let f = bridge.resolve_answer(
            "Choose the forced subtitle track",
            "single",
            true,
            false,
            "Group 1/1 • 1 files",
            &sub_tracks,
        );
        assert_eq!(f, "");
    }

    #[test]
    fn set_default_without_selection_leaves_prompts_empty() {
        let _lock = api_test_guard();
        let api = Api::new();
        let bridge = bridge_for(&api, WebJobOptions::default());
        let tracks = probe_values();
        let answer = bridge.resolve_answer(
            "Choose the default audio track",
            "single",
            true,
            true,
            "Group 1/1 • 1 files",
            &tracks[..2],
        );
        assert_eq!(answer, "");
    }

    #[test]
    fn set_default_skip_answers_s() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.skip = true;
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let answer = bridge.resolve_answer(
            "Choose the default audio track",
            "single",
            true,
            true,
            "Group 1/1 • 1 files",
            &probe_values()[..2],
        );
        assert_eq!(answer, "s");
    }

    // --- edit_metadata ----------------------------------------------------------

    #[test]
    fn edit_metadata_answers_prompts_in_selected_track_order() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.keep = vec!["4".to_string(), "1".to_string()];
        sel.metadata_edits = vec![
            MetadataEditSpec {
                track_id: Some(1),
                language: Some("ita".to_string()),
                name: Some("Italiano".to_string()),
            },
            MetadataEditSpec {
                track_id: Some(4),
                language: None,
                name: Some("Sub ITA".to_string()),
            },
        ];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();

        let selection = bridge.resolve_answer(
            "Select audio or subtitle tracks to edit metadata",
            "multiple",
            false,
            true,
            "Group 1/1 • 2 files",
            &tracks,
        );
        // Answer order is preserved for the metadata prompt sequence.
        assert_eq!(selection, "4,1");

        // Prompt order follows the selection answer: track 4 first, then 1.
        let m1 = bridge.resolve_answer(
            "Edit metadata for [ID: 4] SUB (ENG)",
            "metadata",
            true,
            false,
            "Group 1/1 • 2 files",
            &[],
        );
        assert_eq!(m1, r#"{"name":"Sub ITA"}"#);
        let m2 = bridge.resolve_answer(
            "Edit metadata for [ID: 1] AUDIO (JPN)",
            "metadata",
            true,
            false,
            "Group 1/1 • 2 files",
            &[],
        );
        assert_eq!(m2, r#"{"language":"ita","name":"Italiano"}"#);
        // No further edits pending.
        let m3 = bridge.resolve_answer(
            "Edit metadata for [ID: 2] AUDIO (ENG)",
            "metadata",
            true,
            false,
            "Group 1/1 • 2 files",
            &[],
        );
        assert_eq!(m3, "");
    }

    #[test]
    fn edit_metadata_empty_selection_prompts_all_tracks() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.metadata_edits = vec![MetadataEditSpec {
            track_id: Some(3),
            language: Some("ita".to_string()),
            name: None,
        }];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();
        let selection = bridge.resolve_answer(
            "Select audio or subtitle tracks to edit metadata",
            "multiple",
            false,
            true,
            "Group 1/1 • 2 files",
            &tracks,
        );
        assert_eq!(selection, "");
        // All four tracks are prompted in payload order; only track 3 has an edit.
        for id in [1, 2, 3, 4] {
            let m = bridge.resolve_answer(
                &format!("Edit metadata for [ID: {}] x", id),
                "metadata",
                true,
                false,
                "Group 1/1 • 2 files",
                &[],
            );
            if id == 3 {
                assert_eq!(m, r#"{"language":"ita"}"#);
            } else {
                assert_eq!(m, "");
            }
        }
    }

    #[test]
    fn edit_metadata_end_to_end_through_request_input() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.keep = vec!["1".to_string()];
        sel.metadata_edits = vec![MetadataEditSpec {
            track_id: Some(1),
            language: Some("ita".to_string()),
            name: Some("Italiano".to_string()),
        }];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );

        let selection = ask_via_api(
            &api,
            bridge.clone(),
            "Select audio or subtitle tracks to edit metadata",
            AskOptions {
                tracks: probe_tracks(),
                kind: "multiple".to_string(),
                allow_empty: false,
                allow_skip: true,
                context: Some("Group 1/1 • 2 files".to_string()),
                files: vec![],
            },
        );
        assert_eq!(selection, "1");

        let meta = ask_via_api(
            &api,
            bridge,
            "Edit metadata for [ID: 1] AUDIO (JPN)",
            AskOptions {
                tracks: vec![],
                kind: "metadata".to_string(),
                allow_empty: true,
                allow_skip: false,
                context: Some("Group 1/1 • 2 files".to_string()),
                files: vec![],
            },
        );
        assert_eq!(meta, r#"{"language":"ita","name":"Italiano"}"#);
    }

    // --- injection (booleans + opus) -------------------------------------------

    #[test]
    fn injection_booleans_and_opus_defaults() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.booleans.insert("keep_target_audio".to_string(), false);
        sel.booleans.insert("import_audio".to_string(), true);
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                opus_mode: Some("prompt".to_string()),
                ..Default::default()
            },
        );

        // Injection setup prompts carry no group context -> group 0 fallback.
        assert_eq!(
            bridge.resolve_answer(
                "Keep original audio from the target?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "n"
        );
        assert_eq!(
            bridge.resolve_answer(
                "Import audio from the source?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "y"
        );
        // Unconfigured confirms default to yes.
        assert_eq!(
            bridge.resolve_answer(
                "Keep original subtitles from the target?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "y"
        );
        // Opus prompt without an explicit boolean follows opus_mode.
        assert_eq!(
            bridge.resolve_answer(
                "Convert injected audio to Opus (128k, stereo downmix)?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "n"
        );
    }

    #[test]
    fn injection_opus_always_and_boolean_override() {
        let _lock = api_test_guard();
        let api = Api::new();
        let bridge_always = bridge_for(
            &api,
            WebJobOptions {
                opus_mode: Some("always".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(
            bridge_always.resolve_answer(
                "Convert kept audio tracks to Opus (128k, stereo downmix)?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "y"
        );

        let mut sel = GroupTrackSelection::default();
        sel.booleans.insert("opus".to_string(), false);
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge_override = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                opus_mode: Some("always".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(
            bridge_override.resolve_answer(
                "Convert merged audio tracks to Opus (128k, stereo downmix)?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "n"
        );
    }

    // --- custom_merge (folder A/B selections) -----------------------------------

    #[test]
    fn custom_merge_resolves_folder_a_and_b_selections() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.folder_a_audio = vec!["jpn".to_string()];
        sel.folder_a_subs = vec!["all".to_string()];
        sel.folder_b_audio = vec!["2".to_string()];
        sel.folder_b_subs = vec!["none".to_string()];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();
        let ctx = "Batch 1/1 / 2 pairs";

        let aa = bridge.resolve_answer(
            "Choose audio tracks from Folder A",
            "multiple",
            false,
            false,
            ctx,
            &tracks[..2],
        );
        assert_eq!(aa, "1");
        let as_ = bridge.resolve_answer(
            "Choose subtitle tracks from Folder A",
            "multiple",
            false,
            false,
            ctx,
            &tracks[2..],
        );
        assert_eq!(as_, "3,4");
        let ba = bridge.resolve_answer(
            "Choose audio tracks from Folder B",
            "multiple",
            false,
            false,
            ctx,
            &tracks[..2],
        );
        assert_eq!(ba, "2");
        // "none" resolves to "n" (multiple) => keep nothing from Folder B subs.
        let bs = bridge.resolve_answer(
            "Choose subtitle tracks from Folder B",
            "multiple",
            false,
            false,
            ctx,
            &tracks[2..],
        );
        assert_eq!(bs, "n");
    }

    // --- internal_sync (singles + booleans) -------------------------------------

    #[test]
    fn internal_sync_resolves_reference_and_target_singles() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.booleans.insert("sync_audio".to_string(), true);
        sel.booleans.insert("sync_subs".to_string(), false);
        sel.singles.insert("ref_audio".to_string(), "1".to_string());
        sel.singles
            .insert("target_audio".to_string(), "eng".to_string());
        sel.singles
            .insert("target_sub".to_string(), "4".to_string());
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        let tracks = probe_values();

        assert_eq!(
            bridge.resolve_answer(
                "Synchronize an audio track?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "y"
        );
        assert_eq!(
            bridge.resolve_answer(
                "Synchronize a subtitle track?",
                "confirm",
                false,
                false,
                "",
                &[]
            ),
            "n"
        );
        assert_eq!(
            bridge.resolve_answer(
                "Select REFERENCE Audio Track (in sync with video)",
                "single",
                false,
                false,
                "Batch 1/2",
                &tracks[..2],
            ),
            "1"
        );
        // Language spec resolved against the audio tracks only.
        assert_eq!(
            bridge.resolve_answer(
                "Select TARGET Audio Track to synchronize",
                "single",
                false,
                false,
                "Batch 1/2",
                &tracks[..2],
            ),
            "2"
        );
        assert_eq!(
            bridge.resolve_answer(
                "Select TARGET Subtitle Track to synchronize",
                "single",
                false,
                false,
                "Batch 1/2",
                &tracks[2..],
            ),
            "4"
        );
    }

    #[test]
    fn internal_sync_unknown_spec_falls_back_to_first_track() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut sel = GroupTrackSelection::default();
        sel.singles
            .insert("ref_audio".to_string(), "zzz-not-a-track".to_string());
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let bridge = bridge_for(
            &api,
            WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
        );
        // An unresolvable spec must degrade to the first available track
        // instead of looping or failing: `select_track_interactive` retries
        // forever on empty answers, so the bridge never returns one when the
        // prompt disallows empty.
        let answer = bridge.resolve_answer(
            "Select REFERENCE Audio Track (in sync with video)",
            "single",
            false,
            false,
            "Batch 1/1",
            &probe_values()[..2],
        );
        assert_eq!(answer, "1");
    }

    // --- sync_preview -------------------------------------------------------------

    #[test]
    fn sync_preview_auto_confirms_with_context_delays() {
        let _lock = api_test_guard();
        let api = Api::new();
        let bridge = bridge_for(&api, WebJobOptions::default());
        let ctx = json!({
            "filename": "ep.mkv",
            "audio_delay_ms": 1500,
            "sub_delay_ms": -300,
        })
        .to_string();
        let answer = bridge.resolve_answer(
            "Verify subtitle sync for ep.mkv",
            "sync_preview",
            false,
            false,
            &ctx,
            &[],
        );
        assert_eq!(
            answer,
            r#"{"action":"confirm","audio_delay_ms":1500,"sub_delay_ms":-300}"#
        );
        // Non-JSON context degrades to zero delays.
        let answer2 = bridge.resolve_answer(
            "Verify subtitle sync for ep.mkv",
            "sync_preview",
            false,
            false,
            "not json",
            &[],
        );
        assert_eq!(
            answer2,
            r#"{"action":"confirm","audio_delay_ms":0,"sub_delay_ms":0}"#
        );
    }

    // --- matcher ------------------------------------------------------------------

    #[test]
    fn matcher_uses_explicit_pairs() {
        let _lock = api_test_guard();
        let api = Api::new();
        let mut opts = WebJobOptions::default();
        opts.pairs = vec![
            ("/media/two.mkv".to_string(), "/media/src2.mkv".to_string()),
            ("/media/one.mkv".to_string(), "/media/src1.mkv".to_string()),
        ];
        let bridge = bridge_for(&api, opts.clone());
        api.set_bridge(Some(bridge));

        let targets = vec!["/media/one.mkv".to_string(), "/media/two.mkv".to_string()];
        let sources = vec!["/media/src1.mkv".to_string(), "/media/src2.mkv".to_string()];
        let result = api
            .request_matcher(targets, sources, None::<fn(Vec<String>)>)
            .unwrap();
        assert_eq!(result, opts.pairs);
    }

    #[test]
    fn matcher_falls_back_to_one_to_one_pairs() {
        let _lock = api_test_guard();
        let api = Api::new();
        let bridge = bridge_for(&api, WebJobOptions::default());
        api.set_bridge(Some(bridge));

        let targets = vec!["/media/one.mkv".to_string(), "/media/two.mkv".to_string()];
        let sources = vec!["/media/src1.mkv".to_string(), "/media/src2.mkv".to_string()];
        let result = api
            .request_matcher(targets, sources, None::<fn(Vec<String>)>)
            .unwrap();
        assert_eq!(
            result,
            vec![
                ("/media/one.mkv".to_string(), "/media/src1.mkv".to_string()),
                ("/media/two.mkv".to_string(), "/media/src2.mkv".to_string()),
            ]
        );
    }
}
