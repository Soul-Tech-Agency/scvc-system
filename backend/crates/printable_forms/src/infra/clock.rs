use chrono::{DateTime, Utc};

use crate::application::ports::clock::Clock;

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        shared_kernel::now()
    }
}
