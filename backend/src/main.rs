mod broker;
mod chart_history;

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path as RoutePath, Query, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use broker::{Broker, ConnectionStatus, Message, Topic};
use rumqttc::QoS;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

const MAX_TOPIC_BYTES: usize = 512;
const MAX_BROKERS: usize = 16;

#[derive(Clone, Deserialize, Serialize)]
pub struct Profile {
    id: Uuid,
    name: String,
    host: String,
    port: u16,
    tls: bool,
    username: Option<String>,
    password: Option<String>,
    filter: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct ProfileInput {
    name: String,
    host: String,
    port: u16,
    tls: bool,
    username: Option<String>,
    password: Option<String>,
    filter: String,
}

impl ProfileInput {
    fn into_profile(self, previous: Option<&Profile>) -> Result<Profile, ApiError> {
        let name = self.name.trim().to_owned();
        let host = self.host.trim().to_owned();
        let filter = self.filter.trim().to_owned();
        let username = self.username.filter(|value| !value.is_empty());
        let password = match self.password {
            None => previous
                .filter(|profile| profile.username == username)
                .and_then(|profile| profile.password.clone()),
            Some(value) => (!value.is_empty()).then_some(value),
        };

        if name.is_empty() || name.len() > 80 {
            return Err(ApiError::bad("Enter a broker name of up to 80 bytes."));
        }
        if host.is_empty()
            || host.len() > 253
            || host.contains(['/', '[', ']'])
            || host
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(ApiError::bad(
                "Enter a hostname or IP address without a scheme or port.",
            ));
        }
        if self.port == 0 || (host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err()) {
            return Err(ApiError::bad(
                "Enter a valid address and a port from 1 to 65535.",
            ));
        }
        if !valid_filter(&filter) {
            return Err(ApiError::bad(
                "Enter a valid MQTT filter, such as # or sensors/+/temperature.",
            ));
        }
        if username
            .as_ref()
            .is_some_and(|value| value.len() > 256 || value.contains('\0'))
            || password.as_ref().is_some_and(|value| value.len() > 1024)
            || (username.is_none() && password.is_some())
        {
            return Err(ApiError::bad(
                "Set a username when using a password. Credentials exceed the supported length if the username is over 256 bytes or password is over 1024 bytes.",
            ));
        }

        Ok(Profile {
            id: previous.map_or_else(Uuid::new_v4, |profile| profile.id),
            name,
            host,
            port: self.port,
            tls: self.tls,
            username,
            password,
            filter,
            enabled: previous.is_none_or(|profile| profile.enabled),
        })
    }
}

fn valid_topic_length(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TOPIC_BYTES && !value.contains('\0')
}

fn valid_filter(value: &str) -> bool {
    valid_topic_length(value)
        && value
            .split('/')
            .enumerate()
            .all(|(index, level)| match level {
                "+" => true,
                "#" => index + 1 == value.split('/').count(),
                _ => !level.contains(['+', '#']),
            })
}

#[derive(Serialize)]
struct BrokerView<'a> {
    id: Uuid,
    name: &'a str,
    host: &'a str,
    port: u16,
    tls: bool,
    username: &'a Option<String>,
    has_password: bool,
    filter: &'a str,
    enabled: bool,
    status: ConnectionStatus,
    topics: Vec<Topic>,
}

struct Workspace {
    profiles_file: PathBuf,
    brokers: BTreeMap<Uuid, Broker>,
}

