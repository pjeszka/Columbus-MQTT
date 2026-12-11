use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::body::Bytes;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS, SubscribeReasonCode, Transport};
use serde::Serialize;
use tokio::{task::JoinHandle, time::sleep};
use uuid::Uuid;

use crate::{Profile, chart_history::ChartHistory};

const MAX_TOPICS: usize = 512;
const MESSAGES_PER_TOPIC: usize = 10;
const MAX_PREVIEW_BYTES: usize = 8192;
const MAX_INCOMING_PACKET_BYTES: usize = 8 * 1024 * 1024;
const MAX_FULL_PAYLOAD_BYTES: usize = 96 * 1024 * 1024;
pub const MAX_PACKET_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Disconnected,
    Connecting,
    Connected,
    Retrying,
    Rejected,
}

#[derive(Clone, Serialize)]
pub struct ConnectionStatus {
    phase: Phase,
    detail: String,
}

struct Connection {
    status: Arc<Mutex<ConnectionStatus>>,
    client: Option<AsyncClient>,
    task: Option<JoinHandle<()>>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

pub struct Broker {
    pub profile: Profile,
    connection: Connection,
    pub feed: Arc<Mutex<Feed>>,
}

impl Broker {
    pub fn new(profile: Profile, feed: Arc<Mutex<Feed>>) -> Self {
        let status = Arc::new(Mutex::new(ConnectionStatus {
            phase: Phase::Disconnected,
            detail: String::new(),
        }));
        let (client, task) = if profile.enabled {
            set_status(&status, Phase::Connecting, "");
            let (client, task) = start(&profile, status.clone(), feed.clone());
            (Some(client), Some(task))
        } else {
            (None, None)
        };
        Self {
            profile,
            connection: Connection {
                status,
                client,
                task,
            },
            feed,
        }
    }

    pub fn status(&self) -> ConnectionStatus {
        self.connection.status.lock().unwrap().clone()
    }

    pub fn publish(
        &self,
        topic: String,
        payload: String,
        qos: QoS,
        retain: bool,
    ) -> Result<(), &'static str> {
        if let (Phase::Connected, Some(client)) = (self.status().phase, &self.connection.client) {
            client
                .try_publish(topic, qos, retain, payload)
                .map_err(|_| "The MQTT send queue is busy. Try again.")
        } else {
            Err("Connect this broker before publishing.")
        }
    }
}

fn set_status(status: &Mutex<ConnectionStatus>, phase: Phase, detail: impl Into<String>) {
    *status.lock().unwrap() = ConnectionStatus {
        phase,
        detail: detail.into(),
    };
}

fn start(
    profile: &Profile,
    status: Arc<Mutex<ConnectionStatus>>,
    feed: Arc<Mutex<Feed>>,
) -> (AsyncClient, JoinHandle<()>) {
    // Each worker gets its own client ID, including during a profile replacement.
    let mut options = MqttOptions::new(
        format!("col-{}", &Uuid::new_v4().simple().to_string()[..16]),
        &profile.host,
        profile.port,
    );
    options.set_keep_alive(Duration::from_secs(20));
    options.set_max_packet_size(MAX_INCOMING_PACKET_BYTES, MAX_PACKET_BYTES);
    if let Some(username) = &profile.username {
        options.set_credentials(username, profile.password.as_deref().unwrap_or_default());
    }
    if profile.tls {
        options.set_transport(Transport::tls_with_default_config());
    }

    let filter = profile.filter.clone();
    let (client, mut events) = AsyncClient::new(options, 32);
    let worker_client = client.clone();
    let task = tokio::spawn(async move {
        loop {
            match events.poll().await {
                Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                    feed.lock().unwrap().retained.clear();
                    set_status(&status, Phase::Connecting, "Subscribing to topics");
                    if worker_client
                        .try_subscribe(&filter, QoS::ExactlyOnce)
                        .is_err()
                    {
                        set_status(&status, Phase::Rejected, "Could not queue the subscription");
                    }
                }
                Ok(Event::Incoming(Incoming::SubAck(ack))) => {
                    if ack
                        .return_codes
                        .iter()
                        .any(|code| matches!(code, SubscribeReasonCode::Success(_)))
                    {
                        set_status(&status, Phase::Connected, "");
                    } else {
                        set_status(
                            &status,
                            Phase::Rejected,
                            "The broker rejected the subscription filter",
                        );
                    }
                }
                Ok(Event::Incoming(Incoming::Publish(packet))) => {
                    feed.lock().unwrap().record(packet);
                }
                Ok(_) => {}
                Err(error) => {
                    set_status(&status, Phase::Retrying, error.to_string());
                    sleep(Duration::from_secs(3)).await;
                }
            }
        }
    });
    (client, task)
}

