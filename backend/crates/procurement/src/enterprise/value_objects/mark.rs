use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    quote_id: Uuid,
    reason: Option<String>,
    marked_by: Option<Uuid>,
    marked_at: DateTime<Utc>,
}

impl Mark {
    pub fn new(
        quote_id: Uuid,
        reason: Option<String>,
        marked_by: Option<Uuid>,
        marked_at: DateTime<Utc>,
    ) -> Self {
        Self {
            quote_id,
            reason,
            marked_by,
            marked_at,
        }
    }

    pub fn quote_id(&self) -> Uuid {
        self.quote_id
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn marked_by(&self) -> Option<Uuid> {
        self.marked_by
    }

    pub fn marked_at(&self) -> DateTime<Utc> {
        self.marked_at
    }
}
