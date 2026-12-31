use chrono::NaiveDate;
use uuid::Uuid;

use super::reversal_reason::ReversalReason;

/// Why, when, and by whom something is taken back (ADR 0042 D2.R 2 and 3): one for everything a
/// single act undoes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReversalCause {
    pub reason: ReversalReason,
    pub settled_on: NaiveDate,
    /// `settled_on` was moved out of a closed month.
    pub month_closed: bool,
    pub created_by: Option<Uuid>,
    /// The "Não cobrar" that takes a commission back; only with [`ReversalReason::NotCharged`].
    pub offset_id: Option<Uuid>,
}

impl ReversalCause {
    pub fn text(&self) -> String {
        self.reason
            .reason(self.month_closed.then_some(self.settled_on))
    }

    pub fn because(self, reason: ReversalReason) -> Self {
        Self { reason, ..self }
    }
}