#[derive(Default)]
pub struct Feed {
    total: u64,
    topics: BTreeMap<String, Topic>,
    messages: BTreeMap<String, VecDeque<Message>>,
    retained: BTreeMap<String, Message>,
    pub charts: ChartHistory,
    full_payloads: BTreeMap<u64, Bytes>,
    full_payload_bytes: usize,
}

#[derive(Clone, Serialize)]
pub struct Topic {
    pub path: String,
    pub count: u64,
    pub latest_at: String,
}

#[derive(Clone, Serialize)]
pub struct Message {
    id: u64,
    topic: String,
    received_at: String,
    qos: u8,
    retain: bool,
    bytes: usize,
    payload: String,
    encoding: &'static str,
    truncated: bool,
}

impl Feed {
    fn record(&mut self, packet: rumqttc::Publish) {
        if packet.topic.len() > crate::MAX_TOPIC_BYTES {
            return;
        }
        let now = Utc::now();
        let received_at = now.to_rfc3339_opts(SecondsFormat::Millis, true);
        if self.topics.len() == MAX_TOPICS && !self.topics.contains_key(&packet.topic) {
            if let Some(oldest) = self.topics.values().min_by_key(|topic| &topic.latest_at) {
                let path = oldest.path.clone();
                self.topics.remove(&path);
                self.charts.remove(&path);
                for message in self.messages.remove(&path).into_iter().flatten() {
                    self.remove_full_payload(message.id);
                }
                if let Some(message) = self.retained.remove(&path) {
                    self.remove_full_payload(message.id);
                }
            }
        }
        let topic = self
            .topics
            .entry(packet.topic.clone())
            .or_insert_with(|| Topic {
                path: packet.topic.clone(),
                count: 0,
                latest_at: String::new(),
            });
        topic.count += 1;
        topic.latest_at.clone_from(&received_at);
        self.total += 1;

        let bytes = packet.payload.len();
        let (payload, encoding) = match std::str::from_utf8(&packet.payload) {
            Ok(value) => {
                let mut end = bytes.min(MAX_PREVIEW_BYTES);
                while !value.is_char_boundary(end) {
                    end -= 1;
                }
                (value[..end].to_owned(), "utf8")
            }
            Err(_) => (
                STANDARD.encode(&packet.payload[..bytes.min(MAX_PREVIEW_BYTES)]),
                "base64",
            ),
        };
        let message = Message {
            id: self.total,
            topic: packet.topic,
            received_at,
            qos: packet.qos as u8,
            retain: packet.retain,
            bytes,
            payload,
            encoding,
            truncated: bytes > MAX_PREVIEW_BYTES,
        };
        let topic = message.topic.clone();
        let history = self.messages.entry(topic.clone()).or_default();
        let expired = if history.len() == MESSAGES_PER_TOPIC {
            history.pop_front()
        } else {
            None
        };
        let mut replaced_retained = None;
        if message.retain {
            replaced_retained = self.retained.insert(topic.clone(), message.clone());
        }
        let id = message.id;
        let truncated = message.truncated;
        let chart_payload =
            (!truncated && message.encoding == "utf8").then_some(message.payload.as_str());
        self.charts
            .record(&topic, id, now.timestamp_millis(), chart_payload);
        history.push_back(message);
        for message in expired.into_iter().chain(replaced_retained) {
            if !self.messages[&topic]
                .iter()
                .any(|entry| entry.id == message.id)
                && !self
                    .retained
                    .get(&topic)
                    .is_some_and(|entry| entry.id == message.id)
            {
                self.remove_full_payload(message.id);
            }
        }
        if truncated {
            self.store_full_payload(&topic, id, packet.payload);
        }
    }

    fn store_full_payload(&mut self, topic: &str, id: u64, payload: Bytes) {
        let over_limit =
            |feed: &Self| feed.full_payload_bytes + payload.len() > MAX_FULL_PAYLOAD_BYTES;
        if over_limit(self) {
            // Prefer discarding older messages from busy topics over the last
            // message on a quiet topic or the broker's retained replay.
            let keep: HashSet<_> = self
                .messages
                .values()
                .filter_map(VecDeque::back)
                .chain(self.retained.values())
                .filter(|message| message.truncated)
                .map(|message| message.id)
                .collect();
            let same_topic: HashSet<_> = self.messages[topic]
                .iter()
                .map(|message| message.id)
                .collect();
            while over_limit(self) {
                let oldest = self
                    .full_payloads
                    .keys()
                    .find(|id| same_topic.contains(id) && !keep.contains(id))
                    .or_else(|| self.full_payloads.keys().find(|id| !keep.contains(id)))
                    .or_else(|| self.full_payloads.keys().next());
                let Some(&oldest) = oldest else {
                    return;
                };
                self.remove_full_payload(oldest);
            }
        }
        self.full_payload_bytes += payload.len();
        self.full_payloads.insert(id, payload);
    }

