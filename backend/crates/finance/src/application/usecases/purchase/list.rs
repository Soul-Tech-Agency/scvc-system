use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::purchase_repository::PurchaseFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListPurchasesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub producer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub contract_id: Option<Uuid>,
}

pub struct ListPurchasesResponse {
    pub data: Vec<Purchase>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListPurchasesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListPurchasesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPurchasesRequest,
    ) -> Result<ListPurchasesResponse, UseCaseError> {
        actor.require("purchase:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = PurchaseFilter {
            producer_id: request.producer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            contract_id: request.contract_id,
        };

        let purchases = self
            .repositories
            .purchases
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, purchases.items.iter()),
        )
        .await?;

        Ok(ListPurchasesResponse {
            meta: PageMeta::new(&page, purchases.total),
            data: purchases.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;

    fn request() -> ListPurchasesRequest {
        ListPurchasesRequest {
            page: None,
            per_page: None,
            producer_id: None,
            product_id: None,
            harvest_id: None,
            status: None,
            from: None,
            to: None,
            contract_id: None,
        }
    }

    fn seed(kit: &Kit, purchased_on: &str) -> Purchase {
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date(purchased_on),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    #[tokio::test]
    async fn lists_the_latest_first_and_filters_by_status_and_period() {
        let kit = Kit::new();
        let older = seed(&kit, "2026-03-01");
        let newer = seed(&kit, "2026-03-10");
        let usecase = ListPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let all = usecase
            .handle(&kit.member(&["purchase:read"]), request())
            .await
            .unwrap();
        let march_first = usecase
            .handle(
                &kit.owner(),
                ListPurchasesRequest {
                    status: Some("pending".to_string()),
                    to: Some(date("2026-03-05")),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.data, [newer, older.clone()]);
        assert_eq!(march_first.data, [older]);
    }

    #[tokio::test]
    async fn requires_purchase_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&[]), request())
                .await,
            Err(UseCaseError::Forbidden("purchase:read"))
        ));
    }
}
