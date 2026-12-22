use futures_util::{StreamExt, future::join_all};
use reqwest::{Client, StatusCode, Url};
use std::{env, path::PathBuf, process::ExitCode, time::Duration};
use xanode_core::{
    config::{AppPaths, Config},
    provider::{Profile, Providers},
};
use xanode_server::worker::{Job, Update};

struct Core {
    client: Client,
    origin: String,
    token: String,
    session: String,
}
impl Core {
    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.client
            .request(method, format!("{}/v1/worker{path}", self.origin))
            .bearer_auth(&self.token)
            .header("x-xanode-worker-session", &self.session)
    }
    async fn heartbeat(&self, providers: &Providers, profiles: &[Profile]) -> Result<(), ()> {
        let models = join_all(profiles.iter().map(|p| providers.info(p))).await;
        self.request(reqwest::Method::POST, "/heartbeat")
            .json(&models)
            .send()
            .await
            .map_err(|_| ())?
            .error_for_status()
            .map_err(|_| ())?;
        Ok(())
    }
    async fn update(&self, id: &str, event: &Update) -> Result<(), ()> {
        for _ in 0..5 {
            if let Ok(response) = self
                .request(reqwest::Method::POST, &format!("/jobs/{id}"))
                .json(event)
                .send()
                .await
            {
                if response.status().is_success() {
                    return Ok(());
                }
                if response.status() != StatusCode::TOO_MANY_REQUESTS
                    && !response.status().is_server_error()
                {
                    return Err(());
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Err(())
    }
    async fn execute(&self, job: Job, providers: &Providers, profiles: &[Profile]) {
        let mut sequence = 0;
        let result = async {
            let mut profile = profiles
                .iter()
                .find(|p| p.id == job.profile_id && p.kind == job.kind && p.model == job.model)
                .ok_or(xanode_core::provider::ProviderError::InvalidProfile)?
                .clone();
            profile.max_output_tokens = profile.max_output_tokens.min(job.max_output_tokens);
            if let Some(context_tokens) = job.context_tokens {
                profile.context_tokens = profile.context_tokens.min(context_tokens);
            }
            if job.reasoning.is_some() {
                profile.reasoning = job.reasoning.clone();
            }
            if profile.max_output_tokens == 0 {
                return Err(xanode_core::provider::ProviderError::InvalidProfile);
            }
            let provider = providers.get(profile.kind);
            let mut stream = provider.stream(&profile, &job.messages).await?;
            let mut reasoning = false;
            while let Some(chunk) = stream.next().await {
                let text = match chunk? {
                    xanode_core::provider::GenerationEvent::Text(text) => {
                        reasoning = false;
                        text
                    }
                    xanode_core::provider::GenerationEvent::Reasoning => {
                        if job.progress && !reasoning {
                            self.update(&job.id, &Update::Reasoning { sequence })
                                .await
                                .map_err(|_| xanode_core::provider::ProviderError::Disconnected)?;
                            sequence += 1;
                            reasoning = true;
                        }
                        continue;
                    }
                    xanode_core::provider::GenerationEvent::Usage(usage) => {
                        if job.report_usage {
                            self.update(&job.id, &Update::Usage { sequence, usage })
                                .await
                                .map_err(|_| xanode_core::provider::ProviderError::Disconnected)?;
                            sequence += 1;
                        }
                        continue;
                    }
                    xanode_core::provider::GenerationEvent::ReasoningText(_) => continue,
                    xanode_core::provider::GenerationEvent::ToolCalls(_) => {
                        return Err(xanode_core::provider::ProviderError::InvalidResponse);
                    }
                };
                if text.is_empty() {
                    continue;
                }
                self.update(&job.id, &Update::Delta { sequence, text })
                    .await
                    .map_err(|_| xanode_core::provider::ProviderError::Disconnected)?;
                sequence += 1;
            }
            Ok(())
        };
        let monitor = async {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !self
                    .request(reqwest::Method::GET, &format!("/jobs/{}", job.id))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    return;
                }
            }
        };
        tokio::select! {result=result=>{let event=match result{Ok(())=>Update::Complete{sequence},Err(error)=>Update::Failed{sequence,code:job.progress.then(||error.code().to_owned())}};let _=self.update(&job.id,&event).await;},_=monitor=>{}}
    }
}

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
    let token = env::var("XANODE_WORKER_TOKEN").map_err(|_| ())?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(());
    }
    let mut builder = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5));
    if let Some(path) = env::var_os("XANODE_CA_FILE") {
        let pem = std::fs::read(path).map_err(|_| ())?;
        builder =
            builder.add_root_certificate(reqwest::Certificate::from_pem(&pem).map_err(|_| ())?);
    }
    let core = Core {
        client: builder.build().map_err(|_| ())?,
        origin: url.origin().ascii_serialization(),
        token,
        session: uuid::Uuid::new_v4().to_string(),
    };
    let paths = AppPaths::discover().map_err(|_| ())?;
    let config = Config::load(
        &paths,
        env::var_os("XANODE_CONFIG").map(PathBuf::from).as_deref(),
    )
    .map_err(|_| ())?;
    let profiles = config.profiles;
    if profiles.iter().any(|p| p.worker_id.is_some()) {
        return Err(());
    }
    let providers = Providers::new().map_err(|_| ())?;
    core.heartbeat(&providers, &profiles).await?;
    let heartbeat = async {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let _ = core.heartbeat(&providers, &profiles).await;
        }
    };
    let work = async {
        loop {
            let result = core.request(reqwest::Method::GET, "/jobs").send().await;
            if let Ok(response) = result {
                if matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                ) {
                    return Err(());
                }
                if response.status().is_success()
                    && let Ok(Some(job)) = response.json::<Option<Job>>().await
                {
                    core.execute(job, &providers, &profiles).await;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    };
    tokio::select! {_=heartbeat=>Ok(()),result=work=>result,_=tokio::signal::ctrl_c()=>Ok(())}
}
#[tokio::main]
async fn main() -> ExitCode {
    if run().await.is_err() {
        eprintln!("Worker configuration, authentication or connection failed.");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
