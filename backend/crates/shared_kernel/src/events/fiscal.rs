use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificateExpiryDetected {
    pub company_id: Uuid,
    pub company_name: String,
    pub expires_at: DateTime<Utc>,
    pub days_left: i64,
}

impl_event!(CertificateExpiryDetected);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn certificate_expiry_detected_round_trips_through_an_envelope() {
        assert_round_trip(CertificateExpiryDetected {
            company_id: Uuid::now_v7(),
            company_name: "Cerealista Boa Safra".to_string(),
            expires_at: Utc::now(),
            days_left: 15,
        });
    }
}
