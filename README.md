# SyncForge

<p align="center">
  <img src="web/public/icon.svg" alt="SyncForge logo" width="112" height="112" />
</p>

SyncForge batch-processes video files with MKVToolNix, FFmpeg, and `ffsubsync`,
powered by a native **Rust** backend and **Tauri v2** desktop interface.

<p align="center">
  <img src="assets/syncforge-preview.gif" alt="SyncForge Preview" width="100%" />
</p>

**[3.5.5 — Full-Screen Settings & 5-Target Releases](https://github.com/itsmrma/SyncForge/releases/tag/v3.5.5)**
turns Settings into a dedicated two-pane full-screen view, simplifies workspace and sidebar navigation, expands `syncforge-cli` with OpenSubtitles and media utilities, and publishes five release targets (Windows x64/arm64, Linux x64/arm64, macOS Apple Silicon). See [CHANGELOG.md](CHANGELOG.md).

> [!NOTE]
> **Personal Project & Disclaimer**: SyncForge is a personal project developed for individual media workflows. The pre-compiled executables and release bundles are provided "as is", without any guarantee or warranty of correct functioning, stability, or compatibility with your setup. Use at your own discretion, and always maintain backups of your original media files before modifying them.

## Features

- **Remove & Filter Tracks:** remove unwanted audio/subtitle tracks and optionally convert audio to Opus.
- **Set Default & Forced Flags:** edit MKV metadata in-place without remuxing.
- **Sync Subtitle Files to Audio:** align external subtitle files (.srt, .ass) to video speech/audio using the `ffsubsync` executable.
- **Extract & Sync Subs from MKV:** extract, synchronize, and inject subtitles from another video.
- **Waveform Audio Sync & Merge:** synchronize and merge source audio/subtitles using native Rust FFT waveform analysis.
- **Direct Track Merge (No Sync):** combine selected tracks from two videos or batches of videos (direct lossless remux without sync).
- **Self-Sync Audio & Subtitles (In-Place):** synchronize audio delay, subtitle tracks, or both within an existing standalone video file against reference dialogue/speech in-place, without requiring external video files or secondary muxing.
- **Headless CLI & Script Automation (`syncforge-cli`):** lightweight standalone CLI tool (compiled without WebView/GUI dependencies) supporting all 7 modules via CLI flags or `.json` workflow scripts, plus a built-in **CLI Command** generator in the GUI.
- **Live Tool Detection (Portable Mode):** real-time indicators in Settings (**Settings → System & Updates**) showing whether external CLI tools (`mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, `mpv`) are found in `PATH` or the local app directory, with green/red status badges and detected path tooltips.
- **Online Subtitle Search (OpenSubtitles):** find, download, hash-match, and auto-align subtitles directly from `syncforge-cli opensubtitles` by title, IMDb/TMDb ID, episode, or exact 64-bit video `moviehash`, sharing credentials with GUI Settings.
- **Docker & Mobile-First Web App (PWA):** self-host SyncForge as a headless Rust web server with an installable mobile PWA (`web-mobile/`) for managing files, workflows, presets, and the live job queue from a phone or browser.

Track dialogs show MKVToolNix IDs, language, codec, names, and flags. The sidebar
collapses to an icon rail, wraps long module titles onto multiple lines for full readability when resized, and prevents text selection during drag gestures. Use **File** or
**Folder** to select each target/source; external subtitles also accept a single
subtitle file. File and folder inputs can be combined. Output remains a folder;
leave it empty to use the target file's parent folder or the target folder.
**Repeat Last** restores files, folders, and the confirmed source ordering, with new files appended for
review. Scroll up to pause terminal following; scroll down or press **Go to end**
to resume. Task results appear in the app and optional desktop notifications.

**Stop task** interrupts analysis and tool processes. Completed mux outputs are
kept and partial output is removed. In-place metadata edits finish their current
write before stopping. Keep backups of media you intend to modify.

## Download and requirements

Download Windows (`x64` and `arm64`) installer/portable editions, the macOS Apple Silicon app, and Linux (`x64` and `arm64`) AppImage, `.deb`, and `.rpm` packages from
[GitHub Releases](https://github.com/itsmrma/SyncForge/releases).

On Windows, choose **`SyncForge-Windows-<arch>-<version>-setup.exe`** (`x64` or `arm64`) for a per-user installation
with automatic updates, or **`SyncForge-Windows-<arch>-<version>-portable.exe`** to run without
installing. On macOS (Apple Silicon), extract **`SyncForge-macOS-AppleSilicon-<version>-app.zip`** and run
**SyncForge.app**. On Linux, use
**`SyncForge-Linux-<arch>-<version>.AppImage`** (`x64` or `arm64`) for automatic updates; make it executable
with `chmod +x` and keep it in a writable folder. Native **`.deb`** and **`.rpm`** packages are also
available for manual updates. Standalone **`syncforge-cli`** archives/executables are published for every platform.

In all supported editions, **Settings → System & Updates**
controls automatic downloads, checks for updates manually, and shows progress and release
notes. Updates are checked at startup and every four hours. Once a signed update is
downloaded, choose **Restart to install** after media processing finishes. Settings and
external media tools beside the app are preserved. Windows portable, Linux `.deb`/`.rpm`, and
development builds use manual downloads. Existing Windows portable users need to
install the Windows edition once.

macOS builds use ad-hoc code signing and signed Tauri update archives without an Apple
Developer account. They are not Apple-notarized, so Gatekeeper can require manual approval.

See [Automatic update release setup](docs/automatic-updates.md) for signing and release maintenance.

SyncForge interfaces with external CLI tools. You have two convenient options:
1. **Portable Mode (No installation required)**: Simply drop the executables (`mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, `mpv` or their folders `tools/`, `bin/`) directly in the same folder as the `SyncForge` executable, next to `SyncForge.app` on macOS, or next to the Linux AppImage file.
2. **System Installation**: Install them via your package manager (`winget`, `choco`, `brew`, `apt`, `pip`) and make them available on `PATH`.

- **MKVToolNix** (`mkvmerge`, `mkvextract`, `mkvpropedit`) — for MKV remuxing, metadata editing, and track extraction.
- **FFmpeg** (`ffmpeg`) — for audio waveform extraction and Opus audio encoding.
- **ffsubsync** (`ffsubsync`) — for speech-to-subtitle synchronization (install via `pip install ffsubsync`, `brew install ffsubsync`, or place the executable in the app folder).
- **mpv** (`mpv`, optional) — for real-time audio and subtitle synchronization auditioning before muxing (`Preview sync with mpv before muxing`).

*(Note: Audio delay cross-correlation in WaveSync Injection is computed natively by SyncForge's built-in Rust FFT engine without external dependencies).*

## Headless CLI & Script Automation (`syncforge-cli`)

SyncForge provides a lightweight, standalone CLI binary (**`syncforge-cli`**) compiled without GUI or WebView dependencies (`--no-default-features`), alongside an integrated **CLI Command** generator inside the desktop GUI.

- **All 7 Modules Supported**: Run `stream_manager`, `set_default`, `sync_subs`, `sync_subs_mkv`, `injection`, `custom_merge`, and `internal_sync` directly from the terminal.
- **Automated & Interactive Modes**: Pass semantic CLI flags (by track ID `1,2` or language code `ita,eng,jpn`) with `-y` (`--yes`) for 100% unattended scripting, or omit flags to use interactive `stdin` prompts.
- **JSON Workflow Scripts**: Execute single tasks or multi-step pipelines with `syncforge-cli script workflow.json`.
- **OpenSubtitles & Standalone Utilities**: Search, download, and auto-sync subtitles (`syncforge-cli opensubtitles`), extract tracks or font attachments (`syncforge-cli extract`), convert audio to Opus (`syncforge-cli convert-opus`), align standalone subtitle files (`syncforge-cli sync-sub`), and diagnose episode pairing (`syncforge-cli match`).
- **Diagnostic Subcommands**: Inspect media (`syncforge-cli inspect`), calculate FFT audio delay (`syncforge-cli delay`), preview sync in `mpv` (`syncforge-cli preview`), and verify external tools (`syncforge-cli tools`).
- See **[CLI.md](CLI.md)** for the complete CLI guide, flag reference, and JSON script examples.

## Docker & Mobile Web App (PWA)

SyncForge can also run headless in Docker, serving an installable mobile-first PWA (`web-mobile/`) backed by a JSON/WebSocket API.

- **Pre-built `:dev` image (multi-arch `amd64` / `arm64`)**: automatically published from `main` to `ghcr.io/itsmrma/syncforge:dev`.
- **Docker Compose**: run `docker compose up -d` using [`docker-compose.yml`](docker-compose.yml) (builds locally as `syncforge:local` on port `8080`, mounting `./media/source`, `./media/dest`, and `./config`).
- **Environment variables**: `PUID`/`PGID`/`UMASK` for file ownership, plus optional `SYNCFORGE_PORT`, `SYNCFORGE_SOURCE_DIRS`, `SYNCFORGE_DEST_DIR`, `SYNCFORGE_CONFIG_DIR`, `SYNCFORGE_PASSWORD` (password protection), and `SYNCFORGE_BASE_PATH` (reverse-proxy sub-path).
- **Mobile PWA features**:
  - Add to Home Screen support (iOS & Android) with full-screen standalone layout (`100vh` fix for WebKit Bug 254868 + safe-area insets) and network-first HTML navigation in the service worker (`sw.js`) so installed apps receive updates on launch.
  - Persistent **Display** text scale (`100%`, `115%`, `130%`, `145%`) under Settings, tap-to-home brand header, and reduced-motion-aware view/press animations.

## Run from source (Development)

### Common Prerequisites

1. **[Rust](https://rustup.rs/)** (stable toolchain, `1.92+` — see `src-tauri/Cargo.toml`).
2. **[Node.js](https://nodejs.org/)** (`v18+`, `v22` LTS recommended).
3. **External CLI tools** available on `PATH` (or placed alongside the binary in portable mode): `mkvmerge`, `mkvextract`, `mkvpropedit` (MKVToolNix), `ffmpeg`, `ffsubsync`, and optionally `mpv`.

### OS-Specific Prerequisites

#### Linux

Install the Tauri v2 system libraries and build tools for your distribution:

- **Ubuntu / Debian**:
  ```sh
  sudo apt-get update
  sudo apt-get install -y build-essential curl wget file libssl-dev libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf libayatana-appindicator3-dev
  ```
  *(On older Debian/Ubuntu releases where `libayatana-appindicator3-dev` is unavailable, use `libappindicator3-dev` instead.)*

- **Fedora**:
  ```sh
  sudo dnf group install -y "c-development"
  sudo dnf install -y webkit2gtk4.1-devel gtk3-devel librsvg2-devel libappindicator-gtk3-devel openssl-devel patchelf curl wget file
  ```

- **Arch Linux**:
  ```sh
  sudo pacman -Syu --needed base-devel webkit2gtk-4.1 gtk3 librsvg libappindicator-gtk3 appmenu-gtk-module openssl patchelf curl wget file
  ```

#### macOS

1. Install **Xcode Command Line Tools**:
   ```sh
   xcode-select --install
   ```
2. Install Rust (`rustup`) and Node.js (e.g. via [Homebrew](https://brew.sh/)):
   ```sh
   brew install node mkvtoolnix ffmpeg ffsubsync
   ```

#### Windows

1. Install **[Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)** (select the **"Desktop development with C++"** workload).
2. Ensure **Microsoft Edge WebView2 Runtime** is installed (pre-installed on Windows 11 and most Windows 10 systems).
3. Install Rust (`rustup`, MSVC toolchain) and Node.js (PowerShell):
   ```powershell
   winget install Rustlang.Rustup OpenJS.NodeJS.LTS
   ```

### Start the App in Dev Mode

From the repository root (`SyncForge/`), install the frontend dependencies and launch Tauri dev mode (which automatically starts the Vite dev server on `http://127.0.0.1:5173` and compiles/opens the native window):

```sh
git clone https://github.com/itsmrma/SyncForge.git
cd SyncForge
npm --prefix web ci
npm run dev
```

Other useful development commands from the repository root:
- **Frontend only** (Vite dev server with browser mocks, no Rust/Tauri window): `npm run web:dev`
- **Headless CLI** (`syncforge-cli`, without GUI/WebView dependencies): `cargo run --no-default-features --bin syncforge-cli -- --help`
- **Production bundle**: `npm run build`

## Development

Rust backend code is under `src-tauri/src`, separated into `core`, `features`, and `ui`.
React frontend source is under `web/src` (desktop GUI) and `web-mobile/src` (mobile PWA),
with separate components, module definitions, IPC/API bridges, and themes.
Rust regression, cancellation, and integration tests are in `src-tauri/tests`; browser
integration tests are in `web/tests` and `web-mobile/tests`.

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for structure, test, and build commands.

## Project Design & Documentation

Living architecture, requirements, ADRs, data model, contracts, and software design documents live under [`design/v1/`](design/v1/00-project-specification.md):

- [Project Specification (`00-project-specification.md`)](design/v1/00-project-specification.md)
- [Open Questions and Answers (`01-open-questions-and-answers.md`)](design/v1/01-open-questions-and-answers.md)
- [Requirements (`02-requirements.md`)](design/v1/02-requirements.md)
- [ADR Definition & ADRs (`03-adr-definition.md`)](design/v1/03-adr-definition.md)
- [Architecture and Components (`04-architecture.md`)](design/v1/04-architecture.md)
- [Data Model (`05-data-model.md`)](design/v1/05-data-model.md)
- [Communication Contracts (`06-contracts.md`)](design/v1/06-contracts.md)
- [Software Design (`07-software-design.md`)](design/v1/07-software-design.md)
- [Implementation Plan (`08-implementation-plan.md`)](design/v1/08-implementation-plan.md)

Run `npm run docs:check` from the repository root to verify traceability, backward-only links, and diagram rules.

## Licenses and Third-Party Credits

SyncForge is licensed under the [MIT License](LICENSE).

### Bundled & Embedded Assets
- **Inter Font Family**: Copyright (c) 2016 The Inter Project Authors, licensed under the [SIL Open Font License 1.1](web/public/Inter-LICENSE.txt). Included in builds and distributions.
- **Material Design Icons & MUI**: Copyright (c) Google LLC ([Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0)) and Material-UI SAS ([MIT License](https://github.com/mui/material-ui/blob/master/LICENSE)).

### External Tools & APIs
- **MKVToolNix** (`mkvmerge`, `mkvextract`, `mkvpropedit`): Copyright (c) Moritz Bunkus, licensed under the [GNU General Public License v2 (GPL-2.0)](https://www.gnu.org/licenses/old-licenses/gpl-2.0.html).
- **FFmpeg** (`ffmpeg`): Copyright (c) FFmpeg developers, licensed under the [GNU LGPL v2.1+ or GPL v2+](https://ffmpeg.org/legal.html) depending on configuration.
- **ffsubsync**: Copyright (c) 2018 Stephen Macke, licensed under the [MIT License](web/public/ffsubsync-LICENSE.txt).
- **OpenSubtitles.com REST API**: Non-commercial community subtitle database for personal use. Requires user-provided Consumer API Key (`OPENSUBTITLES_API_KEY`). Prohibited for commercial exploitation without an enterprise agreement with OpenSubtitles.

