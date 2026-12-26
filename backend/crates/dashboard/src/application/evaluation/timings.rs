use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_SAMPLES: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percentiles {
    pub evaluations: usize,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
}

struct Window {
    started: Instant,
    samples: Vec<Duration>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            samples: Vec::new(),
        }
    }
}

#[derive(Default)]
pub struct EvaluationTimings {
    numbers: Mutex<Window>,
    charts: Mutex<Window>,
}

impl EvaluationTimings {
    pub fn record_numbers(&self, cards: usize, leaves: usize, took: Duration) {
        tracing::info!(
            cards,
            leaves,
            duration_ms = took.as_millis(),
            "dashboard evaluated"
        );
        if let Some(closed) = add(&self.numbers, took) {
            closed.log("numbers");
        }
    }

    pub fn record_chart(&self, took: Duration) {
        tracing::info!(
            cards = 1,
            leaves = 1,
            duration_ms = took.as_millis(),
            "dashboard evaluated"
        );
        if let Some(closed) = add(&self.charts, took) {
            closed.log("charts");
        }
    }
}

impl Percentiles {
    fn log(&self, of: &'static str) {
        tracing::info!(
            of,
            evaluations = self.evaluations,
            p50_ms = self.p50.as_millis(),
            p95_ms = self.p95.as_millis(),
            p99_ms = self.p99.as_millis(),
            "dashboard evaluations in the window"
        );
    }
}

fn add(window: &Mutex<Window>, took: Duration) -> Option<Percentiles> {
    let mut window = window
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let closed = if window.started.elapsed() >= WINDOW {
        window.started = Instant::now();
        percentiles(std::mem::take(&mut window.samples))
    } else {
        None
    };
    if window.samples.len() < MAX_SAMPLES {
        window.samples.push(took);
    }
    closed
}

fn percentiles(mut samples: Vec<Duration>) -> Option<Percentiles> {
    samples.sort_unstable();
    let at = |percent: usize| {
        let rank = (samples.len() * percent).div_ceil(100);
        samples.get(rank.saturating_sub(1)).copied()
    };
    Some(Percentiles {
        evaluations: samples.len(),
        p50: at(50)?,
        p95: at(95)?,
        p99: at(99)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_window_of_15_minutes_answers_its_percentiles_once() {
        let timings = EvaluationTimings::default();
        for milliseconds in 1..=100 {
            assert_eq!(
                add(&timings.numbers, Duration::from_millis(milliseconds)),
                None
            );
        }

        tokio::time::advance(WINDOW).await;
        let closed = add(&timings.numbers, Duration::from_millis(500)).unwrap();

        assert_eq!(closed.evaluations, 100);
        assert_eq!(closed.p50, Duration::from_millis(50));
        assert_eq!(closed.p95, Duration::from_millis(95));
        assert_eq!(closed.p99, Duration::from_millis(99));
        assert_eq!(add(&timings.numbers, Duration::from_millis(1)), None);
    }

    #[tokio::test(start_paused = true)]
    async fn many_short_charts_do_not_hide_slow_numbers() {
        let timings = EvaluationTimings::default();
        timings.record_numbers(24, 48, Duration::from_secs(9));
        for _ in 0..1_000 {
            timings.record_chart(Duration::from_millis(5));
        }

        tokio::time::advance(WINDOW).await;
        let numbers = add(&timings.numbers, Duration::ZERO).unwrap();
        let charts = add(&timings.charts, Duration::ZERO).unwrap();

        assert_eq!((numbers.evaluations, charts.evaluations), (1, 1_000));
        assert_eq!(numbers.p50, Duration::from_secs(9));
        assert_eq!(charts.p99, Duration::from_millis(5));
    }
}
