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
const MENU_TIMEOUT: Duration = Duration::from_secs(60);
const MENU_POLL_INTERVAL: Duration = Duration::from_millis(500);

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
pub(crate) struct LoadQuery {
    #[serde(default)]
    return_to_menu: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplayStatusQuery {
    track: Option<String>,
    session: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayNavigationResponse {
    loading_status: Option<ReplayLoadingStatus>,
    state: Option<ReplayNavigationState>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayLoadingStatus {
    loading: Option<bool>,
    percentage: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayNavigationState {
    navigation_state: Option<String>,
    game_state: Option<String>,
    setting_mode: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplaySessionInfo {
    track_name: Option<String>,
    session: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplayStatusResponse {
    status: &'static str,
    loading: Option<bool>,
    percentage: Option<f64>,
    navigation_state: Option<String>,
    game_state: Option<String>,
    setting_mode: Option<String>,
    replay_active: Option<bool>,
    track_name: Option<String>,
    session: Option<String>,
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

pub(crate) async fn replay_status(
    State(state): State<ReplayState>,
    Query(query): Query<ReplayStatusQuery>,
) -> Result<Json<ReplayStatusResponse>, ReplayError> {
    let active_url = state.url("/rest/replay/isActive")?;
    let session_url = state.url("/rest/watch/sessionInfo")?;
    let (navigation_result, active_result, session_result) = tokio::join!(
        get_navigation(&state),
        get_json::<bool>(&state.client, active_url),
        get_json::<ReplaySessionInfo>(&state.client, session_url)
    );

    // During replay loading, isActive can return 400 and sessionInfo can be
    // empty or unavailable. Navigation remains the source of loading progress.
    let navigation = navigation_result?;
    let active = active_result.ok();
    let session = session_result.ok();
    Ok(Json(build_status_response(
        navigation,
        active,
        session.as_ref(),
        &query,
    )))
}

pub(crate) async fn load_replay(
    State(state): State<ReplayState>,
    Query(query): Query<LoadQuery>,
    Path(id): Path<u64>,
) -> Result<(StatusCode, Json<LoadResponse>), ReplayError> {
    if query.return_to_menu {
        ensure_main_menu(&state).await?;
    }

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

async fn get_navigation(state: &ReplayState) -> Result<ReplayNavigationResponse, ReplayError> {
    let url = state.url("/navigation/state")?;
    get_json(&state.client, url).await
}

fn is_main_menu(navigation: &ReplayNavigationResponse) -> bool {
    let state = navigation.state.as_ref();
    let at_main_menu =
        state.and_then(|state| state.navigation_state.as_deref()) == Some("NAV_MAIN_MENU");
    let setup = state.and_then(|state| state.game_state.as_deref()) == Some("GSTATE_SETUP");
    let still_loading = navigation
        .loading_status
        .as_ref()
        .and_then(|status| status.loading)
        == Some(true);
    at_main_menu && setup && !still_loading
}

async fn ensure_main_menu(state: &ReplayState) -> Result<(), ReplayError> {
    let navigation = get_navigation(state).await?;
    let navigation_state = navigation
        .state
        .as_ref()
        .and_then(|state| state.navigation_state.as_deref());
    let Some(navigation_state) = navigation_state else {
        return Err(ReplayError::new(
            StatusCode::BAD_GATEWAY,
            "LMU returned a navigation response without navigationState",
        ));
    };

    if navigation_state == "NAV_MAIN_MENU" {
        return wait_for_main_menu(state).await;
    }

    let url = state.url("/navigation/action/NAV_TO_MAIN_MENU")?;
    let response = state
        .client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body("{}")
        .send()
        .await
        .map_err(ReplayError::from_request)?;
    let status = response.status();
    if !status.is_success() {
        return Err(ReplayError::new(
            StatusCode::BAD_GATEWAY,
            format!("LMU returned HTTP {status} while returning to the main menu"),
        ));
    }
    response.bytes().await.map_err(ReplayError::from_request)?;
    wait_for_main_menu(state).await
}

async fn wait_for_main_menu(state: &ReplayState) -> Result<(), ReplayError> {
    let deadline = std::time::Instant::now() + MENU_TIMEOUT;
    loop {
        if let Ok(navigation) = get_navigation(state).await {
            if is_main_menu(&navigation) {
                return Ok(());
            }
        }
        if std::time::Instant::now() >= deadline {
            return Err(ReplayError::new(
                StatusCode::GATEWAY_TIMEOUT,
                "Timed out waiting for LMU to return to the main menu",
            ));
        }
        tokio::time::sleep(MENU_POLL_INTERVAL).await;
    }
}

fn build_status_response(
    navigation: ReplayNavigationResponse,
    active: Option<bool>,
    session: Option<&ReplaySessionInfo>,
    query: &ReplayStatusQuery,
) -> ReplayStatusResponse {
    let loading_status = navigation.loading_status.as_ref();
    let state = navigation.state.as_ref();
    let track_name = session.and_then(|info| info.track_name.as_deref());
    let session_name = session.and_then(|info| info.session.as_deref());
    let ready = active == Some(true)
        && state.and_then(|state| state.game_state.as_deref()) == Some("GSTATE_DYN")
        && state.and_then(|state| state.setting_mode.as_deref()) == Some("SETTING_REPLAY_PLAYBACK")
        && session.is_some_and(|info| info.track_name.is_some() || info.session.is_some())
        && matches_track(query.track.as_deref(), track_name)
        && matches_session(query.session.as_deref(), session_name);

    ReplayStatusResponse {
        status: if ready { "ready" } else { "loading" },
        loading: loading_status.and_then(|status| status.loading),
        percentage: loading_status.and_then(|status| status.percentage),
        navigation_state: state.and_then(|state| state.navigation_state.clone()),
        game_state: state.and_then(|state| state.game_state.clone()),
        setting_mode: state.and_then(|state| state.setting_mode.clone()),
        replay_active: active,
        track_name: session.and_then(|info| info.track_name.clone()),
        session: session.and_then(|info| info.session.clone()),
    }
}

fn matches_track(expected: Option<&str>, actual: Option<&str>) -> bool {
    match expected {
        Some(expected) => actual == Some(expected),
        None => true,
    }
}

fn matches_session(expected: Option<&str>, actual: Option<&str>) -> bool {
    match expected {
        Some(expected) => {
            actual.is_some_and(|actual| actual == expected || actual.starts_with(expected))
        }
        None => true,
    }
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
    use axum::{
        routing::{get, post},
        Router,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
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
            )
            .route(
                "/navigation/state",
                get(|| async {
                    r#"{"loadingStatus":{"loading":false,"percentage":-1.0},"state":{"navigationState":"NAV_EVENT","gameState":"GSTATE_DYN","settingMode":"SETTING_REPLAY_PLAYBACK"}}"#
                }),
            )
            .route("/rest/replay/isActive", get(|| async { "true" }))
            .route(
                "/rest/watch/sessionInfo",
                get(|| async {
                    r#"{"trackName":"Circuit A","session":"RACE1","inRealtime":false}"#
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

    async fn spawn_menu_lmu(initial_menu: bool) -> (ReplayState, JoinHandle<()>, Arc<AtomicUsize>) {
        let menu_returned = Arc::new(AtomicUsize::new(usize::from(initial_menu)));
        let action_calls = Arc::new(AtomicUsize::new(0));
        let navigation_menu = Arc::clone(&menu_returned);
        let action_menu = Arc::clone(&menu_returned);
        let action_counter = Arc::clone(&action_calls);
        let app = Router::new()
            .route(
                "/navigation/state",
                get(move || {
                    let menu_returned = Arc::clone(&navigation_menu);
                    async move {
                        if menu_returned.load(Ordering::SeqCst) == 1 {
                            r#"{"loadingStatus":{"loading":false},"state":{"navigationState":"NAV_MAIN_MENU","gameState":"GSTATE_SETUP"}}"#
                        } else {
                            r#"{"loadingStatus":{"loading":false},"state":{"navigationState":"NAV_EVENT"}}"#
                        }
                    }
                }),
            )
            .route(
                "/navigation/action/NAV_TO_MAIN_MENU",
                post(move |body: String| {
                    let menu_returned = Arc::clone(&action_menu);
                    let action_calls = Arc::clone(&action_counter);
                    async move {
                        assert_eq!(body, "{}");
                        action_calls.fetch_add(1, Ordering::SeqCst);
                        menu_returned.store(1, Ordering::SeqCst);
                        ""
                    }
                }),
            )
            .route("/rest/watch/play/{id}", get(|| async { "7" }));
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("failed to bind test menu server");
        let address = listener.local_addr().expect("failed to read test address");
        let handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("test menu server failed");
        });
        let config = LmuConfig {
            host: "127.0.0.1".to_string(),
            port: address.port(),
        };
        (ReplayState::new(Some(config)), handle, action_calls)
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
        let (status, Json(response)) =
            load_replay(State(state), Query(LoadQuery::default()), Path(1))
                .await
                .expect("failed to request replay playback");
        server.abort();

        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(response.status, "requested");
        assert_eq!(response.replay_id, 1);
    }

    #[test]
    fn main_menu_requires_setup_instead_of_post_transition() {
        let post: ReplayNavigationResponse = serde_json::from_str(
            r#"{"loadingStatus":{"loading":false},"state":{"navigationState":"NAV_MAIN_MENU","gameState":"GSTATE_POST"}}"#,
        )
        .expect("failed to parse POST navigation response");
        let setup: ReplayNavigationResponse = serde_json::from_str(
            r#"{"loadingStatus":{"loading":false},"state":{"navigationState":"NAV_MAIN_MENU","gameState":"GSTATE_SETUP"}}"#,
        )
        .expect("failed to parse SETUP navigation response");

        assert!(!is_main_menu(&post));
        assert!(is_main_menu(&setup));
    }

    #[tokio::test]
    async fn load_can_return_to_main_menu_before_playback() {
        let (state, server, action_calls) = spawn_menu_lmu(false).await;
        let (status, Json(response)) = load_replay(
            State(state),
            Query(LoadQuery {
                return_to_menu: true,
            }),
            Path(1),
        )
        .await
        .expect("failed to load replay through the main menu");
        server.abort();

        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(response.replay_id, 1);
        assert_eq!(action_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn main_menu_load_does_not_repeat_navigation_action() {
        let (state, server, action_calls) = spawn_menu_lmu(true).await;
        let (status, Json(_)) = load_replay(
            State(state),
            Query(LoadQuery {
                return_to_menu: true,
            }),
            Path(1),
        )
        .await
        .expect("failed to load replay from the main menu");
        server.abort();

        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(action_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn status_reports_ready_for_matching_replay() {
        let (state, server) = spawn_lmu().await;
        let query = ReplayStatusQuery {
            track: Some("Circuit A".to_string()),
            session: Some("RACE".to_string()),
        };
        let Json(response) = replay_status(State(state), Query(query))
            .await
            .expect("failed to read replay status");
        server.abort();

        assert_eq!(response.status, "ready");
        assert_eq!(response.replay_active, Some(true));
        assert_eq!(response.track_name.as_deref(), Some("Circuit A"));
        assert_eq!(response.session.as_deref(), Some("RACE1"));
    }

    #[tokio::test]
    async fn status_does_not_confirm_a_different_track() {
        let (state, server) = spawn_lmu().await;
        let query = ReplayStatusQuery {
            track: Some("Circuit B".to_string()),
            session: None,
        };
        let Json(response) = replay_status(State(state), Query(query))
            .await
            .expect("failed to read replay status");
        server.abort();

        assert_eq!(response.status, "loading");
    }

    #[test]
    fn status_exposes_loading_progress_without_optional_endpoints() {
        let navigation: ReplayNavigationResponse = serde_json::from_str(
            r#"{"loadingStatus":{"loading":true,"percentage":0.5},"state":{"gameState":"GSTATE_INIT","settingMode":"SETTING_REPLAY_PLAYBACK"}}"#,
        )
        .expect("failed to parse navigation response");
        let response = build_status_response(navigation, None, None, &ReplayStatusQuery::default());

        assert_eq!(response.status, "loading");
        assert_eq!(response.loading, Some(true));
        assert_eq!(response.percentage, Some(0.5));
        assert_eq!(response.replay_active, None);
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
