# Communication Contracts

[<- Data Model](05-data-model.md)

**Document:** `design/v1/06-contracts.md` (CTR) · **Answers:** *exactly how do the Desktop GUI, Headless CLI, and MCP Server communicate?*

---

## Summary of Contracts

| ID | Interface | Contract | Caller / Producer | Receiver / Consumer |
|---|---|---|---|---|
| [C-01](#13-c-01---run-module) | Tauri v2 IPC | Execute a processing module | Desktop GUI | Rust Backend (`run_module`) |
| [C-02](#14-c-02---stop-active-task) | Tauri v2 IPC | Request cooperative cancellation | Desktop GUI | Rust Backend (`stop_task`) |
| [C-03](#15-c-03---interactive-input-and-matcher-callbacks) | Tauri v2 IPC + Window eval | Prompt for tracks or batch pairing | Rust Backend ↔ Desktop GUI | Desktop GUI ↔ Rust Backend |
| [C-04](#16-c-04---inspect-media) | Tauri v2 IPC | Inspect MKV tracks or folder summary | Desktop GUI | Rust Backend (`inspect_media`) |
| [C-05](#17-c-05---preview-sync-in-mpv) | Tauri v2 IPC | Launch `mpv` with offset flags | Desktop GUI | Rust Backend (`preview_sync_mpv`) |
| [C-06](#18-c-06---settings-and-external-tools) | Tauri v2 IPC | Load/save `config.json` and check CLI tools | Desktop GUI | Rust Backend |
| [C-07](#19-c-07---signed-application-updates) | Tauri v2 IPC + Channel | Check, download, and install signed updates | Desktop GUI | Rust Updater (`updater.rs`) |
| [C-08](#23-c-08---cli-run-module) | CLI | `syncforge-cli run <MODULE>` | Shell / Script / User | `syncforge-cli` |
| [C-09](#24-c-09---cli-workflow-script) | CLI | `syncforge-cli script <FILE.json>` | Shell / CI / User | `syncforge-cli` |
| [C-10](#25-c-10---cli-diagnostics-and-config) | CLI | `inspect`, `delay`, `preview`, `tools`, `modules`, `config` | Shell / User | `syncforge-cli` |
| [C-11](#33-c-11---mcp-inspection-and-diagnostic-tools) | MCP Stdio | Inspection, delay, matching, and preview tools | AI Agent Client | `syncforge-mcp` |
| [C-12](#34-c-12---mcp-media-processing-and-batch-tools) | MCP Stdio | Track filtering, flagging, sync, merge, Opus, batch tools | AI Agent Client | `syncforge-mcp` |
| [C-13](#35-c-13---mcp-opensubtitles-tools) | MCP Stdio | Online subtitle search, download, auto-sync, config | AI Agent Client | `syncforge-mcp` |
| [C-14](#36-c-14---mcp-resources-and-prompts) | MCP Stdio | Read-only resources and prompt templates | AI Agent Client | `syncforge-mcp` |

---

## 1. Tauri v2 Desktop IPC Contracts (WebView <-> Rust Backend)

### 1.1 Protocol Specifications

| Item | Value |
|---|---|
| Transport | Tauri v2 `invoke` RPC (JSON payloads) and `Channel<Value>` streaming (`download_update`); Playwright test fallback via `window.pywebview.api` in `web/src/bridge.js` |
| Backend push callbacks | `TauriWindowBridge` evaluates `window.frontend_api.<fn>(...)` for `append_terminal`, `ask_input`, `ask_matcher`, `cancel_requests`, `update_progress` |
| Concurrency | `run_module` acquires `ApiInner.run_lock`; concurrent calls return `RunResult { status: "busy" }` without interrupting the active task |
| Error format | Rust `Result<T, String>` rejects the JS `invoke()` promise with a readable `String`; `run_module` returns structured `RunResult` for task outcomes |

### 1.2 DTOs

Shared DTOs (`PathsInput`, `RunResult`, `Track`, `ToolStatus`) are defined in [DM.2](05-data-model.md#2-data-dictionary).

### 1.3 C-01 - Run Module

- **Command:** `run_module(module_name: String, settings: Value, paths: Option<PathsInput>, repeat: Option<bool>) -> Result<RunResult, String>`
- **Requirements:** FR-01..FR-08, FR-11

```json
{
  "moduleName": "injection",
  "settings": { "auto_audio": true, "auto_subs": true, "enable_max_offset": false, "opus_mode": "off" },
  "paths": { "video": "/media/target", "sub": "/media/source", "output": "/media/out" },
  "repeat": false
}
```

**Response (`RunResult`):**
```json
{ "status": "ok", "message": "Task completed. 3 file(s) processed.", "output_dir": "/media/out" }
```

**Validation & error cases:**
- Another task or `install_update` holds `run_lock`: returns `{ "status": "busy", "message": "A task is already running." }`.
- `repeat: true` with no previous run: returns `{ "status": "error", "message": "There is no previous task to repeat." }`.
- Unknown `module_name`: returns `{ "status": "error", "message": "Unknown module." }`.
- `enable_max_offset: true` with non-positive or non-integer `max_offset`: returns `{ "status": "error", "message": "Max offset must be a positive whole number." }`.

### 1.4 C-02 - Stop Active Task

- **Command:** `stop_task() -> Value`
- **Requirements:** FR-10
- **Responses:** `{ "status": "stopping" }` when `active_task` is present (sets `cancel_event`, wakes pending `input_events` / `matcher_events`, calls `bridge.cancel_requests()`); `{ "status": "idle" }` otherwise.

### 1.5 C-03 - Interactive Input and Matcher Callbacks

- **Backend -> Frontend:** `window.frontend_api.ask_input(payload, callback_id)` and `window.frontend_api.ask_matcher(targets, sources, callback_id)`
- **Frontend -> Backend:** `resolve_input(callback_id: String, result: Option<String>)` and `resolve_matcher(callback_id: String, res: Vec<(String, String)>, source_order: Option<Vec<String>>)`
- **Cancellation:** `window.frontend_api.cancel_requests()` closes open dialogs when a task stops or the window is destroyed (`WindowEvent::Destroyed`).
- **Requirements:** FR-09, FR-10

### 1.6 C-04 - Inspect Media

- **Command:** `inspect_media(path: String) -> Result<Value, String>`
- **Requirements:** FR-09, QR-01
- **Behavior:** Empty or non-existent path returns `null`. Directory returns `{ kind: "folder", name, video_count, sub_count, tracks }`. File returns `{ kind: "file", name, container, size_bytes, tracks, has_attachments }` using cached `mkv_tools` metadata for `.mkv`.

### 1.7 C-05 - Preview Sync in `mpv`

- **Command:** `preview_sync_mpv(target, audio_file, audio_delay_ms, sub_file, sub_delay_ms, start_time) -> Result<Value, String>`
- **Requirements:** FR-05, FR-07
- **Response:** `{ "status": "ok", "cmd": ["mpv", ...] }`, or `Err(String)` if `mpv` is unavailable or fails to spawn.

### 1.8 C-06 - Settings and External Tools

- **Commands:** `load_settings() -> Value`, `save_settings(settings: Value) -> Result<(), String>`, `check_external_tools() -> HashMap<String, ToolStatus>`
- **Requirements:** FR-14, QR-03

### 1.9 C-07 - Signed Application Updates

- **Commands:** `updater_info() -> Value`, `download_update(on_progress: Channel<Value>) -> Result<Value, String>`, `install_update() -> Result<(), String>`
- **Requirements:** FR-11, FR-14, QR-03
- **Validation & error cases:**
  - Non-release or unsupported package (e.g. dev build, Windows portable, standalone Linux binary): returns error requiring Windows installer, macOS `.app`, or Linux AppImage.
  - Non-HTTPS `download_url` in update manifest: rejected with `"The update download URL must use HTTPS."`.
  - `install_update` invoked while `run_lock` is held: rejected with `"Wait for the current media task to finish before restarting."`.

---

## 2. Headless CLI & JSON Workflow Script Contracts

### 2.1 Protocol Specifications

| Item | Value |
|---|---|
| Binaries | Standalone `syncforge-cli` (`--no-default-features`) and automatic CLI dispatch in `SyncForge` (`main.rs`) |
| Exit codes | `0` for `"ok"` or `"warning"`; non-zero (`1` or `2`) for `"error"`, `"cancelled"`, `"busy"`, or invalid arguments |
| Stream separation | With `--json`, structured JSON is printed to `stdout` while live subprocess logs route to `stderr` (`set_log_to_stderr(true)`) |
| Track selector grammar | Numeric IDs (`1,2`), ISO language codes (`ita,eng,jpn`), inline type prefixes (`a:jpn,s:ita,v:0`), `all` (`*`), `none` (`n`), `skip` (`s`) |

### 2.2 DTOs

`CliRunOptions` is defined in [DM.2](05-data-model.md#24-taskprogress-toolstatus-and-clirunoptions), and the workflow script JSON format in [DM.4](05-data-model.md#43-declarative-workflow-script-workflowjson).

### 2.3 C-08 - CLI Run Module

- **Syntax:** `syncforge-cli [run] <MODULE> -v <VIDEO> [-s <SUB>] [-o <OUT>] [OPTIONS] [-y] [--json]`
- **Modules & Aliases:** `stream_manager` (`filter`, `remove-tracks`, `stream`), `set_default` (`flags`, `default-flags`, `default`), `sync_subs` (`subs`, `sub-sync`), `sync_subs_mkv` (`subs-mkv`, `extract-subs`), `injection` (`wavesync`, `inject`), `custom_merge` (`merge`, `direct-merge`), `internal_sync` (`self-sync`, `inplace-sync`).
- **Requirements:** FR-01..FR-08, FR-12

### 2.4 C-09 - CLI Workflow Script

- **Syntax:** `syncforge-cli script <FILE.json> [--json]`
- **Behavior:** Parses `{ "jobs": [...] }` (or single job object), executes each `CliRunOptions` sequentially, stops on failure, and returns aggregate exit code.
- **Requirements:** FR-12

### 2.5 C-10 - CLI Diagnostics and Config

- **Subcommands:** `inspect <PATH> [--json]`, `delay <REF> <TGT> [--start <TS>] [--duration <DUR>] [--json]`, `preview --target <VIDEO> [...]`, `tools [--json]`, `modules [--json]`, `config [show|path|set|reset]`
- **Requirements:** FR-12, FR-14

---

## 3. MCP Stdio Server Contracts (AI Agent Client <-> `mcp/index.js`)

### 3.1 Protocol Specifications

| Item | Value |
|---|---|
| Transport | Model Context Protocol JSON-RPC 2.0 over `StdioServerTransport` (`mcp/index.js`) |
| Server identity | `name: "syncforge-mcp"`, version from `mcp/version.js` |
| Diagnostic logging | Startup and fatal logs written strictly to `stderr`; `stdout` reserved for JSON-RPC frames |
| Error format | `{ isError: true, content: [{ type: "text", text: "SyncForge Error: <message>" }] }` |

### 3.2 DTOs

Tool arguments are validated against JSON Schemas in `mcp/tools.js`. Tool responses return MCP `content: [{ type: "text", text: ... }]`.

### 3.3 C-11 - MCP Inspection and Diagnostic Tools

- **Tools (`6`):** `syncforge_check_dependencies`, `syncforge_inspect_media`, `syncforge_calculate_audio_delay`, `syncforge_list_modules`, `syncforge_match_episodes`, `syncforge_preview_mpv`.
- **Requirements:** FR-13, FR-14

### 3.4 C-12 - MCP Media Processing and Batch Tools

- **Tools (`10`):** `syncforge_filter_and_clean_tracks`, `syncforge_set_track_flags`, `syncforge_sync_subtitles`, `syncforge_sync_subs_from_mkv`, `syncforge_wavesync_injection`, `syncforge_merge_tracks`, `syncforge_extract_track`, `syncforge_extract_attachments`, `syncforge_convert_audio_opus`, `syncforge_run_batch` (accepts all 7 `module_id` values).
- **Requirements:** FR-01..FR-07, FR-13

### 3.5 C-13 - MCP OpenSubtitles Tools

- **Tools (`4`):** `syncforge_search_subtitles_online`, `syncforge_download_subtitle_online`, `syncforge_auto_fetch_and_sync_subtitle`, `syncforge_configure_opensubtitles`.
- **Requirements:** FR-13, QR-03, CON-05

### 3.6 C-14 - MCP Resources and Prompts

- **Resources (`3`):** `syncforge://modules`, `syncforge://config`, `syncforge://status`.
- **Prompts (`3`):** `inspect_and_clean_mkv`, `sync_and_embed_subtitles`, `waveform_audio_sync`.
- **Requirements:** FR-13
