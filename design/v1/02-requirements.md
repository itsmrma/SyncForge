# Requirements

[<- Open Questions and Answers](01-open-questions-and-answers.md)

**Document:** `design/v1/02-requirements.md` (REQ) · **Answers:** *what must the system achieve, how will it be evaluated, and what is left open for the design?*

---

## 1. Context and Goals

SyncForge automates multi-track Matroska/MKV synchronization, subtitle alignment, stream filtering, metadata flag editing, and lossless merging across a Desktop GUI and a standalone headless CLI ([SPEC.1](00-project-specification.md#1-goal), [SPEC.2](00-project-specification.md#2-context-what-already-exists-and-what-is-to-be-developed)).

---

## 2. Functional Requirements

| ID | Requirement | Source | Acceptance criterion |
|---|---|---|---|
| FR-01 | **Remove & Filter Tracks (`stream_manager`)**: The system keeps only user-selected video, audio, and subtitle tracks for single files or batch folders, optionally converting kept audio to Opus using `opus_mode`, `opus_bitrate`, and `opus_downmix`. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test/Demo: Running `stream_manager` with selected track IDs/languages outputs a valid `.mkv` containing only those tracks (transcoded to Opus when enabled). |
| FR-02 | **Set Default & Forced Flags (`set_default`)**: The system updates Default and Forced Matroska track header flags in-place via `mkvpropedit` without remuxing video payloads. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test/Demo: Running `set_default` updates `default_track` and `forced_track` metadata in the target `.mkv` without creating a new muxed file. |
| FR-03 | **Sync Subtitle Files to Audio (`sync_subs`)**: The system aligns external subtitle files (`.srt`, `.ass`, `.ssa`, `.vtt`) to reference video speech via `ffsubsync` and muxes them into the output MKV. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test/Demo: Running `sync_subs` invokes `ffsubsync` (respecting `auto_subs` and `max_offset` when enabled) and produces an output MKV with the aligned subtitle track. |
| FR-04 | **Extract & Sync Subs from MKV (`sync_subs_mkv`)**: The system extracts selected subtitle tracks from a source MKV, aligns them to target video speech, imports font attachments, and muxes them into the target. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test/Demo: Running `sync_subs_mkv` extracts source subtitles, aligns them to target audio, and outputs a muxed MKV containing the synced tracks. |
| FR-05 | **Waveform Audio Sync & Merge (`injection`)**: The system computes the millisecond audio delay between target and source audio within `±3000 ms`, aligns subtitles, imports font attachments, optionally converts audio to Opus, and muxes into the target. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.2](01-open-questions-and-answers.md#2-audio-delay-window-and-unusable-audio) | Test: Waveform delay calculation returns exact millisecond offset for shifted WAV fixtures within `±3000 ms` and fails cleanly on silent or mismatched-sample-rate audio. |
| FR-06 | **Direct Track Merge (`custom_merge`)**: The system losslessly remuxes selected tracks from two inputs without running waveform sync, subtitle alignment, or altering track delays. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.3](01-open-questions-and-answers.md#3-per-module-settings-and-direct-track-merge) | Test/Inspection: Running `custom_merge` never invokes `find_audio_delay` or `ffsubsync` and applies only `opus_*` and `notify_on_finish` settings. |
| FR-07 | **Self-Sync Audio & Subtitles (`internal_sync`)**: The system synchronizes audio tracks, subtitle tracks, or both inside an existing standalone video file against its internal reference stream. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test/Demo: Running `internal_sync` on a single MKV aligns the selected internal audio/subtitle tracks and writes the synced MKV to the output directory. |
| FR-08 | **Per-Module Settings & Validation**: The system validates module identifiers and settings (rejecting unknown modules and non-positive integer `max_offset` when `enable_max_offset` is enabled) and applies settings strictly per module. | [OQ.3](01-open-questions-and-answers.md#3-per-module-settings-and-direct-track-merge) | Test: Passing an unknown module name or `max_offset <= 0` (when enabled) returns `status: "error"` before launching any subprocess. |
| FR-09 | **Interactive Selection, Batch Matcher & Repeat Last**: The system supports interactive track/file selection, manual or episode-based batch pairing, and Repeat Last restoration of module, directories, and matcher ordering. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test: Playwright and Rust tests verify `ask_input`/`resolve_input`, `ask_matcher`/`resolve_matcher`, and `repeat: true` restoring prior choices (or returning error when no prior run exists). |
| FR-10 | **Task Cancellation & Atomic Output Safety**: When `stop_task` is called, the system terminates active subprocess trees, removes partial `.syncforge-part-*.mkv` files, preserves completed outputs, and allows an in-flight `mkvpropedit` write to finish. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure) | Test: Cancelling a running `mkvmerge` task deletes the staged `.syncforge-part-*.mkv` file and leaves the target path untouched; `mkvpropedit` completes before cancellation is reported. |
| FR-11 | **Single-Task Concurrency Guard**: The system permits at most one active media task at a time and rejects concurrent `run_module` or `install_update` calls while busy. | [SPEC.5](00-project-specification.md#5-expectations), [OQ.6](01-open-questions-and-answers.md#6-concurrent-tasks-and-application-update-installation) | Test: Invoking `run_module` or `install_update` while `run_lock` is held returns `status: "busy"` or an error without releasing the active task's lock. |
| FR-12 | **Headless CLI & JSON Workflow Scripts**: `syncforge-cli` (and `SyncForge <subcommand>`) executes all 7 modules via CLI flags (`-y` unattended or `stdin` interactive), declarative JSON scripts (`script`), and diagnostics (`inspect`, `delay`, `preview`, `tools`, `modules`, `config`). | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.4](01-open-questions-and-answers.md#4-headless-cli-interaction-when-choices-are-omitted) | Test: Rust CLI unit/integration tests verify module normalization, semantic track resolution (`ID`, ISO language, `a:/s:/v:`), JSON script parsing, and `--json` output. |
| FR-13 | **Online Subtitles & Standalone CLI Utilities**: `syncforge-cli` provides native OpenSubtitles REST API v1 integration (`opensubtitles` `search`, `download`, `auto-sync`, `hash`, `config` with 64-bit `moviehash` and shared credentials) and standalone utilities (`extract track|attachments`, `convert-opus`, `sync-sub`, `match`). | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.4](01-open-questions-and-answers.md#4-headless-cli-interaction-when-choices-are-omitted), [OQ.5](01-open-questions-and-answers.md#5-shared-user-configuration-and-api-credentials) | Test: Rust unit and mock HTTP tests verify 64-bit `moviehash`, OpenSubtitles search/download/auto-fetch fallback, episode matching, and CLI subcommands. |
| FR-14 | **Portable Tool Discovery & Signed Auto-Updates**: The system discovers external CLI tools in portable app-adjacent folders and `PATH`, reports tool status, and downloads/installs signed HTTPS updates only on supported release packages. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [OQ.6](01-open-questions-and-answers.md#6-concurrent-tasks-and-application-update-installation), [OQ.7](01-open-questions-and-answers.md#7-portable-external-tool-discovery) | Test: Rust tests verify `supports_updates` per platform/package type, HTTPS URL enforcement, and `check_all_tools()` / `check_external_tools` status reporting. |
| FR-15 | **Docker Mobile Web & PWA Surface**: The system serves the same processing modules from a headless `syncforge-web` server (compiled `--no-default-features --features web`, no WebView dependencies) as an installable mobile-first PWA (`web-mobile/`, manifest + service worker), deployed as a single-user self-hosted Docker container configured entirely via `SYNCFORGE_*` environment variables. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | Test/Demo: `docker compose up` serves the PWA and JSON/WebSocket API on port 8080; `cargo build --release --no-default-features --features web --bin syncforge-web` builds without GUI system packages; `web-mobile` Playwright tests pass. |
| FR-16 | **Mount Sandbox & Source Cleanup**: The system resolves every user-supplied web path inside the configured mount roots (`SYNCFORGE_SOURCE_DIRS`, `SYNCFORGE_DEST_DIR`), rejects `..` traversal and symlink escapes, refuses to delete mount roots, and allows file deletion only inside source mounts behind explicit confirmation. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints), [SPEC.5](00-project-specification.md#5-expectations) | Test: Rust sandbox tests reject parent traversal, absolute paths outside roots, and symlink escapes; `fs/delete-source` refuses destination paths, mount roots, and unconfirmed deletions. |
| FR-17 | **Radarr/Sonarr Naming & Collision Policies**: The system previews and applies deterministic Radarr/Sonarr-style naming (movies as `Title (Year)`, series as `Title/Season SS/Title - SSSSEE`) with detected title/year/season/episode hints, optional quality tags, and `overwrite`, `skip`, or `suffix` collision policies resolved against the destination mount. | [SPEC.3](00-project-specification.md#3-what-the-system-must-do) | Test: `compute_naming_preview` returns the expected folder/file layout and collision flags for movie/series fixtures; `skip` and `suffix` never overwrite an existing target file. |
| FR-18 | **Server-Side Sequential Queue, Persistence & Optional Password Auth**: The web surface accepts jobs into a server-side sequential `JobQueue` that runs one `Api::run_module` task at a time (preserving the ADR-0006 `run_lock` single-task invariant), persists job history and named presets (`jobs.json`, `presets.json`) under `SYNCFORGE_CONFIG_DIR`, marks jobs running at shutdown as `interrupted`, and enforces an optional HMAC-SHA256 session-cookie password gate (`SYNCFORGE_PASSWORD`). | [SPEC.5](00-project-specification.md#5-expectations), [SPEC.6](00-project-specification.md#6-out-of-scope) | Test: Rust queue tests verify sequential execution, persistence round-trips, cancellation, and restart marking of running jobs as `interrupted`; auth tests verify `401` without a valid session cookie and successful login/logout flows. |

---

## 3. Quality Requirements

| ID | Requirement | Source | Acceptance criterion |
|---|---|---|---|
| QR-01 | *(Performance Efficiency)* Pure-Rust FFT cross-correlation computes audio delay on 8 kHz mono WAV segments without external DSP runtimes; MKV metadata queries reuse cached results for unchanged files (`filepath`, `size`, `modified_ns`). | [SPEC.5](00-project-specification.md#5-expectations), [OQ.2](01-open-questions-and-answers.md#2-audio-delay-window-and-unusable-audio) | Test/Inspection: `mkv_tools` cache tests confirm repeated `get_tracks_info` calls on an unchanged file invoke `mkvmerge -J` only once. |
| QR-02 | *(Reliability)* Staged output guarantees that a failed or cancelled mux never leaves a half-written `.mkv` at the final output path. | [SPEC.5](00-project-specification.md#5-expectations), [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure) | Test: Subprocess failure/cancellation tests verify staged `.syncforge-part-*.mkv` cleanup and zero partial files at the target path. |
| QR-03 | *(Security)* Automatic updates enforce HTTPS download URLs and verify Tauri signatures before installation; OpenSubtitles API keys are stored only in local user `config.json` and never committed or logged. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints), [OQ.5](01-open-questions-and-answers.md#5-shared-user-configuration-and-api-credentials) | Inspection/Test: `updater.rs` rejects non-HTTPS URLs; `config.json` resides under user config directory outside the repo. |
| QR-04 | *(Portability)* `syncforge-cli` compiles with `--no-default-features` without GUI/WebView dependencies; external tools work from both portable directories and system `PATH` across Windows, macOS, and Linux. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints), [OQ.7](01-open-questions-and-answers.md#7-portable-external-tool-discovery) | Test: CI runs `cargo check --no-default-features --bin syncforge-cli` and passes on Ubuntu without WebKit dependencies for the CLI target. |
| QR-05 | *(Maintainability & Usability)* Live subprocess logs stream in real time; the GUI uses Material Design icons only (zero emojis) and pixel-aligned form controls; living design docs under `design/v1/` stay consistent with code. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints), [SPEC.7](00-project-specification.md#7-expected-deliverables) | Test/Lint: `oxlint`, Playwright tests, and `npm run docs:check` pass with zero errors. |
| QR-06 | *(Usability & Portability)* The mobile PWA is touch-first with zero horizontal overflow at phone viewports and is installable via web manifest and service worker; the Docker container runs headless on any Docker host without GUI/WebKit system packages. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints), [SPEC.5](00-project-specification.md#5-expectations) | Test/Lint: `web-mobile` Playwright viewport tests, `npm run lint`, and `npm run build` pass; the Docker image builds from slim base images with only the media tooling installed. |

---

## 4. Constraints

| ID | Constraint | Imposed by |
|---|---|---|
| CON-01 | Desktop backend is written in Rust with Tauri v2 (`src-tauri/`). | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) |
| CON-02 | Desktop frontend is built with React 19, MUI v9, and Vite (`web/`). | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) |
| CON-03 | CLI HTTP/TLS integration uses pure-Rust `reqwest` + `rustls` (`ring` crypto provider), avoiding native OpenSSL or external Node.js runtime dependencies. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) |
| CON-04 | Media container operations rely on external CLI binaries (`mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, optional `mpv`). | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) |
| CON-05 | Distributed under the MIT License; OpenSubtitles integration is restricted to personal, non-commercial use with user-supplied API keys. | [SPEC.6](00-project-specification.md#6-out-of-scope) |

---

## 5. Assumptions

| ID | Assumption | Source | If it turns out to be false |
|---|---|---|---|
| ASM-01 | The output directory resides on a local or mounted filesystem supporting file rename within the same directory. | Team (needed for atomic staging) | Cross-device rename fails; staging would need copy-then-delete fallback. |
| ASM-02 | Required external CLI binaries are installed on `PATH` or placed in portable folders next to the binary. | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | Media tasks fail with executable-not-found errors until tools are provided. |
| ASM-03 | Users invoking online subtitle search/download provide a valid OpenSubtitles.com Consumer API key. | [SPEC.2](00-project-specification.md#2-context-what-already-exists-and-what-is-to-be-developed) | `syncforge-cli opensubtitles` returns an authentication/API-key configuration error. |

---

## 6. Scope Exclusions

| ID | Excluded from SyncForge | Source | Note |
|---|---|---|---|
| OUT-01 | Video stream re-encoding or transcoding | [SPEC.6](00-project-specification.md#6-out-of-scope) | Video tracks are always stream-copied losslessly; only audio supports optional Opus transcoding. |
| OUT-02 | Multi-user authentication or remote web server mode | [SPEC.6](00-project-specification.md#6-out-of-scope) | SyncForge is a local single-user workstation/CLI tool. |
| OUT-03 | Cloud media hosting or streaming server | [SPEC.6](00-project-specification.md#6-out-of-scope) | Operates solely on local/mounted filesystems. |
| OUT-04 | Commercial OpenSubtitles API redistribution | [SPEC.6](00-project-specification.md#6-out-of-scope) | Prohibited by OpenSubtitles Terms of Service. |

---

## 7. Open Points for the Design

| # | How? | From |
|---|---|---|
| 7.1 | How is millisecond audio waveform cross-correlation computed natively without external Python DSP dependencies? | FR-05, FR-07, QR-01, [OQ.2](01-open-questions-and-answers.md#2-audio-delay-window-and-unusable-audio) |
| 7.2 | How are MKV outputs written so cancellation or crash never leaves a half-written target file? | FR-10, QR-02, [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure), ASM-01 |
| 7.3 | How do the Tauri desktop GUI and headless CLI share the exact same backend orchestration without coupling the CLI binary to WebView/GUI crates? | FR-09, FR-12, QR-04, CON-01, [OQ.4](01-open-questions-and-answers.md#4-headless-cli-interaction-when-choices-are-omitted) |
| 7.4 | How are repeated `mkvmerge -J` inspections avoided during batch workflows without serving stale track data after edits? | FR-01..FR-07, QR-01 |
| 7.5 | How do GUI and CLI share persistent settings and OpenSubtitles credentials consistently across OSes? | FR-12, FR-13, QR-03, [OQ.5](01-open-questions-and-answers.md#5-shared-user-configuration-and-api-credentials) |
| 7.6 | How is mutual exclusion guaranteed between media processing tasks and signed application update installation? | FR-11, FR-14, QR-03, [OQ.6](01-open-questions-and-answers.md#6-concurrent-tasks-and-application-update-installation) |
| 7.7 | How are external CLI subprocesses terminated cleanly on cancellation across Windows, macOS, and Linux? | FR-10, CON-04, [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure) |
| 7.8 | How does the self-hosted Docker mobile web surface reuse the single-task shared backend from phone browsers while keeping filesystem access sandboxed, job execution sequential and persisted, and authentication optional and single-user? | FR-15, FR-16, FR-17, FR-18, QR-06 |
