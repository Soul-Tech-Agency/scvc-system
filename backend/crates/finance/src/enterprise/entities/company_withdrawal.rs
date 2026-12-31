use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::sale::Sale;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::text::WITHDRAWAL_REASON;
use crate::enterprise::value_objects::withdrawal_purpose::WithdrawalPurpose;

/// The company's grain that left without a buyer (EST-P5 and CVR-14, user, 2026-12-30): no sale, no
/// bill and no money, only what it was for. One per movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyWithdrawal {
    pub id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub ticket_id: Option<Uuid>,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub withdrawn_on: NaiveDate,
    pub occurred_at: DateTime<Utc>,
    pub status: CompanyWithdrawalStatus,
    pub answer: Option<WithdrawalAnswer>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawalAnswer {
    pub purpose: WithdrawalPurpose,
    pub reason: String,
    pub recipient_id: Option<Uuid>,
    /// `None` when an integration key answered.
    pub answered_by: Option<Uuid>,
    pub answered_at: DateTime<Utc>,
}

impl WithdrawalAnswer {
    pub fn new(
        purpose: Option<&str>,
        reason: Option<&str>,
        recipient_id: Option<Uuid>,
        answered_by: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            purpose: purpose.unwrap_or_default().parse()?,
            reason: WITHDRAWAL_REASON.required(reason.unwrap_or_default())?,
            recipient_id,
            answered_by,
            answered_at: shared_kernel::now(),
        })
    }
}

impl CompanyWithdrawal {
    /// The grain of a canceled sale: it left, and it was no sale.
    pub fn of_canceled_sale(sale: &Sale, answer: Option<WithdrawalAnswer>) -> Self {
        let mut withdrawal = Self {
            id: Uuid::now_v7(),
            company_id: sale.company_id(),
            movement_id: sale.movement_id(),
            ticket_id: sale.ticket_id(),
            product_id: sale.product_id(),
            harvest_id: sale.harvest_id(),
            quantity: sale.quantity(),
            withdrawn_on: sale.sold_on(),
            occurred_at: sale.occurred_at(),
            status: CompanyWithdrawalStatus::Waiting,
            answer: None,
            version: 0,
            created_at: shared_kernel::now(),
        };
        withdrawal.lose_sale(answer);
        withdrawal
    }

    /// Its sale was canceled: it waits for an answer again, unless one came with the cancel.
    pub fn lose_sale(&mut self, answer: Option<WithdrawalAnswer>) {
        self.status = match answer {
            Some(_) => CompanyWithdrawalStatus::Answered,
            None => CompanyWithdrawalStatus::Waiting,
        };
        self.answer = answer;
    }

    pub fn check_standing(&self) -> Result<(), DomainError> {
        if self.status.is_ended() {
            return Err(DomainError::Rule {
                code: "company_withdrawal_ended",
                message: "Esta retirada já virou venda ou foi desfeita.".to_string(),
            });
        }
        Ok(())
    }

    pub fn answer(&mut self, answer: WithdrawalAnswer) -> Result<(), DomainError> {
        self.check_standing()?;
        self.lose_sale(Some(answer));
        Ok(())
    }

