use std::collections::HashMap;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{Shareholder, settings_json, shareholders};
use crate::application::repositories::traits::unit_of_work::{Changes, SettingsChange, Stored};
use crate::application::usecases::commercial::withdrawal_title;
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::withdrawal::withdrawal_json;
use crate::application::usecases::{Ports, Repositories, system_category};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;

const MAX_SHAREHOLDERS: usize = 50;

pub struct UpdateSettingsRequest {
    pub withdrawal_markup_per_sack: Option<i64>,
    pub drying_cleaning_fee_per_sack: Option<i64>,
    pub shareholder_ids: Option<Vec<Uuid>>,
    pub buyer_payment_business_days: Option<Option<i32>>,
    pub producer_payment_business_days: Option<Option<i32>>,
    pub shortfall_charge_term_business_days: Option<Option<i32>>,
    pub shareholder_withdrawals_fee_free: Option<bool>,
}

pub struct UpdateSettingsResponse {
    pub data: Settings,
    pub shareholders: Vec<Shareholder>,
    /// The withdrawals still with no fee because their month is closed.
    pub withdrawals_in_closed_months: usize,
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
        request
            .withdrawal_markup_per_sack
            .map(|markup| capped_money("withdrawal_markup_per_sack", markup))
            .transpose()?;
        request
            .drying_cleaning_fee_per_sack
            .map(|fee| capped_money("drying_cleaning_fee_per_sack", fee))
            .transpose()?;

        let stored = self.repositories.settings.get(actor.company_id()).await?;
        let mut settings = stored.clone();
        if let Some(markup) = request.withdrawal_markup_per_sack {
            settings.set_withdrawal_markup(markup)?;
        }
        if let Some(fee) = request.drying_cleaning_fee_per_sack {
            settings.set_drying_cleaning_fee(fee)?;
        }
        if let Some(days) = request.buyer_payment_business_days {
            settings.set_buyer_payment_days(days)?;
        }
        if let Some(days) = request.producer_payment_business_days {
            settings.set_producer_payment_days(days)?;
        }
        if let Some(days) = request.shortfall_charge_term_business_days {
            settings.set_shortfall_charge_term(days)?;
        }
        if let Some(on) = request.shareholder_withdrawals_fee_free {
            settings.set_shareholder_withdrawals_fee_free(on);
        }
        if let Some(ids) = request.shareholder_ids {
            settings.set_shareholders(ids);
            if settings.shareholder_ids().len() > MAX_SHAREHOLDERS {
                return Err(DomainError::Invalid {
                    field: "shareholder_ids",
                    message: format!("Informe no máximo {MAX_SHAREHOLDERS} sócios."),
                }
                .into());
            }
            let new_ids: Vec<Uuid> = settings
                .shareholder_ids()
                .iter()
                .filter(|id| !stored.shareholder_ids().contains(id))
                .copied()
                .collect();
            if !new_ids.is_empty()
                && self
                    .ports
                    .partners
                    .names(actor.company_id(), &new_ids)
                    .await?
                    .len()
                    != new_ids.len()
            {
                return Err(UseCaseError::NotFound("partner"));
            }
        }
        if settings == stored {
            let shareholders = shareholders(&self.ports, actor, &stored).await?;
            let waiting = match request.drying_cleaning_fee_per_sack {
                Some(_) => self.waiting(actor).await?.0.len(),
                None => 0,
            };
            return Ok(UpdateSettingsResponse {
                data: stored,
                shareholders,
                withdrawals_in_closed_months: waiting,
            });
        }

        let fee = request.drying_cleaning_fee_per_sack;
        let (changes, mut waiting) = self.changes(actor, &stored, &settings, fee).await?;
        match self.repositories.unit_of_work.commit(changes).await {
            Err(RepositoryError::PeriodClosed { .. }) => {
                let (changes, left) = self.changes(actor, &stored, &settings, fee).await?;
                self.repositories.unit_of_work.commit(changes).await?;
                waiting = left;
            }
            outcome => {
                outcome?;
            }
        }

