use std::collections::HashMap;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::settings_json;
use crate::application::repositories::traits::unit_of_work::{Changes, SettingsChange, Stored};
use crate::application::usecases::commercial::withdrawal_title;
use crate::application::usecases::withdrawal::withdrawal_json;
use crate::application::usecases::{Ports, Repositories, system_category};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct UpdateSettingsRequest {
    pub withdrawal_markup_per_sack: Option<i64>,
    pub drying_cleaning_fee_per_sack: Option<i64>,
}

pub struct UpdateSettingsResponse {
    pub data: Settings,
}

pub struct UpdateSettingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateSettingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSettingsRequest,
    ) -> Result<UpdateSettingsResponse, UseCaseError> {
        actor.require_owner()?;

        let stored = self.repositories.settings.get(actor.company_id()).await?;
        let mut settings = stored.clone();
        if let Some(markup) = request.withdrawal_markup_per_sack {
            settings.set_withdrawal_markup(markup)?;
        }
        if let Some(fee) = request.drying_cleaning_fee_per_sack {
            settings.set_drying_cleaning_fee(fee)?;
        }
        if settings == stored {
            return Ok(UpdateSettingsResponse { data: stored });
        }

        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.settings.update",
                "settings",
                actor.company_id(),
            )
            .before(settings_json(&stored))
            .after(settings_json(&settings)),
        );
        if let Some(fee) = request.drying_cleaning_fee_per_sack {
            let pending = self
                .repositories
                .withdrawals
                .pending(actor.company_id())
                .await?;
            if !pending.is_empty() {
                let category =
                    system_category(&self.repositories, actor, SystemCategory::DryingCleaningFee)
                        .await?;
                let mut product_ids: Vec<Uuid> = pending
                    .iter()
                    .map(|withdrawal| withdrawal.product_id())
                    .collect();
                product_ids.sort();
                product_ids.dedup();
                let names: HashMap<Uuid, String> = self
                    .ports
                    .products
                    .find(actor.company_id(), &product_ids)
                    .await?
                    .into_iter()
                    .map(|product| (product.id, product.name))
                    .collect();
                for stored in pending {
                    let mut withdrawal = stored.clone();
                    withdrawal.charge_fee(fee)?;
                    let title = withdrawal_title(
                        &withdrawal,
                        names.get(&withdrawal.product_id()).map(String::as_str),
                        category.id(),
                    )?;
                    changes.actions.push(
                        ActionPerformed::new(
                            actor,
                            "finance.withdrawal.price",
                            "withdrawal",
                            withdrawal.id(),
                        )
                        .before(withdrawal_json(&stored))
                        .after(json!({
                            "withdrawal": withdrawal_json(&withdrawal),
                            "title_id": title.as_ref().map(|title| title.id()),
                        }))
                        .subject_ids([withdrawal.producer_id()]),
                    );
                    if let Some(title) = title {
                        changes.titles.push(Stored::New(title));
                    }
                    changes.withdrawals.push(Stored::Changed(withdrawal));
                }
            }
        }
        changes.settings = Some(SettingsChange {
            before: stored,
            after: settings,
        });
        self.repositories.unit_of_work.commit(changes).await?;

        let data = self.repositories.settings.get(actor.company_id()).await?;
        Ok(UpdateSettingsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, moment, sacks};
    use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(markup: Option<i64>, fee: Option<i64>) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            withdrawal_markup_per_sack: markup,
            drying_cleaning_fee_per_sack: fee,
        }
    }

    #[tokio::test]
    async fn the_owner_changes_the_markup() {
        let kit = Kit::new();

        let settings = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(Some(1_200), None))
            .await
            .unwrap()
            .data;

        assert_eq!(settings.withdrawal_markup_per_sack(), 1_200);
        assert_eq!(kit.store.state().settings, [settings]);
        assert_eq!(kit.store.action_names(), ["finance.settings.update"]);
    }

    #[tokio::test]
    async fn setting_the_fee_values_the_pending_withdrawals() {
        let kit = Kit::new();
        let withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(300),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.withdrawals.push(withdrawal.clone()));

        UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(350)))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.withdrawals[0].status(), CommercialStatus::Priced);
        assert_eq!(state.withdrawals[0].charge().unwrap().value(), 105_000);
        let title = state
            .titles
            .iter()
            .find(|title| title.origin() == TitleOrigin::Withdrawal(withdrawal.id()))
            .unwrap();
        assert_eq!(title.amount(), 105_000);
        assert_eq!(
            title.description(),
            "Taxa de secagem e limpeza de Soja em 10/03/2026"
        );
    }

    #[tokio::test]
    async fn only_the_owner_and_never_negative() {
        let kit = Kit::new();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.member(&["withdrawal:update"]), request(Some(1), None))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase.handle(&kit.owner(), request(None, Some(-1))).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "drying_cleaning_fee_per_sack",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_each_withdrawal_it_values_names_the_producer_and_the_settings_name_nobody()
     {
        let kit = Kit::new();
        let withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(300),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.withdrawals.push(withdrawal.clone()));

        UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(350)))
            .await
            .unwrap();

        let actions = kit.store.actions();
        let settings = actions
            .iter()
            .find(|action| action.action == "finance.settings.update")
            .unwrap();
        let priced = actions
            .iter()
            .find(|action| action.action == "finance.withdrawal.price")
            .unwrap();
        assert!(settings.subject_ids.is_empty());
        assert_eq!(priced.subject_ids, [kit.producer]);
        assert!(
            actions
                .iter()
                .all(|action| action.personal_fields.is_empty())
        );
    }
}
