use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{FixationView, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::fixation::Fixation;

pub struct ListFixationsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub contract_id: Option<Uuid>,
}

pub struct ListFixationsResponse {
    pub data: Vec<FixationView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListFixationsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListFixationsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListFixationsRequest,
    ) -> Result<ListFixationsResponse, UseCaseError> {
        actor.require("fixation:read")?;
        let page = page(request.page, request.per_page)?;

        let fixations = self
            .repositories
            .fixations
            .list(actor.company_id(), request.contract_id, &page)
            .await?;
        let ids: Vec<Uuid> = fixations.items.iter().map(Fixation::id).collect();
        let used = if ids.is_empty() {
            Default::default()
        } else {
            self.repositories
                .fixations
                .used(actor.company_id(), &ids)
                .await?
        };
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, fixations.items.iter()),
        )
        .await?;

        Ok(ListFixationsResponse {
            meta: PageMeta::new(&page, fixations.total),
            data: fixations
                .items
                .into_iter()
                .map(|fixation| FixationView {
                    used_quantity: used.get(&fixation.id()).copied().unwrap_or(0),
                    fixation,
                })
                .collect(),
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
    async fn lists_the_fixations_of_a_contract_latest_first() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let other = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let first = kit.fixation(&contract, 100, 13_000, "2026-03-01");
        let second = kit.fixation(&contract, 100, 13_100, "2026-03-10");
        kit.fixation(&other, 100, 13_000, "2026-03-10");

        let response = ListFixationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["fixation:read"]),
                ListFixationsRequest {
                    page: None,
                    per_page: None,
                    contract_id: Some(contract.id()),
                },
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = response
            .data
            .iter()
            .map(|view| view.fixation.id())
            .collect();
        assert_eq!(ids, [second.id(), first.id()]);
    }

    #[tokio::test]
    async fn requires_fixation_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListFixationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&[]),
                    ListFixationsRequest {
                        page: None,
                        per_page: None,
                        contract_id: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("fixation:read"))
        ));
    }
}
