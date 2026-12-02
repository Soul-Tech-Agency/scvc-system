#![cfg_attr(not(test), allow(dead_code))]

use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{action, charge_json};
use crate::application::repositories::traits::service_contract_repository::WAIVER_LEVELING_CHANGED;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{GeneratedTitle, generated};
use crate::application::usecases::{Ports, Repositories, product_name, system_category};
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::entities::waiver_shortfall_charge::WaiverShortfallCharge;
use crate::enterprise::value_objects::calendar::{format_date, today};
use crate::enterprise::value_objects::payment_terms::add_business_days;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const UPDATE: &str = "withdrawal:update";

pub struct ApproveShortfallChargeRequest {
    pub id: Uuid,
    pub version: i64,
    pub fee_per_sack: Option<i64>,
    pub due_on: Option<NaiveDate>,
}

pub struct ApproveShortfallChargeResponse {
    pub data: WaiverShortfallCharge,
}

pub struct ApproveShortfallChargeUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub fn stale() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict(
        WAIVER_LEVELING_CHANGED.to_string(),
    ))
}

pub async fn find_charge(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
    version: i64,
) -> Result<WaiverShortfallCharge, UseCaseError> {
    let charge = repositories
        .service_contracts
        .shortfall_charge(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("waiver_shortfall_charge"))?;
    if charge.version() != version {
        return Err(stale());
    }
    Ok(charge)
}

/// ADR 0034 D15.3, Q-W12: the approval date in Brasília plus the Settings term in business days.
pub fn proposed_due_on(on: NaiveDate, term_business_days: Option<i32>) -> NaiveDate {
    add_business_days(on, term_business_days.unwrap_or(0))
}

