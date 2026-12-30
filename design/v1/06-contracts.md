# Communication Contracts

[<- Data Model](05-data-model.md)

**Document:** `design/v1/06-contracts.md` (CTR) · **Answers:** *exactly how do the Desktop GUI, Headless CLI, and Self-Hosted Mobile Web App communicate with the backend and external services?*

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
| [C-11](#26-c-11---cli-standalone-media-utilities) | CLI | `extract`, `convert-opus`, `sync-sub`, `match` | Shell / Script / User | `syncforge-cli` |
| [C-12](#27-c-12---cli-opensubtitles-integration) | CLI + HTTPS | `opensubtitles search|download|auto-sync|hash|config` | Shell / User | `syncforge-cli` -> OpenSubtitles REST API v1 |
| [C-13](#33-c-13---web-rest-and-event-contract) | HTTP REST + WebSocket | PWA job lifecycle, browsing, inspection, naming, settings, presets | `web-mobile/` PWA | `syncforge-web` (`web/routes.rs`) |
| [C-14](#34-c-14---mount-sandbox-and-auth-cookie-contract) | HTTP middleware + sandbox | Path confinement to mount roots and optional session-cookie auth | `syncforge-web` routes | Sandbox (`web/sandbox.rs`) + `AuthManager` (`web/auth.rs`) |
| [C-15](#35-c-15---radarr-and-sonarr-naming-and-collision-contract) | HTTP REST | Radarr/Sonarr-style naming preview and collision resolution | `web-mobile/` PWA wizard | Naming engine (`web/naming.rs`) |
| [C-16](#36-c-16---docker-container-env-and-health-contract) | Container env + healthcheck | `SYNCFORGE_*`/`PUID`/`PGID`/`UMASK` configuration and `/api/health` probe | Docker / Compose operator | `syncforge-web` process + container entrypoint |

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
- **Behavior:** Empty or non-existent path returns `null`. Directory returns `{ kind: "folder", name, video_count, sub_count, tracks }`. File returns `{ kind: "file", name, container, size_bytes, tracks, has_attachments, attachments_count, attachments }` using cached `mkv_tools` metadata for `.mkv`.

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
  - Non-release or unsupported package (e.g. dev build, Windows portable, Linux `.deb`/`.rpm` system package): returns error requiring Windows installer, macOS Apple Silicon `.app`, or Linux AppImage.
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

- **Subcommands:** `inspect <PATH> [--json]`, `delay <REF> <TGT> [--start <TS>] [--duration <DUR>] [--json]`, `preview --target <VIDEO> [--dry-run] [...]`, `tools [--json]`, `modules [--json]`, `config [show [--reveal]|path|get <KEY>|set <KEY> <VAL>|reset]`
- **Requirements:** FR-12, FR-14

### 2.6 C-11 - CLI Standalone Media Utilities

- **Subcommands:**
  - `extract track -v <MKV> --track <ID|LANG> -o <OUT_FILE> [--json]`
  - `extract attachments -v <MKV> -o <OUT_DIR> [--json]`
  - `convert-opus -i <INPUT> -o <OUT.opus> [--bitrate <KBPS>] [--downmix|--no-downmix] [--audio-index <N>] [--json]`
  - `sync-sub -v <VIDEO> -s <SUB> -o <OUT_SUB> [--max-offset <SEC>] [--json]`
  - `match -v <TARGET> -s <SOURCE> [--json]`
- **Requirements:** FR-13

### 2.7 C-12 - CLI OpenSubtitles Integration

- **Subcommands (`opensubtitles` / `osub`):**
  - `search [--query <Q>] [--file <VIDEO>] [--languages <LANGS>] [--imdb-id <ID>] [--tmdb-id <ID>] [--season <N>] [--episode <N>] [--type movie|episode|all] [--hearing-impaired include|exclude|only] [--order-by download_count|ratings|upload_date] [--page <N>] [--api-key <KEY>] [--token <TOKEN>] [--json]`
  - `download --file-id <ID> -o <PATH> [--format srt|vtt] [--api-key <KEY>] [--token <TOKEN>] [--json]`
  - `auto-sync -v <VIDEO> -o <OUT_SUB> [--languages <LANGS>] [--max-offset <SEC>] [--no-sync] [--api-key <KEY>] [--token <TOKEN>] [--json]`
  - `hash <FILE> [--json]`
  - `config [--api-key <KEY>] [--token <TOKEN>] [--json]`
- **Requirements:** FR-13, QR-03, CON-03, CON-05

---

## 3. Self-Hosted Web Server Contracts (Mobile PWA <-> `syncforge-web`)

### 3.1 Protocol Specifications

| Item | Value |
|---|---|
| Server | `syncforge-web` (axum + tokio, Cargo `web` feature), listening on `0.0.0.0:<SYNCFORGE_PORT>` (default `8080`) |
| URL layout | PWA bundle served under `SYNCFORGE_BASE_PATH` (default `/`); JSON API under `<base_path>/api/...`; events over `<base_path>/api/events` (WebSocket) |
| Payloads | JSON with `camelCase` fields for HTTP DTOs; WebSocket frames are tagged with `"type"` and carry `snake_case` payload fields (`queue_snapshot`, `job_updated`, `job_progress`, `job_log`). The OpenSubtitles proxy responses additionally emit `snake_case` aliases (`output_path`, `file_id`, ...) alongside the `camelCase` fields for client compatibility |
| Auth | When `SYNCFORGE_PASSWORD` is set, every `/api` route requires the `syncforge_session` cookie (see C-14); otherwise the server is open on the private network |
| Concurrency | `POST /api/jobs` enqueues into the sequential `JobQueue`; the worker runs exactly one `Api::run_module` task at a time, preserving the `run_lock` admission semantics (see C-01) |
| Error format | `400` with `{ "status": 400, "error": "<message>" }` for sandbox/validation failures, `401` with `{ "status": 401, "error": "authentication required" }` when auth is required and the session cookie is missing or invalid, `404`/`405`/`500` per Axum defaults |
| Reverse proxy | Honors `x-forwarded-proto` / `x-forwarded-port` headers to decide `Secure` cookie emission behind TLS-terminating proxies |

### 3.2 DTOs

Shared DTOs (`JobSpec`, `JobRecord`, `Preset`, `NamingOptions`, `NamingPreview`, `MountRoot`, `WebConfig`) are defined in [DM.2](05-data-model.md#2-data-dictionary) and [DM.4](05-data-model.md#4-files-read-and-written).

### 3.3 C-13 - Web REST and Event Contract

- **Endpoints** (all under `<base_path>/api`):
  - `GET /health` — liveness probe (used by the Docker healthcheck)
  - `GET /auth/status`, `POST /auth/login`, `POST /auth/logout` — session bootstrap (see C-14)
  - `GET /mounts` — list sandboxed mount roots
  - `GET /fs/list?path=...`, `POST /fs/mkdir` (`{ parent?, name }`), `POST /fs/delete-source` (`{ path, confirmed }`) — sandboxed browsing (see C-14)
  - `POST /inspect/analyze` (`{ path }`) — track/media analysis for the wizard
  - `POST /match` (`{ target, source, source_kind? }`) — episode pairing preview
  - `POST /naming/preview` — renamed output layout (see C-15)
  - `POST /subtitles/upload` — multipart subtitle upload into `<config_dir>/uploads` (extension- and size-limited; the legacy `<config_dir>/temp_uploads` directory is still accepted). Paths listed in `JobSpec.uploads` are removed once the job reaches a terminal state
  - `POST /opensubtitles/search`, `POST /opensubtitles/download` — server-side OpenSubtitles REST v1 proxy
  - `GET /jobs`, `POST /jobs` (`JobSpec`), `GET /jobs/{id}`, `POST /jobs/{id}/cancel` — queue lifecycle
  - `GET /events` — WebSocket event stream
  - `GET /settings`, `PUT /settings` — `config.json` in `SYNCFORGE_CONFIG_DIR`
  - `GET /presets`, `POST /presets`, `DELETE /presets/{id}` — named `JobSpec` presets
- **WebSocket events** (`{"type": ...}` frames pushed to every connected client):
  - `queue_snapshot` — `{ jobs: JobRecord[] }` on connect and after queue mutations
  - `job_updated` — `{ job: JobRecord }` on any status/log change
  - `job_progress` — `{ job_id, current_file, file_index, total_files, percent }`
  - `job_log` — `{ job_id, line }` (bounded to `MAX_LOG_LINES` = 500 per job)
- **Validation & error cases:** unknown module or paths outside the sandbox at enqueue time return `400`; cancelling a terminal job returns `400`; the PWA falls back to polling `GET /jobs` when the WebSocket cannot be established.
- **Requirements:** FR-15, FR-18, QR-06

### 3.4 C-14 - Mount Sandbox and Auth Cookie Contract

- **Sandbox:** every user-supplied path is canonicalized inside the configured mount roots (`SYNCFORGE_SOURCE_DIRS` source mounts + `SYNCFORGE_DEST_DIR` destination). Parent traversal (`..`), absolute paths outside the roots, and symlink escapes are rejected; symlinks resolving inside a root are allowed. Mount roots themselves can never be deleted.
- **Source cleanup:** `POST /fs/delete-source` deletes only files/directories inside source mounts, requires `confirmed: true`, and refuses destination-mount paths; writes are restricted to the destination mount and `SYNCFORGE_CONFIG_DIR`.
- **Auth cookie:** when `SYNCFORGE_PASSWORD` is non-empty, `POST /auth/login` (`{ password }`) verifies the password with a constant-time HMAC-SHA256 check and responds `Set-Cookie: syncforge_session=<exp_unix>.<hmac_hex>; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000` (plus `Secure` when the request is HTTPS-aware). The token embeds its Unix expiry and an HMAC-SHA256 signature over that expiry, keyed by a signing key deterministically derived from the password; verification is constant-time and enforces `now <= exp_unix`, so sessions survive restarts without server-side storage but expire on their own after 30 days. `POST /auth/logout` expires the cookie (`Max-Age=0`, emitted with `Secure` under the same TLS-aware conditions as the login cookie). Unauthenticated `/api` requests receive `401` with `{ "status": 401, "error": "authentication required" }`; `GET /auth/status` reports `{ authRequired, authenticated }`; a wrong password on login returns `401` with `{ "error": "invalid password" }`.
- **Requirements:** FR-16, FR-18

### 3.5 C-15 - Radarr and Sonarr Naming and Collision Contract

- **Request:** `POST /api/naming/preview` with the camelCase body `{ destCategory, files: string[], naming?: NamingOptions, collisionPolicy?: "overwrite" | "skip" | "suffix" }` (default policy `suffix`). All paths are sandbox-resolved; paths outside the destination/source mounts return `400`.
- **Response:** `NamingPreview { folderPath, folderExists, files: NamingFilePreview[], collisions }` where each `NamingFilePreview` carries `{ origPath, origName, outName, collision }`.
- **Layouts:** movies render as `<Title> (<Year>)/<Title> (<Year>)[ <QualityTags>].mkv` (year omitted when blank); series render as `<Title>/Season <SS>/<Title> - S<SS>E<EE>[ <QualityTags>].mkv` with zero-padded numbering, avoiding double-nesting when the category folder already ends with that season. `save_directly` skips the subfolder; `enabled: false` preserves original names.
- **Collisions:** `overwrite` replaces the target, `skip` leaves the existing file untouched, `suffix` appends a deterministic counter suffix ` (1)`, ` (2)`, ... before the file extension until the target path is free, so no existing file is ever silently replaced; applied moves use copy-then-rename atomicity.
- **Requirements:** FR-17

### 3.6 C-16 - Docker Container Env and Health Contract

- **Environment variables:**

| Variable | Default | Meaning |
|---|---|---|
| `SYNCFORGE_PORT` | `8080` | HTTP/WebSocket listen port |
| `SYNCFORGE_STATIC_DIR` | `/app/static` | Built `web-mobile/` PWA bundle directory |
| `SYNCFORGE_CONFIG_DIR` | `/config` | Persistent settings, `jobs.json`, `presets.json`, uploads |
| `SYNCFORGE_SOURCE_DIRS` | `/media/source` | Comma-separated read/browse source mount roots |
| `SYNCFORGE_DEST_DIR` | `/media/dest` | Destination mount root for outputs and renames |
| `SYNCFORGE_BASE_PATH` | `/` | Sub-path prefix behind a reverse proxy |
| `SYNCFORGE_PASSWORD` | unset | Enables session-cookie auth when non-empty |
| `PUID` / `PGID` / `UMASK` | `1000` / `1000` / `022` | Entrypoint privilege alignment |

- **Health:** `HEALTHCHECK` probes `GET http://127.0.0.1:${SYNCFORGE_PORT}${SYNCFORGE_BASE_PATH}/api/health` (the base path is normalized to a `/.../` prefix, so an empty or root base path probes `/api/health`) every 30 s (5 s timeout, 15 s start period, 3 retries).
- **Entrypoint:** runs as root when needed, applies `UMASK`, creates the `SYNCFORGE_CONFIG_DIR` (default `/config`) plus the media mount directories, aligns the `PUID`/`PGID` user and group (reusing an existing account for the UID as-is — its primary group is never mutated — and only creating the dedicated `syncforge` account when the UID is free), `chown`s the config directory, exports a writable `HOME` inside it, then drops privileges via `gosu` and execs `syncforge-web`; already-non-root containers skip the `gosu` hop and fall back to a writable `HOME` when the runtime set none. Graceful shutdown on `SIGINT`/`SIGTERM`.
- **Runtime image:** slim Debian base containing only the media tooling (`mkvtoolnix`, `ffmpeg`, `python3` + `ffsubsync` — compiled with temporary `build-essential`/`python3-dev` build dependencies that are purged in the same layer, `ca-certificates`, `curl`, `gosu`) — no GUI/WebKit libraries.
- **Requirements:** FR-15, FR-18, QR-06
