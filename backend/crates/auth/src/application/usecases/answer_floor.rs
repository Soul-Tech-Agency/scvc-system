use std::time::Duration;

use tokio::time::Instant;

pub const ANSWER_FLOOR: Duration = Duration::from_secs(1);

pub async fn wait_out(started: Instant, floor: Duration, answer: &'static str) {
    let elapsed = started.elapsed();
    if elapsed > floor {
        tracing::warn!(answer, ?floor, "an answer took longer than its floor");
    }
    tokio::time::sleep_until(started + wait(elapsed, floor)).await;
}

fn wait(elapsed: Duration, floor: Duration) -> Duration {
    if floor.is_zero() {
        return elapsed;
    }
    let floors = elapsed.as_nanos().div_ceil(floor.as_nanos()).max(1);
    floor.saturating_mul(u32::try_from(floors).unwrap_or(u32::MAX))
}
