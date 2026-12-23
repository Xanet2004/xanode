use directories::ProjectDirs;
use serde::Deserialize;
use std::{
    error::Error,
    fmt, fs, io,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self, ConfigError> {
        let directories =
            ProjectDirs::from("", "", "Xanode").ok_or(ConfigError::DirectoriesUnavailable)?;
        Ok(Self {
            config_file: directories.config_local_dir().join("config.toml"),
            data_dir: directories.data_local_dir().to_path_buf(),
            cache_dir: directories.cache_dir().to_path_buf(),
        })
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub bind: SocketAddr,
    pub profiles: Vec<crate::provider::Profile>,
    pub remote: Option<RemoteConfig>,
    pub memory: crate::embedding::MemoryConfig,
    pub discovery: Option<crate::catalog::DiscoverySettings>,
    pub system_context: bool,
    pub assistant_role: String,
    pub archive: Option<crate::postgres_archive::ArchiveConfig>,
    pub vision: crate::attachments::VisionConfig,
    pub device_roots: Vec<crate::device_files::RootConfig>,
    pub remote_device_roots: Vec<crate::device_files::RemoteRootGrant>,
    pub mcp_servers: Vec<crate::mcp::ServerConfig>,
    pub mcp_containers: Vec<crate::mcp::ContainerConfig>,
    pub terminal: Option<TerminalConfig>,
    pub project_commands: Vec<crate::project::ProjectCommand>,
    pub voice: crate::voice::VoiceConfig,
}
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TerminalConfig {
    pub docker_executable: PathBuf,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RemoteConfig {
    pub bind: SocketAddr,
    pub origin: String,
    pub cert_file: PathBuf,
    pub key_file: PathBuf,
    pub web_root: Option<PathBuf>,
}

impl RemoteConfig {
    pub fn validate(&self) -> bool {
        let ip = self.bind.ip();
        let private = match ip {
            std::net::IpAddr::V4(v) => {
                v.is_loopback()
                    || v.is_private()
                    || v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1])
            }
            std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unique_local(),
        };
        let Ok(url) = reqwest::Url::parse(&self.origin) else {
            return false;
        };
        private
            && self.bind.port() != 0
            && url.scheme() == "https"
            && url.host_str().is_some()
            && url.port_or_known_default() == Some(self.bind.port())
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.origin().ascii_serialization() == self.origin
            && self.cert_file.is_absolute()
            && self.key_file.is_absolute()
            && self.web_root.as_ref().is_none_or(|p| p.is_absolute())
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from((Ipv4Addr::LOCALHOST, 3210)),
            profiles: vec![crate::provider::Profile::mock()],
            remote: None,
            memory: Default::default(),
            discovery: None,
            system_context: true,
            assistant_role: String::new(),
            archive: None,
            vision: Default::default(),
            device_roots: Vec::new(),
            remote_device_roots: Vec::new(),
            mcp_servers: Vec::new(),
            mcp_containers: Vec::new(),
            terminal: None,
            project_commands: Vec::new(),
            voice: Default::default(),
        }
    }
}

impl Config {
    pub fn load(paths: &AppPaths, override_path: Option<&Path>) -> Result<Self, ConfigError> {
        let path = override_path.unwrap_or(&paths.config_file);
        match fs::read_to_string(path) {
            Ok(contents) => Self::parse(&contents),
            Err(error) if error.kind() == io::ErrorKind::NotFound && override_path.is_none() => {
                Ok(Self::default())
            }
            Err(_) => Err(ConfigError::ReadFailed),
        }
    }

