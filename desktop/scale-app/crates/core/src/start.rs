use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::source::SourceCursor;

pub const DEFAULT_TIME_ZONE: Tz = chrono_tz::America::Sao_Paulo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartPoint {
    pub date: NaiveDate,
    pub zone: Tz,
}

impl StartPoint {
    pub fn new(date: NaiveDate, zone: Tz) -> Self {
        StartPoint { date, zone }
    }

    pub fn since(&self) -> DateTime<Utc> {
        let midnight = self
            .date
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time");
        self.zone
            .from_local_datetime(&midnight)
            .earliest()
            .unwrap_or_else(|| Utc.from_utc_datetime(&midnight).with_timezone(&self.zone))
            .with_timezone(&Utc)
    }

    pub fn includes(&self, second_weighing_at: DateTime<Utc>) -> bool {
        second_weighing_at >= self.since()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum ReadPosition {
    NotStarted,
    Backlog {
        since: DateTime<Utc>,
        after: Option<String>,
        follow: SourceCursor,
    },
    Following {
        cursor: SourceCursor,
    },
}