impl Workspace {
    fn load(profiles_file: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let profiles: Vec<Profile> = match fs::read(&profiles_file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let profiles = env::var("MQTT_DEMO_HOST")
                    .ok()
                    .map(|host| Profile {
                        id: Uuid::new_v4(),
                        name: "Local Mosquitto".into(),
                        host,
                        port: 1883,
                        tls: false,
                        username: None,
                        password: None,
                        filter: "#".into(),
                        enabled: true,
                    })
                    .into_iter()
                    .collect::<Vec<_>>();
                save(&profiles_file, profiles.iter())?;
                profiles
            }
            Err(error) => return Err(error.into()),
        };
        let brokers = profiles
            .into_iter()
            .map(|profile| (profile.id, Broker::new(profile, Arc::default())))
            .collect();
        Ok(Self {
            profiles_file,
            brokers,
        })
    }

    fn persist_change(&self, id: Uuid, replacement: Option<&Profile>) -> Result<(), ApiError> {
        let profiles = self
            .brokers
            .values()
            .map(|broker| &broker.profile)
            .filter(|profile| profile.id != id)
            .chain(replacement);
        save(&self.profiles_file, profiles).map_err(|error| {
            eprintln!("Profile save failed: {error}");
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not save broker settings.".into(),
            )
        })
    }

    fn put(&mut self, profile: Profile) -> Result<(), ApiError> {
        self.persist_change(profile.id, Some(&profile))?;
        let feed = self
            .brokers
            .get(&profile.id)
            .filter(|broker| {
                let existing = &broker.profile;
                existing.host == profile.host
                    && existing.port == profile.port
                    && existing.tls == profile.tls
                    && existing.username == profile.username
                    && existing.password == profile.password
                    && existing.filter == profile.filter
            })
            .map_or_else(Arc::default, |broker| broker.feed.clone());
        self.brokers.insert(profile.id, Broker::new(profile, feed));
        Ok(())
    }
}

fn save<'a>(path: &Path, profiles: impl Iterator<Item = &'a Profile>) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&temporary)?;
        serde_json::to_writer_pretty(&mut file, &profiles.collect::<Vec<_>>())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    fs::rename(temporary, path)
}

type Shared = Arc<Mutex<Workspace>>;

struct ApiError(StatusCode, String);

