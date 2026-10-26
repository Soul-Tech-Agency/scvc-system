use std::sync::Mutex;

use chrono::{DateTime, Utc};

use crate::application::ports::clock::Clock;

pub struct FixedClock(pub DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

pub struct SteppingClock {
    readings: Mutex<Vec<DateTime<Utc>>>,
}

impl SteppingClock {
    pub fn new(readings: &[DateTime<Utc>]) -> Self {
        let mut readings = readings.to_vec();
        readings.reverse();
        Self {
            readings: Mutex::new(readings),
        }
    }
}

impl Clock for SteppingClock {
    fn now(&self) -> DateTime<Utc> {
        let mut readings = self.readings.lock().unwrap();
        if readings.len() > 1 {
            readings.pop().unwrap()
        } else {
            readings[0]
        }
    }
}
