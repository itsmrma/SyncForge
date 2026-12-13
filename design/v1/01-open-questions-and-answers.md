# Open Questions and Answers

[<- Project Specification](00-project-specification.md)

**Document:** `design/v1/01-open-questions-and-answers.md` (OQ) · **Answers:** *what was unclear in the specification, and what did the stakeholders decide?*

---

## Summary

| Section | Question | From | Importance |
|---|---|---|---|
| [OQ.1](#1-partial-outputs-on-cancellation-or-failure) | What happens to output files when a task is cancelled or a subprocess fails mid-mux? | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.5](00-project-specification.md#5-expectations) | High |
| [OQ.2](#2-audio-delay-window-and-unusable-audio) | What is the maximum searchable audio delay window, and how are silent or mismatched-rate streams handled? | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.5](00-project-specification.md#5-expectations) | High |
| [OQ.3](#3-per-module-settings-and-direct-track-merge) | Do settings apply globally across all modules, and does Direct Track Merge alter track delays? | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | High |
| [OQ.4](#4-headless-cli-and-mcp-interaction-when-choices-are-omitted) | How must CLI and MCP executions behave when interactive track or pairing choices are omitted? | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | Medium |
| [OQ.5](#5-shared-user-configuration-and-api-credentials) | Where are persistent settings and OpenSubtitles credentials stored across GUI, CLI, and MCP? | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | High |
| [OQ.6](#6-concurrent-tasks-and-application-update-installation) | Can two media tasks or an application update install run at the same time? | [SPEC.3](00-project-specification.md#3-what-the-system-must-do), [SPEC.5](00-project-specification.md#5-expectations) | High |
| [OQ.7](#7-portable-external-tool-discovery) | How should external CLI binaries be located when not installed on system `PATH`? | [SPEC.4](00-project-specification.md#4-interfaces-and-constraints) | Medium |

---

## 1. Partial Outputs on Cancellation or Failure

**Question.** When a user cancels a running batch task or an external tool (`mkvmerge`, `ffmpeg`, `ffsubsync`, `mkvpropedit`) fails mid-operation, what happens to already-completed files, the in-flight output file, and in-place metadata edits?

**Why it matters.** Media files are large and irreplaceable if overwritten. Leaving truncated `.mkv` files or killing `mkvpropedit` mid-header write would corrupt a user's library.

**Answer.**
> Completed files from earlier batch items are **kept**. In-flight `.mkv` mux outputs must **never** appear at the final destination path if cancelled or failed; partial artifacts are removed. In-place `mkvpropedit` metadata edits finish their current header write before stopping.

**Left to the team:** Choose the staging/atomic commit mechanism and cross-platform subprocess-tree termination strategy.

---

## 2. Audio Delay Window and Unusable Audio

**Question.** What is the maximum audio delay window SyncForge searches during waveform alignment, and what should happen if an audio segment is silent or the two streams have mismatched sample rates?

**Why it matters.** Unbounded cross-correlation can match false echoes far away from dialogue, while silently defaulting to `0 ms` on broken audio would produce desynced output without warning.

**Answer.**
> The audio waveform delay search window is bounded to **`±3000 ms`**. If either audio segment is empty, silent (zero standard deviation), or has mismatched sample rates, the analysis must **fail with an explicit error** rather than guessing `0 ms`.

**Left to the team:** Decide how waveform extraction and FFT cross-correlation are implemented.

---

## 3. Per-Module Settings and Direct Track Merge

**Question.** Should synchronization and transcoding settings (such as `auto_audio`, `auto_subs`, `max_offset`, and `opus_mode`) apply globally to every module, and should `custom_merge` adjust track delays?

**Why it matters.** Applying `ffsubsync` or waveform delay automatically inside `custom_merge` or `set_default` would silently alter media that the user explicitly asked to merge or flag without sync.

**Answer.**
> **No.** Settings are strictly **per-module**: each module reads only its applicable flags. Specifically, `custom_merge` (Direct Track Merge) must **never** run waveform sync or `ffsubsync` and must **never** alter track delays.

---

## 4. Headless CLI and MCP Interaction When Choices Are Omitted

**Question.** In the Desktop GUI, track selection and batch pairing use modal dialogs. How should `syncforge-cli` and the MCP server behave when those choices are not passed upfront?

**Why it matters.** Automated shell scripts, cron jobs, and AI agents cannot click GUI dialogs and will hang indefinitely if a backend blocks on an unanswered prompt.

**Answer.**
> - `syncforge-cli` supports an unattended mode (`-y` / `--yes`) with semantic track selectors (IDs, ISO language codes, `a:`/`s:`/`v:` prefixes, `all`, `none`, `skip`) and sorted 1:1 pairing; when `-y` is omitted, it falls back to interactive `stdin` prompts.
> - MCP tools never block on interactive prompts; they require structured JSON parameters and return structured results or errors immediately.

**Left to the team:** Design how the backend orchestration (`Api`) supports both GUI dialogs and headless CLI/script execution without duplicating module logic.

---

## 5. Shared User Configuration and API Credentials

**Question.** Where are user preferences (such as default output directory, Opus defaults, and OpenSubtitles API keys) persisted so GUI, CLI, and MCP stay consistent without leaking secrets into the repository?

**Why it matters.** Users configure OpenSubtitles once in Settings and expect CLI and MCP tools to reuse it, while credentials must never be committed to source control or echoed in logs.

**Answer.**
> Persist user configuration in a local JSON file outside the repository: `~/.config/syncforge/config.json` on Linux/macOS and `%APPDATA%\syncforge\config.json` on Windows.

**Left to the team:** Define the JSON read/write helpers and precedence between user config defaults and per-run overrides.

---

## 6. Concurrent Tasks and Application Update Installation

**Question.** May two media processing tasks run concurrently, or may an application update install and restart the app while a media task is running?

**Why it matters.** Concurrent tasks contend on disk I/O, progress bars, and `repeat_state`; restarting for an update mid-mux would abort user media writes.

**Answer.**
> **No.** At most one media processing task runs at a time; a concurrent `run_module` call returns `busy`. Installing a downloaded update must be refused while a media task is active, and starting a new media task must be blocked while an update installation is in progress.

**Left to the team:** Choose the mutual-exclusion mechanism shared by task execution and update installation.

---

## 7. Portable External Tool Discovery

**Question.** How should SyncForge locate `mkvmerge`, `mkvextract`, `mkvpropedit`, `ffmpeg`, `ffsubsync`, and `mpv` on machines where users do not install them globally on `PATH`?

**Why it matters.** Many desktop users prefer portable bundles without modifying system environment variables, and need immediate visibility into missing tools.

**Answer.**
> Search portable locations beside the running executable (including macOS `.app` parent directory, Linux AppImage directory, and common subdirectories like `bin/`, `tools/`, `ffmpeg/`, `mkvtoolnix/`, `ffsubsync/`, `mpv/`) before falling back to system `PATH`, and expose live found/missing status in Settings, CLI (`tools`), and MCP (`syncforge_check_dependencies`).
