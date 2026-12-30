//! Headless SyncForge web server (`syncforge-web`).
//!
//! Reads its configuration from `SYNCFORGE_*` environment variables, serves
//! the Axum HTTP/WebSocket API on `0.0.0.0:<SYNCFORGE_PORT>` and runs the
//! sequential job queue worker. Shuts down gracefully on SIGINT/SIGTERM.

use std::sync::Arc;

use syncforge_lib::web::routes::{build_router, AppState};
use syncforge_lib::web::sandbox::WebConfig;

#[tokio::main]
async fn main() {
    syncforge_lib::core::processes::setup_environment();

    let config = Arc::new(WebConfig::from_env());
    let state = AppState::new(config.clone());
    state.queue.spawn_worker();

    let app = build_router(state.clone());
    let addr = std::net::SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, config.port));

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("syncforge-web: cannot bind {}: {}", addr, e);
            std::process::exit(1);
        }
    };

    eprintln!(
        "syncforge-web: listening on {} (base path '{}', auth {})",
        addr,
        config.base_path,
        if config.password.is_some() {
            "enabled"
        } else {
            "disabled"
        }
    );

    let shutdown_state = state.clone();
    let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown_signal().await;
        // Cooperative shutdown: cancel the running job so its worker
        // unwinds through `check_cancelled` and removes partial staging
        // artifacts while the HTTP connections drain.
        shutdown_state.queue.shutdown();
    });

    if let Err(e) = serve.await {
        eprintln!("syncforge-web: server error: {}", e);
        std::process::exit(1);
    }

    // Wait for the worker thread to finish cancelling the current job,
    // cleaning up partial artifacts and persisting `jobs.json` before the
    // process exits.
    state.queue.join_worker();
}

/// Resolves when SIGINT or SIGTERM is received, triggering graceful shutdown.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                let _ = signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}