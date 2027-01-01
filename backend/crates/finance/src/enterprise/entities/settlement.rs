use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::money::cents;
use crate::enterprise::value_objects::offset_reason::{
    REASON_MIN_CHARS, REVERSAL_REASON, is_reason_forbidden, is_reason_space,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettlementKind {
    Payment {
        account_id: Uuid,
    },
    Offset {
        offset_id: Uuid,
    },
    /// ADR 0025: paid with another company's offered account; the money left that company's
    /// account, so this settlement has no account of its own.
    Intercompany {
        payment_id: Uuid,
    },
}

impl SettlementKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SettlementKind::Payment { .. } => "payment",
            SettlementKind::Offset { .. } => "offset",
            SettlementKind::Intercompany { .. } => "intercompany",
        }
    }
}

pub const SETTLEMENT_INTERCOMPANY: &str =
    "Esta baixa foi paga com a conta de outra companhia. Estorne pelo pagamento.";

pub fn settlement_intercompany() -> DomainError {
    DomainError::Rule {
        code: "settlement_intercompany",
        message: SETTLEMENT_INTERCOMPANY.to_string(),
    }
}

pub const REVERSAL_REASON_MISSING: &str = "Informe o motivo do estorno.";
/// A technical ceiling against abuse, never shown as a limit of the field.
const REVERSAL_REASON_CEILING: usize = 5_000;

/// Why a payment carries interest or a discount: optional, and only when it has one of them.
const ADJUSTMENT_REASON_MAX: usize = 10_000;

/// Why an input purchase or one receipt of it is undone, or why more came than was bought.
const INPUT_REASON_MAX: usize = 10_000;

/// Any text, with line breaks, trimmed; empty when nothing was typed.
fn typed_reason<'a>(
    input: &'a str,
    field: &'static str,
    (max, too_long): (usize, &str),
) -> Result<&'a str, DomainError> {
    let text = input.trim_matches(is_reason_space);
    if text
        .chars()
        .any(|c| is_reason_forbidden(c) && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(invalid(field, "O motivo tem caracteres inválidos."));
    }
    if text.chars().count() > max {
        return Err(invalid(field, too_long));
    }
    Ok(text)
}

/// Why a person reverses a payment.
pub fn reversal_reason(input: &str) -> Result<String, DomainError> {
    let ceiling = (
        REVERSAL_REASON_CEILING,
        "O motivo é grande demais para guardar.",
    );
    match typed_reason(input, "reason", ceiling)? {
        "" => Err(invalid("reason", REVERSAL_REASON_MISSING)),
        text => Ok(text.to_string()),
    }
}

/// `None` when nothing was typed.
pub fn input_undo_reason(input: &str) -> Result<Option<String>, DomainError> {
    input_reason(input, "reason")
}

/// Why more of an input came than was bought; `None` when nothing was typed.
pub fn input_excess_reason(input: &str) -> Result<Option<String>, DomainError> {
    input_reason(input, "excess_reason")
}

fn input_reason(input: &str, field: &'static str) -> Result<Option<String>, DomainError> {
    let max = (
        INPUT_REASON_MAX,
        "O motivo deve ter no máximo 10.000 caracteres.",
    );
    let text = typed_reason(input, field, max)?;
    Ok((!text.is_empty()).then(|| text.to_string()))
}

/// The reason where it is all the person gives, with no proof: as `reversal_reason`, 10 characters
/// or more.
pub fn explained_reversal(input: &str) -> Result<String, DomainError> {
    let text = reversal_reason(input)?;
    if text.chars().count() < REASON_MIN_CHARS {
        return Err(invalid("reason", REVERSAL_REASON.short));
    }
    Ok(text)
}

/// The reason as the export and the other company's entry tell it, after what the person stated.
pub fn told_reversal(reason: String, no_money_moved: bool) -> String {
    if no_money_moved {
        format!("Digitado por engano, nenhum dinheiro saiu nem entrou: {reason}")
    } else {
        reason
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    kind: SettlementKind,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    no_money_moved: bool,
    adjustment_reason: Option<String>,
}

pub struct SettlementDraft {
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub account_id: Uuid,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
}

pub struct SettlementRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub account_id: Option<Uuid>,
    pub offset_id: Option<Uuid>,
    pub intercompany_payment_id: Option<Uuid>,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub reversal_reason: Option<String>,
    pub no_money_moved: bool,
    pub adjustment_reason: Option<String>,
}

