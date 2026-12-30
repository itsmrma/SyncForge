# Software Design

[<- Communication Contracts](06-contracts.md)

**Document:** `design/v1/07-software-design.md` (SWD) · **Answers:** *what is the static structure of the software, and how do its parts collaborate over time?*

---

## Diagram Conventions

Every UML class diagram in this document follows these rules:
- **Values** (`String`, `i64`, `bool`, `AtomicBool`, data structs) are written as **attributes** inside the class box.
- **Collaborating objects** are drawn as **associations** labeled with the attribute or role name.
- A filled diamond (`*--`, **composition**) denotes ownership/lifetime; a plain arrow (`-->`) denotes shared reference; a dashed arrow (`..>`) denotes usage/creation; `..|>` denotes trait implementation.
- External library types are marked `<<external library>>` and named in the accompanying text.
- Class, struct, trait, and method names match the Rust codebase verbatim.

---

## 1. UML Class Diagrams

### 1.1 Backend Orchestration and Bridge Layer

```mermaid
classDiagram
    class FrontendBridge {
        <<interface>>
        +append_terminal(text: str) None
        +ask_input(payload: Value, callback_id: str) bool
        +ask_matcher(targets: list, sources: list, callback_id: str) bool
        +cancel_requests() None
        +pick_folder() str
        +pick_file(label: str, extensions: list) str
        +update_progress(current_file: str, file_index: int, total_files: int, file_percent: float) None
        +clear_progress() None
    }
    class TauriWindowBridge {
        -app: AppHandle
    }
    class CliBridge {
        -options: CliRunOptions
        -log_to_stderr: bool
    }
    class Api {
        +inner: Arc~ApiInner~
        +run_module(module_name: str, settings: Value, paths: PathsInput, repeat: bool) RunResult
        +stop_task() Value
        +resolve_input(callback_id: str, result: str) None
        +resolve_matcher(callback_id: str, res: list, source_order: list) None
        +inspect_media(path: str) Value
        +preview_sync_mpv(target: str, audio_file: str, audio_delay_ms: int, sub_file: str, sub_delay_ms: int, start_time: str) Value
    }
    class ApiInner {
        +run_lock: Mutex~bool~
        +last_browsed_dir: Mutex~str~
        +input_events: Mutex~dict~
        +matcher_events: Mutex~dict~
    }
    class TaskProgress {
        +outputs: AtomicUsize
        +warnings: AtomicUsize
        +cancel_event: AtomicBool
        +cancel() None
        +is_cancelled() bool
        +check_cancelled() Result
    }
    class RepeatState {
        +last_run_module: str
        +last_directory_choices: list~str~
        +is_repeating: bool
        +current_directory_index: int
        +matcher_orders: list
        +repeat_matcher_order: bool
    }
    class PathsInput {
        +video: str
        +sub: str
        +output: str
    }
    class RunResult {
        +status: str
        +message: str
        +output_dir: str
    }
    class RuntimeConfig {
        +max_offset_seconds: int
        +enable_max_offset: bool
        +auto_sync_audio: bool
        +auto_sync_subs: bool
        +opus_mode: str
        +opus_bitrate: int
        +opus_downmix: bool
    }

    FrontendBridge <|.. TauriWindowBridge : implements
    FrontendBridge <|.. CliBridge : implements
    Api *-- ApiInner : inner
    ApiInner --> "0..1" TaskProgress : active_task
    ApiInner *-- RepeatState : repeat_state
    ApiInner --> "0..1" FrontendBridge : bridge
    Api ..> PathsInput : accepts
    Api ..> RunResult : returns
    Api ..> RuntimeConfig : configures
```

