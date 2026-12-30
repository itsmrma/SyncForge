//! Web server module for SyncForge (gated behind the `web` Cargo feature).
//!
//! Headless job backend: sandboxed filesystem access, Radarr/Sonarr-style
//! naming, media inspection, a non-interactive [`bridge::WebJobBridge`] and a
//! sequential [`queue::JobQueue`] with persisted history and presets.

pub mod auth;
pub mod bridge;
pub mod inspect;
pub mod naming;
pub mod queue;
pub mod routes;
pub mod sandbox;
