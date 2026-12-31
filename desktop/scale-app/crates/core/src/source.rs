use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::ticket::{Direction, ScaleTicket};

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
    /// The scale's own final weight differs from the one the system will compute by more
    /// than the tolerance (AC-18a): held, not an error, until the scale's ticket is fixed.
    FinalWeightMismatch {
        system_kg: Decimal,
        scale_kg: Decimal,
    },
    /// The scale's final weight is negative (a reversal, AC-18a): held like a mismatch.
    FinalWeightNegative {
        scale_kg: Decimal,
    },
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
        /// Above zero, the scale's final weight counts a discount the app does not know.
        percentage: Decimal,
    },
    DiscountRounded {
        discount_id: String,
        computed_kg: Decimal,
        sent_kg: Decimal,
    },
}

/// What the scale already knows of a ticket it has not finished.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenDetails {
    pub scale_code: Option<String>,
    pub direction: Option<Direction>,
    pub product_name: Option<String>,
    pub producer_name: Option<String>,
    pub customer_name: Option<String>,
    pub tractor_plate: Option<String>,
    pub gross_weight_kg: Option<i32>,
    pub tare_weight_kg: Option<i32>,
    pub first_weighing_at: Option<DateTime<FixedOffset>>,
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
        /// Set when the weighings are done and the ticket only waits for the scale to
        /// close it (BJ: an inbound ticket without `PesoFinalTotal`): the second weighing.
        #[serde(default)]
        closing_since: Option<DateTime<FixedOffset>>,
        /// `None` when the ticket must not show in the system (an excluded product).
        #[serde(default)]
        details: Option<OpenDetails>,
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
    /// A ticket ready to send that a brand check holds (AC-18a): counted apart ("Retidos")
    /// and never sent as it is, by the reads or by "Reenviar" (#179).
    Held {
        ticket: ScaleTicket,
        notes: Vec<ReadNote>,
        problem: TicketProblem,
    },
}

impl SourceRead {
    pub fn external_id(&self) -> &str {
        match self {
            SourceRead::Finished { ticket, .. } | SourceRead::Held { ticket, .. } => {
                &ticket.external_id
            }
            SourceRead::Open { external_id, .. }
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

/// What the scale's change log says happened to a ticket (ADR 0006, Decision 16).
/// `Other` carries a value the adapter does not know; the core handles it as
/// `Updated` and never raises an alert from it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ChangeKind {
    Updated,
    Deleted,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeMark {
    pub external_id: String,
    pub kind: ChangeKind,
    /// The scale's own time of the change, converted with the setup's zone.
    pub at: DateTime<FixedOffset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePage {
    pub marks: Vec<ChangeMark>,
    pub next: SourceCursor,
    pub more: bool,
    /// Distinct log rows dated after the scale PC's clock (a clock step or a wrong
    /// clock) seen in this cycle; the core keeps the value of the last cycle (a gauge,
    /// not a sum) for "Copiar diagnóstico" (QA Security LOW-2).
    pub future_rows: u32,
}

/// The raw message of a failed query. It may quote ticket values, so `Debug` hides it;
/// only `raw` reads it, to summarize the error by number and object name.
#[derive(Clone, PartialEq, Eq)]
pub struct SqlMessage(String);

impl SqlMessage {
    pub fn raw(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SqlMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SqlMessage(..)")
    }
}

impl From<String> for SqlMessage {
    fn from(message: String) -> Self {
        SqlMessage(message)
    }
}

impl From<&str> for SqlMessage {
    fn from(message: &str) -> Self {
        SqlMessage(message.to_owned())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("source unavailable: {0}")]
    Unavailable(String),
    #[error("source busy: lock timeout")]
    LockTimeout,
    #[error("source query timed out")]
    QueryTimeout,
    #[error("source query failed")]
    Query(SqlMessage),
    #[error("source configuration invalid: {0}")]
    Config(String),
}

impl SourceError {
    pub fn kind(&self) -> &'static str {
        match self {
            SourceError::Unavailable(_) => "unavailable",
            SourceError::LockTimeout => "lock_timeout",
            SourceError::QueryTimeout => "query_timeout",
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

    /// Whether the scale's database lets the app read the driver and the carrier (ADR 0006,
    /// Decision 17). Asked before every read, so the adapter keeps the answer until the app
    /// starts again. `Ok(None)`: this brand has no permission of its own for them.
    async fn transport_allowed(&self) -> Result<Option<bool>, SourceError> {
        Ok(None)
    }

    /// One page of the scale's change log (ADR 0006, Decision 16). `Ok(None)`:
    /// this brand has no change log, and deletes are found by absence only.
    /// The cursor is opaque and owned by the adapter; `None` starts at `since`.
    async fn read_changes(
        &self,
        _cursor: Option<&SourceCursor>,
        _since: DateTime<Utc>,
        _limit: u32,
    ) -> Result<Option<ChangePage>, SourceError> {
        Ok(None)
    }
}
