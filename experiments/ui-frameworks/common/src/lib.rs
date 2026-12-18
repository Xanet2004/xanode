use serde::{Deserialize, Serialize};
use std::{env, fs, time::Duration};

pub const HEALTH_URL: &str = "http://127.0.0.1:3210/v1/health";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fixture {
    pub conversations: Vec<String>,
    pub normal: String,
    pub rich: String,
    pub tokens: Vec<String>,
}

impl Fixture {
    pub fn load() -> Self {
        serde_json::from_str(include_str!("../../fixture.json")).expect("valid synthetic fixture")
    }

    pub fn messages(&self, count: usize, rich: bool) -> Vec<String> {
        let body = if rich { &self.rich } else { &self.normal };
        (0..count)
            .map(|index| format!("Message {}. {body}", index + 1))
            .collect()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Scenario {
    pub count: usize,
    pub rate: u32,
    pub rich: bool,
    pub mode: String,
}

impl Scenario {
    pub fn from_env() -> Self {
        Self {
            count: env::var("XANODE_UI_COUNT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(100)
                .min(10_000),
            rate: env::var("XANODE_UI_RATE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
                .min(100),
            rich: env::var("XANODE_UI_RICH").as_deref() == Ok("1"),
            mode: env::var("XANODE_UI_MODE").unwrap_or_else(|_| "idle".into()),
        }
    }
}

pub fn token_count(elapsed: Duration, rate: u32) -> usize {
    ((elapsed.as_secs_f64() * f64::from(rate)).floor() as usize).min(60_000)
}

pub fn mark_ready() {
    if let Some(path) = env::var_os("XANODE_UI_READY") {
        if fs::write(path, b"ready\n").is_err() {
            eprintln!("Unable to write the benchmark readiness marker");
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameStats {
    pub intervals: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

pub fn frame_stats(intervals: &[f64]) -> Option<FrameStats> {
    if intervals.is_empty() {
        return None;
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by(f64::total_cmp);
    let percentile = |p: f64| sorted[((sorted.len() - 1) as f64 * p).round() as usize];
    Some(FrameStats {
        intervals: sorted.len(),
        p50_ms: percentile(0.5),
        p95_ms: percentile(0.95),
        max_ms: *sorted.last().unwrap(),
    })
}

pub fn write_frame_stats(stats: &FrameStats) {
    if let Some(path) = env::var_os("XANODE_UI_METRICS") {
        if let Ok(json) = serde_json::to_string(stats) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_and_rate_are_deterministic() {
        let fixture = Fixture::load();
        assert_eq!(fixture.conversations.len(), 5);
        assert_eq!(fixture.tokens.len(), 8);
        assert_eq!(fixture.messages(10_000, false).len(), 10_000);
        assert_ne!(fixture.messages(2, false)[0], fixture.messages(2, false)[1]);
        for rate in [20, 50, 100] {
            assert_eq!(token_count(Duration::from_secs(2), rate), rate as usize * 2);
        }
        assert_eq!(frame_stats(&[16.0, 17.0, 18.0]).unwrap().p50_ms, 17.0);
        assert!(frame_stats(&[]).is_none());
    }
}
