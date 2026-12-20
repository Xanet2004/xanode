use std::{
    net::{SocketAddr, TcpStream},
    process::{Command, Stdio},
    time::Duration,
};

pub fn start_local_core() {
    std::thread::spawn(|| {
        if crate::chat::configured_origin() != "http://127.0.0.1:3210" {
            return;
        }
        let address = SocketAddr::from(([127, 0, 0, 1], 3210));
        if TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_ok() {
            return;
        }
        let Ok(executable) = std::env::current_exe() else {
            return;
        };
        let Some(directory) = executable.parent() else {
            return;
        };
        let server = directory.join(if cfg!(windows) {
            "xanode-server.exe"
        } else {
            "xanode-server"
        });
        if !server.is_file() {
            return;
        }
        let Some(paths) = directories::ProjectDirs::from("", "", "Xanode") else {
            return;
        };
        let data = std::env::var_os("XANODE_DATA_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| paths.data_local_dir().to_path_buf());
        if !data.is_absolute()
            || data.components().any(|c| {
                c.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("SynologyDrive")
            })
            || data.to_string_lossy().starts_with("\\\\")
            || std::fs::create_dir_all(&data).is_err()
        {
            return;
        }
        let Ok(log) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(data.join("core-launch.log"))
        else {
            return;
        };
        let Ok(stderr) = log.try_clone() else {
            return;
        };
        let mut command = Command::new(server);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let _ = command.spawn();
    });
}
