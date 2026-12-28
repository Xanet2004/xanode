use serde::Deserialize;
use std::{
    fs,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
static STATUS: Mutex<String> = Mutex::new(String::new());

#[derive(Deserialize)]
struct Build {
    service: String,
    version: String,
    build: String,
    managed: bool,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into()
}

fn build(origin: &str) -> Option<Build> {
    let mut response = agent().get(format!("{origin}/v1/build")).call().ok()?;
    let build: Build = response
        .body_mut()
        .with_config()
        .limit(4096)
        .read_json()
        .ok()?;
    (build.service == "xanode-core"
        && !build.build.is_empty()
        && semver::Version::parse(&build.version).is_ok())
    .then_some(build)
}

fn compare(version: &str) -> Result<std::cmp::Ordering, String> {
    let running = semver::Version::parse(version).map_err(|_| "Invalid Core version".to_owned())?;
    Ok(running.cmp(&semver::Version::parse(VERSION).expect("Package version")))
}

fn data_dir() -> Result<PathBuf, String> {
    let paths = directories::ProjectDirs::from("", "", "Xanode")
        .ok_or("Local data directory unavailable")?;
    let data = std::env::var_os("XANODE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.data_local_dir().to_path_buf());
    if !data.is_absolute()
        || data.to_string_lossy().starts_with("\\\\")
        || data.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case("SynologyDrive")
        })
    {
        return Err("The Core data directory must be local and absolute.".into());
    }
    fs::create_dir_all(&data).map_err(|_| "Unable to prepare the Core data directory")?;
    Ok(data)
}

fn command(path: &Path) -> Command {
    let command = Command::new(path);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x08000000);
        command
    };
    command
}

fn occupied(address: SocketAddr) -> bool {
    TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
}

fn stop_managed(
    origin: &str,
    data: &Path,
    address: SocketAddr,
    running: &Build,
) -> Result<(), String> {
    if !running.managed {
        return Err(
            "This Core is not locally managed. Stop it explicitly before upgrading.".into(),
        );
    }
    let token = fs::read_to_string(data.join("core-management-token")).map_err(
        |_| "Local Core management credential is unavailable. Stop the Core explicitly.",
    )?;
    let result = agent()
        .post(format!("{origin}/v1/local/stop"))
        .header("Authorization", format!("Bearer {}", token.trim()))
        .send_empty();
    match result {
        Ok(response) if response.status() == 204 => {}
        Err(ureq::Error::StatusCode(409)) => {
            return Err("Core is busy. Finish active work and retry the upgrade or stop.".into());
        }
        _ => return Err("Managed shutdown refused. The existing Core was left running.".into()),
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while occupied(address) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(200));
    }
    if occupied(address) {
        return Err(
            "The Core did not release its port. Inspect core-launch.log before retrying.".into(),
        );
    }
    Ok(())
}

