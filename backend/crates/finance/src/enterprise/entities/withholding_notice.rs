use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WithholdingChange {
    TaxRemoved {
        purchase_id: Uuid,
        reason: WithholdingReason,
    },
    RateChanged {
        reason: WithholdingReason,
        previous: WithholdingRate,
        rate: WithholdingRate,
    },
    MonthMoved {
        purchase_id: Uuid,
        previous: NaiveDate,
        month: NaiveDate,
    },
    /// The tax was turned off, or stopped being withheld by default.
    TaxStopped { reason: WithholdingReason },
    ProducerStopped {
        producer_id: Uuid,
        reason: WithholdingReason,
    },
}

impl WithholdingChange {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::TaxRemoved { .. } => "tax_removed",
            Self::RateChanged { .. } => "rate_changed",
            Self::MonthMoved { .. } => "month_moved",
            Self::TaxStopped { .. } => "tax_stopped",
            Self::ProducerStopped { .. } => "producer_stopped",
        }
    }
}

/// A change in what is withheld that somebody else needs to know about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithholdingNotice {
    pub id: Uuid,
    pub company_id: Uuid,
    /// The names of the taxes it is about, in one text.
    pub tax_name: String,
    pub change: WithholdingChange,
    pub changed_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[cfg(test)]
impl WithholdingNotice {
    pub fn new(
        company_id: Uuid,
        tax_names: &[&str],
        change: WithholdingChange,
        changed_by: Option<Uuid>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            tax_name: tax_names.join(", "),
            change,
            changed_by,
            created_at: shared_kernel::now(),
        }
    }
}