    fn remove_full_payload(&mut self, id: u64) {
        if let Some(payload) = self.full_payloads.remove(&id) {
            self.full_payload_bytes -= payload.len();
        }
    }

    pub fn full_payload(&self, id: u64) -> Option<Bytes> {
        self.full_payloads.get(&id).cloned()
    }

    pub fn topics(&self) -> Vec<Topic> {
        self.topics.values().cloned().collect()
    }

    pub fn history(&self, topic: &str) -> Vec<Message> {
        let mut history: Vec<_> = self
            .messages
            .get(topic)
            .into_iter()
            .flat_map(|messages| messages.iter().rev())
            .cloned()
            .collect();
        if let Some(retained) = self.retained.get(topic) {
            if !history.iter().any(|message| message.id == retained.id) {
                history.push(retained.clone());
            }
        }
        history
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_topic_keeps_ten_orders_when_another_topic_is_busy() {
        let mut feed = Feed::default();
        let topic = "test/agv/order";
        let order = vec![b'o'; MAX_PREVIEW_BYTES + 128];
        for _ in 0..12 {
            feed.record(rumqttc::Publish::new(
                topic,
                QoS::AtLeastOnce,
                order.clone(),
            ));
        }

        let telemetry = vec![b't'; 192 * 1024];
        for _ in 0..270 {
            feed.record(rumqttc::Publish::new(
                "test/agv/state",
                QoS::AtMostOnce,
                telemetry.clone(),
            ));
        }

        let history = feed.history(topic);
        assert_eq!(
            history.iter().map(|message| message.id).collect::<Vec<_>>(),
            (3..=12).rev().collect::<Vec<_>>()
        );
        for message in history {
            assert!(message.truncated);
            assert_eq!(feed.full_payload(message.id).unwrap().as_ref(), order);
        }
        assert_eq!(feed.full_payloads.len(), 2 * MESSAGES_PER_TOPIC);
        assert!(feed.full_payload_bytes <= MAX_FULL_PAYLOAD_BYTES);
    }

    #[test]
    fn large_payload_history_stays_bounded_and_full_bytes_are_retrievable() {
        let mut feed = Feed::default();
        let topic = "test/large";
        let payload = vec![b'x'; MAX_INCOMING_PACKET_BYTES - 1024];
        for other_topic in [topic, "test/other"] {
            for _ in 0..MESSAGES_PER_TOPIC {
                feed.record(rumqttc::Publish::new(
                    other_topic,
                    QoS::AtLeastOnce,
                    payload.clone(),
                ));
            }
        }
        let history = feed.history(topic);
        assert!(history[0].truncated);
        assert_eq!(history[0].payload.len(), MAX_PREVIEW_BYTES);
        assert_eq!(feed.full_payload(history[0].id).unwrap().as_ref(), payload);
        assert!(feed.full_payload(history[9].id).is_some());
        let other_history = feed.history("test/other");
        assert!(feed.full_payload(other_history[0].id).is_some());
        assert!(feed.full_payload(other_history[9].id).is_none());
        assert!(feed.full_payload_bytes <= MAX_FULL_PAYLOAD_BYTES);
    }

    #[test]
    fn retained_replay_remains_in_history_after_live_messages_fill_it() {
        let topic = "test/retained";
        let mut feed = Feed::default();
        let mut replay = rumqttc::Publish::new(topic, QoS::AtLeastOnce, "stored");
        replay.retain = true;
        feed.record(replay);
        assert_eq!(feed.history(topic).len(), 1);

        for _ in 0..270 {
            feed.record(rumqttc::Publish::new(topic, QoS::AtLeastOnce, "live"));
        }

        let history = feed.history(topic);
        assert_eq!(history.len(), MESSAGES_PER_TOPIC + 1);
        assert_eq!(history[0].payload, "live");
        assert_eq!(history.last().unwrap().payload, "stored");
        assert!(history.last().unwrap().retain);
    }
}