| Type | Source File | Responsibility | Requirements / Contracts |
|---|---|---|---|
| `Api`, `ApiInner`, `RepeatState` | `src-tauri/src/ui/backend.rs` | Single-task admission control, callback routing, Repeat Last, media inspection | FR-08, FR-09, FR-10, FR-11, C-01..C-05 |
| `FrontendBridge` | `src-tauri/src/ui/backend.rs` | UI/CLI abstraction trait decoupling orchestration from Tauri | FR-09, FR-12, QR-04, ADR-0003 |
| `TauriWindowBridge` | `src-tauri/src/lib.rs` | Desktop WebView `eval()` + `rfd` native dialog bridge (`gui` feature) | FR-09, FR-10, C-03 |
| `CliBridge` | `src-tauri/src/cli.rs` | Non-interactive `-y` / `stdin` bridge and CLI subcommand handlers for `syncforge-cli` | FR-12, FR-13, C-08, C-09, C-10, C-11, C-12 |
| `TaskProgress`, `TaskError` | `src-tauri/src/core/tasks.rs` | Thread-local cooperative cancellation and output/warning counters | FR-10, C-02 |
| `RuntimeConfig` | `src-tauri/src/core/config.rs` | Per-run configuration snapshot and `config.json` persistence | FR-08, C-06, ADR-0005 |
| `opensubtitles`, `matcher` | `src-tauri/src/core/{opensubtitles.rs, matcher.rs}` | OpenSubtitles REST v1 client (`moviehash`, search, download, auto-sync) and episode key matching | FR-13, C-11, C-12, ADR-0005 |

### 1.2 Media Core, Subprocess, and Updater Layer

In this layer, `FftPlanner` (`rustfft` crate) and `AppHandle` (`tauri` crate) are `<<external library>>` types.

```mermaid
classDiagram
    class MkvMetadata {
        +tracks: list~Track~
        +attachments: list~Value~
    }
    class Track {
        +id: int
        +track_type: str
        +codec: str
    }
    class TrackProperties {
        +language: str
        +track_name: str
        +default_track: bool
        +forced_track: bool
        +codec_id: str
    }
    class ToolStatus {
        +name: str
        +found: bool
        +path: str
    }
    class CompletedProcess {
        +cmd: list~str~
        +returncode: int
        +stdout: str
        +stderr: str
    }
    class AskOptions {
        +tracks: list~Track~
        +kind: str
        +allow_empty: bool
        +allow_skip: bool
        +context: str
    }
    class ProgressState {
        +current_file: str
        +file_index: int
        +total_files: int
        +file_percent: float
    }
    class PendingUpdate {
        -ready: Mutex~Update~
    }
    class InstallReservation
    class FftPlanner {
        <<external library>>
    }
    class AppHandle {
        <<external library>>
    }

    MkvMetadata *-- Track : tracks
    Track *-- "0..1" TrackProperties : properties
    AskOptions *-- Track : tracks
    InstallReservation --> "1" Api : reserves run_lock on
    PendingUpdate ..> AppHandle : downloads via
```

| Type | Source File | Responsibility | Requirements / Contracts |
|---|---|---|---|
| `MkvMetadata`, `Track`, `TrackProperties` | `src-tauri/src/core/mkv_tools.rs` | Parsed `mkvmerge -J` track/attachment model and bounded cache entries | FR-01..FR-07, QR-01, ADR-0004 |
| `ToolStatus`, `CompletedProcess` | `src-tauri/src/core/processes.rs` | Portable/PATH tool discovery and process-group execution output | FR-14, QR-04, C-06 |
| `AskOptions`, `ProgressState` | `src-tauri/src/core/utils.rs` | Prompt metadata, subprocess streaming, `.syncforge-part-*.mkv` staging | FR-09, FR-10, QR-02, ADR-0002 |
| `PendingUpdate`, `InstallReservation` | `src-tauri/src/updater.rs` | Signed HTTPS update download state and RAII `run_lock` reservation | FR-11, FR-14, QR-03, C-07, ADR-0006 |
| `FftPlanner` | `rustfft` crate | Forward and inverse FFT for audio waveform cross-correlation | FR-05, FR-07, QR-01, ADR-0001 |

### 1.3 Web Server, Queue, and Sandbox Layer

