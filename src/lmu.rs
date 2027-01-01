use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::RwLock;
use tokio::time::{timeout, MissedTickBehavior};

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 6397;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
const REQUEST_TIMEOUT: Duration = Duration::from_millis(700);
const POLL_INTERVAL: Duration = Duration::from_secs(1);

fn default_host() -> String {
    DEFAULT_HOST.to_string()
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LmuConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
}

impl Default for LmuConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ConnectionStatus {
    Red,
    Orange,
    Green,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LmuStatus {
    pub status: ConnectionStatus,
    pub navigation_state: Option<String>,
}

impl Default for LmuStatus {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Red,
            navigation_state: None,
        }
    }
}

impl LmuStatus {
    fn red() -> Self {
        Self::default()
    }

    fn orange() -> Self {
        Self {
            status: ConnectionStatus::Orange,
            navigation_state: None,
        }
    }

    fn green(navigation_state: String) -> Self {
        Self {
            status: ConnectionStatus::Green,
            navigation_state: Some(navigation_state),
        }
    }
}

pub(crate) type SharedLmuStatus = Arc<RwLock<LmuStatus>>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavigationResponse {
    state: NavigationState,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavigationState {
    navigation_state: String,
}

pub(crate) fn spawn_polling(
    config: LmuConfig,
    status: SharedLmuStatus,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to create LMU HTTP client");
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            interval.tick().await;
            let next_status = check_connection(&config, &client).await;
            *status.write().await = next_status;
        }
    })
}

async fn check_connection(config: &LmuConfig, client: &Client) -> LmuStatus {
    if !tcp_available(config).await {
        return LmuStatus::red();
    }

    let url = format!(
        "http://{}:{}/rest/navigation/state",
        config.host, config.port
    );
    let response = match client.get(url).send().await {
        Ok(response) => response,
        Err(error) if error.is_connect() => return LmuStatus::red(),
        Err(_) => return LmuStatus::orange(),
    };
    if response.status() != reqwest::StatusCode::OK {
        return LmuStatus::orange();
    }

    let body = match response.bytes().await {
        Ok(body) => body,
        Err(_) => return LmuStatus::orange(),
    };
    match serde_json::from_slice::<NavigationResponse>(&body) {
        Ok(response) => LmuStatus::green(response.state.navigation_state),
        Err(_) => LmuStatus::orange(),
    }
}

async fn tcp_available(config: &LmuConfig) -> bool {
    timeout(
        CONNECT_TIMEOUT,
        TcpStream::connect((config.host.as_str(), config.port)),
    )
    .await
    .is_ok_and(|result| result.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{http::StatusCode, routing::get, Router};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    const VALID_BODY: &str = r#"{"state":{"navigationState":"NAV_MAIN_MENU"}}"#;

    async fn spawn_test_server(
        status: StatusCode,
        body: &'static str,
    ) -> (LmuConfig, JoinHandle<()>) {
        let app = Router::new().route(
            "/rest/navigation/state",
            get(move || async move { (status, body) }),
        );
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("failed to bind test server");
        let address = listener.local_addr().expect("failed to read test address");
        let handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("test server failed");
        });
        (
            LmuConfig {
                host: "127.0.0.1".to_string(),
                port: address.port(),
            },
            handle,
        )
    }

    fn test_client() -> Client {
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to create test client")
    }

    #[tokio::test]
    async fn valid_navigation_response_is_green() {
        let (config, server) = spawn_test_server(StatusCode::OK, VALID_BODY).await;
        let client = test_client();
        let status = check_connection(&config, &client).await;
        server.abort();

        assert_eq!(status.status, ConnectionStatus::Green);
        assert_eq!(status.navigation_state.as_deref(), Some("NAV_MAIN_MENU"));
    }

    #[tokio::test]
    async fn http_error_is_orange() {
        let (config, server) = spawn_test_server(StatusCode::INTERNAL_SERVER_ERROR, "error").await;
        let client = test_client();
        let status = check_connection(&config, &client).await;
        server.abort();

        assert_eq!(status.status, ConnectionStatus::Orange);
        assert!(status.navigation_state.is_none());
    }

    #[tokio::test]
    async fn invalid_json_is_orange() {
        let (config, server) = spawn_test_server(StatusCode::OK, "not json").await;
        let client = test_client();
        let status = check_connection(&config, &client).await;
        server.abort();

        assert_eq!(status.status, ConnectionStatus::Orange);
        assert!(status.navigation_state.is_none());
    }

    #[tokio::test]
    async fn missing_navigation_state_is_orange() {
        let (config, server) = spawn_test_server(StatusCode::OK, r#"{"state":{}}"#).await;
        let client = test_client();
        let status = check_connection(&config, &client).await;
        server.abort();

        assert_eq!(status.status, ConnectionStatus::Orange);
        assert!(status.navigation_state.is_none());
    }

    #[tokio::test]
    async fn connection_refused_is_red() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("failed to bind test listener");
        let port = listener
            .local_addr()
            .expect("failed to read address")
            .port();
        drop(listener);
        let config = LmuConfig {
            host: "127.0.0.1".to_string(),
            port,
        };
        let client = test_client();
        let status = check_connection(&config, &client).await;

        assert_eq!(status.status, ConnectionStatus::Red);
        assert!(status.navigation_state.is_none());
    }
}
