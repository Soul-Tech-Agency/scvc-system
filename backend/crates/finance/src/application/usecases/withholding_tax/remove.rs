use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::withholding_tax_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::withholding::required_reason;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::withholding_tax::WithholdingTax;

pub struct RemoveWithholdingTaxRequest {
    pub id: Uuid,
    pub reason: Option<String>,
}

pub struct RemoveWithholdingTaxResponse {
    pub data: WithholdingTax,
}

pub struct RemoveWithholdingTaxUseCase {
    repositories: Repositories,
}

impl RemoveWithholdingTaxUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveWithholdingTaxRequest,
    ) -> Result<RemoveWithholdingTaxResponse, UseCaseError> {
        actor.require("withholding_tax:delete")?;

        let stored = self
            .repositories
            .withholding_taxes
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withholding_tax"))?;
        if self
            .repositories
            .withholding_taxes
            .in_use(actor.company_id(), stored.id())
            .await?
        {
            return Err(rule(
                "withholding_tax_in_use",
                "Este imposto já foi retido em compras. Desative-o em vez de removê-lo.",
            ));
        }
        let reason = required_reason(
            "reason",
            "Diga por que o imposto está sendo removido.",
            request.reason.as_deref(),
        )?;
        let mut tax = stored.clone();
        tax.remove();

        let mut after = withholding_tax_json(&tax);
        after["removal_reason"] = reason.as_str().into();
        let action = ActionPerformed::new(
            actor,
            "finance.withholding_tax.remove",
            "withholding_tax",
            tax.id(),
        )
        .before(withholding_tax_json(&stored))
        .after(after)
        .personal_fields(["/name", "/removal_reason"])
        .subject_ids([tax.payee_id()]);
        let mut changes = Changes::audited(action);
        changes.withholding_taxes.push(Stored::Changed(tax.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveWithholdingTaxResponse { data: tax })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date, sacks};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};

    fn removal(tax: &WithholdingTax, reason: Option<&str>) -> RemoveWithholdingTaxRequest {
        RemoveWithholdingTaxRequest {
            id: tax.id(),
            reason: reason.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn removes_a_tax_never_withheld_and_the_producer_settings_for_it() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Senar", 20, true);
        let kept = kit.withholding_tax("Funrural", 163, true);
        kit.producer_setting(&tax, false);
        kit.producer_setting(&kept, false);

        let removed = RemoveWithholdingTaxUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["withholding_tax:delete"]),
                removal(&tax, Some(" Cadastrado em dobro ")),
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        let state = kit.store.state();
        assert!(
            state
                .withholding_taxes
                .iter()
                .any(WithholdingTax::is_removed)
        );
        assert_eq!(state.producer_withholdings.len(), 1);
        assert_eq!(state.producer_withholdings[0].tax_id(), kept.id());
        drop(state);
        let action = kit.store.actions().pop().unwrap();
        assert_typed_text_is_personal(&action, &["Senar", "Cadastrado em dobro"]);
        assert_eq!(
            action.after.unwrap()["removal_reason"],
            "Cadastrado em dobro"
        );
    }

    #[tokio::test]
    async fn a_tax_is_removed_only_with_a_reason() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Senar", 20, true);

        for reason in [None, Some("  "), Some("em dobro")] {
            assert!(matches!(
                RemoveWithholdingTaxUseCase::new(kit.repositories.clone())
                    .handle(&kit.owner(), removal(&tax, reason))
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_tax_some_purchase_withheld_is_refused() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase.withhold(std::slice::from_ref(&tax)).unwrap();
        kit.store.seed(|state| state.purchases.push(purchase));

        assert!(matches!(
            RemoveWithholdingTaxUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), removal(&tax, None))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "withholding_tax_in_use",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_tax_of_another_company_is_not_found_and_removing_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase = RemoveWithholdingTaxUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase.handle(&kit.owner(), removal(&foreign, None)).await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["withholding_tax:update"]),
                    removal(&foreign, None)
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:delete"))
        ));
        assert!(!other.store.state().withholding_taxes[0].is_removed());
    }
}
