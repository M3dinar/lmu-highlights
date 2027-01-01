use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use reqwest::Client;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};

use crate::lmu::LmuConfig;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub(crate) struct ReplayState {
    config: Option<LmuConfig>,
    client: Client,
}

impl ReplayState {
    pub(crate) fn new(config: Option<LmuConfig>) -> Self {
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to create replay HTTP client");
        Self { config, client }
    }

    fn config(&self) -> Result<&LmuConfig, ReplayError> {
        self.config.as_ref().ok_or_else(|| {
            ReplayError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "LMU connection is not configured",
            )
        })
    }

    fn url(&self, path: &str) -> Result<String, ReplayError> {
        let config = self.config()?;
        Ok(format!("http://{}:{}{}", config.host, config.port, path))
    }
}

#[derive(Debug)]
pub(crate) struct ReplayError {
    status: StatusCode,
    message: String,
}

impl ReplayError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn from_request(error: reqwest::Error) -> Self {
        let status = if error.is_connect() || error.is_timeout() {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::BAD_GATEWAY
        };
        Self::new(status, format!("LMU request failed: {error}"))
    }
}

impl IntoResponse for ReplayError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: self.message,
            }),
        )
            .into_response()
    }
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReplay {
    id: u64,
    metadata: Option<ReplayMetadata>,
    replay_name: String,
    size: u64,
    timestamp: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayMetadata {
    event_type: Option<String>,
    scene_desc: Option<String>,
    session: Option<String>,
    event_title: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    scene_desc: Option<String>,
    proper_track_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Replay {
    id: u64,
    name: String,
    scene_desc: Option<String>,
    circuit: Option<String>,
    session: Option<String>,
    event_type: Option<String>,
    event_title: Option<String>,
    timestamp: u64,
    size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReplayFilters {
    circuits: Vec<String>,
    sessions: Vec<String>,
    event_types: Vec<String>,
}

impl ReplayFilters {
    fn from_replays(replays: &[Replay]) -> Self {
        Self {
            circuits: sorted_values(replays.iter().filter_map(|replay| replay.circuit.clone())),
            sessions: sorted_values(replays.iter().filter_map(|replay| replay.session.clone())),
            event_types: sorted_values(
                replays
                    .iter()
                    .filter_map(|replay| replay.event_type.clone()),
            ),
        }
    }
}

fn sorted_values(values: impl Iterator<Item = String>) -> Vec<String> {
    values.collect::<BTreeSet<_>>().into_iter().collect()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplayListResponse {
    replays: Vec<Replay>,
    filters: ReplayFilters,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadResponse {
    status: &'static str,
    replay_id: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplayQuery {
    circuit: Option<String>,
    session: Option<String>,
    event_type: Option<String>,
    #[serde(default)]
    sort: ReplaySort,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReplaySort {
    #[default]
    DateDesc,
    DateAsc,
}

pub(crate) async fn list_replays(
    State(state): State<ReplayState>,
    Query(query): Query<ReplayQuery>,
) -> Result<Json<ReplayListResponse>, ReplayError> {
    Ok(Json(build_list(&state, &query).await?))
}

pub(crate) async fn load_replay(
    State(state): State<ReplayState>,
    Path(id): Path<u64>,
) -> Result<(StatusCode, Json<LoadResponse>), ReplayError> {
    let url = state.url(&format!("/rest/watch/play/{id}"))?;
    let response = state
        .client
        .get(url)
        .send()
        .await
        .map_err(ReplayError::from_request)?;
    let status = response.status();
    if !status.is_success() {
        let error_status = match status {
            StatusCode::NOT_FOUND => StatusCode::NOT_FOUND,
            StatusCode::CONFLICT => StatusCode::CONFLICT,
            _ => StatusCode::BAD_GATEWAY,
        };
        return Err(ReplayError::new(
            error_status,
            format!("LMU returned HTTP {status} while loading replay {id}"),
        ));
    }
    response.bytes().await.map_err(ReplayError::from_request)?;

    Ok((
        StatusCode::ACCEPTED,
        Json(LoadResponse {
            status: "requested",
            replay_id: id,
        }),
    ))
}

async fn build_list(
    state: &ReplayState,
    query: &ReplayQuery,
) -> Result<ReplayListResponse, ReplayError> {
    let replays_url = state.url("/rest/watch/replays")?;
    let tracks_url = state.url("/rest/sessions/getTracksAll")?;
    let (replays_result, tracks_result) = tokio::join!(
        get_json::<Vec<RawReplay>>(&state.client, replays_url),
        get_json::<Vec<Track>>(&state.client, tracks_url)
    );

    let raw_replays = replays_result?;
    // Replay names remain useful when track metadata is temporarily unavailable.
    let tracks = tracks_result.unwrap_or_default();
    let all_replays = map_replays(raw_replays, tracks);
    let filters = ReplayFilters::from_replays(&all_replays);
    let mut replays: Vec<Replay> = all_replays
        .into_iter()
        .filter(|replay| {
            matches_filter(&replay.circuit, &query.circuit)
                && matches_filter(&replay.session, &query.session)
                && matches_filter(&replay.event_type, &query.event_type)
        })
        .collect();

    replays.sort_by(|left, right| match query.sort {
        ReplaySort::DateDesc => right
            .timestamp
            .cmp(&left.timestamp)
            .then_with(|| right.id.cmp(&left.id)),
        ReplaySort::DateAsc => left
            .timestamp
            .cmp(&right.timestamp)
            .then_with(|| left.id.cmp(&right.id)),
    });

    Ok(ReplayListResponse { replays, filters })
}

fn matches_filter(actual: &Option<String>, expected: &Option<String>) -> bool {
    match expected {
        Some(expected) => actual.as_deref() == Some(expected.as_str()),
        None => true,
    }
}

fn map_replays(raw_replays: Vec<RawReplay>, tracks: Vec<Track>) -> Vec<Replay> {
    let track_names: HashMap<String, String> = tracks
        .into_iter()
        .filter_map(|track| Some((track.scene_desc?, track.proper_track_name?)))
        .collect();

    raw_replays
        .into_iter()
        .map(|replay| {
            let metadata = replay.metadata.unwrap_or_default();
            let scene_desc = metadata.scene_desc;
            let circuit = scene_desc.as_ref().map(|scene| {
                track_names
                    .get(scene)
                    .cloned()
                    .unwrap_or_else(|| scene.clone())
            });
            Replay {
                id: replay.id,
                name: replay.replay_name,
                scene_desc,
                circuit,
                session: metadata.session,
                event_type: metadata.event_type,
                event_title: metadata.event_title,
                timestamp: replay.timestamp,
                size: replay.size,
            }
        })
        .collect()
}

async fn get_json<T: DeserializeOwned>(client: &Client, url: String) -> Result<T, ReplayError> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(ReplayError::from_request)?;
    let status = response.status();
    if !status.is_success() {
        return Err(ReplayError::new(
            StatusCode::BAD_GATEWAY,
            format!("LMU returned HTTP {status}"),
        ));
    }
    let body = response.bytes().await.map_err(ReplayError::from_request)?;
    serde_json::from_slice(&body).map_err(|error| {
        ReplayError::new(
            StatusCode::BAD_GATEWAY,
            format!("Invalid LMU response: {error}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Router};
    use tokio::{net::TcpListener, task::JoinHandle};

    const REPLAYS_BODY: &str = r#"[
        {
            "id": 1,
            "metadata": {
                "eventType": "quick-race",
                "sceneDesc": "TRACK_A",
                "session": "RACE",
                "eventTitle": "Event A"
            },
            "replayName": "Replay A",
            "size": 100,
            "timestamp": 100
        },
        {
            "id": 2,
            "metadata": {
                "eventType": "daily",
                "sceneDesc": "TRACK_B",
                "session": "PRACTICE"
            },
            "replayName": "Replay B",
            "size": 200,
            "timestamp": 300
        },
        {
            "id": 3,
            "metadata": null,
            "replayName": "Replay C",
            "size": 300,
            "timestamp": 200
        }
    ]"#;
    const TRACKS_BODY: &str = r#"[
        {"sceneDesc": "TRACK_A", "properTrackName": "Circuit A"},
        {"sceneDesc": "TRACK_B", "properTrackName": "Circuit B"}
    ]"#;

    async fn spawn_lmu() -> (ReplayState, JoinHandle<()>) {
        let app = Router::new()
            .route("/rest/watch/replays", get(|| async { REPLAYS_BODY }))
            .route("/rest/sessions/getTracksAll", get(|| async { TRACKS_BODY }))
            .route(
                "/rest/watch/play/{id}",
                get(|Path(id): Path<u64>| async move {
                    assert_eq!(id, 1);
                    "7"
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("failed to bind test LMU server");
        let address = listener.local_addr().expect("failed to read test address");
        let handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("test LMU server failed");
        });
        let config = LmuConfig {
            host: "127.0.0.1".to_string(),
            port: address.port(),
        };
        (ReplayState::new(Some(config)), handle)
    }

    #[tokio::test]
    async fn lists_maps_and_sorts_replays() {
        let (state, server) = spawn_lmu().await;
        let response = build_list(&state, &ReplayQuery::default())
            .await
            .expect("failed to build replay list");
        server.abort();

        assert_eq!(
            response
                .replays
                .iter()
                .map(|replay| replay.id)
                .collect::<Vec<_>>(),
            vec![2, 3, 1]
        );
        assert_eq!(response.replays[2].circuit.as_deref(), Some("Circuit A"));
        assert_eq!(response.replays[1].circuit, None);
        assert_eq!(response.filters.circuits, vec!["Circuit A", "Circuit B"]);
        assert_eq!(response.filters.sessions, vec!["PRACTICE", "RACE"]);
        assert_eq!(response.filters.event_types, vec!["daily", "quick-race"]);
    }

    #[tokio::test]
    async fn filters_replays_and_sorts_oldest_first() {
        let (state, server) = spawn_lmu().await;
        let query = ReplayQuery {
            sort: ReplaySort::DateAsc,
            ..ReplayQuery::default()
        };
        let response = build_list(&state, &query)
            .await
            .expect("failed to build replay list");
        server.abort();

        assert_eq!(
            response
                .replays
                .iter()
                .map(|replay| replay.id)
                .collect::<Vec<_>>(),
            vec![1, 3, 2]
        );

        let (state, server) = spawn_lmu().await;
        let query = ReplayQuery {
            circuit: Some("Circuit A".to_string()),
            ..ReplayQuery::default()
        };
        let response = build_list(&state, &query)
            .await
            .expect("failed to filter replay list");
        server.abort();
        assert_eq!(response.replays.len(), 1);
        assert_eq!(response.replays[0].id, 1);
        assert_eq!(response.filters.circuits.len(), 2);
    }

    #[tokio::test]
    async fn filters_by_session_and_event_type() {
        let (state, server) = spawn_lmu().await;
        let query = ReplayQuery {
            session: Some("PRACTICE".to_string()),
            event_type: Some("daily".to_string()),
            ..ReplayQuery::default()
        };
        let response = build_list(&state, &query)
            .await
            .expect("failed to filter replay list");
        server.abort();

        assert_eq!(response.replays.len(), 1);
        assert_eq!(response.replays[0].id, 2);
    }

    #[tokio::test]
    async fn load_requests_playback_without_interpreting_result_code() {
        let (state, server) = spawn_lmu().await;
        let (status, Json(response)) = load_replay(State(state), Path(1))
            .await
            .expect("failed to request replay playback");
        server.abort();

        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(response.status, "requested");
        assert_eq!(response.replay_id, 1);
    }

    #[tokio::test]
    async fn missing_lmu_config_is_service_unavailable() {
        let state = ReplayState::new(None);
        let error = build_list(&state, &ReplayQuery::default())
            .await
            .expect_err("missing config should fail");

        assert_eq!(error.status, StatusCode::SERVICE_UNAVAILABLE);
    }
}