The `syncforge-web` binary (Cargo `web` feature) wires the shared `Api` to a headless HTTP/WebSocket surface. `WebJobBridge` implements `FrontendBridge` non-interactively, and the sequential `JobQueue` worker calls `Api::run_module` one job at a time, preserving the `run_lock` admission semantics of ADR-0006.

```mermaid
classDiagram
    class AppState {
        +config: Arc~WebConfig~
        +api: Api
        +queue: JobQueue
        +presets: PresetStore
        +auth: AuthManager
        +events_tx: broadcast
    }
    class WebConfig {
        +source_roots: list~MountRoot~
        +dest_root: MountRoot
        +config_dir: str
        +port: int
        +base_path: str
        +password: str
        +static_dir: str
    }
    class MountRoot {
        +id: str
        +label: str
        +kind: str
        +path: str
    }
    class JobQueue {
        +enqueue(spec: JobSpec) JobRecord
        +cancel(id: str) JobRecord
        +get(id: str) JobRecord
        +spawn_worker() None
    }
    class JobRecord {
        +id: str
        +spec: JobSpec
        +status: JobStatus
        +logs: list~str~
        +percent: float
    }
    class JobSpec {
        +module: str
        +video: str
        +sub: str
        +output: str
        +settings: Value
        +dest_category: str
        +naming: NamingOptions
        +collision_policy: CollisionPolicy
        +uploads: list~str~
    }
    class Preset {
        +name: str
        +spec: JobSpec
        +created_at: int
    }
    class PresetStore {
        +path: str
    }
    class WebJobOptions {
        +group_selections: dict
        +pairs: list
        +opus_mode: str
    }
    class GroupTrackSelection
    class MetadataEditSpec
    class WebJobBridge {
        -api: Api
        -options: WebJobOptions
        -job_id: str
    }
    class AuthManager {
        -password: str
        -signing_key: bytes
    }
    class NamingOptions {
        +enabled: bool
        +media_kind: str
        +season: int
    }
    class CollisionPolicy
    class NamingPreview {
        +folder_path: str
        +files: list
        +collisions: list
    }

    AppState *-- JobQueue
    AppState *-- PresetStore
    AppState *-- AuthManager
    AppState --> Api : orchestrates
    AppState ..> WebConfig
    WebConfig *-- "1..*" MountRoot : roots
    JobQueue *-- "0..*" JobRecord : jobs
    JobRecord *-- JobSpec : spec
    Preset *-- JobSpec : spec
    PresetStore ..> Preset : persists
    JobSpec *-- NamingOptions : naming
    JobSpec ..> CollisionPolicy : policy
    JobQueue ..> WebJobBridge : creates per job
    WebJobBridge ..|> FrontendBridge : implements
    WebJobBridge *-- WebJobOptions : options
    WebJobOptions *-- "0..*" GroupTrackSelection
    WebJobOptions *-- "0..*" MetadataEditSpec
    NamingOptions ..> NamingPreview : previews as
```

