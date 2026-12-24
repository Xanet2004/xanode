use crate::{auth::Auth, chat::Chat, health};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{future::Future, io, time::Duration};
use tokio::net::TcpListener;
use xanode_core::config::RemoteConfig;

pub fn router(chat: Chat, auth: Auth, config: &RemoteConfig) -> Router {
    let workers = chat.workers();
    let mut router = Router::new()
        .route("/health", get(health))
        .route("/v1/health", get(health))
        .merge(crate::chat::remote_routes(chat, auth.clone()))
        .merge(crate::worker::routes(workers, auth.clone()))
        .merge(crate::device_agent::remote_routes(auth.clone()))
        .merge(crate::auth::pairing_routes(auth));
    if let Some(root) = &config.web_root {
        router = router
            .route_service(
                "/",
                tower_http::services::ServeFile::new(root.join("index.html")),
            )
            .nest_service(
                "/assets",
                tower_http::services::ServeDir::new(root.join("assets")),
            );
    }
    let origin = config.origin.clone();
    router.layer(crate::chat::cors()).layer(middleware::from_fn(
        move |request: Request<Body>, next: Next| {
            let origin = origin.clone();
            async move { guard(request, next, &origin).await }
        },
    ))
}

async fn guard(request: Request<Body>, next: Next, origin: &str) -> Response {
    let authority = origin.trim_start_matches("https://");
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| request.uri().authority().map(|a| a.as_str()));
    let allowed_host = host
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
        .zip(authority.parse::<axum::http::uri::Authority>().ok())
        .is_some_and(|(actual, expected)| {
            actual.host().eq_ignore_ascii_case(expected.host())
                && actual.port_u16().unwrap_or(443) == expected.port_u16().unwrap_or(443)
        });
    let allowed_origin = request
        .headers()
        .get(header::ORIGIN)
        .is_none_or(|v| v == origin || crate::chat::ORIGINS.iter().any(|a| v == *a));
    if !allowed_host || !allowed_origin {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,header::HeaderValue::from_static("default-src 'self'; connect-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"));
    response
}

pub async fn serve(
    local: TcpListener,
    chat: Chat,
    auth: Auth,
    remote: Option<RemoteConfig>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_managed(local, chat, auth, remote, shutdown, None).await
}

pub async fn serve_managed(
    local: TcpListener,
    chat: Chat,
    auth: Auth,
    remote: Option<RemoteConfig>,
    shutdown: impl Future<Output = ()> + Send + 'static,
    lifecycle: Option<crate::lifecycle::Lifecycle>,
) -> io::Result<()> {
    if !local.local_addr()?.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The local server requires a loopback listener",
        ));
    }
    if remote.as_ref().is_some_and(|config| !config.validate()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid remote TLS configuration",
        ));
    }
    let admin_shutdown = auth.shutdown_signal();
    let mut local_router = crate::router_with_chat(chat.clone())
        .merge(crate::auth::admin_routes(auth.clone()))
        .merge(crate::device_agent::owner_routes(auth.clone()));
    if local.local_addr()?.port() == 3210
        && let Some(web) = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|directory| directory.join("web")))
        && web.join("index.html").is_file()
    {
        local_router = local_router
            .route_service(
                "/",
                tower_http::services::ServeFile::new(web.join("index.html")),
            )
            .nest_service(
                "/assets",
                tower_http::services::ServeDir::new(web.join("assets")),
            );
    }
    if let Some(lifecycle) = lifecycle {
        local_router = lifecycle.attach(local_router);
    }
    let remote_server = if let Some(config) = remote {
        let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(
            &config.cert_file,
            &config.key_file,
        )
        .await?;
        let listener = std::net::TcpListener::bind(config.bind)?;
        listener.set_nonblocking(true)?;
        Some((listener, tls, router(chat.clone(), auth, &config)))
    } else {
        None
    };
    let signal = tokio_util::sync::CancellationToken::new();
    let handle = axum_server::Handle::new();
    let stop = signal.clone();
    let remote_handle = handle.clone();
    let shutdown_chat = chat.clone();
    let shutdown_task = tokio::spawn(async move {
        tokio::select! {_=shutdown=>{},_=admin_shutdown.cancelled()=>{}}
        stop.cancel();
        remote_handle.graceful_shutdown(Some(Duration::from_secs(5)));
        shutdown_chat.shutdown().await;
    });
    let run_local =
        axum::serve(local, local_router).with_graceful_shutdown(signal.clone().cancelled_owned());
    let result = if let Some((listener, tls, router)) = remote_server {
        tokio::try_join!(run_local, async {
            axum_server::from_tcp_rustls(listener, tls)?
                .handle(handle)
                .serve(router.into_make_service())
                .await
        })
        .map(|_| ())
    } else {
        run_local.await
    };
    if signal.is_cancelled() {
        let _ = shutdown_task.await;
    } else {
        shutdown_task.abort();
        chat.shutdown().await;
    }
    result
}
