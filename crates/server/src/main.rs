use std::{env, path::PathBuf, process::ExitCode};
use tokio::net::TcpListener;
use tracing_subscriber::fmt;
use xanode_core::config::{AppPaths, Config};

#[tokio::main]
async fn main() -> ExitCode {
    fmt().json().with_target(false).init();

    let paths = match AppPaths::discover() {
        Ok(paths) => paths,
        Err(error) => {
            tracing::error!(message = %error);
            return ExitCode::FAILURE;
        }
    };
    let override_path = env::var_os("XANODE_CONFIG").map(PathBuf::from);
    let config = match Config::load(&paths, override_path.as_deref()) {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(message = %error);
            return ExitCode::FAILURE;
        }
    };
    let listener = match TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(_) => {
            tracing::error!("Unable to bind the configured loopback address");
            return ExitCode::FAILURE;
        }
    };

    tracing::info!("Health server started");
    if xanode_server::serve(listener, shutdown_signal())
        .await
        .is_err()
    {
        tracing::error!("Health server stopped with an error");
        return ExitCode::FAILURE;
    }
    tracing::info!("Health server stopped");
    ExitCode::SUCCESS
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {},
                    _ = terminate.recv() => {},
                }
            }
            Err(_) => {
                tracing::warn!("Terminate signal handler is unavailable");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    if tokio::signal::ctrl_c().await.is_err() {
        tracing::warn!("Interrupt signal handler is unavailable");
    }
}
