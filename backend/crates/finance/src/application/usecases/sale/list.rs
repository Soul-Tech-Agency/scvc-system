use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::period::DatePeriod;

fn unallocated_filter(unallocated: Option<&str>) -> Result<Option<bool>, DomainError> {
    match unallocated.filter(|unallocated| !unallocated.is_empty()) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "unallocated",
            message: "Filtro de saldo não alocado inválido: use true ou false.".to_string(),
        }),
    }
}

pub struct ListSalesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub buyer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub contract_id: Option<Uuid>,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
    pub unallocated: Option<String>,
}

pub struct ListSalesResponse {
    pub data: Vec<Sale>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListSalesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListSalesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSalesRequest,
    ) -> Result<ListSalesResponse, UseCaseError> {
        actor.require("sale:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = SaleFilter {
            buyer_id: request.buyer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            contract_id: request.contract_id,
            ticket_id: request.ticket_id,
            movement_id: request.movement_id,
            unallocated: unallocated_filter(request.unallocated.as_deref())?,
        };

        let sales = self
            .repositories
            .sales
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, sales.items.iter()),
        )
        .await?;

        Ok(ListSalesResponse {
            meta: PageMeta::new(&page, sales.total),
            data: sales.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request() -> ListSalesRequest {
        ListSalesRequest {
            page: None,
            per_page: None,
            buyer_id: None,
            product_id: None,
            harvest_id: None,
            status: None,
            from: None,
            to: None,
            contract_id: None,
            ticket_id: None,
            movement_id: None,
            unallocated: None,
        }
    }

    #[tokio::test]
    async fn the_unallocated_filter_keeps_the_sales_with_a_remainder_that_are_not_canceled() {
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let waiting = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let mut allocated = kit.sale(kit.buyer, 100, "2026-03-11T15:00:00Z");
        allocated
            .price_by_fixed_contract(contract.id(), 6_500, None)
            .unwrap();
        kit.store_sale(&allocated);
        let mut canceled = kit.sale(kit.buyer, 100, "2026-03-12T15:00:00Z");
        canceled.cancel().unwrap();
        kit.store_sale(&canceled);
        let usecase = ListSalesUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let ids = |unallocated: &str| {
            let usecase = &usecase;
            let request = ListSalesRequest {
                unallocated: Some(unallocated.to_string()),
                ..request()
            };
            let owner = kit.owner();
            async move {
                usecase
                    .handle(&owner, request)
                    .await
                    .map(|response| response.data.iter().map(Sale::id).collect::<Vec<_>>())
            }
        };

        assert_eq!(ids("true").await.unwrap(), [waiting.id()]);
        assert_eq!(ids("false").await.unwrap(), [canceled.id(), allocated.id()]);
        assert!(matches!(
            ids("yes").await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "unallocated",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn filters_by_the_movement_and_the_buyer() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.sale(kit.producer, 100, "2026-03-11T15:00:00Z");
        let usecase = ListSalesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let by_movement = usecase
            .handle(
                &kit.member(&["sale:read"]),
                ListSalesRequest {
                    movement_id: Some(sale.movement_id()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let by_buyer = usecase
            .handle(
                &kit.owner(),
                ListSalesRequest {
                    buyer_id: Some(kit.buyer),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(by_movement.data, std::slice::from_ref(&sale));
        assert_eq!(by_buyer.data, [sale]);
    }

    #[tokio::test]
    async fn requires_sale_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListSalesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&[]), request())
                .await,
            Err(UseCaseError::Forbidden("sale:read"))
        ));
    }

    #[tokio::test]
    async fn the_commissions_of_the_sales_show_only_to_a_caller_with_commission_read() {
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
            },
        )
        .unwrap()
        .unwrap();
        kit.store
            .seed(|state| state.commissions.push(commission.clone()));
        let usecase = ListSalesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let without = usecase
            .handle(&kit.member(&["sale:read"]), request())
            .await
            .unwrap();
        let with = usecase
            .handle(&kit.member(&["sale:read", "commission:read"]), request())
            .await
            .unwrap();

        assert!(without.labels.commission_of(sale.id()).is_none());
        assert_eq!(
            with.labels.commission_of(sale.id()).map(Commission::id),
            Some(commission.id())
        );
    }
}
