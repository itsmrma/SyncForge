# SyncForge - Project Specification

**Document:** `design/v1/00-project-specification.md` (SPEC) · **Version:** 3.5.x baseline · **Scope:** Cross-platform local desktop, headless CLI, and AI-agent MCP media processing suite.

---

## 1. Goal

Media curators, home-server archivists, and fansub collectors maintain multi-track, multi-language video libraries (primarily Matroska/MKV). Aligning mismatched audio or subtitle streams from different releases traditionally requires manual Non-Linear Editor (NLE) timeline inspection, video re-encoding, or fragile one-off shell scripts.

**SyncForge** eliminates manual timeline guessing and video re-encoding by providing automated, millisecond-precision audio waveform synchronization, speech-to-subtitle alignment, stream filtering, in-place Matroska metadata flag editing, and lossless staged remuxing across three surfaces:

- a **Desktop GUI** (Tauri v2 + React);
- a **Headless CLI** (`syncforge-cli`, plus CLI dispatch from `SyncForge`);
- an **AI Agent MCP Server** (`syncforge-mcp` over stdio).

```mermaid
flowchart LR
    U["Media Curator / AI Agent"] -->|"GUI / CLI / MCP"| SF["SyncForge"]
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
        CORE["Rust Core Engine & Tauri Backend<br/><i>Audio FFT, 7 Modules, Task Guard, Updater</i>"]
        CLI["Headless CLI<br/><i>syncforge-cli</i>"]
        MCP["MCP Stdio Server<br/><i>Node.js</i>"]
    end
    subgraph EXT["Existing or External (NOT developed here)"]
        TOOLS["MKVToolNix, FFmpeg, ffsubsync, mpv"]
        OSUB["OpenSubtitles REST API v1"]
        GH["GitHub Releases Update Endpoint"]
        FS[("Local Filesystem / NAS & User Config")]
    end

    GUI --> CORE
    CLI --> CORE
    MCP --> TOOLS
    CORE --> TOOLS
    CORE --> FS
    CORE --> GH
    MCP --> OSUB
    MCP --> FS

    style EXT stroke-dasharray: 5 5
```

| Part | Role in the system | To be developed? |
|---|---|---|
| **Desktop GUI** | Interactive workspace for the 7 modules, batch matcher, live terminal, settings, and CLI exporter | **Yes** |
| **Rust Core Engine & Tauri Backend** | Pure-Rust FFT audio delay, 7 processing modes, cancellation, staged atomic muxing, metadata cache, IPC, updater | **Yes** |
| **Headless CLI** | Standalone `--no-default-features` binary and GUI-less CLI/script runner | **Yes** |
| **MCP Stdio Server** | Model Context Protocol server exposing tools, resources, and prompts to AI agents | **Yes** |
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
- **Headless CLI & Workflow Scripts**: Support all 7 modules via CLI flags (non-interactive or `stdin` fallback), declarative `.json` workflow scripts, and diagnostic subcommands.
- **AI Agent Automation (MCP)**: Expose media inspection, delay calculation, processing modules, batch execution, and OpenSubtitles workflows over MCP stdio.
- **Portable Tool Discovery & Auto-Updates**: Detect external CLI binaries in `PATH` or portable app-adjacent folders, and support signed automatic updates for desktop release packages.

---

## 4. Interfaces and Constraints

- **Desktop GUI**: Tauri v2 native window hosting a React 19 + MUI v9 frontend, using Material Design icons exclusively (no emojis in UI controls/logs) and pixel-aligned form controls.
- **Headless CLI**: `syncforge-cli` compiled without GUI/WebView dependencies (`--no-default-features`), plus automatic headless dispatch when CLI arguments are passed to `SyncForge`.
- **MCP Server**: Node.js (>= 18) stdio transport (`mcp/index.js`) speaking Model Context Protocol JSON-RPC 2.0.
- **External Binaries**: Requires `mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, and optionally `mpv` on `PATH` or in portable directories beside the executable.
- **Target Platforms**: Windows (NSIS installer and portable), macOS (universal `.app`), and Linux (AppImage and standalone binary).

---

## 5. Expectations

- Audio waveform synchronization computes millisecond offsets within a bounded search window (`±3000 ms`) without spawning external Python DSP runtimes.
- Media writes are non-destructive: failed or cancelled muxing never overwrites or corrupts existing target files.
- Subprocess output and progress stream in real time to the GUI terminal or CLI stderr/stdout.
- At most one media processing task executes at a time; concurrent task launches or update installations during an active task are rejected cleanly.

---

## 6. Out of Scope

- Video stream re-encoding or transcoding (video streams are always copied losslessly).
- Remote multi-user web hosting, user accounts, or network authentication.
- Cloud media storage or streaming playback server functionality.
- Commercial exploitation of the OpenSubtitles.com REST API.

---

## 7. Expected Deliverables

- Cross-platform desktop installers/bundles, standalone `syncforge-cli` binaries, and the `mcp/` server package.
- Living architecture, contract, data-model, and design documentation under `design/v1/` consistent with the codebase.
- Automated verification suites covering Rust core/features, Web GUI, MCP server, CLI shell escaping, and design-document consistency.
