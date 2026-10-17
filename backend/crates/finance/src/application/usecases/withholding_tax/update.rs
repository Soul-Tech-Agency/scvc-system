use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, label_ids, withholding_tax_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, load_labels, require_partner,
};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

#[derive(Default)]
pub struct UpdateWithholdingTaxRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub rate: Option<String>,
    pub withheld_by_default: Option<bool>,
    pub active: Option<bool>,
    pub payee_id: Option<Uuid>,
    pub due_day: Option<i16>,
}

pub struct UpdateWithholdingTaxResponse {
    pub data: WithholdingTax,
    pub labels: Labels,
}

pub struct UpdateWithholdingTaxUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateWithholdingTaxUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateWithholdingTaxRequest,
    ) -> Result<UpdateWithholdingTaxResponse, UseCaseError> {
        actor.require("withholding_tax:update")?;

        let stored = self
            .repositories
            .withholding_taxes
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withholding_tax"))?;
        let mut tax = stored.clone();
        if let Some(name) = &request.name {
            tax.rename(name)?;
        }
        if let Some(rate) = &request.rate {
            tax.set_rate(WithholdingRate::parse(rate)?);
        }
        if let Some(withheld) = request.withheld_by_default {
            tax.set_withheld_by_default(withheld);
        }
        if let Some(active) = request.active {
            tax.set_active(active);
        }
        if let Some(due_day) = request.due_day {
            tax.set_due_day(due_day)?;
        }
        if let Some(payee_id) = request.payee_id {
            tax.set_payee(payee_id);
        }

        if tax != stored {
            if tax.payee_id() != stored.payee_id() {
                require_partner(&self.ports, actor.company_id(), tax.payee_id()).await?;
            }
            if tax.name() != stored.name()
                && self
                    .repositories
                    .withholding_taxes
                    .name_taken(actor.company_id(), tax.name(), Some(tax.id()))
                    .await?
            {
                return Err(conflict("withholding_tax_name_in_use", NAME_IN_USE));
            }
            let mut subjects = vec![stored.payee_id(), tax.payee_id()];
            subjects.dedup();
            let action = ActionPerformed::new(
                actor,
                "finance.withholding_tax.update",
                "withholding_tax",
                tax.id(),
            )
            .before(withholding_tax_json(&stored))
            .after(withholding_tax_json(&tax))
            .personal_fields(["/name"])
            .subject_ids(subjects);
            let mut changes = Changes::audited(action);
            changes.withholding_taxes.push(Stored::Changed(tax.clone()));
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&tax)),
        )
        .await?;
        Ok(UpdateWithholdingTaxResponse { data: tax, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};

    #[tokio::test]
    async fn changes_only_what_the_request_names() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        let updated = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["withholding_tax:update"]),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    rate: Some("1.5".to_string()),
                    active: Some(false),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.rate().hundredths(), 150);
        assert!(!updated.is_active());
        assert_eq!(updated.name(), "Funrural");
        assert_eq!(updated.due_day(), 20);
        assert_eq!(kit.store.state().withholding_taxes, [updated]);
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some(" Funrural ".to_string()),
                    rate: Some("1.63".to_string()),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_name_of_another_tax_and_invalid_values_are_refused() {
        let kit = Kit::new();
        kit.withholding_tax("Senar", 20, true);
        let tax = kit.withholding_tax("Funrural", 163, true);
        let usecase = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        name: Some("Senar".to_string()),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "withholding_tax_name_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        due_day: Some(32),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_day",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: tax.id(),
                        payee_id: Some(Uuid::now_v7()),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_tax_of_another_company_is_not_found_and_updating_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase = UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateWithholdingTaxRequest {
                        id: foreign.id(),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["withholding_tax:read", "purchase:update"]),
                    UpdateWithholdingTaxRequest {
                        id: foreign.id(),
                        ..UpdateWithholdingTaxRequest::default()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_old_and_the_new_payee_and_marks_the_name() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        UpdateWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateWithholdingTaxRequest {
                    id: tax.id(),
                    name: Some("Funrural PF".to_string()),
                    payee_id: Some(kit.supplier),
                    ..UpdateWithholdingTaxRequest::default()
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.subject_ids, [kit.government, kit.supplier]);
        assert_typed_text_is_personal(action, &["Funrural", "Funrural PF"]);
    }
}
