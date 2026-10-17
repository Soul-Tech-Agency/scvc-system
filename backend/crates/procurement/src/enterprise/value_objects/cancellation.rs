use chrono::{DateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancellation {
    reason: String,
    canceled_at: DateTime<Utc>,
}

impl Cancellation {
    pub fn new(reason: String, canceled_at: DateTime<Utc>) -> Self {
        Self {
            reason,
            canceled_at,
        }
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn canceled_at(&self) -> DateTime<Utc> {
        self.canceled_at
    }
}
