use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::fixation_json;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::title::title_has_settlements;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RemoveFixationRequest {
    pub id: Uuid,
    /// Why, 10 to 200 characters; the screen always sends it.
    pub reason: Option<String>,
}

pub struct RemoveFixationResponse {
    pub data: Fixation,
}

pub struct RemoveFixationUseCase {
    repositories: Repositories,
}

impl RemoveFixationUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveFixationRequest,
    ) -> Result<RemoveFixationResponse, UseCaseError> {
        actor.require("fixation:delete")?;
        let reason = request
            .reason
            .as_deref()
            .map(ReopenReason::parse)
            .transpose()?;

        let fixation = self
            .repositories
            .fixations
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("fixation"))?;
        let used = self
            .repositories
            .fixations
            .used(actor.company_id(), &[fixation.id()])
            .await?
            .get(&fixation.id())
            .copied()
            .unwrap_or(0);
        if used > 0 {
            return Err(rule(
                "fixation_in_use",
                "Esta fixação já precificou vendas e não pode ser apagada.",
            ));
        }
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Fixation(fixation.id()),
        )
        .await?;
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
        if let Some(title) = &title
            && self
                .repositories
                .settlements
                .has_offset_history(actor.company_id(), title.id())
                .await?
        {
            return Err(crate::application::usecases::title::purge::title_has_offset_history());
        }
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), fixation.contract_id())
            .await?;

        let mut changes = Changes::audited(
            ActionPerformed::new(actor, "finance.fixation.remove", "fixation", fixation.id())
                .before(json!({
                    "fixation": fixation_json(&fixation),
                    "title_id": title.as_ref().map(|title| title.id()),
                }))
                .after(json!({ "reason": reason.as_ref().map(ReopenReason::as_str) }))
                .personal_fields(["/reason"])
                .subject_ids(contract.as_ref().map(Contract::partner_id)),
        );
        if let Some(title) = &title {
            crate::application::usecases::title::purge::audit_purged_links(
                &self.repositories,
                actor,
                title,
                &mut changes,
            )
            .await?;
            crate::application::usecases::shareholder::audit_purged_marks(
                &self.repositories,
                actor,
                title,
                &mut changes,
            )
            .await?;
        }
        changes.purged_titles.extend(title);
        changes
            .periods
            .push(PeriodTouch::month(actor.company_id(), fixation.fixed_on()));
        changes.deleted_fixations.push(fixation.clone());
        changes.touched_contracts.extend(contract);
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(crate::application::usecases::shareholder::purge_refusal)?;

        Ok(RemoveFixationResponse { data: fixation })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn contract(kit: &Kit) -> crate::enterprise::entities::contract::Contract {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        )
    }

    #[tokio::test]
    async fn a_fixation_of_a_closed_month_is_not_deleted() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            RemoveFixationUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    RemoveFixationRequest {
                        id: fixation.id(),
                        reason: None,
                    },
                )
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert_eq!(kit.store.state().fixations.len(), 1);
    }

    #[tokio::test]
    async fn deletes_a_fixation_that_priced_nothing() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["fixation:delete"]),
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None,
                },
            )
            .await
            .unwrap();

        assert!(kit.store.state().fixations.is_empty());
    }

    #[tokio::test]
    async fn a_removal_audits_the_buyer_as_subject() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None,
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let removal = actions
            .iter()
            .find(|action| action.action == "finance.fixation.remove")
            .unwrap();
        assert_eq!(removal.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn a_fixation_a_sale_uses_is_kept() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let sale = kit.sale(kit.buyer, 50, "2026-03-11T15:00:00Z");
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                },
            )
            .await
            .unwrap();

        assert!(matches!(
            RemoveFixationUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    RemoveFixationRequest {
                        id: fixation.id(),
                        reason: None,
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fixation_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_removal_keeps_why_as_personal_data() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: Some("Preço digitado errado.".to_string()),
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let removal = actions
            .iter()
            .find(|action| action.action == "finance.fixation.remove")
            .unwrap();
        assert_eq!(
            removal.after,
            Some(serde_json::json!({ "reason": "Preço digitado errado." }))
        );
        assert_eq!(removal.personal_fields, ["/reason"]);
    }

    #[tokio::test]
    async fn requires_fixation_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveFixationUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["fixation:create"]),
                    RemoveFixationRequest {
                        id: Uuid::now_v7(),
                        reason: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("fixation:delete"))
        ));
    }
}
