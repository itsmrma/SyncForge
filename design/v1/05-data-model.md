# Data Model

[<- Architecture and Components](04-architecture.md)

**Document:** `design/v1/05-data-model.md` (DM) · **Answers:** *which data does the system handle, and who owns them?*

---

## 1. Conceptual Data Model (ER Diagram)

```mermaid
erDiagram
    USER_CONFIG ||--o| RUNTIME_CONFIG : "provides defaults for"
    TASK_EXECUTION ||--|| RUNTIME_CONFIG : "reads"
    TASK_EXECUTION ||--o| REPEAT_STATE : "updates"
    MEDIA_FILE ||--|{ TRACK : "contains"
    WORKFLOW_SCRIPT ||--|{ WORKFLOW_JOB : "defines"
    WORKFLOW_JOB ||--|| TASK_EXECUTION : "runs as"

    USER_CONFIG {
        string config_path PK
        string opensubtitles_api_key
        string opensubtitles_user_token
        string default_output_dir
        string opus_mode
        int opus_bitrate "kbps"
        bool opus_downmix
    }
    RUNTIME_CONFIG {
        int max_offset_seconds "s"
        bool enable_max_offset
        bool auto_sync_audio
        bool auto_sync_subs
        string opus_mode "off, always, prompt"
        int opus_bitrate "kbps"
        bool opus_downmix
        string default_output_dir
        bool preview_mpv
    }
    MEDIA_FILE {
        string filepath PK
        int size "bytes"
        int modified_ns "ns"
        bool has_attachments
    }
    TRACK {
        int id PK
        string filepath FK
        string track_type "video, audio, subtitles"
        string codec
        string language
        bool default_track
        bool forced_track
    }
    TASK_EXECUTION {
        string module_name
        string status "ok, warning, cancelled, error, busy"
        int outputs
        int warnings
        bool cancel_event
    }
    REPEAT_STATE {
        string last_run_module
        bool is_repeating
        int current_directory_index
        bool repeat_matcher_order
    }
    TOOL_STATUS {
        string name PK
        bool found
        string path
    }
    WORKFLOW_SCRIPT {
        string file_path PK
    }
    WORKFLOW_JOB {
        string module
        string video
        string sub
        string output
        bool yes
    }
```

---

## 2. Data Dictionary

### 2.1 `RuntimeConfig` (`src-tauri/src/core/config.rs`)

| Attribute | Type | Unit | Values / constraints | Required | Meaning |
|---|---|---|---|---|---|
| `max_offset_seconds` | integer (`i64`) | s | `> 0` when `enable_max_offset` is `true` (default `1`) | yes | Maximum `ffsubsync` subtitle offset window |
| `enable_max_offset` | boolean | - | `true` / `false` (default `false`) | yes | Whether `max_offset_seconds` is enforced |
| `auto_sync_audio` | boolean | - | `true` / `false` (default `true`) | yes | Enable automatic waveform audio delay sync (`injection`, `internal_sync`) |
| `auto_sync_subs` | boolean | - | `true` / `false` (default `true`) | yes | Enable automatic `ffsubsync` alignment |
| `opus_mode` | string | - | `"off"`, `"always"`, `"prompt"` (default `"off"`) | yes | Audio-to-Opus conversion policy |
| `opus_bitrate` | integer (`u32`) | kbps | Positive integer, typically `64..320` (default `128`) | yes | Target Opus bitrate |
| `opus_downmix` | boolean | - | `true` / `false` (default `true`) | yes | Downmix converted audio to 2.0 stereo |
| `default_output_dir` | string (optional) | - | Valid directory path or `null` | no | Fallback output directory |
| `preview_mpv` | boolean | - | `true` / `false` (default `false`) | yes | Launch `mpv` preview before muxing |

### 2.2 `PathsInput` and `RunResult` (`src-tauri/src/ui/backend.rs`)

| Entity | Attribute | Type | Unit | Values / constraints | Required | Meaning |
|---|---|---|---|---|---|---|
| `PathsInput` | `video` | string | - | File or directory path | no | Target/primary video input path |
| `PathsInput` | `sub` | string | - | File or directory path | no | Source video or subtitle input path |
| `PathsInput` | `output` | string | - | Directory path | no | Destination output directory |
| `RunResult` | `status` | string | - | `"ok"`, `"warning"`, `"cancelled"`, `"error"`, `"busy"` | yes | Terminal outcome of `run_module` |
| `RunResult` | `message` | string (optional) | - | Human-readable summary or error detail | no | Status message logged to terminal |
| `RunResult` | `output_dir` | string (optional) | - | Resolved output folder path | no | Folder opened by "Show in folder" |

### 2.3 `MkvMetadata`, `Track`, `TrackProperties`, and `CacheKey` (`src-tauri/src/core/mkv_tools.rs`)

