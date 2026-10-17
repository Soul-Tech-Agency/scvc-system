use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::settings_json;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::repositories::traits::withholding_tax_repository::ProducerTax;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, invalid, load_labels, require_partner,
};
use crate::enterprise::entities::producer_withholding::ProducerWithholding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProducerWithholdingInput {
    pub tax_id: Uuid,
    pub withheld: Option<bool>,
}

pub struct UpdateProducerWithholdingsRequest {
    pub producer_id: Uuid,
    pub taxes: Vec<ProducerWithholdingInput>,
}

pub struct UpdateProducerWithholdingsResponse {
    pub data: Vec<ProducerTax>,
    pub producer_id: Uuid,
    pub labels: Labels,
}

pub struct UpdateProducerWithholdingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateProducerWithholdingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProducerWithholdingsRequest,
    ) -> Result<UpdateProducerWithholdingsResponse, UseCaseError> {
        actor.require("withholding_tax:update")?;
        let mut ids: Vec<Uuid> = request.taxes.iter().map(|input| input.tax_id).collect();
        ids.sort();
        ids.dedup();
        if ids.len() != request.taxes.len() {
            return Err(invalid(
                "taxes",
                "Um imposto foi informado mais de uma vez.",
            ));
        }
        require_partner(&self.ports, actor.company_id(), request.producer_id).await?;

        let stored = self
            .repositories
            .withholding_taxes
            .of_producer(actor.company_id(), request.producer_id)
            .await?;
        let mut taxes = stored.clone();
        let mut changes = Changes::default();
        for input in &request.taxes {
            let producer_tax = taxes
                .iter_mut()
                .find(|producer_tax| producer_tax.tax.id() == input.tax_id)
                .ok_or(UseCaseError::NotFound("withholding_tax"))?;
            if producer_tax.setting == input.withheld {
                continue;
            }
            producer_tax.setting = input.withheld;
            let setting = ProducerWithholding::new(
                actor.company_id(),
                request.producer_id,
                input.tax_id,
                input.withheld.unwrap_or_default(),
            );
            match input.withheld {
                Some(_) => changes.producer_withholdings.push(setting),
                None => changes.cleared_producer_withholdings.push(setting),
            }
        }

        if taxes != stored {
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.producer_withholding.update",
                    "producer_withholding",
                    request.producer_id,
                )
                .before(settings_json(request.producer_id, &stored))
                .after(settings_json(request.producer_id, &taxes))
                .subject_ids([request.producer_id]),
            );
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: vec![request.producer_id],
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(UpdateProducerWithholdingsResponse {
            data: taxes,
            producer_id: request.producer_id,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn input(tax_id: Uuid, withheld: Option<bool>) -> ProducerWithholdingInput {
        ProducerWithholdingInput { tax_id, withheld }
    }

    #[tokio::test]
    async fn sets_and_clears_the_producer_settings() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, false);
        kit.producer_setting(&senar, true);

        let response =
            UpdateProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withholding_tax:update"]),
                    UpdateProducerWithholdingsRequest {
                        producer_id: kit.producer,
                        taxes: vec![input(funrural.id(), Some(false)), input(senar.id(), None)],
                    },
                )
                .await
                .unwrap();

        let settings: Vec<Option<bool>> = response
            .data
            .iter()
            .map(|producer_tax| producer_tax.setting)
            .collect();
        assert_eq!(settings, [Some(false), None]);
        let state = kit.store.state();
        assert_eq!(state.producer_withholdings.len(), 1);
        assert_eq!(state.producer_withholdings[0].tax_id(), funrural.id());
        assert!(!state.producer_withholdings[0].withheld());
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        kit.producer_setting(&funrural, false);

        UpdateProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateProducerWithholdingsRequest {
                    producer_id: kit.producer,
                    taxes: vec![input(funrural.id(), Some(false))],
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn an_unknown_or_foreign_tax_is_not_found_and_a_repeated_one_is_invalid() {
        let kit = Kit::new();
        let other = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase =
            UpdateProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateProducerWithholdingsRequest {
                        producer_id: kit.producer,
                        taxes: vec![input(foreign.id(), Some(false))],
                    }
                )
                .await,
            Err(UseCaseError::NotFound("withholding_tax"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateProducerWithholdingsRequest {
                        producer_id: kit.producer,
                        taxes: vec![
                            input(funrural.id(), Some(false)),
                            input(funrural.id(), None)
                        ],
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "taxes",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateProducerWithholdingsRequest {
                        producer_id: other.producer,
                        taxes: vec![],
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_withholding_tax_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withholding_tax:read", "purchase:update"]),
                    UpdateProducerWithholdingsRequest {
                        producer_id: kit.producer,
                        taxes: vec![],
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_carries_no_name() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);

        UpdateProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateProducerWithholdingsRequest {
                    producer_id: kit.producer,
                    taxes: vec![input(funrural.id(), Some(false))],
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.producer_withholding.update");
        assert_eq!(action.subject_ids, [kit.producer]);
        assert!(action.personal_fields.is_empty());
        assert!(
            !action
                .after
                .as_ref()
                .unwrap()
                .to_string()
                .contains("Funrural")
        );
    }
}
