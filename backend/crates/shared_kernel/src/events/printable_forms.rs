use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintImageDeleted {
    pub company_id: Uuid,
    pub file_id: Uuid,
}

impl_event!(PrintImageDeleted);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    fn deleted() -> PrintImageDeleted {
        PrintImageDeleted {
            company_id: Uuid::now_v7(),
            file_id: Uuid::now_v7(),
        }
    }

    #[test]
    fn print_image_deleted_round_trips_through_an_envelope() {
        assert_round_trip(deleted());
    }

    #[test]
    fn print_image_deleted_is_not_sensitive() {
        assert!(!EventEnvelope::new(&Caller::system(None), &deleted()).sensitive);
    }
}
