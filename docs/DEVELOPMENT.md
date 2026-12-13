# Development

Backend application code lives in `src-tauri/src` (Rust + Tauri v2). `core` contains
shared media, audio FFT cross-correlation, process, notification, and task utilities;
`features` contains the seven processing modes; `ui` implements the desktop state
manager and frontend bridge; `cli.rs` and `bin/syncforge-cli.rs` implement the
standalone headless CLI. `lib.rs` and `main.rs` wire Tauri v2 IPC commands,
window lifecycle events, and headless CLI dispatch.

The frontend source is in `web/src`. Vite builds into `web/dist`, which Tauri embeds
into the native binary. The MCP stdio server lives in `mcp/`, and living project
design documentation lives in `design/v1/`.

## Source setup

Install Rust (`rustup`) and Node.js, then run:

```sh
cd web
npm ci
npm run build
npx tauri dev
```

MKVToolNix (`mkvmerge`, `mkvextract`, `mkvpropedit`), FFmpeg (`ffmpeg`), and
`ffsubsync` must be available on `PATH`.

## Verification

```sh
cd web
npm run lint
npm run build
npx playwright install --only-shell chromium
npm test
cd ..
cargo test --workspace
npm run mcp:test
npm run docs:check
```

Browser tests cover file/folder selection, dialogs, source ordering, sidebar
collapse/resize, terminal scrolling, module-specific settings, and Tauri v2 IPC.
Rust tests verify task lifecycle, cancellation, staged muxing, metadata caching,
pure-Rust FFT waveform alignment, and all seven processing modes.
MCP and design checks verify stdio server tools/resources/prompts and `design/v1/`
traceability and consistency rules.

## Distributions

Build the standalone desktop executable with Tauri:

```sh
cd web
npm ci
npm run build
npx tauri build --no-bundle
```

The compiled binary is written to `target/release/SyncForge` (or `SyncForge.exe` on Windows).
