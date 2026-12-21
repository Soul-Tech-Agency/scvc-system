use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use crate::application::ports::clock::Clock;

#[derive(Debug)]
pub struct FakeClock {
    times: Mutex<VecDeque<DateTime<Utc>>>,
}

impl FakeClock {
    pub fn at(now: DateTime<Utc>) -> Self {
        Self::sequence(vec![now])
    }

    pub fn sequence(times: Vec<DateTime<Utc>>) -> Self {
        FakeClock {
            times: Mutex::new(times.into()),
        }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        let mut times = self.times.lock().unwrap();
        if times.len() > 1 {
            times.pop_front().unwrap()
        } else {
            *times.front().unwrap()
        }
    }
}
