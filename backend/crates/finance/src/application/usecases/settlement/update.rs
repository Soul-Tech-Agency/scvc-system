use std::convert::Infallible;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::contract_advance::settlement_of_advance;
use crate::application::usecases::intercompany::settlement_of_refund;
use crate::application::usecases::not_charged::reverse::offset_is_intercompany;
use crate::application::usecases::paid_by_other::settlement_paid_by_other;
use crate::application::usecases::partner_credit::settlement_of_credit;
use crate::application::usecases::reversal::waits_only_for_its_payments;
use crate::application::usecases::settlement::remove::CORRECTION_OF_UNDONE;
use crate::application::usecases::{Repositories, refuse_hidden_pay, rule};
use crate::enterprise::entities::offset::{Offset, reversal_is_final};
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

pub const NOT_CHARGED_NOT_EDITABLE: &str =
    "Este Não cobrado não pode ser editado. Estorne-o e registre de novo.";

pub const ON_CARD_NOT_EDITABLE: &str =
    "Esta baixa foi feita no cartão e não pode ser editada. Estorne e registre de novo.";

pub const EDIT_ENDED: &str = "A baixa não é mais corrigida. Estorne com o motivo e registre outra.";

pub struct UpdateSettlementRequest {
    pub id: Uuid,
}

/// Always refuses: a payment is reversed with a reason and registered again, except where the bill
/// would close and take no other. Kept for the
/// screens of the versions before, which get what to do instead.
pub struct UpdateSettlementUseCase {
    repositories: Repositories,
}

impl UpdateSettlementUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSettlementRequest,
    ) -> Result<Infallible, UseCaseError> {
        actor.require("settlement:update")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "settlement").await?;

        let settlement = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        if let Some(offset_id) = settlement.offset_id() {
            let offsets = self
                .repositories
                .settlements
                .offsets(actor.company_id(), &[offset_id])
                .await?;
            if offsets.iter().any(Offset::is_reversal) {
                return Err(reversal_is_final().into());
            }
            if offsets.iter().any(Offset::is_not_charged) {
                return Err(rule("settlement_is_offset", NOT_CHARGED_NOT_EDITABLE));
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::PaidByOther)
            {
                return Err(settlement_paid_by_other());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::IntercompanyRefund)
            {
                return Err(settlement_of_refund());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::IntercompanyNotCharged)
            {
                return Err(offset_is_intercompany());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::CreditUse)
            {
                return Err(settlement_of_credit());
            }
            if offsets
                .iter()
                .any(|offset| offset.purpose() == OffsetPurpose::ContractAdvance)
            {
                return Err(settlement_of_advance());
            }
        }
        settlement.check_correctable()?;
        if self
            .repositories
            .cards
            .of_settlements(actor.company_id(), &[settlement.id()])
            .await?
            .values()
            .any(|card| card.kind == CardKind::Credit)
        {
            return Err(rule("settlement_on_card", ON_CARD_NOT_EDITABLE));
        }
        let title = self
            .repositories
            .titles
            .find_any(actor.company_id(), settlement.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if waits_only_for_its_payments(&self.repositories, &title).await? {
            return Err(rule("correction_of_undone_operation", CORRECTION_OF_UNDONE));
        }
        Err(rule("settlement_edit_ended", EDIT_ENDED))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    struct Example {
        kit: Kit,
        settlement: Settlement,
    }

    async fn example() -> Example {
        let kit = Kit::new();
        let brasil = kit.account("Banco do Brasil PF", 0);
        let title = kit.manual_title(TitleKind::Receivable, "2026-09-30", 5_000_000);
        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: title.id(),
                        version: Some(0),
                        installment_number: 1,
                        account_id: brasil.id(),
                        amount: 4_800_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-09-25"),
                    },
                )
                .await
                .unwrap()
                .data;
        Example { kit, settlement }
    }

    impl Example {
        fn usecase(&self) -> UpdateSettlementUseCase {
            UpdateSettlementUseCase::new(self.kit.repositories.clone())
        }
    }

    #[tokio::test]
    async fn ac_18_a_barter_offset_is_never_corrected() {
        let kit = Kit::new();
        let offset = Settlement::offset(
            kit.company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            7_200_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(offset.clone()));

        assert!(matches!(
            UpdateSettlementUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), UpdateSettlementRequest { id: offset.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "settlement_is_offset",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn ac_21_a_reversed_or_unknown_or_foreign_settlement_is_not_found() {
        let example = example().await;
        let other = Kit::new();
        let mut reversed = example.settlement.clone();
        reversed.remove("Lançada em duplicidade.");
        example.kit.store.seed(|state| {
            state
                .settlements
                .retain(|stored| stored.id() != reversed.id());
            state.settlements.push(reversed.clone());
        });

        for (kit, id) in [
            (&example.kit, reversed.id()),
            (&example.kit, Uuid::now_v7()),
            (&other, example.settlement.id()),
        ] {
            assert!(matches!(
                UpdateSettlementUseCase::new(kit.repositories.clone())
                    .handle(&kit.owner(), UpdateSettlementRequest { id })
                    .await,
                Err(UseCaseError::NotFound("settlement"))
            ));
        }
    }

    #[tokio::test]
    async fn ac_22_requires_settlement_update_before_anything_else() {
        let example = example().await;

        for granted in [
            &["settlement:create"][..],
            &["settlement:delete"][..],
            &["settlement:read", "title:update"][..],
        ] {
            assert!(matches!(
                example
                    .usecase()
                    .handle(
                        &example.kit.member(granted),
                        UpdateSettlementRequest { id: Uuid::now_v7() },
                    )
                    .await,
                Err(UseCaseError::Forbidden("settlement:update"))
            ));
        }
    }

    #[tokio::test]
    async fn a_payment_is_never_corrected_and_stays_as_it_was() {
        let example = example().await;
        let id = example.settlement.id();

        let refused = example
            .usecase()
            .handle(&example.kit.owner(), UpdateSettlementRequest { id })
            .await;

        match refused {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "settlement_edit_ended");
                assert_eq!(message, EDIT_ENDED);
            }
            other => panic!("expected settlement_edit_ended, got {other:?}"),
        }
        assert_eq!(example.kit.store.commits(), 1);
        assert_eq!(
            example.kit.store.state().settlements,
            vec![example.settlement]
        );
    }

    #[tokio::test]
    async fn an_undone_withdrawal_is_not_told_to_reverse_and_register_another() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let mut withdrawal = kit.withdrawal(100, "2026-03-10T15:00:00Z");
        withdrawal.undo(true);
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.producer),
            description: "Retirada de Soja",
            category_id: kit.income().id(),
            origin: TitleOrigin::Withdrawal(withdrawal.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        kit.store.seed(|state| {
            state
                .withdrawals
                .retain(|stored| stored.id() != withdrawal.id());
            state.withdrawals.push(withdrawal);
        });
        let payment = Settlement::new(SettlementDraft {
            company_id: kit.company_id,
            title_id: title.id(),
            installment_number: 1,
            account_id: account.id(),
            amount: 1_000,
            interest: 0,
            discount: 0,
            settled_on: date("2026-04-10"),
        })
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(payment.clone()));

        assert!(matches!(
            UpdateSettlementUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), UpdateSettlementRequest { id: payment.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "correction_of_undone_operation",
                ..
            }))
        ));
    }
}
