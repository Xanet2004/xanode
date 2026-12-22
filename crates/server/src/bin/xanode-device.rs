use futures_util::StreamExt;
use reqwest::{Client, StatusCode, Url};
use serde_json::json;
use std::{env, path::PathBuf, process::ExitCode, time::Duration};
use xanode_core::{
    config::{AppPaths, Config},
    device_files::DeviceFiles,
    devices::now,
};
use xanode_server::device_agent::{Completion, Job};

async fn run() -> Result<(), ()> {
    let url = Url::parse(&env::var("XANODE_CORE_URL").map_err(|_| ())?).map_err(|_| ())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(());
    }
    let token = env::var("XANODE_DEVICE_TOKEN").map_err(|_| ())?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(());
    }
    let mut builder = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8));
    if let Some(path) = env::var_os("XANODE_CA_FILE") {
        builder = builder.add_root_certificate(
            reqwest::Certificate::from_pem(&std::fs::read(path).map_err(|_| ())?)
                .map_err(|_| ())?,
        );
    }
    let client = builder.build().map_err(|_| ())?;
    let origin = url.origin().ascii_serialization();
    let paths = AppPaths::discover().map_err(|_| ())?;
    let config_file = PathBuf::from(env::var_os("XANODE_DEVICE_CONFIG").ok_or(())?);
    let config = Config::load(&paths, Some(&config_file)).map_err(|_| ())?;
    if config.device_roots.is_empty() || config.device_roots.iter().any(|r| r.writable) {
        return Err(());
    }
    let data_dir = env::var_os("XANODE_DEVICE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or(paths.data_dir);
    if !data_dir.is_absolute() {
        return Err(());
    }
    std::fs::create_dir_all(&data_dir).map_err(|_| ())?;
    let files = DeviceFiles::new(config.device_roots, &data_dir).map_err(|_| ())?;
    let work = async {
        loop {
            if let Ok(response) = client
                .post(format!("{origin}/v1/device-agent/jobs"))
                .bearer_auth(&token)
                .send()
                .await
            {
                if matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                ) {
                    return Err(());
                }
                if response.status().is_success() {
                    let mut stream = response.bytes_stream();
                    let mut bytes = Vec::new();
                    while let Some(chunk) = stream.next().await {
                        let chunk = chunk.map_err(|_| ())?;
                        if bytes.len() + chunk.len() > 16384 {
                            return Err(());
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    if let Some(job) =
                        serde_json::from_slice::<Option<Job>>(&bytes).map_err(|_| ())?
                        && job.expires_at > now()
                        && uuid::Uuid::parse_str(&job.id).is_ok()
                        && matches!(
                            job.operation.name.as_str(),
                            "file_list" | "file_read" | "file_search"
                        )
                    {
                        let result = files
                            .read_scoped(
                                &job.operation.workspace_id,
                                &job.operation.name,
                                &job.operation.arguments,
                            )
                            .unwrap_or_else(|_| json!({"error":"file_operation_denied"}));
                        let result = if result.to_string().len() > 8192 {
                            json!({"error":"tool_result_too_large"})
                        } else {
                            result
                        };
                        let _ = client
                            .post(format!("{origin}/v1/device-agent/jobs/{}", job.id))
                            .bearer_auth(&token)
                            .json(&Completion {
                                lease: job.lease,
                                result,
                            })
                            .send()
                            .await;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    };
    tokio::select! {result=work=>result,_=tokio::signal::ctrl_c()=>Ok(())}
}
#[tokio::main]
async fn main() -> ExitCode {
    if run().await.is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("Device Agent configuration, authentication or connection failed.");
        ExitCode::FAILURE
    }
}
