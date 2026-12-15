# AGENTS.md — Development Guidelines for AI Agents

SyncForge is a native desktop media application written in **Rust** with **Tauri v2** (`https://v2.tauri.app/`) that merges and synchronizes video, audio, and subtitle streams using MKVToolNix, FFmpeg, and the `ffsubsync` CLI executable with a modern React/Vite GUI.

---

## 📐 Structured Design & AI-Agent Workflow

SyncForge maintains living project design documents under `design/v1/`. Read the relevant document before editing code when a branch below applies:

| When your task touches... | Read first |
|---|---|
| Product goals, external boundaries, or scope | [`design/v1/00-project-specification.md`](design/v1/00-project-specification.md) |
| Unspecified behavior, edge cases, or stakeholder choices | [`design/v1/01-open-questions-and-answers.md`](design/v1/01-open-questions-and-answers.md) |
| Feature behavior, quality targets, or acceptance criteria | [`design/v1/02-requirements.md`](design/v1/02-requirements.md) |
| Architectural choices, trade-offs, or revisiting past decisions | [`design/v1/03-adr-definition.md`](design/v1/03-adr-definition.md) & [`design/v1/adr/`](design/v1/adr) |
| System components or module responsibilities | [`design/v1/04-architecture.md`](design/v1/04-architecture.md) |
| Persistent files, `RuntimeConfig`, `Track`, or DTO schemas | [`design/v1/05-data-model.md`](design/v1/05-data-model.md) |
| Tauri IPC commands or CLI flags/scripts | [`design/v1/06-contracts.md`](design/v1/06-contracts.md) |
| Rust structs, `FrontendBridge`, task lifecycle, or core algorithms | [`design/v1/07-software-design.md`](design/v1/07-software-design.md) |
| Incremental phases and *Done when* checks | [`design/v1/08-implementation-plan.md`](design/v1/08-implementation-plan.md) |

### Two-Way Loop & Guardrails
- **Ask instead of guessing**: when a requirement, timeout, error behavior, or contract field is unspecified, propose an Open Question in `design/v1/01-open-questions-and-answers.md` (or an ADR in `design/v1/adr/`) for review before writing code.
- **One increment per task**: cite stable identifiers (`FR-xx`, `QR-xx`, `C-xx`, `ADR-xxxx`), work on a dedicated branch, and verify against the requirement's observable acceptance criterion.
- **Living documentation in the same change**: whenever code changes requirements, contracts, data models, classes, or decisions, update the affected `design/v1/` file(s) in the same commit/PR. Keep document links backward-only (`00` -> `08`), keep Mermaid diagrams free of IDs, and verify with `npm run docs:check`.
- **Close gaps in docs first**: if implementation reveals an unstated assumption or edge case, update `design/v1/` first, then align the implementation.
- **Safety & privacy boundaries**: run tests and experiments only against temporary fixtures or mocks (never user media libraries); keep secrets and API keys (`OPENSUBTITLES_API_KEY`, `~/.config/syncforge/config.json`) out of prompts, logs, and commits.

---

## 🏗️ Architecture Overview