impl ApiError {
    fn bad(message: &str) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }

    fn missing() -> Self {
        Self(StatusCode::NOT_FOUND, "Broker profile not found.".into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

async fn snapshot(State(state): State<Shared>) -> Json<Value> {
    let workspace = state.lock().unwrap();
    let mut brokers = workspace
        .brokers
        .values()
        .map(|broker| {
            let profile = &broker.profile;
            BrokerView {
                id: profile.id,
                name: &profile.name,
                host: &profile.host,
                port: profile.port,
                tls: profile.tls,
                username: &profile.username,
                has_password: profile.password.is_some(),
                filter: &profile.filter,
                enabled: profile.enabled,
                status: broker.status(),
                topics: broker.feed.lock().unwrap().topics(),
            }
        })
        .collect::<Vec<_>>();
    brokers.sort_by(|left, right| left.name.cmp(right.name).then(left.id.cmp(&right.id)));
    Json(json!({ "brokers": brokers }))
}

async fn create(
    State(state): State<Shared>,
    Json(input): Json<ProfileInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let mut workspace = state.lock().unwrap();
    if workspace.brokers.len() >= MAX_BROKERS {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("The workspace supports up to {MAX_BROKERS} broker profiles."),
        ));
    }
    let profile = input.into_profile(None)?;
    let id = profile.id;
    workspace.put(profile)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

async fn edit(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
    Json(input): Json<ProfileInput>,
) -> Result<StatusCode, ApiError> {
    let mut workspace = state.lock().unwrap();
    let previous = &workspace
        .brokers
        .get(&id)
        .ok_or_else(ApiError::missing)?
        .profile;
    let profile = input.into_profile(Some(previous))?;
    workspace.put(profile)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut workspace = state.lock().unwrap();
    if !workspace.brokers.contains_key(&id) {
        return Err(ApiError::missing());
    }
    workspace.persist_change(id, None)?;
    workspace.brokers.remove(&id);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Enabled {
    enabled: bool,
}

async fn connect(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
    Json(input): Json<Enabled>,
) -> Result<StatusCode, ApiError> {
    let mut workspace = state.lock().unwrap();
    let mut profile = workspace
        .brokers
        .get(&id)
        .ok_or_else(ApiError::missing)?
        .profile
        .clone();
    if profile.enabled != input.enabled {
        profile.enabled = input.enabled;
        workspace.put(profile)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct TopicQuery {
    topic: String,
}

async fn history(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
    Query(query): Query<TopicQuery>,
) -> Result<Json<Vec<Message>>, ApiError> {
    let feed = {
        let workspace = state.lock().unwrap();
        workspace
            .brokers
            .get(&id)
            .ok_or_else(ApiError::missing)?
            .feed
            .clone()
    };
    let messages = feed.lock().unwrap().history(&query.topic);
    Ok(Json(messages))
}

#[derive(Deserialize)]
struct ChartHistoryQuery {
    topic: String,
    generation: Option<Uuid>,
    after: Option<u64>,
}

async fn chart_history(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
    Query(query): Query<ChartHistoryQuery>,
) -> Result<Json<chart_history::ChartHistoryPage>, ApiError> {
    let feed = {
        let workspace = state.lock().unwrap();
        workspace
            .brokers
            .get(&id)
            .ok_or_else(ApiError::missing)?
            .feed
            .clone()
    };
    let history = feed
        .lock()
        .unwrap()
        .charts
        .read(&query.topic, query.generation, query.after);
    Ok(Json(history))
}

async fn full_payload(
    State(state): State<Shared>,
    RoutePath((broker_id, message_id)): RoutePath<(Uuid, u64)>,
) -> Result<Response, ApiError> {
    let feed = {
        let workspace = state.lock().unwrap();
        workspace
            .brokers
            .get(&broker_id)
            .ok_or_else(ApiError::missing)?
            .feed
            .clone()
    };
    let payload = feed
        .lock()
        .unwrap()
        .full_payload(message_id)
        .ok_or_else(|| {
            ApiError(
                StatusCode::GONE,
                "The full payload has expired from memory.".into(),
            )
        })?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "application/octet-stream"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=payload.bin",
            ),
            (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        payload,
    )
        .into_response())
}

#[derive(Deserialize)]
struct Publication {
    topic: String,
    payload: String,
    qos: u8,
    retain: bool,
}

async fn publish(
    State(state): State<Shared>,
    RoutePath(id): RoutePath<Uuid>,
    Json(input): Json<Publication>,
) -> Result<StatusCode, ApiError> {
    if !valid_topic_length(&input.topic) || input.topic.contains(['+', '#']) {
        return Err(ApiError::bad(
            "Use a nonempty topic of up to 512 bytes without MQTT wildcards.",
        ));
    }
    if input.payload.len() > broker::MAX_PACKET_BYTES - MAX_TOPIC_BYTES - 16 {
        return Err(ApiError::bad(
            "The message payload exceeds the supported size.",
        ));
    }
    let qos = match input.qos {
        0 => QoS::AtMostOnce,
        1 => QoS::AtLeastOnce,
        2 => QoS::ExactlyOnce,
        _ => return Err(ApiError::bad("QoS must be 0, 1, or 2.")),
    };
    let workspace = state.lock().unwrap();
    workspace
        .brokers
        .get(&id)
        .ok_or_else(ApiError::missing)?
        .publish(input.topic, input.payload, qos, input.retain)
        .map_err(|message| ApiError(StatusCode::CONFLICT, message.into()))?;
    Ok(StatusCode::ACCEPTED)
}

async fn api_request(request: Request<axum::body::Body>, next: Next) -> Response {
    if !request.method().is_safe() && request.headers().get("x-columbus-request").is_none() {
        return ApiError(
            StatusCode::FORBIDDEN,
            "Missing workspace request header.".into(),
        )
        .into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        "no-store".parse().unwrap(),
    );
    response
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = PathBuf::from(env::var("DATA_DIR").unwrap_or_else(|_| "data".into()));
    let ui = PathBuf::from(env::var("UI_DIR").unwrap_or_else(|_| "../frontend/dist".into()));
    fs::create_dir_all(&data)?;
    let workspace = Arc::new(Mutex::new(Workspace::load(data.join("brokers.json"))?));
    let api = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/brokers", get(snapshot).post(create))
        .route("/brokers/{id}", axum::routing::put(edit).delete(remove))
        .route("/brokers/{id}/enabled", post(connect))
        .route("/brokers/{id}/history", get(history))
        .route("/brokers/{id}/chart-history", get(chart_history))
        .route(
            "/brokers/{id}/messages/{message_id}/payload",
            get(full_payload),
        )
        .route("/brokers/{id}/publish", post(publish))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(middleware::from_fn(api_request))
        .with_state(workspace);
    let app = Router::new()
        .nest("/api", api)
        .fallback_service(ServeDir::new(&ui).fallback(ServeFile::new(ui.join("index.html"))));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    println!("Columbus MQTT listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
