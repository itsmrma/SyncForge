# Architecture and Components

[<- ADR Definition](03-adr-definition.md)

**Document:** `design/v1/04-architecture.md` (ARCH) · **Answers:** *which parts compose the system, what do they exchange, and who is responsible for what?*

---

## 1. System Overview

SyncForge separates its **core media orchestration** (Rust) from its two user/automation entry points (Desktop GUI and Headless CLI). External media binaries (`mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, `mpv`) execute as isolated child process groups.

```mermaid
flowchart LR
    USER["Media Curator / Automation"] -->|"UI actions & dialogs"| GUI["Desktop GUI<br/><i>React 19 + MUI v9</i>"]
    USER -->|"flags, scripts, stdin"| CLI["Headless CLI<br/><i>syncforge-cli</i>"]

    GUI -->|"IPC commands & callbacks"| BACK["Rust Backend & Core Engine<br/><i>Api, 7 Modules, FFT, Cache, OpenSubtitles, Updater</i>"]
    CLI -->|"direct Rust calls via bridge"| BACK

    BACK -->|"spawn process groups"| EXT["External CLI Tools<br/><i>MKVToolNix, FFmpeg, ffsubsync, mpv</i>"]
    BACK -->|"read / atomic staged write"| FS[("Local Media & User Config")]
    BACK -->|"HTTPS manifest & signed bundle"| GH["GitHub Releases"]
    BACK -->|"HTTPS REST API v1"| OSUB["OpenSubtitles API"]
```

---

## 2. Internal Backend Modules

Inside `src-tauri/src/`, `ui/backend.rs` (`Api`) coordinates execution, locking, and callbacks through the `FrontendBridge` trait, delegating media work to `features/` and shared utilities to `core/`.

```mermaid
flowchart TB
    LIB["lib.rs & main.rs<br/><i>Tauri commands, CLI dispatch, TauriWindowBridge</i>"]
    CLIMOD["cli.rs<br/><i>CLI parser, JSON scripts, CliBridge</i>"]
    UPD["updater.rs<br/><i>PendingUpdate, InstallReservation</i>"]
    API["ui/backend.rs<br/><i>Api, ApiInner, FrontendBridge, RepeatState</i>"]

    subgraph FEAT["features/ (7 Processing Modules)"]
        SM["stream_manager.rs<br/><i>stream_manager, set_default</i>"]
        SS["sub_sync.rs<br/><i>sync_subs, sync_subs_mkv</i>"]
        INJ["injection.rs<br/><i>injection</i>"]
        CM["custom_merge.rs<br/><i>custom_merge</i>"]
        IS["internal_sync.rs<br/><i>internal_sync</i>"]
    end

    subgraph CORE["core/ (Shared Primitives)"]
        AUD["audio_sync.rs<br/><i>WAV extraction & rustfft delay</i>"]
        MKV["mkv_tools.rs<br/><i>mkvmerge -J & bounded cache</i>"]
        PROC["processes.rs<br/><i>tool discovery & process groups</i>"]
        TASK["tasks.rs<br/><i>TaskProgress, TaskError, cancel</i>"]
        UTIL["utils.rs<br/><i>run_subprocess, atomic staging, logs</i>"]
        CFG["config.rs<br/><i>RuntimeConfig & config.json</i>"]
        OSUBC["opensubtitles.rs & matcher.rs<br/><i>OpenSubtitles REST & Episode Matcher</i>"]
        NOTIF["notifications.rs<br/><i>desktop notifications</i>"]
    end

    LIB --> API
    LIB --> UPD
    UPD --> API
    CLIMOD --> API
    API --> FEAT
    API --> CORE
    FEAT --> CORE
```

---

## 3. Component Responsibilities and Traceability

| Component | Type | Responsibility | Requirements | Decisions |
|---|---|---|---|---|
| **Desktop GUI (`web/src/`)** | Developed, WebView | Grouped module sidebar, simplified module workspace (single contextual Media Inspector, compact Active Profile strip), full-screen two-pane Settings view, batch matcher, track selection dialogs, live terminal, CLI command/script exporter | FR-08, FR-09, FR-14, QR-05, CON-02 | [ADR-0003](adr/ADR-0003.md), [ADR-0005](adr/ADR-0005.md) |
| **Tauri IPC & Dispatch (`lib.rs`, `main.rs`)** | Developed, Rust (`gui` feature) | Expose `#[tauri::command]` handlers, implement `TauriWindowBridge`, dispatch headless CLI args from `SyncForge` | FR-09, FR-10, FR-11, FR-12, FR-14, CON-01 | [ADR-0003](adr/ADR-0003.md) |
| **Backend Orchestrator (`ui/backend.rs`)** | Developed, Rust | Enforce single-task `run_lock`, manage `TaskProgress`, `RepeatState`, `FrontendBridge` callbacks, `inspect_media`, `preview_sync_mpv` | FR-08, FR-09, FR-10, FR-11, QR-05, CON-01 | [ADR-0003](adr/ADR-0003.md), [ADR-0006](adr/ADR-0006.md) |
| **Processing Modules (`features/*`)** | Developed, Rust | Implement `stream_manager`, `set_default`, `sync_subs`, `sync_subs_mkv`, `injection`, `custom_merge`, `internal_sync` | FR-01, FR-02, FR-03, FR-04, FR-05, FR-06, FR-07, FR-08 | [ADR-0001](adr/ADR-0001.md), [ADR-0002](adr/ADR-0002.md), [ADR-0004](adr/ADR-0004.md) |
| **Audio Sync (`core/audio_sync.rs`)** | Developed, Rust | Extract 8 kHz mono WAV segments (`ffmpeg`) and compute bounded `±3000 ms` delay via `hound` + `rustfft` | FR-05, FR-07, QR-01 | [ADR-0001](adr/ADR-0001.md) |
| **MKV Tools & Cache (`core/mkv_tools.rs`)** | Developed, Rust | Run `mkvmerge -J`, parse `MkvMetadata`/`Track`, cache by `(filepath, size, modified_ns)` | FR-01, FR-02, FR-04, FR-05, FR-06, FR-07, QR-01 | [ADR-0004](adr/ADR-0004.md) |
| **Process & Staging Core (`core/processes.rs`, `core/utils.rs`, `core/tasks.rs`)** | Developed, Rust | Portable tool discovery, process-group spawning/kill, `.syncforge-part-<uuid>.mkv` atomic rename, cooperative cancellation | FR-10, FR-14, QR-02, QR-04, CON-04 | [ADR-0002](adr/ADR-0002.md) |
| **Config & Notifications (`core/config.rs`, `core/notifications.rs`)** | Developed, Rust | Manage `RuntimeConfig`, read/write `config.json`, send OS finish notifications | FR-08, FR-12, QR-03 | [ADR-0005](adr/ADR-0005.md) |
| **OpenSubtitles & Matcher (`core/opensubtitles.rs`, `core/matcher.rs`)** | Developed, Rust | OpenSubtitles REST v1 search/download/auto-sync (`moviehash`, `reqwest` + `rustls`), episode key extraction & pairing | FR-13, QR-03, CON-03, CON-05 | [ADR-0005](adr/ADR-0005.md) |
| **Application Updater (`updater.rs`)** | Developed, Rust (`gui` feature) | Check release eligibility, enforce HTTPS + signatures, acquire `InstallReservation` on `run_lock` before install | FR-11, FR-14, QR-03 | [ADR-0006](adr/ADR-0006.md) |
| **Headless CLI (`cli.rs`, `bin/syncforge-cli.rs`)** | Developed, Rust (`--no-default-features`) | Parse CLI flags and JSON workflow scripts, resolve semantic track selectors, implement `CliBridge`, run diagnostics, OpenSubtitles, and standalone media utilities | FR-12, FR-13, QR-04 | [ADR-0003](adr/ADR-0003.md), [ADR-0005](adr/ADR-0005.md) |
| **External Media Tools** | External CLI binaries | Container inspection/muxing/flag edits (`MKVToolNix`), audio extraction/Opus (`ffmpeg`), speech sub sync (`ffsubsync`), preview (`mpv`) | CON-04 | [ADR-0001](adr/ADR-0001.md), [ADR-0002](adr/ADR-0002.md) |
