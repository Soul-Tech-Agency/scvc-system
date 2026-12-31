use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::sale::Sale;

pub struct GetSaleRequest {
    pub id: Uuid,
}

pub struct GetSaleResponse {
    pub data: Sale,
    pub labels: Labels,
}

pub struct GetSaleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetSaleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSaleRequest,
    ) -> Result<GetSaleResponse, UseCaseError> {
        actor.require("sale:read")?;

        let sale = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&sale)),
        )
        .await?;

        Ok(GetSaleResponse { data: sale, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_sale_of_the_company_with_its_buyer_name() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let usecase = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["sale:read"]),
                GetSaleRequest { id: sale.id() },
            )
            .await
            .unwrap();
        assert_eq!(
            response.labels.partner(kit.buyer),
            Some("Cerealista Boa Safra")
        );

        let other = Kit::new();
        assert!(matches!(
            GetSaleUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::NotFound("sale"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::Forbidden("sale:read"))
        ));
    }

    #[tokio::test]
    async fn the_commission_of_a_sale_shows_only_to_a_caller_with_commission_read() {
        use crate::enterprise::entities::commission::{Commission, Delivery};
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
        let commission = Commission::on_delivery(
            &brokerage,
            &Delivery {
                origin: CommissionOrigin::Sale(sale.id()),
                date: sale.sold_on(),
                quantity: sale.quantity(),
                gross: None,
                alternate: None,
                withheld: 0,
                load: None,
            },
        )
        .unwrap()
        .unwrap();
        kit.store
            .seed(|state| state.commissions.push(commission.clone()));
        let usecase = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let id = sale.id();
        let read = |actor: shared_kernel::Actor| {
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&actor, GetSaleRequest { id })
                    .await
                    .unwrap()
                    .labels
                    .commission_of(id)
                    .map(|found| found.id())
            }
        };

        assert_eq!(read(kit.member(&["sale:read"])).await, None);
        assert_eq!(
            read(kit.member(&["sale:read", "commission:read"])).await,
            Some(commission.id())
        );
        assert_eq!(read(kit.owner()).await, Some(commission.id()));
    }
}
