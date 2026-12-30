use chrono::Duration;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::input_purchase_repository::InputPurchaseFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::period::DatePeriod;

const DAYS: i64 = 120;
const LISTED: u32 = 10;
const WRITES: [&str; 4] = [
    "title:create",
    "title:update",
    "transaction:create",
    "transaction:update",
];

pub struct AlikeInputPurchasesRequest {
    pub supplier_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
}

#[derive(Default)]
pub struct AlikeInputPurchasesResponse {
    pub total: i64,
    pub data: Vec<InputPurchase>,
    pub labels: Labels,
}

/// The purchases that may already count what an expense linked to a talhão pays.
pub struct AlikeInputPurchasesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl AlikeInputPurchasesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AlikeInputPurchasesRequest,
    ) -> Result<AlikeInputPurchasesResponse, UseCaseError> {
        if !WRITES.iter().any(|permission| actor.has(permission)) {
            return Err(UseCaseError::Forbidden(WRITES[0]));
        }
        if request.supplier_id.is_none() && request.category_id.is_none() {
            return Ok(AlikeInputPurchasesResponse::default());
        }
        let filter = InputPurchaseFilter {
            alike_supplier_id: request.supplier_id,
            alike_category_id: request.category_id,
            status: Some(InputPurchaseStatus::Registered),
            period: DatePeriod::new(Some(today() - Duration::days(DAYS)), None)?,
            ..InputPurchaseFilter::default()
        };
        let purchases = self
            .repositories
            .input_purchases
            .list(actor.company_id(), &filter, &page(None, Some(LISTED))?)
            .await?;
        if !actor.has("input_purchase:read") {
            return Ok(AlikeInputPurchasesResponse {
                total: purchases.total.min(1),
                ..AlikeInputPurchasesResponse::default()
            });
        }
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(purchases.items.iter()),
        )
        .await?;
        Ok(AlikeInputPurchasesResponse {
            total: purchases.total,
            data: purchases.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};

    fn purchase(kit: &Kit, supplier_id: Uuid, category: &str, days_ago: i64) -> InputPurchase {
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id,
            invoice_number: None,
            purchased_on: today() - Duration::days(days_ago),
            category_id: kit.category(category).id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 100).unwrap()],
        })
        .unwrap();
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        purchase
    }

    async fn alike(
        kit: &Kit,
        granted: &[&str],
        supplier_id: Option<Uuid>,
        category_id: Option<Uuid>,
    ) -> Result<(i64, Vec<Uuid>), UseCaseError> {
        AlikeInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(granted),
                AlikeInputPurchasesRequest {
                    supplier_id,
                    category_id,
                },
            )
            .await
            .map(|response| {
                let ids = response.data.iter().map(InputPurchase::id).collect();
                (response.total, ids)
            })
    }

    const CLERK: &[&str] = &["title:create", "input_purchase:read"];

    #[tokio::test]
    async fn finds_the_same_supplier_or_category_of_the_last_120_days() {
        let kit = Kit::new();
        let fuel = kit.category("Combustível").id();
        let same_supplier = purchase(&kit, kit.supplier, "Energia", 1).id();
        let same_category = purchase(&kit, kit.carrier, "Combustível", 120).id();
        purchase(&kit, kit.carrier, "Energia", 2);
        purchase(&kit, kit.supplier, "Combustível", 121);

        assert_eq!(
            alike(&kit, CLERK, Some(kit.supplier), Some(fuel))
                .await
                .unwrap(),
            (2, vec![same_supplier, same_category])
        );
        assert_eq!(
            alike(&kit, CLERK, None, Some(fuel)).await.unwrap(),
            (1, vec![same_category])
        );
        assert_eq!(alike(&kit, CLERK, None, None).await.unwrap(), (0, vec![]));
    }

    #[tokio::test]
    async fn tells_only_whether_there_is_one_to_who_may_not_read_purchases() {
        let kit = Kit::new();
        assert_eq!(
            alike(&kit, &["transaction:create"], Some(kit.supplier), None)
                .await
                .unwrap(),
            (0, vec![])
        );
        for days_ago in 1..=3 {
            purchase(&kit, kit.supplier, "Combustível", days_ago);
        }

        assert_eq!(
            alike(&kit, &["transaction:create"], Some(kit.supplier), None)
                .await
                .unwrap(),
            (1, vec![])
        );
        assert!(matches!(
            alike(&kit, &["input_purchase:read"], Some(kit.supplier), None).await,
            Err(UseCaseError::Forbidden("title:create"))
        ));
    }
}
