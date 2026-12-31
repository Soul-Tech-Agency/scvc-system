use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FixationView, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct GetFixationRequest {
    pub id: Uuid,
}

pub struct GetFixationResponse {
    pub data: FixationView,
    pub labels: Labels,
}

pub struct GetFixationUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetFixationUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetFixationRequest,
    ) -> Result<GetFixationResponse, UseCaseError> {
        actor.require("fixation:read")?;

        let fixation = self
            .repositories
            .fixations
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("fixation"))?;
        let used_quantity = self
            .repositories
            .fixations
            .used(actor.company_id(), &[fixation.id()])
            .await?
            .get(&fixation.id())
            .copied()
            .unwrap_or(0);
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&fixation)),
        )
        .await?;

        Ok(GetFixationResponse {
            data: FixationView {
                fixation,
                used_quantity,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn gets_a_fixation_of_the_company() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let usecase = GetFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let view = usecase
            .handle(
                &kit.member(&["fixation:read"]),
                GetFixationRequest { id: fixation.id() },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(view.fixation, fixation);
        assert_eq!(view.used_quantity, 0);

        let other = Kit::new();
        assert!(matches!(
            GetFixationUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetFixationRequest { id: fixation.id() })
                .await,
            Err(UseCaseError::NotFound("fixation"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetFixationRequest { id: fixation.id() })
                .await,
            Err(UseCaseError::Forbidden("fixation:read"))
        ));
    }
}
