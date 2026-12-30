use chrono::{DateTime, Datelike, SubsecRound, TimeDelta, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::certificate::brasilia_date;
use crate::enterprise::entities::correction::{
    CORRECTION_WAIT, CorrectionProtocol, LATE_ANSWER, refused_character,
};
use crate::enterprise::entities::invoice::{FREQUENT_QUERIES, SLOW_QUERY_INTERVAL};
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

pub const VOIDING_WAIT: TimeDelta = CORRECTION_WAIT;
pub const PERSONAL_FIELDS: [&str; 1] = ["/reason"];
pub const MAX_RANGE: i64 = 10_000;

const MAX_NUMBER: i64 = 999_999_999;
const MIN_REASON: usize = 15;
const MAX_REASON: usize = 255;

pub type VoidingStatus = CorrectionStatus;
pub type VoidingProtocol = CorrectionProtocol;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberRange {
    pub environment: NfeEnvironment,
    pub series: i32,
    pub first: i64,
    pub last: i64,
}

impl NumberRange {
    pub fn count(&self) -> i64 {
        self.last - self.first + 1
    }

    /// The name of its XML file, one per environment.
    pub fn name(&self) -> String {
        let suffix = match self.environment {
            NfeEnvironment::Homologation => "-homologacao",
            NfeEnvironment::Production => "",
        };
        format!("{}-{}-{}{suffix}", self.series, self.first, self.last)
    }

    #[cfg(test)]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.environment == other.environment
            && self.series == other.series
            && self.first <= other.last
            && other.first <= self.last
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberVoiding {
    pub id: Uuid,
    pub company_id: Uuid,
    pub range: NumberRange,
    pub year: i16,
    pub reason: String,
    pub status: VoidingStatus,
    pub sent_by: Option<Uuid>,
    pub sent_at: DateTime<Utc>,
    pub failed_queries: i32,
    pub queried_at: Option<DateTime<Utc>>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub protocol: Option<VoidingProtocol>,
}

fn invalid(field: &'static str, message: impl Into<String>) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.into(),
    }
}

pub fn check_numbers(first: i64, last: i64) -> Result<(), DomainError> {
    for (field, number) in [("first_number", first), ("last_number", last)] {
        if !(1..=MAX_NUMBER).contains(&number) {
            return Err(invalid(field, "Informe um número de 1 a 999.999.999."));
        }
    }
    if first > last {
        return Err(invalid(
            "last_number",
            "O último número não pode ser menor que o primeiro.",
        ));
    }
    if last - first >= MAX_RANGE {
        return Err(invalid(
            "last_number",
            "A SEFAZ aceita no máximo 10.000 números por pedido. Divida em mais de um.",
        ));
    }
    Ok(())
}

pub fn check_reason(input: &str) -> Result<String, DomainError> {
    let reason = input.trim();
    if reason.chars().any(char::is_control) {
        return Err(invalid("reason", "O motivo tem caracteres inválidos."));
    }
    if !(MIN_REASON..=MAX_REASON).contains(&reason.chars().count()) {
        return Err(invalid(
            "reason",
            "O motivo deve ter de 15 a 255 caracteres.",
        ));
    }
    if let Some(refused) = refused_character(reason) {
        return Err(invalid(
            "reason",
            format!(
                "O motivo tem um caractere que a SEFAZ não aceita: {refused}. Troque ou apague."
            ),
        ));
    }
    Ok(reason.to_string())
}

impl NumberVoiding {
    pub fn send(
        company_id: Uuid,
        range: NumberRange,
        reason: String,
        sent_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            range,
            year: i16::try_from(brasilia_date(now).year()).unwrap_or(i16::MAX),
            reason,
            status: VoidingStatus::Sending,
            sent_by,
            sent_at: now.trunc_subsecs(6),
            failed_queries: 0,
            queried_at: None,
            code: None,
            message: None,
            protocol: None,
        }
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.status == VoidingStatus::Sending
            && self.sent_at < now - VOIDING_WAIT
            && (self.failed_queries < FREQUENT_QUERIES
                || self
                    .queried_at
                    .is_none_or(|queried_at| queried_at <= now - SLOW_QUERY_INTERVAL))
    }

    pub fn is_late(&self, now: DateTime<Utc>) -> bool {
        self.status == VoidingStatus::Sending && self.sent_at <= now - LATE_ANSWER
    }

    pub fn register(&mut self, code: &str, message: &str, protocol: VoidingProtocol) {
        self.status = VoidingStatus::Registered;
        self.code = Some(code.to_string());
        self.message = Some(message.to_string());
        self.protocol = Some(VoidingProtocol {
            registered_at: protocol.registered_at.trunc_subsecs(6),
            ..protocol
        });
    }

    pub fn reject(&mut self, code: &str, message: &str) {
        self.status = VoidingStatus::Rejected;
        self.code = Some(code.to_string());
        self.message = Some(message.to_string());
    }

    pub fn record_failed_query(&mut self, now: DateTime<Utc>) {
        self.failed_queries = self.failed_queries.saturating_add(1);
        self.queried_at = Some(now.trunc_subsecs(6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of<T: std::fmt::Debug>(result: Result<T, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => format!("{field}: {message}"),
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn a_range_goes_from_1_to_the_last_nfe_number_with_at_most_ten_thousand_numbers() {
        for (first, last) in [(1, 1), (1, 10_000), (999_999_999, 999_999_999)] {
            assert!(check_numbers(first, last).is_ok());
        }
        for (first, last, field) in [
            (0, 5, "first_number"),
            (1_000_000_000, 1_000_000_000, "first_number"),
            (5, 1_000_000_000, "last_number"),
            (6, 5, "last_number"),
            (1, 10_001, "last_number"),
        ] {
            assert!(
                field_of(check_numbers(first, last)).starts_with(field),
                "{first} {last}"
            );
        }
    }

    #[test]
    fn a_reason_has_15_to_255_characters_that_sefaz_accepts() {
        assert_eq!(
            check_reason("  Número pulado aqui ").unwrap(),
            "Número pulado aqui"
        );
        assert!(check_reason(&"é".repeat(255)).is_ok());
        for (refused, message) in [
            (
                format!("{:<20}", "curto"),
                "O motivo deve ter de 15 a 255 caracteres.",
            ),
            ("é".repeat(256), "O motivo deve ter de 15 a 255 caracteres."),
            (
                "Número pulado\nna troca".to_string(),
                "O motivo tem caracteres inválidos.",
            ),
            (
                "Número pulado – na troca".to_string(),
                "O motivo tem um caractere que a SEFAZ não aceita: –. Troque ou apague.",
            ),
        ] {
            assert_eq!(
                field_of(check_reason(&refused)),
                format!("reason: {message}")
            );
        }
    }

    #[test]
    fn a_request_uses_the_year_of_brasilia_and_waits_like_a_letter() {
        let range = NumberRange {
            environment: NfeEnvironment::Homologation,
            series: 1,
            first: 3,
            last: 7,
        };
        let now: DateTime<Utc> = "2027-01-01T01:00:00Z".parse().unwrap();
        let mut voiding =
            NumberVoiding::send(Uuid::now_v7(), range, "motivo".to_string(), None, now);

        assert_eq!((voiding.year, range.count()), (2026, 5));
        assert!(!voiding.is_due(now + TimeDelta::minutes(2)));
        let later = now + TimeDelta::minutes(4);
        assert!(voiding.is_due(later));
        for _ in 0..FREQUENT_QUERIES {
            voiding.record_failed_query(later);
        }
        assert!(!voiding.is_due(later + TimeDelta::minutes(5)));
        assert!(voiding.is_due(later + TimeDelta::minutes(61)));
        assert!(!voiding.is_late(now + TimeDelta::minutes(59)));
        assert!(voiding.is_late(now + TimeDelta::hours(1)));
        voiding.reject("241", "Rejeição");
        assert!(!voiding.is_due(later + TimeDelta::minutes(61)));
        assert!(!voiding.is_late(later + TimeDelta::minutes(61)));
    }

    #[test]
    fn ranges_overlap_only_in_the_same_series_and_environment() {
        let range = |environment, series, first, last| NumberRange {
            environment,
            series,
            first,
            last,
        };
        let voided = range(NfeEnvironment::Homologation, 1, 3, 7);

        for (first, last) in [(1, 3), (7, 9), (4, 5), (1, 9)] {
            assert!(voided.overlaps(&range(NfeEnvironment::Homologation, 1, first, last)));
        }
        assert!(!voided.overlaps(&range(NfeEnvironment::Homologation, 1, 8, 9)));
        assert!(!voided.overlaps(&range(NfeEnvironment::Homologation, 2, 3, 7)));
        assert!(!voided.overlaps(&range(NfeEnvironment::Production, 1, 3, 7)));
    }
}
