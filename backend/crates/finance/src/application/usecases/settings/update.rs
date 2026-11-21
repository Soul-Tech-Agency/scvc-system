use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, OperationWriter, SettingsRepository, WithdrawalRepository, Write,
};
use crate::application::usecases::operations::withdrawal_title_change;
use crate::application::usecases::{
    accepted, product_names, settings_seed, snapshot, system_category,
};
use crate::enterprise::entities::Settings;
use crate::enterprise::value_objects::{CommercialStatus, SystemCategory};

pub(crate) struct UpdateSettingsRequest {
    pub(crate) withdrawal_markup_per_sack: Option<i64>,
    pub(crate) drying_cleaning_fee_per_sack: Option<Option<i64>>,
}

pub(crate) struct UpdateSettingsResponse {
    pub(crate) data: Settings,
}

pub(crate) struct UpdateSettingsUseCase {
    settings_repository: Arc<dyn SettingsRepository>,
    withdrawals: Arc<dyn WithdrawalRepository>,
    writer: Arc<dyn OperationWriter>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl UpdateSettingsUseCase {
    pub(crate) fn new(
        settings_repository: Arc<dyn SettingsRepository>,
        withdrawals: Arc<dyn WithdrawalRepository>,
        writer: Arc<dyn OperationWriter>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            settings_repository,
            withdrawals,
            writer,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSettingsRequest,
    ) -> Result<UpdateSettingsResponse, UseCaseError> {
        actor.require_owner()?;

        let company_id = actor.company_id();
        let mut settings = self
            .settings_repository
            .get(company_id, &settings_seed(actor))
            .await?;
        let read = settings.clone();
        let before = snapshot::settings(&settings);
        settings.update(
            request
                .withdrawal_markup_per_sack
                .unwrap_or(settings.withdrawal_markup_per_sack()),
            request
                .drying_cleaning_fee_per_sack
                .unwrap_or(settings.drying_cleaning_fee_per_sack()),
        )?;

        let mut changes = Changes {
            settings_read: Some(read),
            settings: Some(settings.clone()),
            actions: vec![
                ActionPerformed::new(actor, "finance.settings.update", "settings", company_id)
                    .before(before)
                    .after(snapshot::settings(&settings)),
            ],
            ..Changes::default()
        };
        if let Some(fee) = settings.drying_cleaning_fee_per_sack() {
            let pending = self.withdrawals.pending(company_id).await?;
            if !pending.is_empty() {
                let category_id = system_category(
                    self.categories.as_ref(),
                    actor,
                    SystemCategory::DryingCleaningFee,
                )
                .await?;
                let now = Utc::now();
                let names = product_names(
                    self.ports.products.as_ref(),
                    company_id,
                    pending.iter().map(|w| w.product_id()).collect(),
                )
                .await?;
                for mut withdrawal in pending {
                    let before = snapshot::withdrawal(&withdrawal);
                    withdrawal.charge_fee(fee)?;
                    let name = names
                        .get(&withdrawal.product_id())
                        .map_or("grão", String::as_str);
                    changes.titles.extend(withdrawal_title_change(
                        &withdrawal,
                        None,
                        name,
                        category_id,
                        now,
                    )?);
                    changes.actions.push(
                        ActionPerformed::new(
                            actor,
                            "finance.withdrawal.update",
                            "withdrawal",
                            withdrawal.id(),
                        )
                        .before(before)
                        .after(snapshot::withdrawal(&withdrawal))
                        .subject_ids([withdrawal.producer_id()]),
                    );
                    changes
                        .withdrawals
                        .push(Write::Update(withdrawal, CommercialStatus::Pending));
                }
            }
        }
        accepted(self.writer.commit(changes).await?)?;

        Ok(UpdateSettingsResponse { data: settings })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::enterprise::entities::Withdrawal;
    use crate::enterprise::entities::withdrawal::tests::withdrawal;
    use crate::enterprise::value_objects::TitleOrigin;

    #[tokio::test]
    async fn setting_the_fee_values_the_pending_withdrawals() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 6_000_000);
        fake.add_withdrawal(taken.clone());
        let usecase = UpdateSettingsUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );

        let forbidden = usecase
            .handle(
                &restricted(company_id, &[]),
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: None,
                    drying_cleaning_fee_per_sack: Some(Some(250)),
                },
            )
            .await;
        let negative = usecase
            .handle(
                &owner(company_id),
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: Some(-1),
                    drying_cleaning_fee_per_sack: None,
                },
            )
            .await;
        let settings = usecase
            .handle(
                &owner(company_id),
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: None,
                    drying_cleaning_fee_per_sack: Some(Some(250)),
                },
            )
            .await
            .unwrap()
            .data;

        assert!(is_forbidden(&forbidden));
        assert_eq!(invalid_field(&negative), Some("withdrawal_markup_per_sack"));
        assert_eq!(settings.drying_cleaning_fee_per_sack(), Some(250));
        assert_eq!(
            fake.withdrawal(taken.id()).unwrap().status(),
            CommercialStatus::Priced
        );
        assert_eq!(
            fake.title_of(TitleOrigin::Withdrawal(taken.id()))
                .map(|t| t.amount()),
            Some(25_000)
        );
        assert_eq!(fake.operation_actions().len(), 2);
    }

    #[tokio::test]
    async fn the_pending_withdrawals_name_their_products_in_one_lookup() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        let soy = ports.add_grain(company_id);
        let taken = |product_id| {
            Withdrawal::new(
                company_id,
                Uuid::now_v7(),
                None,
                Uuid::now_v7(),
                product_id,
                6_000_000,
                Utc::now(),
                None,
            )
            .unwrap()
        };
        let withdrawals = [taken(corn), taken(soy), taken(corn)];
        for withdrawal in &withdrawals {
            fake.add_withdrawal(withdrawal.clone());
        }
        let usecase = UpdateSettingsUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );

        usecase
            .handle(
                &owner(company_id),
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: None,
                    drying_cleaning_fee_per_sack: Some(Some(250)),
                },
            )
            .await
            .unwrap();

        let lookups = ports.state().product_lookups.clone();
        assert_eq!(lookups.len(), 1);
        assert_eq!(lookups[0].len(), 2);
        assert!(
            withdrawals
                .iter()
                .all(|w| { fake.title_of(TitleOrigin::Withdrawal(w.id())).is_some() })
        );
    }

    #[tokio::test]
    async fn an_update_carries_the_settings_it_read_and_conflicts_when_they_changed() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 6_000_000);
        fake.add_withdrawal(taken.clone());
        let writer = Arc::new(
            crate::application::repositories::fakes::SettingsChangedBeforeCommit::new(
                fake.clone(),
                company_id,
            ),
        );
        let usecase = UpdateSettingsUseCase::new(
            fake.clone(),
            fake.clone(),
            writer.clone(),
            fake.clone(),
            FakePorts::new().ports(),
        );

        let result = usecase
            .handle(
                &owner(company_id),
                UpdateSettingsRequest {
                    withdrawal_markup_per_sack: None,
                    drying_cleaning_fee_per_sack: Some(Some(250)),
                },
            )
            .await;

        assert_eq!(writer.carried_settings(), Some(true));
        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert_eq!(
            fake.withdrawal(taken.id()).unwrap().status(),
            CommercialStatus::Pending
        );
        assert!(fake.title_of(TitleOrigin::Withdrawal(taken.id())).is_none());
    }
}
