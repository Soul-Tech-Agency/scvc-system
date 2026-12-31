use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::with_deliveries;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;

pub struct GetInputPurchaseRequest {
    pub id: Uuid,
}

pub struct GetInputPurchaseResponse {
    pub data: InputPurchase,
    pub labels: Labels,
    pub barter_contract_id: Option<Uuid>,
    pub deliveries: Deliveries,
}

pub struct GetInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetInputPurchaseRequest,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        if !actor.has("input_receipt:create") {
            actor.require("input_purchase:read")?;
        }

        let mut purchase = self
            .repositories
            .input_purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        let (mut deliveries, ids) = with_deliveries(
            &self.repositories,
            actor,
            std::slice::from_mut(&mut purchase),
        )
        .await?;
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;

        let barter_contract_id = self
            .repositories
            .input_purchases
            .barter_contracts(actor.company_id(), &[purchase.id()])
            .await?
            .remove(&purchase.id());
        Ok(GetInputPurchaseResponse {
            barter_contract_id,
            deliveries: deliveries.remove(&purchase.id()).unwrap_or_default(),
            data: purchase,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};

    #[tokio::test]
    async fn gets_an_input_purchase_of_the_company() {
        let kit = Kit::new();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 100).unwrap()],
        })
        .unwrap();
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        let usecase = GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["input_purchase:read"]),
                GetInputPurchaseRequest { id: purchase.id() },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.partner(kit.supplier), Some("Posto Estrada"));
        assert_eq!(
            response
                .labels
                .product(kit.diesel.id)
                .map(|product| product.unit.as_str()),
            Some("liter")
        );

        let other = Kit::new();
        for stranger in [other.owner(), other.member(&["input_receipt:create"])] {
            assert!(matches!(
                GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(&stranger, GetInputPurchaseRequest { id: purchase.id() })
                    .await,
                Err(UseCaseError::NotFound("input_purchase"))
            ));
        }
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    GetInputPurchaseRequest { id: purchase.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("input_purchase:read"))
        ));
    }
}
