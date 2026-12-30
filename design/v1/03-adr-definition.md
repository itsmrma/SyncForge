# ADR Definition

[<- Requirements](02-requirements.md)

**Document:** `design/v1/03-adr-definition.md` (ADRD) · **Answers:** *which open points need an Architecture Decision Record, and which are resolved by a brief design note?*

---

## Summary

| Open point | Question | ADR |
|---|---|---|
| [REQ.7.1](02-requirements.md#7-open-points-for-the-design) | How is millisecond audio waveform cross-correlation computed natively without external Python DSP dependencies? | [ADR-0001](adr/ADR-0001.md) |
| [REQ.7.2](02-requirements.md#7-open-points-for-the-design) | How are MKV outputs written so cancellation or crash never leaves a half-written target file? | [ADR-0002](adr/ADR-0002.md) |
| [REQ.7.3](02-requirements.md#7-open-points-for-the-design) | How do the Tauri desktop GUI and headless CLI share the exact same backend orchestration without coupling the CLI binary to WebView/GUI crates? | [ADR-0003](adr/ADR-0003.md) |
| [REQ.7.4](02-requirements.md#7-open-points-for-the-design) | How are repeated `mkvmerge -J` inspections avoided during batch workflows without serving stale track data after edits? | [ADR-0004](adr/ADR-0004.md) |
| [REQ.7.5](02-requirements.md#7-open-points-for-the-design) | How do GUI and CLI share persistent settings and OpenSubtitles credentials consistently across OSes? | [ADR-0005](adr/ADR-0005.md) |
| [REQ.7.6](02-requirements.md#7-open-points-for-the-design) | How is mutual exclusion guaranteed between media processing tasks and signed application update installation? | [ADR-0006](adr/ADR-0006.md) |
| [REQ.7.7](02-requirements.md#7-open-points-for-the-design) | How are external CLI subprocesses terminated cleanly on cancellation across Windows, macOS, and Linux? | No ADR |
| [REQ.7.8](02-requirements.md#7-open-points-for-the-design) | How does the self-hosted Docker mobile web surface reuse the single-task shared backend from phone browsers while keeping filesystem access sandboxed, job execution sequential and persisted, and authentication optional and single-user? | [ADR-0007](adr/ADR-0007.md) |

---

## 1. Pure-Rust Waveform Cross-Correlation

**Open point:** REQ.7.1 · **From:** FR-05, FR-07, QR-01, [OQ.2](01-open-questions-and-answers.md#2-audio-delay-window-and-unusable-audio)

*How is millisecond audio waveform cross-correlation computed natively without external Python DSP dependencies?*

**Why it needs a decision.** Audio delay calculation could shell out to Python/NumPy/SciPy, invoke FFmpeg filter chains, or compute FFT cross-correlation in Rust. The choice affects bundle size, runtime dependencies, and cross-platform determinism.

**Answered by:** [ADR-0001](adr/ADR-0001.md)

---

## 2. Atomic MKV Output Staging

**Open point:** REQ.7.2 · **From:** FR-10, QR-02, [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure), ASM-01

*How are MKV outputs written so cancellation or crash never leaves a half-written target file?*

**Why it needs a decision.** Writing directly to the final output path risks leaving corrupted `.mkv` files or destroying an existing target on cancel/crash. Staging strategies differ in disk-space overhead and rename atomicity.

**Answered by:** [ADR-0002](adr/ADR-0002.md)

---

## 3. Shared Orchestration Across GUI and Headless CLI

**Open point:** REQ.7.3 · **From:** FR-09, FR-12, QR-04, CON-01, [OQ.4](01-open-questions-and-answers.md#4-headless-cli-interaction-when-choices-are-omitted)

*How do the Tauri desktop GUI and headless CLI share the exact same backend orchestration without coupling the CLI binary to WebView/GUI crates?*

**Why it needs a decision.** Duplicating the 7 processing pipelines for CLI vs GUI would cause behavioral drift, while linking Tauri/WebView into `syncforge-cli` would break headless Linux server builds.

**Answered by:** [ADR-0003](adr/ADR-0003.md)

---

## 4. MKV Metadata Caching

**Open point:** REQ.7.4 · **From:** FR-01..FR-07, QR-01

*How are repeated `mkvmerge -J` inspections avoided during batch workflows without serving stale track data after edits?*

**Why it needs a decision.** Batch runs inspect the same MKV files multiple times (UI preview, track selection, muxing), yet in-place `mkvpropedit` or re-muxing modifies files on disk.

**Answered by:** [ADR-0004](adr/ADR-0004.md)

---

## 5. Cross-Surface Persistent Configuration

**Open point:** REQ.7.5 · **From:** FR-12, FR-13, QR-03, [OQ.5](01-open-questions-and-answers.md#5-shared-user-configuration-and-api-credentials)

*How do GUI and CLI share persistent settings and OpenSubtitles credentials consistently across OSes?*

**Why it needs a decision.** Both surfaces (Tauri Desktop GUI and standalone `syncforge-cli`) must read and write the same user preferences and API keys without diverging.

**Answered by:** [ADR-0005](adr/ADR-0005.md)

---

## 6. Mutual Exclusion Between Media Tasks and Updater

**Open point:** REQ.7.6 · **From:** FR-11, FR-14, QR-03, [OQ.6](01-open-questions-and-answers.md#6-concurrent-tasks-and-application-update-installation)

*How is mutual exclusion guaranteed between media processing tasks and signed application update installation?*

**Why it needs a decision.** Update installation replaces the running bundle and restarts the application; an independent lock would allow a race between starting a media job and restarting the app.

**Answered by:** [ADR-0006](adr/ADR-0006.md)

---

## 7. Cross-Platform Subprocess Group Termination

**Open point:** REQ.7.7 · **From:** FR-10, CON-04, [OQ.1](01-open-questions-and-answers.md#1-partial-outputs-on-cancellation-or-failure)

*How are external CLI subprocesses terminated cleanly on cancellation across Windows, macOS, and Linux?*

**Why it does not need an ADR.** There is a single standard OS mechanism on each platform encapsulated locally inside `src-tauri/src/core/processes.rs`: Unix uses `setsid()` + `killpg` (`SIGTERM` followed by `SIGKILL` after grace period), and Windows uses `CREATE_NEW_PROCESS_GROUP` + `taskkill /F /T`. Changing this implementation is local to one module and affects no interfaces.

---

## 8. Self-Hosted Docker Mobile-First Web Surface

**Open point:** REQ.7.8 · **From:** FR-15, FR-16, FR-17, FR-18, QR-06

*How does the self-hosted Docker mobile web surface reuse the single-task shared backend from phone browsers while keeping filesystem access sandboxed, job execution sequential and persisted, and authentication optional and single-user?*

**Why it needs a decision.** The third surface must run headless in a Docker container without WebView libraries, reuse the exact same `Api` orchestration as the GUI and CLI, confine phone-driven file browsing to operator-configured mount roots, batch jobs from possibly-disconnected phones without violating the single-task invariant, and stay single-user with only optional password protection. These choices shape the Cargo feature layout, the HTTP/WebSocket contract, the queue persistence format, and the container image.

**Answered by:** [ADR-0007](adr/ADR-0007.md)
