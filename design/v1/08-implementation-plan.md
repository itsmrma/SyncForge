# Implementation Plan

[<- Software Design](07-software-design.md)

**Document:** `design/v1/08-implementation-plan.md` (PLAN) · **Answers:** *how is SyncForge built, verified, and evolved in increments?*

---

## Summary of Phases

| Phase | Component | What is implemented | Depends on | Owner | Status |
|---|---|---|---|---|---|
| 1 | Core Media Engine | `TaskProgress`, process groups, staged `.mkv` muxing, `mkv_tools` cache, `stream_manager`, `set_default` | - | Maintainer | Completed |
| 2 | Waveform & Subtitle Sync | Pure-Rust FFT `audio_sync`, `sync_subs`, `sync_subs_mkv`, `injection`, `custom_merge`, `internal_sync` | 1 | Maintainer | Completed |
| 3 | Desktop GUI & Tauri IPC | `Api`, `TauriWindowBridge`, React/MUI workspace, batch matcher, Repeat Last, `mpv` preview | 1, 2 | Maintainer | Completed |
| 4 | Headless CLI | `syncforge-cli` (`--no-default-features`), `CliBridge`, JSON workflow scripts, diagnostics | 1, 2, 3 | Maintainer | Completed |
| 5 | CLI OpenSubtitles & Utilities | Native Rust OpenSubtitles REST v1 (`opensubtitles`), episode `matcher`, `extract`, `convert-opus`, `sync-sub`, `match`, `preview --dry-run` | 1, 2, 4 | Maintainer | Completed |
| 6 | Portable Tools & Auto-Updates | Portable binary discovery, live tool badges, signed HTTPS updater with `InstallReservation` | 3, 4 | Maintainer | Completed |
| 7 | Structured Project Design | `design/v1/` documentation suite, `AGENTS.md` two-way loop, PR template, `npm run docs:check` | 1..6 | Maintainer | In Progress |
| 8 | Ongoing Feature Increments | Future changes following `OQ -> REQ -> ADR -> CTR -> SWD -> Code -> PLAN` | 7 | Team / AI Agents | Planned |
| 9 | UI Simplification & Full-Screen Settings | Grouped sidebar, simplified module workspace, full-screen two-pane `SettingsView` | 3 | Maintainer | Completed |
| 10 | Self-Hosted Docker Mobile Web Surface | `syncforge-web` (Cargo `web` feature), `web-mobile/` PWA, mount sandbox, Radarr/Sonarr naming, sequential job queue, optional password auth, Docker packaging | 1..6 | Maintainer | Completed |

---

## 1. Core Media Engine, Atomic Staging, and Metadata Cache

- Cooperative cancellation (`TaskProgress`), isolated process groups (`processes.rs`), `.syncforge-part-<uuid>.mkv` atomic staging (`utils.rs`), bounded `(filepath, size, modified_ns)` metadata cache (`mkv_tools.rs`), and modules `stream_manager` and `set_default`.
- **Code:** `src-tauri/src/core/{tasks.rs, processes.rs, utils.rs, mkv_tools.rs, config.rs}`, `src-tauri/src/features/stream_manager.rs`
- **Requirements:** FR-01, FR-02, FR-10, QR-01, QR-02
- **Done when:** `cargo test --workspace` passes cancellation, atomic staging, metadata cache, and stream manager / flag-edit tests.

## 2. Waveform FFT Sync and Subtitle Alignment Modules

- 8 kHz mono WAV extraction (`ffmpeg`), pure-Rust `rustfft` cross-correlation bounded to `±3000 ms` (`audio_sync.rs`), `ffsubsync` integration, font attachment import, and modules `sync_subs`, `sync_subs_mkv`, `injection`, `custom_merge`, and `internal_sync`.
- **Code:** `src-tauri/src/core/audio_sync.rs`, `src-tauri/src/features/{sub_sync.rs, injection.rs, custom_merge.rs, internal_sync.rs}`
- **Requirements:** FR-03, FR-04, FR-05, FR-06, FR-07, QR-01
- **Done when:** `cargo test --workspace` verifies FFT delay accuracy on shifted WAV fixtures, error on silent/mismatched WAVs, and `custom_merge` skipping delay/subtitle sync.

