use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;

use crate::gateways::MediaAlert;

const WINDOW: Duration = Duration::from_secs(60);
const ALERT_EVERY: Duration = Duration::from_secs(60 * 60);

struct Window {
    started: Instant,
    calls: u64,
    alerted: Option<Instant>,
}

impl Window {
    fn count(&mut self, now: Instant, threshold: u64) -> bool {
        if now.duration_since(self.started) >= WINDOW {
            self.started = now;
            self.calls = 0;
        }
        self.calls += 1;
        let quiet = self
            .alerted
            .is_none_or(|alerted| now.duration_since(alerted) >= ALERT_EVERY);
        let alert = self.calls > threshold && quiet;
        if alert {
            self.alerted = Some(now);
        }
        alert
    }
}

#[derive(Clone)]
pub struct MediaAuthRate {
    threshold: u64,
    window: Arc<Mutex<Window>>,
    alert: Option<MediaAlert>,
}

impl MediaAuthRate {
    pub fn new(per_minute: u32, alert: Option<MediaAlert>) -> Self {
        Self {
            threshold: u64::from(per_minute),
            window: Arc::new(Mutex::new(Window {
                started: Instant::now(),
                calls: 0,
                alerted: None,
            })),
            alert,
        }
    }

    fn count(&self) -> bool {
        match self.window.lock() {
            Ok(mut window) => window.count(Instant::now(), self.threshold),
            Err(poisoned) => poisoned.into_inner().count(Instant::now(), self.threshold),
        }
    }
}

pub async fn count(State(rate): State<MediaAuthRate>, request: Request, next: Next) -> Response {
    if rate.count() {
        tracing::warn!(
            per_minute = rate.threshold,
            "the media authorization route passed its call rate"
        );
        if let Some(alert) = rate.alert.clone() {
            tokio::spawn(async move { alert.fail().await });
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(started: Instant) -> Window {
        Window {
            started,
            calls: 0,
            alerted: None,
        }
    }

    #[test]
    fn alerts_once_the_calls_of_a_minute_pass_the_threshold() {
        let start = Instant::now();
        let mut window = window(start);

        let alerts: Vec<bool> = (0..4).map(|_| window.count(start, 3)).collect();

        assert_eq!(alerts, [false, false, false, true]);
    }

    #[test]
    fn alerts_at_most_once_an_hour() {
        let start = Instant::now();
        let mut window = window(start);
        for _ in 0..4 {
            window.count(start, 3);
        }

        let next_minute = start + WINDOW;
        let again: Vec<bool> = (0..4).map(|_| window.count(next_minute, 3)).collect();
        let next_hour = start + ALERT_EVERY;
        let after_an_hour: Vec<bool> = (0..4).map(|_| window.count(next_hour, 3)).collect();

        assert_eq!(again, [false; 4]);
        assert_eq!(after_an_hour, [false, false, false, true]);
    }

    #[test]
    fn a_new_minute_starts_the_count_again() {
        let start = Instant::now();
        let mut window = window(start);
        for _ in 0..3 {
            window.count(start, 3);
        }

        assert!(!window.count(start + WINDOW, 3));
    }
}
