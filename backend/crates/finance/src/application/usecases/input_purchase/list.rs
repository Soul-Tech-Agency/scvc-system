use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{INPUT_RECEIPT_ACTIVE, with_deliveries};
use crate::application::repositories::traits::input_purchase_repository::InputPurchaseFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListInputPurchasesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub supplier_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub in_barter: Option<bool>,
    pub pending_delivery: Option<bool>,
}

pub struct ListInputPurchasesResponse {
    pub data: Vec<InputPurchase>,
    pub meta: PageMeta,
    pub labels: Labels,
    pub barter_contracts: HashMap<Uuid, Uuid>,
    pub deliveries: HashMap<Uuid, Deliveries>,
}

pub struct ListInputPurchasesUseCase {
    repositories: Repositories,
    ports: Ports,
    receipts: bool,
}

impl ListInputPurchasesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            receipts: INPUT_RECEIPT_ACTIVE,
        }
    }

    /// Whether who only receives the goods reads the purchases too.
    pub fn with_receipts(self, receipts: bool) -> Self {
        Self { receipts, ..self }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListInputPurchasesRequest,
    ) -> Result<ListInputPurchasesResponse, UseCaseError> {
        let receives = self.receipts && actor.has("input_receipt:create");
        if request.in_barter.is_some() || !receives {
            actor.require("input_purchase:read")?;
        }
        let page = page(request.page, request.per_page)?;
        let filter = InputPurchaseFilter {
            supplier_id: request.supplier_id,
            product_id: request.product_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            in_barter: request.in_barter,
            pending_delivery: request.pending_delivery,
            ..InputPurchaseFilter::default()
        };

        let mut purchases = self
            .repositories
            .input_purchases
            .list(actor.company_id(), &filter, &page)
            .await?;
        let (deliveries, ids) =
            with_deliveries(&self.repositories, actor, &mut purchases.items).await?;
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;

        let ids: Vec<Uuid> = purchases.items.iter().map(InputPurchase::id).collect();
        let barter_contracts = self
            .repositories
            .input_purchases
            .barter_contracts(actor.company_id(), &ids)
            .await?;
        Ok(ListInputPurchasesResponse {
            barter_contracts,
            deliveries,
            meta: PageMeta::new(&page, purchases.total),
            data: purchases.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};

    fn request() -> ListInputPurchasesRequest {
        ListInputPurchasesRequest {
            page: None,
            per_page: None,
            supplier_id: None,
            product_id: None,
            status: None,
            from: None,
            to: None,
            in_barter: None,
            pending_delivery: None,
        }
    }

    #[tokio::test]
    async fn filters_by_product_of_any_item() {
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
        let usecase = ListInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let diesel = usecase
            .handle(
                &kit.member(&["input_purchase:read"]),
                ListInputPurchasesRequest {
                    product_id: Some(kit.diesel.id),
                    ..request()
                },
            )
            .await
            .unwrap();
        let other = usecase
            .handle(
                &kit.owner(),
                ListInputPurchasesRequest {
                    product_id: Some(kit.corn.id),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(diesel.data, [purchase]);
        assert!(other.data.is_empty());

        for (reader, found) in [(&kit, 1), (&Kit::new(), 0)] {
            let listed =
                ListInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .with_receipts(true)
                    .handle(&reader.member(&["input_receipt:create"]), request())
                    .await
                    .unwrap();
            assert_eq!(listed.data.len(), found);
        }
    }

    #[tokio::test]
    async fn who_only_receives_does_not_learn_what_is_in_a_barter() {
        let kit = Kit::new();
        let usecase = ListInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .with_receipts(true);
        let receiver = kit.member(&["input_receipt:create"]);

        assert!(usecase.handle(&receiver, request()).await.is_ok());
        for in_barter in [Some(true), Some(false)] {
            assert!(matches!(
                usecase
                    .handle(
                        &receiver,
                        ListInputPurchasesRequest {
                            in_barter,
                            ..request()
                        },
                    )
                    .await,
                Err(UseCaseError::Forbidden("input_purchase:read"))
            ));
        }
    }

    #[tokio::test]
    async fn requires_input_purchase_read() {
        let kit = Kit::new();

        for granted in [&[] as &[&str], &["input_receipt:create"]] {
            assert!(matches!(
                ListInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(&kit.member(granted), request())
                    .await,
                Err(UseCaseError::Forbidden("input_purchase:read"))
            ));
        }
    }
}