## 3. Desktop GUI, Tauri v2 IPC, Batch Matcher, and Repeat Last

- `Api` state manager (`ui/backend.rs`), Tauri IPC commands (`lib.rs`), React 19 + MUI v9 frontend (`web/src/`), `bridge.js`, interactive track/matcher dialogs, per-module settings validation, and Repeat Last restoration.
- **Code:** `src-tauri/src/ui/backend.rs`, `src-tauri/src/lib.rs`, `web/src/{App.jsx, bridge.js, modules.js, components/*}`
- **Requirements:** FR-08, FR-09, FR-11, QR-05 · **Contracts:** C-01, C-02, C-03, C-04, C-05, C-06
- **Done when:** `cd web && npm run lint && npm run build && npm test` passes all Playwright IPC, dialog, matcher, and module-settings tests.

## 4. Standalone Headless CLI and JSON Workflow Scripts

- `syncforge-cli` compiled with `--no-default-features`, `CliBridge`, semantic track selectors (`ID`, ISO language, `a:/s:/v:`), unattended `-y` and `stdin` fallback, `script` runner, and diagnostic subcommands (`inspect`, `delay`, `preview`, `tools`, `modules`, `config`).
- **Code:** `src-tauri/src/cli.rs`, `src-tauri/src/bin/syncforge-cli.rs`, `src-tauri/src/main.rs`, `web/src/cliExport.js`
- **Requirements:** FR-12, QR-04 · **Contracts:** C-08, C-09, C-10
- **Done when:** `cargo check --no-default-features --bin syncforge-cli`, `cargo test --workspace`, and `node --test scripts/cli-shell.test.mjs` pass.

## 5. CLI OpenSubtitles & Standalone Media Utilities

- Native Rust OpenSubtitles REST v1 client (`core/opensubtitles.rs`), episode key matcher (`core/matcher.rs`), and CLI subcommands (`opensubtitles`, `extract`, `convert-opus`, `sync-sub`, `match`, `preview --dry-run`, `config get`/`--reveal`), sharing `~/.config/syncforge/config.json` / `%APPDATA%\syncforge\config.json` with the GUI.
- **Code:** `src-tauri/src/core/{opensubtitles.rs, matcher.rs, mkv_tools.rs}`, `src-tauri/src/cli.rs`, `src-tauri/src/main.rs`
- **Requirements:** FR-13, QR-03 · **Contracts:** C-10, C-11, C-12
- **Done when:** `cargo test --workspace` and `cargo check --no-default-features --bin syncforge-cli` pass all OpenSubtitles mock HTTP, moviehash, matcher, and CLI subcommand tests.

## 6. Portable Tool Discovery and Signed Automatic Updates

- Executable-adjacent portable tool lookup (`processes.rs`), `check_external_tools`, and signed HTTPS-only updater (`updater.rs`) guarded by `InstallReservation` on `ApiInner.run_lock`.
- **Code:** `src-tauri/src/core/processes.rs`, `src-tauri/src/updater.rs`, `web/src/useUpdater.js`, `web/src/components/UpdateSettings.jsx`
- **Requirements:** FR-11, FR-14, QR-03, QR-04 · **Contracts:** C-06, C-07
- **Done when:** `cargo test --workspace` passes updater eligibility and `InstallReservation` lock tests, and `scripts/create-update-manifest.test.mjs` / `scripts/release-build.test.mjs` pass.

## 7. Structured Project Design and Automated Consistency Checks

