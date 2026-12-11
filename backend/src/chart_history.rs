use std::{
    collections::{BTreeMap, VecDeque},
    mem::size_of,
};

use serde::Serialize;
use uuid::Uuid;

const WINDOW_MS: i64 = 30 * 60 * 1000;
const MAX_SAMPLE_BYTES: usize = 16 * 1024 * 1024;

pub struct ChartHistory {
    generation: Uuid,
    topics: BTreeMap<String, VecDeque<ChartSample>>,
    bytes: usize,
}

impl Default for ChartHistory {
    fn default() -> Self {
        Self {
            generation: Uuid::new_v4(),
            topics: BTreeMap::new(),
            bytes: 0,
        }
    }
}

#[derive(Clone, Serialize)]
struct ChartSample {
    id: u64,
    time: i64,
    payload: Option<String>,
}

impl ChartSample {
    fn bytes(&self) -> usize {
        size_of::<Self>() + self.payload.as_ref().map_or(0, String::len)
    }
}

#[derive(Serialize)]
pub struct ChartHistoryPage {
    generation: Uuid,
    oldest_id: Option<u64>,
    samples: Vec<ChartSample>,
}

impl ChartHistory {
    pub fn record(&mut self, topic: &str, id: u64, time: i64, payload: Option<&str>) {
        let history = self.topics.entry(topic.to_owned()).or_default();
        let time = history.back().map_or(time, |last| time.max(last.time));
        if history
            .back()
            .is_some_and(|last| last.time / 1000 == time / 1000)
        {
            self.bytes -= history.pop_back().unwrap().bytes();
        }
        let sample = ChartSample {
            id,
            time,
            payload: payload.map(str::to_owned),
        };
        self.bytes += sample.bytes();
        history.push_back(sample);
        while history
            .front()
            .is_some_and(|first| first.time <= time - WINDOW_MS)
        {
            self.bytes -= history.pop_front().unwrap().bytes();
        }

        while self.bytes > MAX_SAMPLE_BYTES {
            let oldest = self
                .topics
                .values_mut()
                .filter(|queue| !queue.is_empty())
                .min_by_key(|queue| queue[0].id)
                .unwrap();
            self.bytes -= oldest.pop_front().unwrap().bytes();
        }
    }

    pub fn remove(&mut self, topic: &str) {
        if let Some(history) = self.topics.remove(topic) {
            self.bytes -= history.iter().map(ChartSample::bytes).sum::<usize>();
        }
    }

    pub fn read(
        &self,
        topic: &str,
        generation: Option<Uuid>,
        after: Option<u64>,
    ) -> ChartHistoryPage {
        let after = if generation == Some(self.generation) {
            after.unwrap_or(0)
        } else {
            0
        };
        let history = self.topics.get(topic);
        ChartHistoryPage {
            generation: self.generation,
            oldest_id: history.and_then(VecDeque::front).map(|sample| sample.id),
            samples: history
                .into_iter()
                .flatten()
                .filter(|sample| sample.id > after)
                .cloned()
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_rolling_window_and_sends_only_new_or_replaced_buckets() {
        let mut history = ChartHistory::default();
        let topic = "temperature";
        for id in 1..=35 {
            history.record(topic, id, id as i64 * 1000, Some("20.5"));
        }
        let initial = history.read(topic, None, None);
        assert_eq!(initial.samples.len(), 35);
        history.record(topic, 36, 35_200, Some("21.2"));
        let update = history.read(topic, Some(initial.generation), Some(35));
        assert_eq!(update.samples.len(), 1);
        assert_eq!(update.samples[0].payload.as_deref(), Some("21.2"));
        assert_eq!(history.read(topic, None, Some(99)).samples.len(), 35);

        history.record(topic, 37, 1_000 + WINDOW_MS, None);
        assert_eq!(history.read(topic, None, None).oldest_id, Some(2));
        history.remove(topic);
        assert_eq!(history.bytes, 0);
    }

    #[test]
    fn evicts_old_samples_when_the_broker_budget_is_full() {
        let mut history = ChartHistory::default();
        let payload = "0".repeat(8192);
        for id in 1..=2100 {
            let topic = if id % 2 == 0 { "first" } else { "second" };
            history.record(topic, id, id as i64 * 500, Some(&payload));
        }
        assert!(history.bytes <= MAX_SAMPLE_BYTES);
        assert!(history.read("second", None, None).oldest_id.unwrap() > 1);
        assert_eq!(
            history.read("first", None, None).samples.last().unwrap().id,
            2100
        );
    }
}