    /// The exit was undone: the grain is back, and the answer stays as history.
    pub fn undo(&mut self) -> Result<(), DomainError> {
        self.check_standing()?;
        self.status = CompanyWithdrawalStatus::Undone;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::enterprise::entities::sale::SaleDraft;

    fn sale() -> Sale {
        Sale::new(SaleDraft {
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: Some(Uuid::now_v7()),
            buyer_id: None,
            product_id: Uuid::now_v7(),
            quantity: 6_000_000,
            occurred_at: "2026-03-11T01:30:00Z".parse().unwrap(),
            harvest_id: Some(Uuid::now_v7()),
        })
        .unwrap()
    }

    fn donation() -> WithdrawalAnswer {
        WithdrawalAnswer::new(
            Some("donation"),
            Some(" Festa da comunidade "),
            Some(Uuid::now_v7()),
            None,
        )
        .unwrap()
    }

    fn refused(purpose: Option<&str>, reason: Option<&str>) -> (&'static str, String) {
        match WithdrawalAnswer::new(purpose, reason, None, None) {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected an invalid answer, got {other:?}"),
        }
    }

    #[test]
    fn the_grain_of_a_canceled_sale_waits_for_an_answer() {
        let sale = sale();

        let withdrawal = CompanyWithdrawal::of_canceled_sale(&sale, None);

        assert_eq!(withdrawal.status, CompanyWithdrawalStatus::Waiting);
        assert_eq!(withdrawal.answer, None);
        assert_eq!(withdrawal.movement_id, sale.movement_id());
        assert_eq!(withdrawal.ticket_id, sale.ticket_id());
        assert_eq!(withdrawal.harvest_id, sale.harvest_id());
        assert_eq!(withdrawal.quantity, 6_000_000);
        assert_eq!(
            withdrawal.withdrawn_on,
            NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
        );
        assert_eq!(withdrawal.occurred_at, sale.occurred_at());
    }

    #[test]
    fn the_answer_given_with_the_cancel_is_kept() {
        let withdrawal = CompanyWithdrawal::of_canceled_sale(&sale(), Some(donation()));

        assert_eq!(withdrawal.status, CompanyWithdrawalStatus::Answered);
        assert_eq!(withdrawal.answer.unwrap().reason, "Festa da comunidade");
    }

    #[test]
    fn an_answer_is_corrected_while_the_withdrawal_stands() {
        let mut withdrawal = CompanyWithdrawal::of_canceled_sale(&sale(), Some(donation()));
        let sample = WithdrawalAnswer::new(Some("sample"), Some("Prova"), None, None).unwrap();

        withdrawal.answer(sample.clone()).unwrap();

        assert_eq!(withdrawal.answer, Some(sample));
    }

    #[test]
    fn an_undone_withdrawal_keeps_its_answer_and_takes_no_other() {
        let mut withdrawal = CompanyWithdrawal::of_canceled_sale(&sale(), Some(donation()));
        withdrawal.undo().unwrap();

        assert_eq!(withdrawal.status, CompanyWithdrawalStatus::Undone);
        assert_eq!(
            withdrawal.answer.as_ref().unwrap().reason,
            "Festa da comunidade"
        );
        for refused in [withdrawal.answer(donation()), withdrawal.undo()] {
            assert!(matches!(
                refused,
                Err(DomainError::Rule {
                    code: "company_withdrawal_ended",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_withdrawal_that_became_a_sale_takes_no_answer_until_the_sale_is_canceled() {
        let mut withdrawal = CompanyWithdrawal::of_canceled_sale(&sale(), None);
        withdrawal.status = CompanyWithdrawalStatus::Sold;
        assert!(withdrawal.answer(donation()).is_err());

        withdrawal.lose_sale(None);

        assert_eq!(withdrawal.status, CompanyWithdrawalStatus::Waiting);
        assert!(withdrawal.answer(donation()).is_ok());
    }

    #[test]
    fn an_answer_needs_what_it_was_for_and_a_reason_of_at_most_200_characters() {
        let what_for = ("purpose", "Escolha para que o grão saiu.".to_string());
        assert_eq!(refused(None, Some("Festa")), what_for);
        assert_eq!(refused(Some("gift"), Some("Festa")), what_for);
        assert_eq!(
            refused(Some("sample"), Some("  ")),
            ("reason", "Informe o motivo.".to_string())
        );
        assert_eq!(
            refused(Some("sample"), Some(&"a".repeat(201))),
            (
                "reason",
                "O motivo deve ter no máximo 200 caracteres.".to_string()
            )
        );
        assert!(WithdrawalAnswer::new(Some("own_use"), Some(&"ã".repeat(200)), None, None).is_ok());
    }
}