fn launch(origin: &str, address: SocketAddr, server: &Path, data: &Path) -> Result<String, String> {
    if let Some(directory) = server.parent() {
        let manifest = directory.join("version.txt");
        if manifest.is_file()
            && fs::read_to_string(manifest)
                .map_err(|_| "Unable to read portable version")?
                .trim()
                != VERSION
        {
            return Err("Portable launcher and desktop versions differ. Extract a complete matching package.".into());
        }
    }
    let output = command(server)
        .arg("--version")
        .output()
        .map_err(|_| "Unable to run the adjacent Core executable")?;
    let candidate: Build = serde_json::from_slice(&output.stdout).map_err(|_| "Adjacent Core does not provide build identification. Extract a complete matching package.")?;
    if !output.status.success()
        || candidate.service != "xanode-core"
        || candidate.version != VERSION
        || candidate.build != env!("XANODE_BUILD_ID")
    {
        return Err(
            "Adjacent Core and desktop builds differ. Extract a complete matching package.".into(),
        );
    }
    if occupied(address) {
        let running = build(origin).ok_or_else(|| match crate::health::fetch_health(&format!("{origin}/v1/health")) {
            crate::health::Connection::Online(version) => format!("Legacy Core {version} is running. Stop it explicitly, then reopen Xanode {VERSION}."),
            _ => "Core port is occupied by an unidentified service. No process was stopped.".into(),
        })?;
        match compare(&running.version)? {
            std::cmp::Ordering::Equal if running.build == candidate.build => {
                return Ok(format!(
                    "Reused Core {} ({})",
                    running.version, running.build
                ));
            }
            std::cmp::Ordering::Greater => {
                return Err(format!(
                    "Core {} is newer than desktop {VERSION}. Downgrade refused.",
                    running.version
                ));
            }
            std::cmp::Ordering::Less | std::cmp::Ordering::Equal => {
                stop_managed(origin, data, address, &running)?
            }
        }
    }
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("core-launch.log"))
        .map_err(|_| "Unable to open Core startup log")?;
    let stderr = log
        .try_clone()
        .map_err(|_| "Unable to open Core startup log")?;
    let mut child = command(server)
        .arg("--managed")
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|_| "Unable to start the adjacent Core")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Some(running) = build(origin) {
            if running.version == VERSION && running.build == candidate.build {
                return Ok(format!(
                    "Started Core {} ({})",
                    running.version, running.build
                ));
            }
            return Err(
                "Unexpected Core appeared during startup. No process was terminated.".into(),
            );
        }
        if child
            .try_wait()
            .map_err(|_| "Unable to check Core startup")?
            .is_some()
        {
            return Err(
                "Core startup failed. Inspect core-launch.log in the local Xanode data directory."
                    .into(),
            );
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err("Core startup is taking longer than expected. Inspect core-launch.log and refresh.".into())
}

fn set_status(result: Result<String, String>) {
    if let Ok(mut status) = STATUS.lock() {
        *status = result.unwrap_or_else(|error| error);
    }
}

pub(crate) fn status() -> String {
    STATUS
        .lock()
        .map(|message| message.clone())
        .unwrap_or_default()
}

pub(crate) fn local_address(origin: &str) -> Option<SocketAddr> {
    let url = url::Url::parse(origin).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let ip: std::net::IpAddr = url.host_str()?.trim_matches(['[', ']']).parse().ok()?;
    ip.is_loopback()
        .then(|| SocketAddr::new(ip, url.port_or_known_default().unwrap_or(80)))
}

pub fn check_local_core() -> Result<String, String> {
    let origin = crate::chat::configured_origin();
    let address = local_address(&origin).ok_or("Selected Core is not a local managed address")?;
    let executable = std::env::current_exe().map_err(|_| "Unable to locate desktop executable")?;
    let server = executable
        .parent()
        .ok_or("Unable to locate portable directory")?
        .join(if cfg!(windows) {
            "xanode-server.exe"
        } else {
            "xanode-server"
        });
    launch(&origin, address, &server, &data_dir()?)
}

pub fn start_local_core() {
    if local_address(&crate::chat::configured_origin()).is_none() {
        return;
    }
    set_status(Ok("Checking portable Core and version…".into()));
    thread::spawn(|| set_status(check_local_core()));
}

pub(crate) fn stop_local_core() {
    let origin = crate::chat::configured_origin();
    let Some(address) = local_address(&origin) else {
        return;
    };
    thread::spawn(move || {
        set_status((|| {
            let running = build(&origin).ok_or("No identified local Core to stop")?;
            stop_managed(&origin, &data_dir()?, address, &running)?;
            Ok("Local Core stopped.".into())
        })())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_refuses_downgrade_and_identifies_upgrade() {
        assert_eq!(compare(VERSION).unwrap(), std::cmp::Ordering::Equal);
        assert_eq!(compare("0.0.1").unwrap(), std::cmp::Ordering::Less);
        assert_eq!(compare("99.0.0").unwrap(), std::cmp::Ordering::Greater);
        assert!(compare("not-a-version").is_err());
    }
}
