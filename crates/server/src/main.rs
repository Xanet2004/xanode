use std::{env, path::PathBuf, process::ExitCode};
use tokio::net::TcpListener;
use tracing_subscriber::fmt;
use xanode_core::config::{AppPaths, Config};

#[tokio::main]
async fn main() -> ExitCode {
    fmt().json().with_target(false).init();

    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    if arguments.first().is_some_and(|arg| arg == "--version") {
        println!("{}", xanode_server::build_info(false));
        return ExitCode::SUCCESS;
    }
    if arguments
        .first()
        .is_some_and(|arg| arg == "--verify-snapshot")
    {
        return if arguments.len() == 2
            && xanode_core::store::Store::verify_snapshot(&PathBuf::from(&arguments[1])).is_ok()
        {
            println!("Snapshot integrity verified.");
            ExitCode::SUCCESS
        } else {
            eprintln!("Snapshot verification failed.");
            ExitCode::FAILURE
        };
    }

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

    let data_dir = env::var_os("XANODE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or(paths.data_dir);
    if !data_dir.is_absolute()
        || data_dir.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case("SynologyDrive")
        })
        || data_dir.to_string_lossy().starts_with("\\\\")
    {
        tracing::error!(
            "The database must use an absolute local directory outside synchronized storage"
        );
        return ExitCode::FAILURE;
    }
    if arguments.first().is_some_and(|arg| arg == "--snapshot") {
        let source = data_dir.join("xanode.sqlite");
        return if arguments.len() == 2
            && source.is_file()
            && xanode_core::store::Store::snapshot_file(&source, &PathBuf::from(&arguments[1]))
                .is_ok()
        {
            println!("Snapshot created and verified.");
            ExitCode::SUCCESS
        } else {
            eprintln!("Snapshot creation failed.");
            ExitCode::FAILURE
        };
    }
    let listener = match TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(_) => {
            tracing::error!("Unable to bind the configured loopback address");
            return ExitCode::FAILURE;
        }
    };
    if std::fs::create_dir_all(&data_dir).is_err() {
        tracing::error!("Unable to prepare local storage");
        return ExitCode::FAILURE;
    }
    if let Err(message) = xanode_server::lifecycle::prepare_storage(&data_dir) {
        tracing::error!(message);
        return ExitCode::FAILURE;
    }
    let chat = match xanode_core::store::Store::open(&data_dir.join("xanode.sqlite"))
        .ok()
        .and_then(|store| {
            xanode_server::chat::Chat::configured(
                store,
                config.profiles,
                config.memory,
                config
                    .discovery
                    .or_else(|| override_path.is_none().then(Default::default)),
                config.system_context,
                config.assistant_role,
            )
            .ok()
        }) {
        Some(chat) => chat,
        None => {
            tracing::error!("Unable to initialize local chat storage or providers");
            return ExitCode::FAILURE;
        }
    };
    if let Some(archive) = config.archive
        && chat.configure_archive(archive).is_err()
    {
        tracing::warn!("Archive configuration is unavailable; local storage remains active");
    }
    if chat.configure_voice(config.voice).is_err() {
        tracing::error!("Invalid voice configuration");
        return ExitCode::FAILURE;
    }
    if chat.configure_vision(config.vision).is_err() {
        tracing::error!("Invalid vision configuration");
        return ExitCode::FAILURE;
    }
    if chat
        .configure_device_files(config.device_roots, &data_dir)
        .is_err()
    {
        tracing::error!("Invalid device root configuration");
        return ExitCode::FAILURE;
    }
    if chat.configure_mcp(config.mcp_servers).is_err() {
        tracing::error!("Invalid MCP configuration");
        return ExitCode::FAILURE;
    }
    if chat
        .configure_mcp_containers(config.mcp_containers)
        .is_err()
    {
        tracing::error!("Invalid isolated MCP configuration");
        return ExitCode::FAILURE;
    }
    if let Some(terminal) = config.terminal
        && let Err(code) = chat.configure_terminal(terminal).await
    {
        tracing::warn!(
            error_code = code,
            "Terminal isolation unavailable; terminal disabled"
        );
    }
    if chat
        .configure_project_commands(config.project_commands)
        .is_err()
    {
        tracing::error!("Invalid project command configuration");
        return ExitCode::FAILURE;
    }
    let admin_token = env::var("XANODE_ADMIN_TOKEN").ok();
    if config.remote.is_some() && admin_token.is_none() {
        tracing::error!("Remote access requires an admin token");
        return ExitCode::FAILURE;
    }
    let auth = match xanode_server::auth::Auth::new(chat.store().clone(), admin_token.as_deref()) {
        Ok(auth) => auth,
        Err(error) => {
            tracing::error!(message = error);
            return ExitCode::FAILURE;
        }
    };
    if auth
        .device_jobs()
        .configure(config.remote_device_roots)
        .is_err()
    {
        tracing::error!("Invalid remote device root configuration");
        return ExitCode::FAILURE;
    }
    let managed = arguments.iter().any(|arg| arg == "--managed") && config.remote.is_none();
    let lifecycle = match xanode_server::lifecycle::Lifecycle::new(
        &data_dir,
        managed,
        chat.clone(),
        auth.clone(),
    ) {
        Ok(value) => value,
        Err(message) => {
            tracing::error!(message);
            return ExitCode::FAILURE;
        }
    };
    if xanode_server::lifecycle::record_version(&data_dir).is_err() {
        tracing::error!("Unable to record the local Core version");
        return ExitCode::FAILURE;
    }
    tracing::info!("Core started");
    if xanode_server::remote::serve_managed(
        listener,
        chat,
        auth,
        config.remote,
        shutdown_signal(),
        Some(lifecycle),
    )
    .await
    .is_err()
    {
        tracing::error!("Core stopped with an error");
        return ExitCode::FAILURE;
    }
    tracing::info!("Core stopped");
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
