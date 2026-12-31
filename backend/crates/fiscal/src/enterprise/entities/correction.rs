use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::invoice::{FREQUENT_QUERIES, Invoice, SLOW_QUERY_INTERVAL};
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::invoice::IssueStatus;

pub const MAX_CORRECTIONS: i16 = 20;
pub const CORRECTION_WAIT: TimeDelta = TimeDelta::minutes(3);
pub const LATE_ANSWER: TimeDelta = TimeDelta::hours(1);
pub const DUPLICATE_EVENT: &str = "573";
pub const PERSONAL_FIELDS: [&str; 1] = ["/correction/text"];

const MIN_TEXT: usize = 15;
const MAX_TEXT: usize = 1_000;
const LAST_ACCEPTED: char = 'ÿ';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectionProtocol {
    pub number: String,
    pub registered_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceCorrection {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub company_id: Uuid,
    pub sequence: i16,
    pub text: String,
    pub status: CorrectionStatus,
    pub sent_by: Option<Uuid>,
    pub sent_at: DateTime<Utc>,
    pub failed_queries: i32,
    pub queried_at: Option<DateTime<Utc>>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub protocol: Option<CorrectionProtocol>,
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

pub fn not_correctable() -> DomainError {
    rule(
        "invoice_not_correctable",
        "Só uma nota autorizada pela SEFAZ pode receber carta de correção.",
    )
}

/// A character the screen can't draw goes by its code.
fn shown(character: char) -> String {
    if character.escape_debug().count() == 1 {
        character.to_string()
    } else {
        format!("U+{:04X}", u32::from(character))
    }
}

/// The first character outside SEFAZ's official text pattern, from the space to `ÿ`.
pub fn refused_character(text: &str) -> Option<String> {
    text.chars()
        .find(|character| *character > LAST_ACCEPTED)
        .map(shown)
}

pub fn check_text(input: &str) -> Result<String, DomainError> {
    let text = input.trim();
    let length = text.chars().count();
    if !(MIN_TEXT..=MAX_TEXT).contains(&length) || text.chars().any(char::is_control) {
        return Err(DomainError::Invalid {
            field: "text",
            message: "A correção precisa ter de 15 a 1.000 caracteres, em uma só linha."
                .to_string(),
        });
    }
    if let Some(refused) = refused_character(text) {
        return Err(DomainError::Invalid {
            field: "text",
            message: format!(
                "A correção tem um caractere que a SEFAZ não aceita: {refused}. Troque ou apague."
            ),
        });
    }
    Ok(text.to_string())
}

pub fn check_correctable(invoice: &Invoice) -> Result<(), DomainError> {
    if invoice.status() != Some(IssueStatus::Authorized)
        || invoice.unanswered_cancellation().is_some()
    {
        return Err(not_correctable());
    }
    Ok(())
}

/// SEFAZ discards a refused event, so its number is free, except when the refusal is
/// that another event already holds it.
pub fn next_sequence(letters: &[InvoiceCorrection]) -> i16 {
    letters
        .iter()
        .filter(|letter| {
            letter.status != CorrectionStatus::Rejected
                || letter.code.as_deref() == Some(DUPLICATE_EVENT)
        })
        .map(|letter| letter.sequence)
        .max()
        .unwrap_or(0)
        + 1
}

pub fn in_force(letters: &[InvoiceCorrection]) -> Option<&InvoiceCorrection> {
    letters
        .iter()
        .filter(|letter| letter.status == CorrectionStatus::Registered)
        .max_by_key(|letter| letter.sequence)
}

impl InvoiceCorrection {
    pub fn send(
        invoice: &Invoice,
        letters: &[InvoiceCorrection],
        text: String,
        sent_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        check_correctable(invoice)?;
        let sequence = next_sequence(letters);
        if sequence > MAX_CORRECTIONS {
            return Err(rule(
                "correction_limit_reached",
                "Esta nota já tem 20 cartas de correção, o limite da SEFAZ. Para outra mudança, cancele a nota, se ainda estiver no prazo.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            invoice_id: invoice.id(),
            company_id: invoice.company_id(),
            sequence,
            text,
            status: CorrectionStatus::Sending,
            sent_by,
            sent_at: now.trunc_subsecs(6),
            failed_queries: 0,
            queried_at: None,
            code: None,
            message: None,
            protocol: None,
        })
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.status == CorrectionStatus::Sending
            && self.sent_at < now - CORRECTION_WAIT
            && (self.failed_queries < FREQUENT_QUERIES
                || self
                    .queried_at
                    .is_none_or(|queried_at| queried_at <= now - SLOW_QUERY_INTERVAL))
    }

    pub fn is_late(&self, now: DateTime<Utc>) -> bool {
        self.status == CorrectionStatus::Sending && self.sent_at <= now - LATE_ANSWER
    }

    pub fn register(&mut self, code: &str, message: &str, protocol: CorrectionProtocol) {
        self.status = CorrectionStatus::Registered;
        self.code = Some(code.to_string());
        self.message = Some(message.to_string());
        self.protocol = Some(CorrectionProtocol {
            registered_at: protocol.registered_at.trunc_subsecs(6),
            ..protocol
        });
    }

    pub fn reject(&mut self, code: &str, message: &str) {
        self.status = CorrectionStatus::Rejected;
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

    fn letter(sequence: i16, status: CorrectionStatus) -> InvoiceCorrection {
        InvoiceCorrection {
            id: Uuid::now_v7(),
            invoice_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            sequence,
            text: "A transportadora correta é a Boa Viagem".to_string(),
            status,
            sent_by: None,
            sent_at: Utc::now(),
            failed_queries: 0,
            queried_at: None,
            code: None,
            message: None,
            protocol: None,
        }
    }

    #[test]
    fn a_text_has_from_15_to_1000_characters_in_one_line() {
        assert_eq!(
            check_text("  placa é ABC1D23  ").unwrap(),
            "placa é ABC1D23"
        );
        assert!(check_text(&"é".repeat(1_000)).is_ok());
        for refused in [
            "placa ABC1D23".to_string(),
            format!("{:<20}", "curta"),
            "é".repeat(1_001),
            "a placa correta\né ABC1D23".to_string(),
            "a placa correta\té ABC1D23".to_string(),
        ] {
            assert!(
                matches!(
                    check_text(&refused),
                    Err(DomainError::Invalid { field: "text", message })
                        if message == "A correção precisa ter de 15 a 1.000 caracteres, em uma só linha."
                ),
                "{refused:.30}"
            );
        }
    }

    #[test]
    fn a_text_has_only_the_characters_of_the_official_schema() {
        for accepted in [
            "Transportadora: \"São João\" & Cia, 50% - n° 7",
            "ÿ£§ª°±·½ çãéíõü ÀÉÎ",
        ] {
            assert_eq!(check_text(accepted).unwrap(), accepted);
        }
        for (refused, named) in [
            ("“", "“"),
            ("’", "’"),
            ("–", "–"),
            ("…", "…"),
            ("€", "€"),
            ("Ā", "Ā"),
            ("😀", "😀"),
            ("\u{200b}", "U+200B"),
            ("a\u{303}", "U+0303"),
        ] {
            assert!(
                matches!(
                    check_text(&format!("Placa correta {refused} ABC1D23")),
                    Err(DomainError::Invalid { field: "text", message })
                        if message == format!(
                            "A correção tem um caractere que a SEFAZ não aceita: {named}. Troque ou apague."
                        )
                ),
                "{named}"
            );
        }
    }

    #[test]
    fn the_letter_in_force_is_the_latest_registered_one_and_a_refused_number_is_used_again() {
        let letters = [
            letter(3, CorrectionStatus::Rejected),
            letter(2, CorrectionStatus::Registered),
            letter(1, CorrectionStatus::Registered),
        ];

        assert_eq!(in_force(&letters).unwrap().sequence, 2);
        assert_eq!(next_sequence(&letters), 3);
        assert_eq!(next_sequence(&letters[..1]), 1);
        assert_eq!(next_sequence(&[]), 1);
        let mut taken = letter(3, CorrectionStatus::Sending);
        assert_eq!(next_sequence(std::slice::from_ref(&taken)), 4);
        taken.reject(DUPLICATE_EVENT, "Rejeição: Duplicidade de Evento");
        assert_eq!(next_sequence(&[taken]), 4);
        assert!(in_force(&letters[..1]).is_none());
    }

    #[test]
    fn a_letter_without_an_answer_is_asked_about_after_three_minutes_and_hourly_after_six_failures()
    {
        let mut waiting = letter(1, CorrectionStatus::Sending);
        let now = waiting.sent_at + TimeDelta::minutes(4);

        assert!(!waiting.is_late(waiting.sent_at + TimeDelta::minutes(59)));
        assert!(waiting.is_late(waiting.sent_at + TimeDelta::hours(1)));
        assert!(!waiting.is_due(waiting.sent_at + TimeDelta::minutes(2)));
        assert!(waiting.is_due(now));
        for _ in 0..FREQUENT_QUERIES {
            waiting.record_failed_query(now);
        }
        assert!(!waiting.is_due(now + TimeDelta::minutes(5)));
        assert!(waiting.is_due(now + TimeDelta::minutes(61)));
        waiting.reject("501", "Rejeição");
        assert!(!waiting.is_due(now + TimeDelta::minutes(61)));
        assert!(!waiting.is_late(now + TimeDelta::minutes(61)));
    }
}
