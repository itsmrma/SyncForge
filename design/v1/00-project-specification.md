# SyncForge - Project Specification

**Document:** `design/v1/00-project-specification.md` (SPEC) · **Version:** 3.5.x baseline · **Scope:** Cross-platform local desktop, headless CLI, and self-hosted Docker mobile-first web media processing suite.

---

## 1. Goal

Media curators, home-server archivists, and fansub collectors maintain multi-track, multi-language video libraries (primarily Matroska/MKV). Aligning mismatched audio or subtitle streams from different releases traditionally requires manual Non-Linear Editor (NLE) timeline inspection, video re-encoding, or fragile one-off shell scripts.

**SyncForge** eliminates manual timeline guessing and video re-encoding by providing automated, millisecond-precision audio waveform synchronization, speech-to-subtitle alignment, stream filtering, in-place Matroska metadata flag editing, and lossless staged remuxing across three surfaces:

- a **Desktop GUI** (Tauri v2 + React);
- a **Headless CLI** (`syncforge-cli`, plus CLI dispatch from `SyncForge`);
- a **Self-Hosted Docker Mobile-First Web App** (`syncforge-web` headless server behind the Cargo `web` feature, plus the installable `web-mobile/` PWA for single-user home servers).

```mermaid
flowchart LR
    U["Media Curator / Automation"] -->|"GUI / CLI"| SF["SyncForge"]
    M["Phone or Tablet Browser"] -->|"touch PWA over HTTP / WS"| SF
    SF -->|"inspect, extract, remux, edit flags"| MKV["MKVToolNix"]
    SF -->|"extract 8 kHz mono WAV / encode Opus"| FFM["FFmpeg"]
    SF -->|"align .srt / .ass to speech"| FFS["ffsubsync"]
    SF -->|"optional auditioning"| MPV["mpv"]
    SF -->|"read and atomic write"| FS[("Local Media & Config Files")]
```

---

## 2. Context: What Already Exists and What Is to Be Developed

Only the components marked **Yes** are developed and maintained as part of the SyncForge repository. External tools and remote services define system boundaries and interfaces.

```mermaid
flowchart LR
    subgraph DEV["To be developed (SyncForge Repository)"]
        GUI["Desktop GUI<br/><i>React 19 + MUI v9 + Vite</i>"]
        CORE["Rust Core Engine & Tauri Backend<br/><i>Audio FFT, 7 Modules, Task Guard, OpenSubtitles, Updater</i>"]
        CLI["Headless CLI<br/><i>syncforge-cli</i>"]
        WEB["Self-Hosted Web Surface<br/><i>syncforge-web (Cargo web feature) + web-mobile PWA</i>"]
    end
    subgraph EXT["Existing or External (NOT developed here)"]
        TOOLS["MKVToolNix, FFmpeg, ffsubsync, mpv"]
        OSUB["OpenSubtitles REST API v1"]
        GH["GitHub Releases Update Endpoint"]
        FS[("Local Filesystem / NAS & User Config")]
    end

    GUI --> CORE
    CLI --> CORE
    WEB --> CORE
    CORE --> TOOLS
    CORE --> FS
    CORE --> GH
    CORE --> OSUB

    style EXT stroke-dasharray: 5 5
```

| Part | Role in the system | To be developed? |
|---|---|---|
| **Desktop GUI** | Interactive workspace for the 7 modules, batch matcher, live terminal, settings, and CLI exporter | **Yes** |
| **Rust Core Engine & Tauri Backend** | Pure-Rust FFT audio delay, 7 processing modes, cancellation, staged atomic muxing, metadata cache, IPC, updater | **Yes** |
| **Headless CLI** | Standalone `--no-default-features` binary and GUI-less CLI/script runner | **Yes** |
| **Self-Hosted Web Surface** | Headless `syncforge-web` HTTP/WebSocket server (Cargo `web` feature) serving the installable `web-mobile/` PWA, packaged as a single-user Docker container | **Yes** |
| **MKVToolNix, FFmpeg, ffsubsync, mpv** | External media CLI binaries invoked by SyncForge | **No** (installed by user or placed in portable folders) |
| **OpenSubtitles REST API v1** | Remote subtitle search and download API | **No** (external service, user-supplied API key) |
| **GitHub Releases** | Hosts signed update manifests and release installers/bundles | **No** (external distribution host) |

---

## 3. What the System Must Do