| Type | Source File | Responsibility | Requirements / Contracts |
|---|---|---|---|
| `AppState`, `build_router` | `src-tauri/src/web/routes.rs` | Axum router nested under `SYNCFORGE_BASE_PATH` + `/api`, auth middleware, JSON REST handlers, WebSocket event fan-out, per-route sandbox path resolution | FR-15, FR-18, QR-06, C-13, C-14, C-16 |
| `JobQueue`, `JobSpec`, `JobRecord`, `JobStatus`, `Preset`, `PresetStore` | `src-tauri/src/web/queue.rs` | Sequential queue with a single worker calling `Api::run_module`, atomic persistence of `jobs.json`/`presets.json` under `SYNCFORGE_CONFIG_DIR`, bounded 500-line logs, restart marking of running jobs as `interrupted`, staging cleanup | FR-18, C-13 |
| `WebJobBridge`, `WebJobOptions`, `GroupTrackSelection`, `MetadataEditSpec` | `src-tauri/src/web/bridge.rs` | Non-interactive `FrontendBridge` implementation answering wizard-selected track groups, explicit matcher pairs, and metadata edits without dialogs | FR-15, C-13 |
| `WebConfig`, `MountRoot`, `resolve_in_roots`, `delete_source_path` (Sandbox) | `src-tauri/src/web/sandbox.rs` | Mount-root configuration from `SYNCFORGE_*` environment variables, canonicalized path resolution rejecting `..`/symlink escapes, confirmation-gated source-mount cleanup, mount roots never deletable | FR-16, C-14 |
| Naming engine (`detect_media_metadata`, `compute_naming_preview`, `resolve_collision_path`, `atomic_move_file`) | `src-tauri/src/web/naming.rs` | Radarr/Sonarr-style movie/series layouts, title/year/season/episode detection, `overwrite`/`skip`/`suffix` collision policies, collision-checked atomic moves into the destination mount | FR-17, C-15 |
| `AuthManager`, `extract_session_token`, `is_secure_request` | `src-tauri/src/web/auth.rs` | Optional single-password gate: constant-time HMAC-SHA256 password check, deterministic session token, `syncforge_session` cookie handling, 401 responses | FR-18, C-14 |
| Mobile PWA shell (Variant A "Precision Media Foundry") | `web-mobile/src/App.jsx`, `web-mobile/src/components/*`, `web-mobile/src/api.js` | Touch-first tab shell (Files, Modules, Queue, Settings), three-step `WorkflowWizard` (Operation → Tracks → Destination), `LoginView`, REST/WS client with polling fallback, installable manifest + service worker (`public/manifest.webmanifest`, `public/sw.js`) | FR-15, FR-17, FR-18, QR-06, C-13, C-15 |

---

## 2. Sequence Diagrams

### 2.1 System Interaction: Desktop Module Execution with Busy Guard and Cancellation

- **Requirements:** FR-08, FR-09, FR-10, FR-11
- **Contracts:** C-01 (`run_module`), C-02 (`stop_task`), C-03 (`ask_input` / `resolve_input`)
- **Initial condition:** User has selected a module and paths in the Desktop GUI.
- **Trigger:** Frontend invokes `run_module`.

```mermaid
sequenceDiagram
    participant UI as Desktop GUI
    participant API as Api (Rust)
    participant MOD as Feature Module
    participant SUB as run_subprocess / mkvmerge

    UI->>+API: run_module(module_name, settings, paths, repeat)
    alt run_lock already held
        API-->>UI: RunResult(status="busy")
    else unknown module or invalid max_offset
        API-->>UI: RunResult(status="error")
    else lock acquired
        API->>MOD: execute with TaskProgress
        MOD->>API: ask_input(payload, callback_id)
        API->>UI: window.frontend_api.ask_input(...)
        UI-->>API: resolve_input(callback_id, result)
        MOD->>SUB: run_subprocess(mkvmerge -o target.mkv)
        Note over SUB: writes .syncforge-part-uuid.mkv
        alt user triggers stop_task mid-mux
            UI->>API: stop_task()
            API->>SUB: terminate process group & delete part file
            SUB-->>MOD: TaskError::Cancelled
            MOD-->>API: Err(Cancelled)
            API-->>UI: RunResult(status="cancelled")
        else subprocess succeeds
            Note over SUB: fs::rename part file -> target.mkv
            SUB-->>MOD: Ok(0)
            MOD-->>API: Ok(())
            API-->>-UI: RunResult(status="ok")
        end
    end
```

### 2.2 System Interaction: Signed Application Update Download and Install

- **Requirements:** FR-11, FR-14, QR-03
- **Contracts:** C-07 (`download_update`, `install_update`)
- **Initial condition:** Application is running as a supported release package (Windows installer, macOS `.app`, or Linux AppImage).
- **Trigger:** User initiates update download and install from Settings.