- **Backend (`src-tauri/src/`)**:
  - `core/`: Shared Rust utilities:
    - `audio_sync.rs`: Audio waveform segment extraction (`ffmpeg`) and pure-Rust FFT cross-correlation delay calculation (`hound` + `rustfft`).
    - `matcher.rs`: Episode key extraction and target/source pairing (`extract_episode_key`, `match_episodes`).
    - `mkv_tools.rs`: Wrappers around MKVToolNix tools (`mkvmerge`, `mkvextract`, `mkvpropedit`) with metadata caching.
    - `opensubtitles.rs`: OpenSubtitles REST API v1 client (64-bit `moviehash`, search, download, auto-fetch + `ffsubsync` alignment, shared credential storage).
    - `tasks.rs`: Thread-safe cancellation and progress primitives (`TaskProgress`, `check_cancelled()`, `TaskError`).
    - `processes.rs`: Hidden, cancellable process-group spawning and termination across Windows, macOS, and Linux.
    - `utils.rs`: Subprocess line streaming, staged `.syncforge-part-<uuid>.mkv` atomic muxing, recursive file discovery, and dialog callbacks.
    - `notifications.rs`: Cross-platform desktop notifications (`osascript`, `notify-send`, Windows Toast).
    - `config.rs`: Global runtime configurations and defaults.
  - `features/`: The processing mode handlers:
    - `stream_manager.rs`: Track removal (`run_stream_manager`), optional Opus conversion, and in-place Default/Forced flag editing (`run_set_default_tracks`).
    - `sub_sync.rs`: Subtitle synchronization from external files (`run_sync_subs`) or extracted from MKV (`run_sync_subs_from_mkv`) using the `ffsubsync` executable.
    - `injection.rs`: WaveSync Injection (audio waveform delay calculation + subtitle alignment + font attachment import + muxing).
    - `custom_merge.rs`: Custom Track Merge (direct lossless muxing of selected tracks without re-syncing).
    - `internal_sync.rs`: Self-Sync Audio & Subtitles (waveform delay calculation and subtitle synchronization within an existing video file without external muxing).
  - `ui/backend.rs`: Thread-safe `Api` state manager, callback coordination, and repeat-last state.
  - `cli.rs` & `bin/syncforge-cli.rs`: Headless CLI runner and standalone binary (`syncforge-cli`, compiled with `--no-default-features` to omit GUI/WebView dependencies) supporting CLI flags, JSON workflow scripts (`syncforge-cli script`), and interactive `stdin` fallback.
  - `lib.rs` & `main.rs`: Tauri v2 application setup, IPC commands (`#[tauri::command]`), native window/dialog bridge (`rfd`), and automatic headless CLI dispatch when CLI arguments are passed to `SyncForge`.

- **Frontend (`web/`)**:
  - `web/src/`: React 19 + MUI v9 + Framer Motion styled with a modern Rust/Tauri dark carbon-slate desktop theme.
  - `web/src/bridge.js`: Unified IPC bridge supporting Tauri v2 (`@tauri-apps/api/core` `invoke`) and Playwright test mocks.
  - `web/src/modules.js`: Definitions of the seven core modules, requirements, and labels.
  - `web/src/components/`:
    - `Sidebar.jsx`: Collapsible and resizable navigation rail.
    - `SettingsDialog.jsx`: Tabbed and collapsible application settings dialog (General, Opus Audio, OpenSubtitles, Keyboard Shortcuts, Portable Mode & External Tools).
    - `CliExportDialog.jsx`: Interactive CLI command generator and `.json` workflow script exporter.
    - `Terminal.jsx`: Live developer console with auto-follow pause/resume.
    - `InputDialog.jsx` & `MatcherDialog.jsx`: Interactive track selection and drag-and-drop batch file matching.
  - `web/vite.config.js`: Builds distribution bundle into `web/dist/` consumed by Tauri v2.

---

## ⚙️ Modules & Settings Applicability Matrix

Never assume a setting applies to all modules. The backend only reads specific flags in corresponding modules:

| Module ID | Title | Purpose | Applicable Settings |
|---|---|---|---|
| `stream_manager` | Remove & Filter Tracks | Track removal, Opus conversion | `opus_mode`, `opus_bitrate`, `opus_downmix`, `notify_on_finish` |
| `set_default` | Set Default & Forced Flags | Metadata editing with `mkvpropedit` | `notify_on_finish` |
| `sync_subs` | Sync Subtitle Files to Audio | Align subtitle files with `ffsubsync` | `auto_subs`, `enable_max_offset`, `max_offset`, `notify_on_finish` |
| `sync_subs_mkv` | Extract & Sync Subs from MKV | Extract + align subtitles from MKV | `auto_subs`, `enable_max_offset`, `max_offset`, `notify_on_finish` |
| `injection` | Waveform Audio Sync & Merge | Full audio delay sync + subtitle sync | `auto_audio`, `auto_subs`, `enable_max_offset`, `max_offset`, `opus_mode`, `opus_bitrate`, `opus_downmix`, `notify_on_finish` |
| `custom_merge` | Direct Track Merge (No Sync) | Direct lossless remux of chosen tracks | `opus_mode`, `opus_bitrate`, `opus_downmix`, `notify_on_finish` |
| `internal_sync` | Self-Sync Audio & Subtitles | Sync audio/subtitles within an existing video | `auto_audio`, `auto_subs`, `enable_max_offset`, `max_offset`, `opus_mode`, `opus_bitrate`, `opus_downmix`, `notify_on_finish` |

> [!IMPORTANT]
> **Direct Track Merge vs. Waveform Audio Sync & Merge**:
> - `custom_merge` does **NOT** alter track delays or run waveform sync/`ffsubsync`; it runs direct `mkvmerge`.
> - If audio synchronization (waveform cross-correlation) is needed, use `injection`.

---

## 🛠️ Development & Verification Commands

### Environment Setup
```sh
cd web
npm ci
npm run build
cd ..
```

### Running the App Locally (Tauri v2)
```sh
# From the project root (SyncForge/):
npm run dev
# or: npm run tauri dev
```

### Frontend Checks
```sh
cd web
npm run lint         # oxlint
npm run build        # compiles to web/dist
npm test             # Playwright browser integration suite
cd ..
```

### Backend Checks (Rust)
```sh
cargo test --workspace
```

### Design Documentation Checks
```sh
npm run docs:check   # design/v1/ consistency & traceability checks
```

---

## 📦 Release & Versioning Guidelines

- **Version Synchrony**: When bumping versions, update:
  1. `src-tauri/Cargo.toml` (`version = "..."`)
  2. `src-tauri/tauri.conf.json` (`"version": "..."`)
  3. `web/package.json` (`"version": "..."`)
  4. `CHANGELOG.md`
  5. `README.md` (top release badge and link)
- **Changelog Convention**: `CHANGELOG.md` maintains notes for the **current release only** under `## <version> - <Title>`.
- **Git Tags & CI Release Trigger**: Release workflows (`.github/workflows/release.yml`) trigger strictly on tag pushes (`push: tags: ['v*']`). Every release version bump MUST be tagged and pushed to origin (`git tag -a vX.Y.Z -m "vX.Y.Z: Summary" && git push origin vX.Y.Z`) along with pushing the commit to `main` (`git push origin main`), otherwise the automated cross-platform compilation and release will never run.
- **Cancel Outdated CI Workflows**: If a new user modification or commit is introduced while GitHub Actions is still building or releasing an older commit, immediately cancel that in-progress/queued workflow run (via `gh run cancel <run_id>`) to prevent wasted runner resources and superseded artifact publishing.

---

## 🎨 UI & Design Guidelines

- **Icons & Visuals**: Always use **Material Design icons** (`@mui/icons-material/*`). **Never use emojis or unicode emotes** in the user interface, modals, tooltips, alerts, status messages, or settings cards.
- **Alignment & Layout**: Always ensure form inputs and action buttons maintain pixel-perfect vertical alignment (e.g., using `alignItems: 'flex-start'` on containers where input fields have `helperText`, with buttons matching the 40px small input height).
- **Clear Buttons**: Input clear actions (`X`) must be integrated inside the input box as an `InputAdornment` (`slotProps.input.endAdornment`), never floating disconnected outside adjacent action buttons.

---

## Agent skills

### Issue tracker

Issues and specs are tracked in GitHub Issues for `itsmrma/SyncForge` via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role triage vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout (`GLOSSARY.md`, `docs/adr/`, and existing living ADRs in `design/v1/adr/`). See `docs/agents/domain.md`.