| Entity | Attribute | Type | Unit | Values / constraints | Required | Meaning |
|---|---|---|---|---|---|---|
| `CacheKey` | `filepath` | string | - | Normalized filesystem path | yes | Part of composite cache key |
| `CacheKey` | `size` | integer (`u64`) | bytes | `>= 0` | yes | File size at inspection time |
| `CacheKey` | `modified_ns` | integer (`u128`) | ns | Unix epoch nanoseconds | yes | Modification timestamp for cache invalidation |
| `MkvMetadata` | `tracks` | list of `Track` | - | Non-null list | yes | Streams reported by `mkvmerge -J` |
| `MkvMetadata` | `attachments` | list of JSON values | - | Non-null list | yes | Embedded fonts and attachments |
| `Track` | `id` | integer (`i64`) | - | `>= 0` | yes | MKVToolNix track ID |
| `Track` | `track_type` | string | - | `"video"`, `"audio"`, `"subtitles"` (JSON key `"type"`) | yes | Stream category |
| `Track` | `codec` | string (optional) | - | Codec name | no | Human-readable codec string |
| `TrackProperties` | `language` | string (optional) | - | ISO 639-2/B code (e.g. `eng`, `ita`, `jpn`) | no | Track language tag |
| `TrackProperties` | `track_name` | string (optional) | - | Free text | no | Track title |
| `TrackProperties` | `default_track` | boolean (optional) | - | `true` / `false` | no | Matroska Default flag |
| `TrackProperties` | `forced_track` | boolean (optional) | - | `true` / `false` | no | Matroska Forced flag |
| `TrackProperties` | `codec_id` | string (optional) | - | MKV CodecID (e.g. `S_TEXT/ASS`) | no | Used to determine subtitle extension and syncability |

### 2.4 `TaskProgress`, `ToolStatus`, and `CliRunOptions`

| Entity | Attribute | Type | Unit | Values / constraints | Required | Meaning |
|---|---|---|---|---|---|---|
| `TaskProgress` | `outputs` | `AtomicUsize` | count | `>= 0` | yes | Completed output files in active task |
| `TaskProgress` | `warnings` | `AtomicUsize` | count | `>= 0` | yes | Non-fatal warnings recorded in active task |
| `TaskProgress` | `cancel_event` | `AtomicBool` | - | `true` / `false` | yes | Cooperative cancellation flag |
| `ToolStatus` | `name` | string | - | `mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, `mpv` | yes | External binary identifier |
| `ToolStatus` | `found` | boolean | - | `true` / `false` | yes | Whether binary resolved on disk |
| `ToolStatus` | `path` | string (optional) | - | Resolved file path or `null` | no | Full path shown in UI/CLI |
| `CliRunOptions` | `module` | string | - | Normalized module ID | yes | Target module (`stream_manager`, etc.) |
| `CliRunOptions` | `yes` | boolean | - | `true` / `false` | yes | Unattended non-interactive mode |
| `CliRunOptions` | `json_output` | boolean | - | `true` / `false` | yes | Emit structured JSON result to stdout |
| `CliRunOptions` | `pairs` | list of `(string, string)` | - | Explicit `(target, source)` pairs | no | Overrides automatic batch pairing |

---

## 3. Data Ownership

- **User configuration (`config.json`)**: Owned by the local user across GUI (`save_settings`), CLI (`syncforge-cli config`), and MCP (`syncforge_configure_opensubtitles`). Persisted on disk; never stored inside the repository.
- **Runtime execution state (`ApiInner`: `run_lock`, `active_task`, `repeat_state`, `METADATA_CACHE`)**: Owned exclusively in memory by the Rust backend process for the lifetime of the app or CLI run.
- **Media files and `.syncforge-part-<uuid>.mkv` staging files**: Owned by the local filesystem; SyncForge only publishes a final `.mkv` atomically after `mkvmerge` succeeds and never deletes user source files.

---

## 4. Files Read and Written

### 4.1 User Configuration (`config.json`)

- **Path**: `~/.config/syncforge/config.json` (Linux/macOS) or `%APPDATA%\syncforge\config.json` (Windows).
- **Read/Written by**: `load_user_config()` / `save_user_config()` (`src-tauri/src/core/config.rs`) and `mcp/opensubtitles.js`.

```json
{
  "default_output_dir": "/media/output",
  "opus_mode": "off",
  "opus_bitrate": 128,
  "opus_downmix": true,
  "opensubtitles_api_key": "<user-supplied-key>"
}
```

### 4.2 Staged MKV Output (`.syncforge-part-<uuid>.mkv`)

- **Path**: `<output_dir>/.syncforge-part-<uuid_simple>.mkv` during `mkvmerge` execution.
- **Rule**: Renamed atomically to `<output_dir>/<target_name>.mkv` only on exit status `0` or `1` and non-cancelled state; deleted immediately on error or cancellation.

### 4.3 Declarative Workflow Script (`workflow.json`)

- **Read by**: `syncforge-cli script <FILE.json>` (`parse_script_jobs()` in `src-tauri/src/cli.rs`).

```json
{
  "jobs": [
    {
      "module": "injection",
      "video": "/media/target",
      "sub": "/media/source",
      "output": "/media/out",
      "import_audio": true,
      "import_subs": true,
      "yes": true
    }
  ]
}
```
