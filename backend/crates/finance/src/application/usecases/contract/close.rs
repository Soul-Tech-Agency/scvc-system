use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct CloseContractRequest {
    pub id: Uuid,
}

pub struct CloseContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct CloseContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl CloseContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseContractRequest,
    ) -> Result<CloseContractResponse, UseCaseError> {
        actor.require("contract:update")?;

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let mut contract = stored.clone();
        contract.close();
        if contract != stored {
            let broker_ids: Vec<Uuid> = self
                .repositories
                .brokerages
                .current_of(actor.company_id(), &[contract.id()])
                .await?
                .iter()
                .map(|brokerage| brokerage.broker_id())
                .collect();
            let action =
                ActionPerformed::new(actor, "finance.contract.close", "contract", contract.id())
                    .before(contract_json(&stored))
                    .after(contract_json(&contract))
                    .personal_fields(["/notes"])
                    .subject_ids(std::iter::once(contract.partner_id()).chain(broker_ids));
            let mut changes = Changes::audited(action);
            changes.contracts.push(Stored::Changed(contract.clone()));
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let mut data = view(&self.repositories, actor.company_id(), contract).await?;
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(CloseContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn closes_a_contract_once() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let closed = usecase
            .handle(
                &kit.member(&["contract:update"]),
                CloseContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data
            .contract;
        usecase
            .handle(&kit.owner(), CloseContractRequest { id: contract.id() })
            .await
            .unwrap();

        assert!(closed.closed_at().is_some());
        assert_eq!(kit.store.action_names(), ["finance.contract.close"]);
    }

    #[tokio::test]
    async fn requires_contract_update() {
        let kit = Kit::new();

        assert!(matches!(
            CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:read"]),
                    CloseContractRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("contract:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_before_and_after_and_names_the_counterparty() {
        let kit = Kit::new();
        let contract = kit.noted(
            kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), CloseContractRequest { id: contract.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Entrega na balsa"]);
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn closing_a_brokered_contract_keeps_its_brokerage_and_names_the_broker() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::Fixed(50_000), None);
        let usecase = CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let without = usecase
            .handle(
                &kit.member(&["contract:update"]),
                CloseContractRequest { id: contract.id() },
            )
            .await
            .unwrap();
        let with = usecase
            .handle(
                &kit.member(&["contract:update", "commission:read"]),
                CloseContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        assert!(without.data.contract.closed_at().is_some());
        assert_eq!(without.data.brokerage.unwrap().id(), brokerage.id());
        assert!(without.data.owed.is_none());
        assert_eq!(with.data.owed.unwrap().commissions_total, 50_000);
        assert!(kit.brokerages()[0].is_current());
        let action = &kit.store.actions()[0];
        assert!(action.subject_ids.contains(&kit.broker));
        assert!(action.subject_ids.contains(&kit.buyer));
    }
}