- **Remove & Filter Tracks (`stream_manager`)**: Keep selected video, audio, and subtitle tracks from single files or batch folders, with optional Opus audio conversion (bitrate and stereo downmix).
- **Set Default & Forced Flags (`set_default`)**: Edit Matroska Default and Forced track flags in-place without remuxing video payloads.
- **Sync Subtitle Files to Audio (`sync_subs`)**: Align external subtitle files (`.srt`, `.ass`, `.ssa`, `.vtt`) to reference video speech and mux them losslessly.
- **Extract & Sync Subs from MKV (`sync_subs_mkv`)**: Extract subtitle streams from a source MKV, align them to target video speech, import font attachments, and mux into the target.
- **Waveform Audio Sync & Merge (`injection`)**: Compute millisecond audio delay between target and source videos, align subtitles, import font attachments, optionally convert audio to Opus, and mux losslessly.
- **Direct Track Merge (`custom_merge`)**: Combine selected tracks from two videos or batches via lossless remux without running waveform sync, subtitle alignment, or altering delays.
- **Self-Sync Audio & Subtitles (`internal_sync`)**: Align audio delay, subtitle tracks, or both inside an existing standalone video file without external source files.
- **Batch Matching & Repeat Last**: Pair target and source files by episode pattern or manual drag-and-drop ordering, and restore previous path/order selections via Repeat Last.
- **Safe Cancellation & Atomic Writes**: Allow interrupting active tasks cleanly without leaving partial or corrupted `.mkv` output files.
- **Headless CLI & Workflow Scripts**: Support all 7 modules via CLI flags (non-interactive or `stdin` fallback), declarative `.json` workflow scripts, standalone utilities (`extract`, `convert-opus`, `sync-sub`, `match`), and OpenSubtitles search/download/auto-sync (`opensubtitles`).
- **Self-Hosted Mobile Web Surface (`syncforge-web`)**: Serve the same processing modules from a headless HTTP/WebSocket server as an installable mobile-first PWA (`web-mobile/`), with sandboxed mount-root browsing, Radarr/Sonarr-style naming previews and collision policies, a server-side sequential job queue with persisted history and presets, optional single-password authentication, and a single-user Docker deployment.
- **Portable Tool Discovery & Auto-Updates**: Detect external CLI binaries in `PATH` or portable app-adjacent folders, and support signed automatic updates for desktop release packages.

---

## 4. Interfaces and Constraints

- **Desktop GUI**: Tauri v2 native window hosting a React 19 + MUI v9 frontend, using Material Design icons exclusively (no emojis in UI controls/logs) and pixel-aligned form controls.
- **Headless CLI**: `syncforge-cli` compiled without GUI/WebView dependencies (`--no-default-features`), plus automatic headless dispatch when CLI arguments are passed to `SyncForge`.
- **Self-Hosted Web App**: `syncforge-web` compiled with `--no-default-features --features web` (axum/tokio only, no WebView), configured entirely through `SYNCFORGE_*` environment variables (`SYNCFORGE_PORT`, `SYNCFORGE_STATIC_DIR`, `SYNCFORGE_CONFIG_DIR`, `SYNCFORGE_SOURCE_DIRS`, `SYNCFORGE_DEST_DIR`, `SYNCFORGE_BASE_PATH`, optional `SYNCFORGE_PASSWORD`), and shipped as a Docker container whose entrypoint drops privileges via `PUID`/`PGID`/`UMASK`. All filesystem access is confined to the configured mount roots.
- **External Binaries**: Requires `mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, and optionally `mpv` on `PATH` or in portable directories beside the executable (baked into the Docker runtime image for the web surface).
- **Target Platforms**: Windows (`x64` and `arm64`: NSIS installer, portable, and `syncforge-cli`), macOS (Apple Silicon `arm64` `.app` and `syncforge-cli`), and Linux (`x64` and `arm64`: AppImage, `.deb`, `.rpm`, and `syncforge-cli`).

---

## 5. Expectations

- Audio waveform synchronization computes millisecond offsets within a bounded search window (`±3000 ms`) without spawning external Python DSP runtimes.
- Media writes are non-destructive: failed or cancelled muxing never overwrites or corrupts existing target files.
- Subprocess output and progress stream in real time to the GUI terminal or CLI stderr/stdout.
- At most one media processing task executes at a time; concurrent task launches or update installations during an active task are rejected cleanly. The web surface honors the same invariant by running a server-side sequential job queue (one job at a time) instead of parallel execution.
- Web filesystem access never escapes the configured mount roots; source-file deletion requires explicit confirmation and is refused outside source mounts.

---

## 6. Out of Scope

- Video stream re-encoding or transcoding (video streams are always copied losslessly).
- Multi-user accounts, role-based access control, or commercial multi-tenant web hosting. The self-hosted Docker web surface is explicitly single-user: it may be protected by one optional shared password, but never by per-user accounts or RBAC.
- Cloud media storage or streaming playback server functionality.
- Commercial exploitation of the OpenSubtitles.com REST API.

---

## 7. Expected Deliverables

- Cross-platform desktop installers/bundles, standalone `syncforge-cli` binaries, and a self-hosted Docker image (`Dockerfile` + `docker-compose.yml`) for the `syncforge-web` mobile web surface.
- Living architecture, contract, data-model, and design documentation under `design/v1/` consistent with the codebase.
- Automated verification suites covering Rust core/features/CLI, Web GUI, mobile PWA, CLI shell escaping, and design-document consistency.
