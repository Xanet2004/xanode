use serde::Deserialize;
use std::time::Duration;

pub const ENDPOINT: &str = "http://127.0.0.1:3210/v1/health";

pub(crate) fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    Checking,
    Online(String),
    Incompatible(String),
    Offline,
    InvalidResponse,
}

#[derive(Deserialize)]
struct Health {
    status: String,
    version: String,
}

fn parse_health(body: &str) -> Connection {
    match serde_json::from_str::<Health>(body) {
        Ok(health) if health.status == "ok" && semver::Version::parse(&health.version).is_ok() => {
            Connection::Online(health.version)
        }
        _ => Connection::InvalidResponse,
    }
}

pub fn fetch_health(endpoint: &str) -> Connection {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls_config())
        .timeout_global(Some(Duration::from_secs(3)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    match agent.get(endpoint).call() {
        Ok(mut response) if response.status().is_success() => {
            match response
                .body_mut()
                .with_config()
                .limit(4096)
                .read_to_string()
            {
                Ok(body) => parse_health(&body),
                Err(_) => Connection::InvalidResponse,
            }
        }
        Ok(_) | Err(ureq::Error::StatusCode(_)) => Connection::InvalidResponse,
        Err(_) => Connection::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn response(status: &str, body: &str) -> Connection {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/health", listener.local_addr().unwrap());
        let raw = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buffer = [0; 1024];
            let _ = socket.read(&mut buffer).unwrap();
            socket.write_all(raw.as_bytes()).unwrap();
        });
        let result = fetch_health(&endpoint);
        server.join().unwrap();
        result
    }

    #[test]
    fn accepts_the_core_contract() {
        assert_eq!(
            parse_health(include_str!("../../../../tests/fixtures/health.json")),
            Connection::Online(env!("CARGO_PKG_VERSION").into())
        );
        assert_eq!(
            response("200 OK", r#"{"status":"ok","version":"0.0.1"}"#),
            Connection::Online("0.0.1".into())
        );
    }

    #[test]
    fn rejects_invalid_and_error_responses() {
        assert_eq!(
            parse_health(r#"{"status":"ok","version":"invalid"}"#),
            Connection::InvalidResponse
        );
        assert_eq!(response("200 OK", "invalid"), Connection::InvalidResponse);
        assert_eq!(
            response("503 Service Unavailable", ""),
            Connection::InvalidResponse
        );
        assert_eq!(response("302 Found", ""), Connection::InvalidResponse);
    }

    #[test]
    fn disconnected_server_recovers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1/health", listener.local_addr().unwrap());
        drop(listener);
        assert_eq!(fetch_health(&endpoint), Connection::Offline);
        assert_eq!(
            response("200 OK", r#"{"status":"ok","version":"0.0.1"}"#),
            Connection::Online("0.0.1".into())
        );
    }
}
