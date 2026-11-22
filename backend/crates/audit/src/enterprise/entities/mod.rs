use chrono::{DateTime, Datelike, TimeZone, Utc};

pub(crate) mod change_record;
pub(crate) mod purged_subject;
pub(crate) mod request_record;

pub(crate) use change_record::{ChangeRecord, ChangeRecordFields};
pub(crate) use purged_subject::PurgedSubject;
pub(crate) use request_record::{RequestRecord, RequestRecordFields};

pub(crate) const ANONYMIZED: &str = "[anonymized]";
pub(crate) const MASKED: &str = "[masked]";

pub(crate) fn anonymized_month(at: DateTime<Utc>) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(at.year(), at.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_anonymization_time_keeps_only_its_month() {
        let at = Utc.with_ymd_and_hms(2026, 11, 22, 15, 42, 7).unwrap();

        assert_eq!(
            anonymized_month(at),
            Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap()
        );
    }
}