pub struct IntercompanySettlementDraft {
    pub company_id: Uuid,
    pub payment_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn check(amount: i64, interest: i64, discount: i64) -> Result<(), DomainError> {
    if amount <= 0 {
        return Err(invalid("amount", "O valor deve ser maior que zero."));
    }
    if interest < 0 {
        return Err(invalid(
            "interest",
            "Os juros e a multa não podem ser negativos.",
        ));
    }
    if discount < 0 {
        return Err(invalid("discount", "O desconto não pode ser negativo."));
    }
    let net = cents(i128::from(amount) + i128::from(interest) - i128::from(discount))?;
    if net <= 0 {
        return Err(invalid(
            "discount",
            "O desconto não pode ser igual ou maior que o valor com juros.",
        ));
    }
    Ok(())
}

impl Settlement {
    pub fn new(draft: SettlementDraft) -> Result<Self, DomainError> {
        check(draft.amount, draft.interest, draft.discount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            title_id: draft.title_id,
            installment_number: draft.installment_number,
            kind: SettlementKind::Payment {
                account_id: draft.account_id,
            },
            amount: draft.amount,
            interest: draft.interest,
            discount: draft.discount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reversal_reason: None,
            no_money_moved: false,
            adjustment_reason: None,
        })
    }

    /// This settlement as `draft` registered it, without its later corrections.
    pub fn as_registered(&self, draft: SettlementDraft) -> Result<Self, DomainError> {
        Ok(Self {
            id: self.id,
            created_at: self.created_at,
            ..Self::new(draft)?
        })
    }

