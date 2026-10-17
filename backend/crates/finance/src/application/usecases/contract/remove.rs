use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, view};
use super::{contract_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::contract_link::ContractLink;

pub struct RemoveContractRequest {
    pub id: Uuid,
}

pub struct RemoveContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct RemoveContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RemoveContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractRequest,
    ) -> Result<RemoveContractResponse, UseCaseError> {
        actor.require("contract:delete")?;

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        if self
            .repositories
            .contracts
            .in_use(actor.company_id(), stored.id())
            .await?
        {
            return Err(rule(
                "contract_in_use",
                "O contrato já tem compras, vendas ou fixações e não pode ser removido.",
            ));
        }
        let current = view(&self.repositories, actor.company_id(), stored.clone()).await?;
        let links = self
            .repositories
            .links
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let mut contract = stored.clone();
        contract.remove();

        let action =
            ActionPerformed::new(actor, "finance.contract.remove", "contract", contract.id())
                .before(contract_json(&stored))
                .after(json!({
                    "contract": contract_json(&contract),
                    "removed_link_ids": links.iter().map(ContractLink::id).collect::<Vec<_>>(),
                }))
                .personal_fields(["/notes", "/contract/notes"])
                .subject_ids([contract.partner_id()]);
        let mut changes = Changes::audited(action);
        changes.contracts.push(Stored::Changed(contract.clone()));
        changes.deleted_links = links;
        self.repositories.unit_of_work.commit(changes).await?;

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&contract)),
        )
        .await?;
        Ok(RemoveContractResponse {
            data: ContractView {
                contract,
                figures: current.figures,
                quality_items: current.quality_items,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, personal_values, sacks,
    };
    use crate::enterprise::entities::fixation::Fixation;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn removes_a_contract_and_its_links() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        kit.store.seed(|state| state.links.push(link));

        let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:delete"]),
                RemoveContractRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data
            .contract;

        assert!(removed.is_removed());
        assert!(kit.store.state().links.is_empty());
    }

    #[tokio::test]
    async fn keeps_a_contract_with_fixations() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixation = Fixation::new(
            kit.company_id,
            sale.id(),
            sacks(1),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store.seed(|state| state.fixations.push(fixation));

        assert!(matches!(
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_contract_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:update"]),
                    RemoveContractRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("contract:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_before_and_after_as_personal() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/notes", "/contract/notes"]);
        assert_eq!(personal_values(action).len(), 2);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_in_both_places_where_it_carries_them() {
        let kit = Kit::new();
        let sale = kit.noted(
            kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["notes"], "Entrega na balsa");
        assert_eq!(
            action.after.as_ref().unwrap()["contract"]["notes"],
            "Entrega na balsa"
        );
        assert_typed_text_is_personal(action, &["Entrega na balsa"]);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }
}
