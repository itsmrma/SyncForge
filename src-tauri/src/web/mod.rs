//! Web server module for SyncForge (gated behind the `web` Cargo feature).
//!
//! Stub seam for the upcoming web backend; server logic lands in later
//! increments. Only the placeholder exists so the crate compiles with
//! `--features web`.

pub mod inspect;
pub mod naming;
pub mod sandbox;

pub fn placeholder() {}