        let data = self.repositories.settings.get(actor.company_id()).await?;
        let shareholders = shareholders(&self.ports, actor, &data).await?;
        Ok(UpdateSettingsResponse {
            data,
            shareholders,
            withdrawals_in_closed_months: waiting,
        })
    }

    /// The withdrawals with no fee yet: the ones of a closed month, and the others.
    async fn waiting(
        &self,
        actor: &Actor,
    ) -> Result<(Vec<Withdrawal>, Vec<Withdrawal>), UseCaseError> {
        let pending = self
            .repositories
            .withdrawals
            .pending(actor.company_id())
            .await?;
        let months: Vec<NaiveDate> = pending
            .iter()
            .map(|withdrawal| first_of_month(withdrawal.withdrawn_on()))
            .collect();
        let closed = closed_months(&self.repositories, actor.company_id(), &months).await?;
        Ok(pending
            .into_iter()
            .partition(|withdrawal| closed.contains(&first_of_month(withdrawal.withdrawn_on()))))
    }

    /// The new settings, with every waiting withdrawal of an open month priced by `fee`, and how
    /// many stay waiting in a closed one. The commit asks the months again under their lock.
    async fn changes(
        &self,
        actor: &Actor,
        stored: &Settings,
        settings: &Settings,
        fee: Option<i64>,
    ) -> Result<(Changes, usize), UseCaseError> {
        let mut waiting = 0;
        let mut subjects: Vec<Uuid> = stored
            .shareholder_ids()
            .iter()
            .chain(settings.shareholder_ids())
            .copied()
            .collect();
        subjects.sort();
        subjects.dedup();

        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.settings.update",
                "settings",
                actor.company_id(),
            )
            .before(settings_json(stored))
            .after(settings_json(settings))
            .subject_ids(subjects),
        );
        if let Some(fee) = fee {
            let (held, pending) = self.waiting(actor).await?;
            waiting = held.len();
            let mut months: Vec<NaiveDate> = pending
                .iter()
                .map(|withdrawal| first_of_month(withdrawal.withdrawn_on()))
                .collect();
            months.sort();
            months.dedup();
            changes.periods.extend(
                months
                    .into_iter()
                    .map(|month| PeriodTouch::month(actor.company_id(), month)),
            );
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
                let mut priced: Vec<Withdrawal> = Vec::new();
                for stored in pending {
                    let mut withdrawal = stored.clone();
                    withdrawal.charge_load_fee(fee, &priced)?;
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
                    priced.push(withdrawal.clone());
                    changes.withdrawals.push(Stored::Changed(withdrawal));
                }
            }
        }
        changes.settings = Some(SettingsChange {
            before: stored.clone(),
            after: settings.clone(),
        });
        Ok((changes, waiting))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::repositories::traits::unit_of_work::UnitOfWork;
    use crate::application::usecases::fixtures::{Kit, moment, sacks};
    use crate::enterprise::entities::withdrawal::WithdrawalDraft;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(markup: Option<i64>, fee: Option<i64>) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            withdrawal_markup_per_sack: markup,
            drying_cleaning_fee_per_sack: fee,
            shareholder_ids: None,
            buyer_payment_business_days: None,
            producer_payment_business_days: None,
            shortfall_charge_term_business_days: None,
            shareholder_withdrawals_fee_free: None,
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
    async fn the_fee_set_later_charges_only_the_covered_part_of_a_pending_withdrawal() {
        let kit = Kit::new();
        kit.withdrawal(500, "2026-03-10T15:00:00Z");
        kit.store
            .seed(|state| state.withdrawals[0].cover(Some(sacks(400))));

        UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(200)))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.withdrawals[0].status(), CommercialStatus::Priced);
        assert_eq!(state.withdrawals[0].charge().unwrap().value(), 80_000);
        assert_eq!(state.titles.len(), 1);
        assert_eq!(state.titles[0].amount(), 80_000);
    }

    #[tokio::test]
    async fn setting_the_fee_leaves_the_withdrawals_of_a_closed_month_pending() {
        let kit = Kit::new();
        let withdrawal = |occurred_at: &str| {
            Withdrawal::new(WithdrawalDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                ticket_id: None,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                quantity: sacks(300),
                occurred_at: moment(occurred_at),
                harvest_id: Some(kit.harvest.id),
            })
            .unwrap()
        };
        let closed = withdrawal("2026-02-10T15:00:00Z");
        let open = withdrawal("2026-03-10T15:00:00Z");
        kit.store.seed(|state| {
            state.withdrawals.push(closed.clone());
            state.withdrawals.push(open.clone());
        });
        kit.store.close_month(kit.company_id, closed.withdrawn_on());

        let response = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(350)))
            .await
            .unwrap();

        assert_eq!(response.withdrawals_in_closed_months, 1);
        assert_eq!(response.data.drying_cleaning_fee_per_sack(), Some(350));
        let commits = kit.store.commits();
        let again = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(350)))
            .await
            .unwrap();
        assert_eq!(again.withdrawals_in_closed_months, 1);
        assert_eq!(kit.store.commits(), commits, "nothing written");
        let state = kit.store.state();
        let status = |id: Uuid| {
            state
                .withdrawals
                .iter()
                .find(|withdrawal| withdrawal.id() == id)
                .unwrap()
                .status()
        };
        assert_eq!(status(closed.id()), CommercialStatus::Pending);
        assert_eq!(status(open.id()), CommercialStatus::Priced);
        let origins: Vec<TitleOrigin> = state.titles.iter().map(|title| title.origin()).collect();
        assert_eq!(origins, [TitleOrigin::Withdrawal(open.id())]);
    }

    struct ClosingUnitOfWork {
        store: Arc<FakeFinance>,
        close: (Uuid, NaiveDate),
    }

    #[async_trait]
    impl UnitOfWork for ClosingUnitOfWork {
        async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
            let (company_id, month) = self.close;
            self.store.close_month(company_id, month);
            self.store.commit(changes).await
        }
    }

    #[tokio::test]
    async fn a_month_closed_while_the_fee_is_saved_keeps_its_withdrawals_pending() {
        let kit = Kit::new();
        let withdrawal = |occurred_at: &str| {
            Withdrawal::new(WithdrawalDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                ticket_id: None,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                quantity: sacks(300),
                occurred_at: moment(occurred_at),
                harvest_id: Some(kit.harvest.id),
            })
            .unwrap()
        };
        let closing = withdrawal("2026-02-10T15:00:00Z");
        let open = withdrawal("2026-03-10T15:00:00Z");
        kit.store.seed(|state| {
            state.withdrawals.push(closing.clone());
            state.withdrawals.push(open.clone());
        });
        let mut repositories = kit.repositories.clone();
        repositories.unit_of_work = Arc::new(ClosingUnitOfWork {
            store: kit.store.clone(),
            close: (kit.company_id, closing.withdrawn_on()),
        });

        let response = UpdateSettingsUseCase::new(repositories, kit.ports.clone())
            .handle(&kit.owner(), request(None, Some(350)))
            .await
            .unwrap();

        assert_eq!(response.withdrawals_in_closed_months, 1);
        assert_eq!(response.data.drying_cleaning_fee_per_sack(), Some(350));
        let state = kit.store.state();
        let kept = state
            .withdrawals
            .iter()
            .find(|withdrawal| withdrawal.id() == closing.id())
            .unwrap();
        assert_eq!(kept.status(), CommercialStatus::Pending);
        let origins: Vec<TitleOrigin> = state.titles.iter().map(|title| title.origin()).collect();
        assert_eq!(origins, [TitleOrigin::Withdrawal(open.id())]);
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

    fn shareholders_request(ids: Vec<Uuid>) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            shareholder_ids: Some(ids),
            ..request(None, None)
        }
    }

    #[tokio::test]
    async fn the_owner_sets_the_shareholders_answered_with_their_names_by_name() {
        let kit = Kit::new();
        let magno = Uuid::now_v7();
        let clovito = Uuid::now_v7();
        kit.partners
            .set(kit.company_id, magno, "Magno Antonio Moreira Lemos");
        kit.partners
            .set(kit.company_id, clovito, "Clovis Barbosa da Costa Neto");

        let response = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                shareholders_request(vec![magno, clovito, magno]),
            )
            .await
            .unwrap();

        let names: Vec<_> = response
            .shareholders
            .iter()
            .map(|shareholder| (shareholder.partner_id, shareholder.partner_name.as_deref()))
            .collect();
        assert_eq!(
            names,
            [
                (clovito, Some("Clovis Barbosa da Costa Neto")),
                (magno, Some("Magno Antonio Moreira Lemos")),
            ]
        );
        assert_eq!(kit.store.state().settings[0].shareholder_ids().len(), 2);
    }

    #[tokio::test]
    async fn a_shareholder_who_isnt_a_partner_of_the_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();

        let refused = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), shareholders_request(vec![other.producer]))
            .await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("partner"))));
        assert!(kit.store.state().settings.is_empty());
    }

    #[tokio::test]
    async fn more_than_fifty_shareholders_are_refused() {
        let kit = Kit::new();
        let ids = (0..51).map(|_| Uuid::now_v7()).collect();

        let refused = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), shareholders_request(ids))
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "shareholder_ids",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn one_unknown_shareholder_among_several_is_not_found() {
        let kit = Kit::new();
        let known = Uuid::now_v7();
        kit.partners.set(kit.company_id, known, "Magno");

        let refused = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                shareholders_request(vec![known, Uuid::now_v7()]),
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("partner"))));
        assert!(kit.store.state().settings.is_empty());
    }

    #[tokio::test]
    async fn the_audit_names_the_shareholders_before_and_after() {
        let kit = Kit::new();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase
            .handle(&kit.owner(), shareholders_request(vec![kit.producer]))
            .await
            .unwrap();

        usecase
            .handle(&kit.owner(), shareholders_request(vec![kit.buyer]))
            .await
            .unwrap();

        let actions = kit.store.actions();
        let mut last = actions.last().unwrap().subject_ids.clone();
        last.sort();
        let mut expected = vec![kit.producer, kit.buyer];
        expected.sort();
        assert_eq!(last, expected);
        assert_eq!(kit.store.state().settings[0].shareholder_ids(), [kit.buyer]);
    }

    #[tokio::test]
    async fn the_payment_terms_are_set_cleared_and_kept_between_0_and_365() {
        let kit = Kit::new();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let terms =
            |buyer: Option<Option<i32>>, producer: Option<Option<i32>>| UpdateSettingsRequest {
                buyer_payment_business_days: buyer,
                producer_payment_business_days: producer,
                ..request(None, None)
            };

        let set = usecase
            .handle(&kit.owner(), terms(Some(Some(2)), Some(Some(3))))
            .await
            .unwrap()
            .data;
        let cleared = usecase
            .handle(&kit.owner(), terms(Some(None), None))
            .await
            .unwrap()
            .data;

        assert_eq!(
            (
                set.buyer_payment_business_days(),
                set.producer_payment_business_days()
            ),
            (Some(2), Some(3))
        );
        assert_eq!(
            (
                cleared.buyer_payment_business_days(),
                cleared.producer_payment_business_days()
            ),
            (None, Some(3))
        );
        assert!(matches!(
            usecase
                .handle(&kit.owner(), terms(Some(Some(366)), None))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "buyer_payment_business_days",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), terms(None, Some(Some(-1))))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "producer_payment_business_days",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_shortfall_charge_term_is_set_audited_cleared_and_kept_between_0_and_365() {
        let kit = Kit::new();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let term = |days: Option<Option<i32>>| UpdateSettingsRequest {
            shortfall_charge_term_business_days: days,
            ..request(None, None)
        };

        let set = usecase
            .handle(&kit.owner(), term(Some(Some(5))))
            .await
            .unwrap()
            .data;
        let action = kit.store.actions().pop().unwrap();
        let kept = usecase.handle(&kit.owner(), term(None)).await.unwrap().data;
        let cleared = usecase
            .handle(&kit.owner(), term(Some(None)))
            .await
            .unwrap()
            .data;
        let refused = usecase.handle(&kit.owner(), term(Some(Some(366)))).await;

        assert_eq!(set.shortfall_charge_term_business_days(), Some(5));
        assert_eq!(
            action.after.unwrap()["shortfall_charge_term_business_days"],
            5
        );
        assert_eq!(kept.shortfall_charge_term_business_days(), Some(5));
        assert_eq!(cleared.shortfall_charge_term_business_days(), None);
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "shortfall_charge_term_business_days",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_shareholder_switch_is_owner_only_audited_kept_when_absent_and_revalues_nothing() {
        let kit = Kit::new();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let switch = |on: Option<bool>| UpdateSettingsRequest {
            shareholder_withdrawals_fee_free: on,
            ..request(None, None)
        };
        let charged = Withdrawal::new(WithdrawalDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(300),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .map(|mut withdrawal| {
            withdrawal.charge_fee(150).unwrap();
            withdrawal
        })
        .unwrap();
        kit.store
            .seed(|state| state.withdrawals.push(charged.clone()));

        assert!(matches!(
            usecase.handle(&kit.member(&[]), switch(Some(true))).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        let on = usecase
            .handle(&kit.owner(), switch(Some(true)))
            .await
            .unwrap()
            .data;
        let action = kit.store.actions().pop().unwrap();
        let kept = usecase
            .handle(&kit.owner(), switch(None))
            .await
            .unwrap()
            .data;
        let off = usecase
            .handle(&kit.owner(), switch(Some(false)))
            .await
            .unwrap()
            .data;

        assert!(on.shareholder_withdrawals_fee_free());
        assert_eq!(action.action, "finance.settings.update");
        assert_eq!(
            action.before.unwrap()["shareholder_withdrawals_fee_free"],
            false
        );
        assert_eq!(
            action.after.unwrap()["shareholder_withdrawals_fee_free"],
            true
        );
        assert!(kept.shareholder_withdrawals_fee_free());
        assert!(!off.shareholder_withdrawals_fee_free());
        assert_eq!(kit.store.state().withdrawals, [charged]);
        assert!(
            kit.store
                .action_names()
                .iter()
                .all(|name| name == "finance.settings.update")
        );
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
