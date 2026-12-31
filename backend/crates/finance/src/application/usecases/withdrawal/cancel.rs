use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::withdrawal_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::period_lock::{due_months, refuse_closed};
use crate::application::usecases::reversal::{asked_by, reversals_json, reverse_title};
use crate::application::usecases::shortfall_charge::return_waiver;
use crate::enterprise::entities::title::title_has_settlements;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::waiver_shortfall::LevelingCause;

pub struct CancelWithdrawalRequest {
    pub id: Uuid,
}

pub struct CancelWithdrawalResponse {
    pub data: Withdrawal,
}

pub struct CancelWithdrawalUseCase {
    repositories: Repositories,
}

impl CancelWithdrawalUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelWithdrawalRequest,
    ) -> Result<CancelWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:update")?;

        let stored = self
            .repositories
            .withdrawals
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;
        stored.check_chargeable()?;
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Withdrawal(stored.id()),
        )
        .await?;
        let mut months = vec![PeriodTouch::month(
            stored.company_id(),
            stored.withdrawn_on(),
        )];
        months.extend(title.iter().flat_map(due_months));
        refuse_closed(&self.repositories, &months).await?;
        if let Some(settled) = title.as_ref().filter(|title| title.has_settlements()) {
            return Err(
                crate::application::usecases::not_charged::origin_guard::settled_refusal(
                    &self.repositories,
                    actor.company_id(),
                    &[settled.id()],
                    title_has_settlements(),
                )
                .await,
            );
        }
        let mut withdrawal = stored.clone();
        withdrawal.undo(false);

        let title_id = title.as_ref().map(|title| title.id());
        let mut changes = Changes::default();
        if let Some(title) = title {
            reverse_title(
                title,
                asked_by(actor, ReversalReason::WithdrawalCanceled),
                None,
                None,
                &mut changes,
            )?;
        }
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.withdrawal.cancel",
                "withdrawal",
                withdrawal.id(),
            )
            .before(withdrawal_json(&stored))
            .after(json!({
                "withdrawal": withdrawal_json(&withdrawal),
                "title_id": title_id,
                "reversals": reversals_json(&changes),
            }))
            .subject_ids([withdrawal.producer_id()]),
        );
        changes.periods.extend(months);
        return_waiver(
            &self.repositories,
            actor,
            &stored,
            LevelingCause::WithdrawalCanceled,
            None,
            &mut changes,
        )
        .await?;
        changes
            .withdrawals
            .push(Stored::Changed(withdrawal.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(CancelWithdrawalResponse { data: withdrawal })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::withdrawal::get::{
        GetWithdrawalRequest, GetWithdrawalUseCase,
    };
    use crate::application::usecases::withdrawal::update::{
        UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
    };
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;

    #[tokio::test]
    async fn a_withdrawal_not_charged_is_canceled_with_its_receivable_and_still_shows_it() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithdrawalRequest {
                    id: withdrawal.id(),
                    fee_per_sack: Some(350),
                },
            )
            .await
            .unwrap();

        let canceled = CancelWithdrawalUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["withdrawal:update"]),
                CancelWithdrawalRequest {
                    id: withdrawal.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert!(kit.store.active_titles().is_empty());
        assert!(kit.store.live_titles()[0].is_reversed());
        let id = withdrawal.id();
        let shown = GetWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetWithdrawalRequest { id })
            .await
            .unwrap();
        assert!(shown.labels.title_of(id).unwrap().is_reversed());
    }

    #[tokio::test]
    async fn a_canceled_withdrawal_is_not_canceled_again() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let usecase = CancelWithdrawalUseCase::new(kit.repositories.clone());
        let request = || CancelWithdrawalRequest {
            id: withdrawal.id(),
        };
        usecase.handle(&kit.owner(), request()).await.unwrap();

        assert!(matches!(
            usecase.handle(&kit.owner(), request()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withdrawal_undone",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_withdrawal_of_a_closed_month_is_not_canceled() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            CancelWithdrawalUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    CancelWithdrawalRequest {
                        id: withdrawal.id()
                    }
                )
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
    }

    #[tokio::test]
    async fn a_closed_month_answers_before_a_bill_already_paid() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithdrawalRequest {
                    id: withdrawal.id(),
                    fee_per_sack: Some(350),
                },
            )
            .await
            .unwrap();
        kit.pay(&kit.store.live_titles()[0], 100);
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            CancelWithdrawalUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    CancelWithdrawalRequest {
                        id: withdrawal.id()
                    }
                )
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
    }

    #[tokio::test]
    async fn requires_withdrawal_update() {
        let kit = Kit::new();

        assert!(matches!(
            CancelWithdrawalUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["withdrawal:read"]),
                    CancelWithdrawalRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("withdrawal:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");

        CancelWithdrawalUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                CancelWithdrawalRequest {
                    id: withdrawal.id(),
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn a_waived_withdrawal_canceled_gives_its_sacks_back_and_cancels_the_charge() {
        use crate::application::usecases::fixtures::sacks;
        use crate::application::usecases::service_contract::fixtures::registered;
        use crate::application::usecases::shortfall_charge::tests::{charges, pending_on, waived};
        use crate::enterprise::value_objects::waiver_shortfall::{
            LevelingCause, ShortfallChargeStatus,
        };

        let kit = Kit::new();
        let contract = registered(&kit).await;
        let withdrawal = waived(&kit, contract.id(), sacks(30));
        pending_on(&kit, contract.id(), sacks(30), None);

        CancelWithdrawalUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["withdrawal:update"]),
                CancelWithdrawalRequest {
                    id: withdrawal.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            charges(&kit),
            [(sacks(30), ShortfallChargeStatus::Canceled)]
        );
        let state = kit.store.state();
        let subject = state.shortfall_charges[0].cancel_subject().unwrap();
        assert_eq!(subject.cause, LevelingCause::WithdrawalCanceled);
        assert_eq!(subject.withdrawal_id, Some(withdrawal.id()));
        assert_eq!(
            state.shortfall_charges[0].reason(),
            Some("Retirada isenta cancelada")
        );
    }
}
