//! Web server module for SyncForge (gated behind the `web` Cargo feature).
//!
//! Headless job backend: sandboxed filesystem access, Radarr/Sonarr-style
//! naming, media inspection, a non-interactive [`bridge::WebJobBridge`] and a
//! sequential [`queue::JobQueue`] with persisted history and presets.

pub mod bridge;
pub mod inspect;
pub mod naming;
pub mod queue;
pub mod sandbox;

/// Stub seam kept until the Axum HTTP server lands (see ticket non-goals);
/// consumed by the `syncforge-web` binary.
pub fn placeholder() {}
