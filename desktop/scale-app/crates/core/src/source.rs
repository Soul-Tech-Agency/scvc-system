use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::ticket::ScaleTicket;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceCursor(String);

impl SourceCursor {
    pub fn new(value: impl Into<String>) -> Self {
        SourceCursor(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkipReason {
    ExcludedProduct {
        product_id: String,
    },
    Cancelled,
    /// A ticket type the source reads but does not send (BJ types 3 and 4: other flows).
    UnsupportedTicketType {
        ticket_type: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TicketProblem {
    NetMismatch {
        net_kg: i64,
        gross_kg: i64,
        tare_kg: i64,
    },
    UnknownDirection {
        value: String,
    },
    DiscountsExceedNet,
    DiscountWithoutWeight {
        discount_id: String,
    },
    DiscountOutOfRange {
        discount_id: String,
    },
    DiscountTooPrecise {
        discount_id: String,
    },
    DiscountOnOutbound,
    SecondBeforeFirst,
    WeightOutOfRange,
    Other {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadNote {
    ProductIgnored {
        product_id: String,
    },
    DiscountNotSent {
        discount_id: String,
    },
    DiscountRounded {
        discount_id: String,
        computed_kg: Decimal,
        sent_kg: Decimal,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceRead {
    Finished {
        ticket: ScaleTicket,
        notes: Vec<ReadNote>,
    },
    Open {
        external_id: String,
    },
    Skipped {
        external_id: String,
        scale_code: Option<String>,
        reason: SkipReason,
    },
    Invalid {
        external_id: String,
        scale_code: Option<String>,
        problem: TicketProblem,
    },
}

impl SourceRead {
    pub fn external_id(&self) -> &str {
        match self {
            SourceRead::Finished { ticket, .. } => &ticket.external_id,
            SourceRead::Open { external_id }
            | SourceRead::Skipped { external_id, .. }
            | SourceRead::Invalid { external_id, .. } => external_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBatch {
    pub items: Vec<SourceRead>,
    pub next_cursor: SourceCursor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowPage {
    pub items: Vec<SourceRead>,
    pub next_after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("source unavailable: {0}")]
    Unavailable(String),
    #[error("source busy: lock timeout")]
    LockTimeout,
    #[error("source query failed: {0}")]
    Query(String),
    #[error("source configuration invalid: {0}")]
    Config(String),
}

impl SourceError {
    pub fn kind(&self) -> &'static str {
        match self {
            SourceError::Unavailable(_) => "unavailable",
            SourceError::LockTimeout => "lock_timeout",
            SourceError::Query(_) => "query",
            SourceError::Config(_) => "config",
        }
    }
}

#[async_trait]
pub trait ScaleSource: Send + Sync {
    fn brand(&self) -> &'static str;

    async fn check(&self) -> Result<(), SourceError>;

    async fn start_cursor(&self, since: DateTime<Utc>) -> Result<SourceCursor, SourceError>;

    async fn read_since(
        &self,
        cursor: &SourceCursor,
        open: &[String],
        limit: u32,
    ) -> Result<SourceBatch, SourceError>;

    async fn read_window(
        &self,
        since: DateTime<Utc>,
        limit: u32,
        after: Option<&str>,
    ) -> Result<WindowPage, SourceError>;

    async fn read_one(&self, external_id: &str) -> Result<Option<SourceRead>, SourceError>;

    async fn count_window(&self, _since: DateTime<Utc>) -> Result<Option<u64>, SourceError> {
        Ok(None)
    }
}