```mermaid
sequenceDiagram
    participant UI as Desktop GUI
    participant UPD as Updater (updater.rs)
    participant GH as GitHub Releases
    participant API as Api (run_lock)

    UI->>+UPD: download_update(on_progress)
    UPD->>GH: check() manifest over HTTPS
    alt unsupported package or non-HTTPS download_url
        UPD-->>UI: Err("Unsupported or non-HTTPS URL")
    else valid signed release
        GH-->>UPD: stream bytes + verify signature
        UPD-->>-UI: Ok({ version, notes })
        UI->>+UPD: install_update()
        UPD->>API: InstallReservation::acquire(api)
        alt media task is active (run_lock == true)
            API-->>UPD: Err("Wait for current media task")
            UPD-->>UI: Err(...)
        else lock acquired
            UPD->>UPD: update.install(bytes) & restart()
            UPD-->>-UI: Ok(()) / app restarts
        end
    end
```

### 2.3 Internal Interaction: WaveSync Injection Pipeline

- **Requirements:** FR-05, QR-01, QR-02
- **Contracts:** C-01
- **Initial condition:** Target and source MKV files are paired; `auto_audio` and `auto_subs` are enabled.
- **Trigger:** `Api::run_module_inner` dispatches `"injection"` to `run_injection()`.

```mermaid
sequenceDiagram
    participant API as Api
    participant INJ as run_injection
    participant MKV as mkv_tools
    participant AUD as audio_sync
    participant SUB as run_subprocess

    API->>+INJ: run_injection()
    INJ->>MKV: get_tracks_info(target) & get_tracks_info(source)
    MKV-->>INJ: MkvMetadata (cached or mkvmerge -J)
    INJ->>AUD: extract_audio_segment(ref) & extract_audio_segment(src)
    AUD->>SUB: ffmpeg -> 8 kHz mono WAV
    INJ->>AUD: find_audio_delay(ref_wav, src_wav)
    alt silent audio or sample rate mismatch
        AUD-->>INJ: Err(TaskError::Message)
        INJ-->>API: Err(...)
    else valid delay_ms within +-3000 ms
        AUD-->>INJ: Ok(delay_ms)
        INJ->>SUB: ffsubsync (if subtitle sync enabled)
        INJ->>SUB: mkvmerge -o output.mkv (staged part -> atomic rename)
        SUB-->>INJ: Ok(0)
        INJ-->>-API: Ok(())
    end
```

### 2.4 System Interaction: Mobile Web Job Enqueue, Sequential Execution, and Live Events

- **Requirements:** FR-15, FR-16, FR-17, FR-18, QR-06
- **Contracts:** C-13 (REST/WS), C-14 (sandbox & auth), C-15 (naming preview)
- **Initial condition:** The Docker container is running, the PWA is loaded, and the user has authenticated if `SYNCFORGE_PASSWORD` is set.
- **Trigger:** The wizard submits a `JobSpec` via `POST /api/jobs`.

```mermaid
sequenceDiagram
    participant PWA as web-mobile PWA
    participant RT as routes (auth gate)
    participant Q as JobQueue
    participant BR as WebJobBridge
    participant API as Api (run_lock)
    participant WS as WebSocket clients

    PWA->>+RT: POST /api/jobs (JobSpec)
    alt auth required and no valid session cookie
        RT-->>PWA: 401 authentication required
    else paths outside mount roots or unknown module
        RT-->>PWA: 400 error
    else accepted
        RT->>Q: enqueue(spec)
        Q->>WS: job_updated (queued)
        RT-->>-PWA: 200 JobRecord
        Note over Q: single worker picks the next queued job
        Q->>BR: create bridge with WebJobOptions
        Q->>API: run_module(module, settings, paths, repeat=false)
        API-->>Q: TaskProgress callbacks
        Q->>WS: job_progress / job_log events
        opt dest_category set
        Q->>Q: naming preview + collision-checked atomic moves
        Q->>WS: queue_snapshot (completed)
    end
    Note over Q: cancel request sets TaskProgress cancel_event;<br/>terminal jobs clean temp_uploads
```

---

## 3. State Diagram and Transition Table