    pub fn offset(
        company_id: Uuid,
        offset_id: Uuid,
        title_id: Uuid,
        installment_number: i16,
        amount: i64,
        settled_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        check(amount, 0, 0)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            title_id,
            installment_number,
            kind: SettlementKind::Offset { offset_id },
            amount,
            interest: 0,
            discount: 0,
            settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reversal_reason: None,
            no_money_moved: false,
            adjustment_reason: None,
        })
    }

    pub fn intercompany(draft: IntercompanySettlementDraft) -> Result<Self, DomainError> {
        check(draft.amount, draft.interest, draft.discount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            title_id: draft.title_id,
            installment_number: draft.installment_number,
            kind: SettlementKind::Intercompany {
                payment_id: draft.payment_id,
            },
            amount: draft.amount,
            interest: draft.interest,
            discount: draft.discount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
            reversal_reason: None,
            no_money_moved: false,
            adjustment_reason: None,
        })
    }

    pub fn restore(record: SettlementRecord) -> Result<Self, DomainError> {
        check(record.amount, record.interest, record.discount)?;
        let kind = match (
            record.account_id,
            record.offset_id,
            record.intercompany_payment_id,
        ) {
            (Some(account_id), None, None) => SettlementKind::Payment { account_id },
            (None, Some(offset_id), None) if record.interest == 0 && record.discount == 0 => {
                SettlementKind::Offset { offset_id }
            }
            (None, None, Some(payment_id)) => SettlementKind::Intercompany { payment_id },
            _ => return Err(invalid("kind", "Tipo de baixa inválido.")),
        };
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            title_id: record.title_id,
            installment_number: record.installment_number,
            kind,
            amount: record.amount,
            interest: record.interest,
            discount: record.discount,
            settled_on: record.settled_on,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            reversal_reason: record.reversal_reason,
            no_money_moved: record.no_money_moved,
            adjustment_reason: record.adjustment_reason,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn title_id(&self) -> Uuid {
        self.title_id
    }

    pub fn installment_number(&self) -> i16 {
        self.installment_number
    }

    pub fn kind(&self) -> SettlementKind {
        self.kind
    }

    pub fn account_id(&self) -> Option<Uuid> {
        match self.kind {
            SettlementKind::Payment { account_id } => Some(account_id),
            SettlementKind::Offset { .. } | SettlementKind::Intercompany { .. } => None,
        }
    }

    pub fn offset_id(&self) -> Option<Uuid> {
        match self.kind {
            SettlementKind::Offset { offset_id } => Some(offset_id),
            SettlementKind::Payment { .. } | SettlementKind::Intercompany { .. } => None,
        }
    }

    pub fn intercompany_payment_id(&self) -> Option<Uuid> {
        match self.kind {
            SettlementKind::Intercompany { payment_id } => Some(payment_id),
            SettlementKind::Payment { .. } | SettlementKind::Offset { .. } => None,
        }
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn interest(&self) -> i64 {
        self.interest
    }

    pub fn discount(&self) -> i64 {
        self.discount
    }

    pub fn net(&self) -> i64 {
        self.amount + self.interest - self.discount
    }

    pub fn settled_on(&self) -> NaiveDate {
        self.settled_on
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn adjustment_reason(&self) -> Option<&str> {
        self.adjustment_reason.as_deref()
    }

    pub fn explain(&mut self, input: &str) -> Result<(), DomainError> {
        const FIELD: &str = "adjustment_reason";
        if input.trim_matches(is_reason_space).is_empty() {
            return Ok(());
        }
        if self.interest == 0 && self.discount == 0 {
            return Err(invalid(
                FIELD,
                "Só há motivo quando há juros, multa ou desconto.",
            ));
        }
        let max = (
            ADJUSTMENT_REASON_MAX,
            "O motivo pode ter até 10.000 caracteres.",
        );
        self.adjustment_reason = Some(typed_reason(input, FIELD, max)?.to_string());
        Ok(())
    }

    /// `None` on a settlement not reversed, and on one reversed before the reason was kept.
    pub fn reversal_reason(&self) -> Option<&str> {
        self.reversal_reason.as_deref()
    }

    pub fn no_money_moved(&self) -> bool {
        self.no_money_moved
    }

    /// Who reversed it stated that it was typed by mistake: no money had left or entered.
    pub fn state_no_money_moved(&mut self) {
        self.no_money_moved = true;
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn remove(&mut self, reason: &str) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
            self.reversal_reason = Some(reason.to_string());
        }
    }

    pub fn check_correctable(&self) -> Result<(), DomainError> {
        match self.kind {
            SettlementKind::Payment { .. } => Ok(()),
            SettlementKind::Offset { .. } => Err(DomainError::Rule {
                code: "settlement_is_offset",
                message: "Esta baixa é uma compensação da troca e não pode ser editada. \
                          Estorne a compensação para refazê-la."
                    .to_string(),
            }),
            SettlementKind::Intercompany { .. } => Err(settlement_intercompany()),
        }
    }
}

#[cfg(test)]
impl Settlement {
    /// What the database does when the partner is forgotten.
    pub fn forget_reversal_reason(&mut self) {
        self.reversal_reason = Some(super::offset::FORGOTTEN_REASON.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(amount: i64, interest: i64, discount: i64) -> SettlementDraft {
        SettlementDraft {
            company_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount,
            interest,
            discount,
            settled_on: "2026-03-10".parse().unwrap(),
        }
    }

    #[test]
    fn only_a_payment_with_interest_or_discount_takes_a_reason() {
        let draft = |interest| SettlementDraft {
            company_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount: 1_000,
            interest,
            discount: 0,
            settled_on: NaiveDate::default(),
        };
        let mut with = Settlement::new(draft(10)).unwrap();
        with.explain("  Peso do comprador ").unwrap();
        assert_eq!(with.adjustment_reason(), Some("Peso do comprador"));
        assert!(with.explain(&"a".repeat(10_001)).is_err());
        assert!(Settlement::new(draft(0)).unwrap().explain("x").is_err());
    }

    #[test]
    fn the_net_adds_the_interest_and_takes_the_discount() {
        let settlement = Settlement::new(draft(10_000, 250, 100)).unwrap();

        assert_eq!(settlement.net(), 10_150);
    }

    #[test]
    fn a_reversal_keeps_its_first_reason() {
        let mut settlement = Settlement::new(draft(100, 0, 0)).unwrap();
        assert_eq!(settlement.reversal_reason(), None);

        settlement.remove("Lançada em duplicidade.");
        settlement.remove("Outro motivo.");

        assert_eq!(
            settlement.reversal_reason(),
            Some("Lançada em duplicidade.")
        );
    }

    #[test]
    fn the_reason_of_a_reversal_is_any_text_but_never_blank() {
        assert_eq!(reversal_reason("  Erro\n ").unwrap(), "Erro");
        let long = "Linha um.\n".repeat(400);
        assert_eq!(reversal_reason(&long).unwrap(), long.trim());
        for input in ["", " \n\t ", "Erro\u{0}", &"a".repeat(5_001)] {
            assert!(matches!(
                reversal_reason(input),
                Err(DomainError::Invalid {
                    field: "reason",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_reason_with_nothing_else_to_show_takes_10_characters_or_more() {
        assert_eq!(
            explained_reversal(" Digitado\nduas vezes ").unwrap(),
            "Digitado\nduas vezes"
        );
        assert_eq!(explained_reversal("áéíóú12345").unwrap(), "áéíóú12345");
        for (input, message) in [
            ("engano   ", REVERSAL_REASON.short),
            ("123456789", REVERSAL_REASON.short),
            ("  ", REVERSAL_REASON_MISSING),
        ] {
            assert!(matches!(
                explained_reversal(input),
                Err(DomainError::Invalid { field: "reason", message: got }) if got == message
            ));
        }
    }

    #[test]
    fn rejects_amounts_that_are_not_positive_and_negative_extras() {
        for (draft, field) in [
            (draft(0, 0, 0), "amount"),
            (draft(1, -1, 0), "interest"),
            (draft(1, 0, -1), "discount"),
            (draft(100, 0, 100), "discount"),
        ] {
            match Settlement::new(draft) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn an_offset_has_no_account_and_no_extras() {
        let offset_id = Uuid::now_v7();
        let settlement = Settlement::offset(
            Uuid::now_v7(),
            offset_id,
            Uuid::now_v7(),
            1,
            7_200_000,
            "2026-03-10".parse().unwrap(),
        )
        .unwrap();

        assert_eq!(settlement.account_id(), None);
        assert_eq!(settlement.offset_id(), Some(offset_id));
        assert_eq!(settlement.kind().as_str(), "offset");
        assert_eq!(settlement.net(), 7_200_000);
    }

    #[test]
    fn an_offset_is_never_corrected() {
        let settlement = Settlement::offset(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            7_200_000,
            "2026-03-10".parse().unwrap(),
        )
        .unwrap();

        assert!(matches!(
            settlement.check_correctable(),
            Err(DomainError::Rule {
                code: "settlement_is_offset",
                ..
            })
        ));
        assert_eq!(settlement.account_id(), None);
    }

    #[test]
    fn restores_only_one_of_an_account_or_an_offset() {
        let record = |account_id, offset_id, interest| SettlementRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id,
            offset_id,
            intercompany_payment_id: None,
            amount: 100,
            interest,
            discount: 0,
            settled_on: "2026-03-10".parse().unwrap(),
            created_at: Utc::now(),
            deleted_at: None,
            reversal_reason: None,
            no_money_moved: false,
            adjustment_reason: None,
        };
        let id = Some(Uuid::now_v7());

        assert!(Settlement::restore(record(id, None, 5)).is_ok());
        assert!(Settlement::restore(record(None, id, 0)).is_ok());
        assert!(Settlement::restore(record(None, id, 5)).is_err());
        assert!(Settlement::restore(record(id, id, 0)).is_err());
        assert!(Settlement::restore(record(None, None, 0)).is_err());
    }

    #[test]
    fn an_intercompany_settlement_has_no_account_keeps_its_extras_and_is_never_corrected() {
        let payment_id = Uuid::now_v7();
        let settlement = Settlement::intercompany(IntercompanySettlementDraft {
            company_id: Uuid::now_v7(),
            payment_id,
            title_id: Uuid::now_v7(),
            installment_number: 1,
            amount: 1_000,
            interest: 50,
            discount: 20,
            settled_on: "2026-11-11".parse().unwrap(),
        })
        .unwrap();

        assert_eq!(settlement.kind().as_str(), "intercompany");
        assert_eq!(settlement.account_id(), None);
        assert_eq!(settlement.offset_id(), None);
        assert_eq!(settlement.intercompany_payment_id(), Some(payment_id));
        assert_eq!(settlement.net(), 1_030);
        assert!(matches!(
            settlement.check_correctable(),
            Err(DomainError::Rule {
                code: "settlement_intercompany",
                ..
            })
        ));
        let restored = Settlement::restore(SettlementRecord {
            id: settlement.id(),
            company_id: settlement.company_id(),
            title_id: settlement.title_id(),
            installment_number: 1,
            account_id: None,
            offset_id: None,
            intercompany_payment_id: Some(payment_id),
            amount: 1_000,
            interest: 50,
            discount: 20,
            settled_on: settlement.settled_on(),
            created_at: settlement.created_at(),
            deleted_at: None,
            reversal_reason: None,
            no_money_moved: false,
            adjustment_reason: None,
        })
        .unwrap();
        assert_eq!(restored.kind(), settlement.kind());
    }
}