    pub fn parse(contents: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(contents).map_err(|_| ConfigError::InvalidFormat)?;
        if !config.bind.ip().is_loopback() || config.bind.port() == 0 {
            return Err(ConfigError::InvalidBindAddress);
        }
        crate::provider::validate_profiles(&config.profiles)
            .map_err(|_| ConfigError::InvalidFormat)?;
        if !config.memory.validate()
            || !config.vision.validate()
            || !config.voice.validate()
            || config.mcp_servers.len() > 16
            || config.mcp_servers.iter().any(|server| !server.validate())
            || config.mcp_containers.len() > 16
            || config.project_commands.len() > 16
            || config
                .project_commands
                .iter()
                .any(|command| !command.validate())
            || config
                .mcp_containers
                .iter()
                .any(|server| !server.validate())
        {
            return Err(ConfigError::InvalidFormat);
        }
        if config
            .archive
            .as_ref()
            .is_some_and(|archive| !archive.validate())
        {
            return Err(ConfigError::InvalidFormat);
        }
        if config
            .discovery
            .as_ref()
            .is_some_and(|settings| !settings.validate())
            || config.assistant_role.len() > 300
        {
            return Err(ConfigError::InvalidFormat);
        }
        if config
            .remote
            .as_ref()
            .is_some_and(|r| !r.validate() || r.bind == config.bind)
        {
            return Err(ConfigError::InvalidBindAddress);
        }
        if config.terminal.as_ref().is_some_and(|t| {
            !t.docker_executable.is_absolute() || !(1..=30).contains(&t.timeout_seconds)
        }) {
            return Err(ConfigError::InvalidFormat);
        }
        Ok(config)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    DirectoriesUnavailable,
    ReadFailed,
    InvalidFormat,
    InvalidBindAddress,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::DirectoriesUnavailable => {
                "Operating system application directories are unavailable"
            }
            Self::ReadFailed => "Configuration could not be read",
            Self::InvalidFormat => "Configuration format is invalid",
            Self::InvalidBindAddress => "Invalid local or explicit private TLS bind address",
        })
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_to_loopback() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
        assert_eq!(Config::default().bind.to_string(), "127.0.0.1:3210");
    }

    #[test]
    fn accepts_explicit_loopback_addresses() {
        for address in ["127.0.0.1:4321", "[::1]:4321"] {
            let config = Config::parse(&format!("bind = \"{address}\"")).unwrap();
            assert_eq!(config.bind.to_string(), address);
        }
    }

    #[test]
    fn rejects_non_loopback_and_zero_port() {
        for address in ["0.0.0.0:3210", "[::]:3210", "192.0.2.1:3210", "127.0.0.1:0"] {
            assert_eq!(
                Config::parse(&format!("bind = \"{address}\"")),
                Err(ConfigError::InvalidBindAddress)
            );
        }
    }

    #[test]
    fn remote_listener_is_explicit_private_and_https_only() {
        let current = std::env::current_dir().unwrap();
        let mut remote = RemoteConfig {
            bind: "192.168.10.2:3443".parse().unwrap(),
            origin: "https://core.example:3443".into(),
            cert_file: current.join("cert.pem"),
            key_file: current.join("key.pem"),
            web_root: None,
        };
        assert!(remote.validate());
        remote.bind = "0.0.0.0:3443".parse().unwrap();
        assert!(!remote.validate());
        remote.bind = "8.8.8.8:3443".parse().unwrap();
        assert!(!remote.validate());
        remote.bind = "192.168.10.2:3443".parse().unwrap();
        remote.origin = "http://core.example:3443".into();
        assert!(!remote.validate());
        remote.origin = "https://core.example:443".into();
        assert!(!remote.validate());
    }

    #[test]
    fn invalid_config_does_not_disclose_contents() {
        let error = Config::parse("unknown = \"synthetic-private-value\"").unwrap_err();
        assert_eq!(error, ConfigError::InvalidFormat);
        assert!(!error.to_string().contains("synthetic-private-value"));
    }

    #[test]
    fn discovers_absolute_local_paths() {
        let paths = AppPaths::discover().unwrap();
        assert!(paths.config_file.is_absolute());
        assert!(paths.data_dir.is_absolute());
        assert!(paths.cache_dir.is_absolute());
        assert_eq!(paths.config_file.file_name().unwrap(), "config.toml");
    }

    #[test]
    fn loads_explicit_config_and_handles_missing_files() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let paths = AppPaths {
            config_file: fixtures.join("absent-config.toml"),
            data_dir: fixtures.clone(),
            cache_dir: fixtures.clone(),
        };
        assert_eq!(Config::load(&paths, None).unwrap(), Config::default());
        assert_eq!(
            Config::load(&paths, Some(&fixtures.join("config.toml")))
                .unwrap()
                .bind
                .to_string(),
            "127.0.0.1:4321"
        );
        assert_eq!(
            Config::load(&paths, Some(&paths.config_file)),
            Err(ConfigError::ReadFailed)
        );
    }
}