### 3.1 Media Task Execution Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Running: run_module (lock acquired)
    Running --> WaitingForUser: ask_input / ask_matcher
    WaitingForUser --> Running: resolve_input / resolve_matcher
    Running --> Stopping: stop_task / window_destroyed
    WaitingForUser --> Stopping: stop_task / window_destroyed
    Stopping --> Cancelled: TaskError::Cancelled
    Running --> Completed: Ok (outputs > 0)
    Running --> Cancelled: Ok (outputs == 0)
    Running --> Failed: TaskError::Message
    Completed --> Idle: lock released
    Cancelled --> Idle: lock released
    Failed --> Idle: lock released
```

### 3.2 Complete Transition Table

| State \ Event | `run_module` | `ask_input` / `ask_matcher` | `resolve_input` / `resolve_matcher` | `stop_task` / `window_destroyed` | `task_finished_ok` | `task_error` |
|---|---|---|---|---|---|---|
| **Idle** | **Running** (acquires `run_lock`) | - | - | - (returns `idle`) | - | - |
| **Running** | - (returns `busy`) | **WaitingForUser** | - | **Stopping** (sets `cancel_event`, wakes waiters) | **Completed** (or **Cancelled** if `outputs == 0`) | **Failed** |
| **WaitingForUser** | - (returns `busy`) | - | **Running** (wakes Condvar) | **Stopping** (wakes Condvar, `cancel_requests`) | - | **Failed** |
| **Stopping** | - (returns `busy`) | - | - | - | **Cancelled** (if `check_cancelled` trips) | **Cancelled** / **Failed** |
| **Completed / Cancelled / Failed** | - | - | - | - | - (returns `RunResult`, releases `run_lock` -> **Idle**) | - |

---

## 4. Core Algorithms (Flowcharts)

### 4.1 Staged Subprocess Execution and Atomic MKV Commit (`run_subprocess`)

```mermaid
flowchart TB
    START(["run_subprocess(cmd, cwd)"]) --> CHECK{"Tool is mkvmerge<br/>and -o ends with .mkv?"}
    CHECK -->|"yes"| STAGE["Redirect -o to .syncforge-part-uuid.mkv"]
    CHECK -->|"no"| SPAWN["start_process() in isolated process group"]
    STAGE --> SPAWN
    SPAWN --> STREAM["Stream stdout/stderr lines & parse %"]
    STREAM --> CANCEL{"Tool != mkvpropedit<br/>and cancelled?"}
    CANCEL -->|"yes"| KILL["stop_process_tree() & remove part file"] --> ERR(["Return TaskError::Cancelled"])
    CANCEL -->|"no"| WAIT{"Process exited?"}
    WAIT -->|"no"| STREAM
    WAIT -->|"yes"| EXIT{"Valid exit code?<br/>(0/1 for MKVToolNix, 0 else)"}
    EXIT -->|"no"| CLEAN["Remove part file if present"] --> FAIL(["Return TaskError::Message"])
    EXIT -->|"yes"| RENAME{"Staged part exists?"}
    RENAME -->|"yes"| COMMIT["fs::rename(part, output)"] --> DONE(["Return Ok(code)"])
    RENAME -->|"no"| DONE
```

### 4.2 Pure-Rust FFT Waveform Delay Calculation (`find_audio_delay`)

```mermaid
flowchart TB
    START(["find_audio_delay(ref_wav, src_wav)"]) --> READ["Read WAV samples via hound"]
    READ --> RATE{"Sample rates<br/>match?"}
    RATE -->|"no"| ERR_RATE(["Return error: sample rates do not match"])
    RATE -->|"yes"| STD["Compute std_dev of ref & src"]
    STD --> SILENT{"Empty or<br/>std_dev == 0?"}
    SILENT -->|"yes"| ERR_SIL(["Return error: no usable audio"])
    SILENT -->|"no"| FFT["Normalize, reverse src, zero-pad to 2^k, FFT * conj + IFFT"]
    FFT --> PEAK["Find max correlation lag within +-3000 ms"]
    PEAK --> MS["Convert lag samples to truncated ms"] --> DONE(["Return Ok(delay_ms)"])
```
