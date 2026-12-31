use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{label_ids, of_the_same_ticket, withdrawal_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{title_of, withdrawal_title};
use crate::application::usecases::period_lock::{due_months, refuse_closed};
use crate::application::usecases::{
    Labels, Ports, Repositories, load_labels, product_name, system_category,
};
use crate::enterprise::entities::title::{InstallmentDraft, title_has_settlements};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct UpdateWithdrawalRequest {
    pub id: Uuid,
    pub fee_per_sack: Option<i64>,
}

pub struct UpdateWithdrawalResponse {
    pub data: Withdrawal,
    pub labels: Labels,
}

pub struct UpdateWithdrawalUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateWithdrawalUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateWithdrawalRequest,
    ) -> Result<UpdateWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:update")?;
        request
            .fee_per_sack
            .map(|fee| capped_money("fee_per_sack", fee))
            .transpose()?;

        let stored = self
            .repositories
            .withdrawals
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;
        let Some(fee) = request.fee_per_sack else {
            return self.respond(actor, stored).await;
        };
        stored.check_chargeable()?;
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Withdrawal(stored.id()),
        )
        .await?;
        let mut months: Vec<PeriodTouch> = title.iter().flat_map(due_months).collect();
        months.push(PeriodTouch::month(
            stored.company_id(),
            stored.withdrawn_on(),
        ));
        if let Some(settled) = title.as_ref().filter(|title| title.has_settlements()) {
            refuse_closed(&self.repositories, &months).await?;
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
        let others = of_the_same_ticket(&self.repositories, &withdrawal).await?;
        withdrawal.charge_load_fee(fee, &others)?;
        if withdrawal == stored {
            return self.respond(actor, withdrawal).await;
        }

        let mut changes = Changes {
            periods: months,
            ..Changes::default()
        };
        let value = withdrawal.charge().map_or(0, |charge| charge.value());
        let title_id = match title {
            Some(mut title) if value > 0 => {
                title.revalue(vec![InstallmentDraft {
                    due_on: withdrawal.withdrawn_on(),
                    amount: value,
                }])?;
                let id = title.id();
                changes.titles.push(Stored::Changed(title));
                Some(id)
            }
            Some(mut title) => {
                title.remove();
                changes.titles.push(Stored::Changed(title));
                None
            }
            None => {
                let category =
                    system_category(&self.repositories, actor, SystemCategory::DryingCleaningFee)
                        .await?;
                let name =
                    product_name(&self.ports, actor.company_id(), withdrawal.product_id()).await?;
                let created = withdrawal_title(&withdrawal, name.as_deref(), category.id())?;
                let id = created.as_ref().map(|title| title.id());
                if let Some(created) = created {
                    changes.titles.push(Stored::New(created));
                }
                id
            }
        };
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.withdrawal.update",
                "withdrawal",
                withdrawal.id(),
            )
            .before(withdrawal_json(&stored))
            .after(json!({
                "withdrawal": withdrawal_json(&withdrawal),
                "title_id": title_id,
            }))
            .subject_ids([withdrawal.producer_id()]),
        );
        changes
            .withdrawals
            .push(Stored::Changed(withdrawal.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        self.respond(actor, withdrawal).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        withdrawal: Withdrawal,
    ) -> Result<UpdateWithdrawalResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&withdrawal)),
        )
        .await?;
        Ok(UpdateWithdrawalResponse {
            data: withdrawal,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;

    fn request(id: Uuid, fee: i64) -> UpdateWithdrawalRequest {
        UpdateWithdrawalRequest {
            id,
            fee_per_sack: Some(fee),
        }
    }

    #[tokio::test]
    async fn setting_the_fee_values_it_and_creates_then_updates_the_receivable() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let usecase = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let charged = usecase
            .handle(
                &kit.member(&["withdrawal:update"]),
                request(withdrawal.id(), 350),
            )
            .await
            .unwrap()
            .data;
        assert_eq!(charged.status(), CommercialStatus::Priced);
        assert_eq!(kit.store.live_titles()[0].amount(), 105_000);

        usecase
            .handle(&kit.owner(), request(withdrawal.id(), 200))
            .await
            .unwrap();
        let titles = kit.store.live_titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].amount(), 60_000);

        usecase
            .handle(&kit.owner(), request(withdrawal.id(), 0))
            .await
            .unwrap();
        assert!(kit.store.live_titles().is_empty());
    }

    /// The release before the covered part charges the whole withdrawal when it changes a fee.
    #[tokio::test]
    async fn saving_the_same_fee_puts_a_bill_out_of_step_right() {
        for (covered, charged) in [(200, Some(70_000)), (0, None)] {
            let kit = Kit::new();
            let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
            let usecase = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());
            usecase
                .handle(&kit.owner(), request(withdrawal.id(), 350))
                .await
                .unwrap();
            assert_eq!(kit.store.live_titles()[0].amount(), 105_000);
            kit.store
                .seed(|state| state.withdrawals[0].cover(Some(sacks(covered))));

            let saved = usecase
                .handle(&kit.owner(), request(withdrawal.id(), 350))
                .await
                .unwrap()
                .data;

            assert_eq!(saved.charge().unwrap().value(), charged.unwrap_or(0));
            let bills = kit.store.live_titles();
            assert_eq!(bills.first().map(|bill| bill.amount()), charged);
        }
    }

    #[tokio::test]
    async fn a_receivable_with_a_settlement_keeps_the_fee() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let usecase = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase
            .handle(&kit.owner(), request(withdrawal.id(), 350))
            .await
            .unwrap();
        let mut title = kit.store.live_titles()[0].clone();
        title.settle(1, 100).unwrap();
        kit.store_title(&title);

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(withdrawal.id(), 100))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_fee_of_a_withdrawal_of_a_closed_month_does_not_change() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(withdrawal.id(), 350))
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn the_closed_month_answers_before_the_paid_fee() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let usecase = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase
            .handle(&kit.owner(), request(withdrawal.id(), 350))
            .await
            .unwrap();
        kit.pay(&kit.store.live_titles()[0], 100);
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(withdrawal.id(), 100))
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
    }

    #[tokio::test]
    async fn requires_withdrawal_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withdrawal:read"]),
                    request(Uuid::now_v7(), 1)
                )
                .await,
            Err(UseCaseError::Forbidden("withdrawal:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");

        UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(withdrawal.id(), 350))
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.withdrawal.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }
}