- Create `design/v1/` (`00`..`08` and `adr/ADR-0001`..`ADR-0006`), update `AGENTS.md` with context pointers and two-way loop guardrails, add `.github/pull_request_template.md`, reconcile "7 modules" drift in existing docs, and enforce consistency via `scripts/design-docs.test.mjs` in CI.
- **Code:** `design/v1/*`, `AGENTS.md`, `.github/pull_request_template.md`, `scripts/design-docs.test.mjs`, `.github/workflows/ci.yml`, `package.json`, `README.md`, `PRODUCT.md`, `CLI.md`, `docs/DEVELOPMENT.md`
- **Requirements:** QR-05 · **Contracts:** C-01..C-12
- **Done when:** `npm run docs:check` passes all structural, backward-reference, ID-free Mermaid, and traceability checks in CI.

## 8. Ongoing Feature Increments (Two-Way Loop)

- Every future feature or bugfix affecting behavior, contracts, or architecture starts by updating `design/v1/` (`OQ` -> `REQ` -> `ADR` -> `CTR` -> `SWD`), implements one increment at a time, and updates `PLAN` in the same PR.
- **Code:** Per-increment target files
- **Requirements:** QR-05
- **Done when:** PR passes `npm run docs:check`, `web` lint/build/tests, and `cargo test --workspace`.

## 9. UI Simplification & Full-Screen Settings Redesign

- Group the sidebar into `Sync & Merge` and `Manage & Metadata`, simplify the module workspace (paired header/description, single contextual Media Inspector, compact Active Profile strip, removal of duplicate inspector and Quick Shortcuts card), and replace the Settings modal with the full-screen two-pane `SettingsView` (`General`, `Audio & Subtitles`, `Integrations`, `Keyboard Shortcuts`, `System & Updates`).
- **Code:** `web/src/App.jsx`, `web/src/components/Sidebar.jsx`, `web/src/components/SettingsView.jsx`, `web/src/components/settings/*`, `DESIGN.md`
- **Requirements:** FR-08, FR-09, FR-14, QR-05
- **Done when:** `cd web && npm run lint && npm run build && npm test` and `npm run docs:check` pass green.

## 10. Self-Hosted Docker Mobile-First Web Surface

- Headless `syncforge-web` binary behind the additive Cargo `web` feature (axum + tokio, no WebView), reusing the shared `Api` through the non-interactive `WebJobBridge`: sandboxed mount roots with traversal/symlink rejection and confirmation-gated source cleanup, Radarr/Sonarr naming previews with `overwrite`/`skip`/`suffix` collision policies, a sequential persisted `JobQueue` (`jobs.json`, `presets.json` under `SYNCFORGE_CONFIG_DIR`, restart-marked `interrupted` jobs) that preserves the ADR-0006 `run_lock` single-task invariant, optional HMAC-SHA256 session-cookie password auth, and a JSON REST + WebSocket API. The `web-mobile/` PWA (Variant A "Precision Media Foundry" shell, three-step workflow wizard, Files/Modules/Queue/Settings tabs, installable manifest + service worker) is the mobile-first frontend, packaged with a multi-stage `Dockerfile`, `docker-compose.yml`, and a `PUID`/`PGID`/`UMASK` privilege-dropping entrypoint with an `/api/health` healthcheck.
- **Code:** `src-tauri/src/web/{mod,routes,queue,sandbox,naming,auth,bridge,inspect}.rs`, `src-tauri/src/bin/syncforge-web.rs`, `web-mobile/src/*`, `web-mobile/public/*`, `Dockerfile`, `docker-compose.yml`, `docker/entrypoint.sh`, `design/v1/adr/ADR-0007.md`
- **Requirements:** FR-15, FR-16, FR-17, FR-18, QR-06 · **Contracts:** C-13, C-14, C-15, C-16
- **Done when:** `cargo test --workspace` passes the web queue, sandbox, naming, auth, and routes tests; `cargo build --release --no-default-features --features web --bin syncforge-web` builds without GUI system packages; `cd web-mobile && npm run lint && npm run build && npm test` passes the Playwright mobile suite; `docker build` and `docker compose up` serve the PWA with a healthy `/api/health`; `npm run docs:check` passes green.