impl ApproveShortfallChargeUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApproveShortfallChargeRequest,
    ) -> Result<ApproveShortfallChargeResponse, UseCaseError> {
        actor.require(UPDATE)?;
        let company_id = actor.company_id();
        let stored = find_charge(&self.repositories, actor, request.id, request.version).await?;
        let today = today();
        let due_on = match request.due_on {
            Some(due_on) => due_on,
            None => proposed_due_on(
                today,
                self.repositories
                    .settings
                    .get(company_id)
                    .await?
                    .shortfall_charge_term_business_days(),
            ),
        };
        let mut charge = stored.clone();
        let value = charge.approve(
            request.fee_per_sack,
            due_on,
            today,
            actor.user_id(),
            Utc::now(),
        )?;
        let mut changes = Changes::default();
        if value > 0 {
            let category =
                system_category(&self.repositories, actor, SystemCategory::DryingCleaningFee)
                    .await?;
            let name = product_name(&self.ports, company_id, charge.product_id()).await?;
            let title = generated(GeneratedTitle {
                company_id,
                kind: TitleKind::Receivable,
                partner_id: charge.partner_id(),
                description: &format!(
                    "Taxa de secagem e limpeza de {}: isenção excedida em {}",
                    name.as_deref().unwrap_or("grão"),
                    format_date(today)
                ),
                category_id: category.id(),
                origin: TitleOrigin::WaiverShortfallCharge(charge.id()),
                installments: vec![InstallmentDraft {
                    due_on,
                    amount: value,
                }],
            })?;
            charge.set_title(title.id());
            changes.titles.push(Stored::New(title));
        }
        changes.actions.push(
            action(actor, "finance.waiver_shortfall_charge.approve", &charge)
                .before(charge_json(&stored))
                .after(json!({
                    "charge": charge_json(&charge),
                    "title_id": charge.title_id(),
                    "value": value,
                })),
        );
        changes
            .service
            .shortfall_charges
            .push(Stored::Changed(charge.clone()));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(ApproveShortfallChargeResponse { data: charge })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::shortfall_charge::tests::pending;
    use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

    fn usecase(kit: &Kit) -> ApproveShortfallChargeUseCase {
        ApproveShortfallChargeUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(charge: &WaiverShortfallCharge) -> ApproveShortfallChargeRequest {
        ApproveShortfallChargeRequest {
            id: charge.id(),
            version: charge.version(),
            fee_per_sack: None,
            due_on: None,
        }
    }

    #[tokio::test]
    async fn approves_with_a_receivable_of_the_current_quantity_due_on_the_term() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(50), Some(200));
        kit.store.seed(|state| {
            let mut settings =
                crate::enterprise::entities::settings::Settings::defaults(kit.company_id);
            settings.set_shortfall_charge_term(Some(3)).unwrap();
            state.settings.push(settings);
        });

        let approved = usecase(&kit)
            .handle(&kit.member(&[UPDATE]), request(&charge))
            .await
            .unwrap()
            .data;

        assert_eq!(approved.status(), ShortfallChargeStatus::Approved);
        assert_eq!(approved.due_on(), Some(proposed_due_on(today(), Some(3))));
        let title = &kit.store.live_titles()[0];
        assert_eq!(title.amount(), 10_000);
        assert_eq!(
            title.origin(),
            TitleOrigin::WaiverShortfallCharge(charge.id())
        );
        assert_eq!(title.partner_id(), Some(kit.producer));
        assert!(title.description().contains("isenção excedida em"));
        assert_eq!(approved.title_id(), Some(title.id()));
        let state = kit.store.state();
        assert_eq!(state.shortfall_charges[0].version(), charge.version() + 1);
        assert_eq!(
            state.actions.last().unwrap().action,
            "finance.waiver_shortfall_charge.approve"
        );
    }

    #[tokio::test]
    async fn without_a_term_the_proposal_is_the_approval_date_and_a_date_may_be_given() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(1), Some(200));
        let later = today() + chrono::Duration::days(10);

        let approved = usecase(&kit)
            .handle(
                &kit.owner(),
                ApproveShortfallChargeRequest {
                    due_on: Some(later),
                    ..request(&charge)
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(approved.due_on(), Some(later));
        assert_eq!(proposed_due_on(today(), None), today());
    }

    #[test]
    fn the_proposal_skips_weekends_and_national_holidays() {
        assert_eq!(
            proposed_due_on(date("2026-12-24"), Some(1)),
            date("2026-12-28")
        );
    }

    #[tokio::test]
    async fn a_charge_without_a_fee_needs_one_and_a_due_date_before_today_is_refused() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(1), None);

        let missing = usecase(&kit).handle(&kit.owner(), request(&charge)).await;
        let past = usecase(&kit)
            .handle(
                &kit.owner(),
                ApproveShortfallChargeRequest {
                    fee_per_sack: Some(300),
                    due_on: Some(today() - chrono::Duration::days(1)),
                    ..request(&charge)
                },
            )
            .await;

        assert!(matches!(
            missing,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "fee_per_sack",
                ..
            }))
        ));
        assert!(matches!(
            past,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_on",
                ..
            }))
        ));
        let approved = usecase(&kit)
            .handle(
                &kit.owner(),
                ApproveShortfallChargeRequest {
                    fee_per_sack: Some(300),
                    ..request(&charge)
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(approved.fee_per_sack(), Some(300));
        assert_eq!(kit.store.live_titles()[0].amount(), sacks(1) * 300 / 60_000);
    }

    #[tokio::test]
    async fn a_value_of_zero_creates_no_title() {
        let kit = Kit::new();
        let charge = pending(&kit, 1, Some(1));

        usecase(&kit)
            .handle(&kit.owner(), request(&charge))
            .await
            .unwrap();

        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_a_decided_charge_another_company_and_no_permission_are_refused() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(1), Some(200));
        let other = Kit::new();

        let stale = usecase(&kit)
            .handle(
                &kit.owner(),
                ApproveShortfallChargeRequest {
                    version: charge.version() + 1,
                    ..request(&charge)
                },
            )
            .await;
        let forbidden = usecase(&kit)
            .handle(&kit.member(&["withdrawal:read"]), request(&charge))
            .await;
        let elsewhere =
            ApproveShortfallChargeUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&other.owner(), request(&charge))
                .await;
        usecase(&kit)
            .handle(&kit.owner(), request(&charge))
            .await
            .unwrap();
        let mut decided = request(&charge);
        decided.version += 1;
        let twice = usecase(&kit).handle(&kit.owner(), decided).await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(forbidden, Err(UseCaseError::Forbidden(UPDATE))));
        assert!(matches!(
            elsewhere,
            Err(UseCaseError::NotFound("waiver_shortfall_charge"))
        ));
        assert!(matches!(
            twice,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "shortfall_charge_decided",
                ..
            }))
        ));
    }
}
