use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UndoneReceipt};
use crate::application::usecases::undo_check::live_receipts;
use crate::application::usecases::{Repositories, require_system};
use crate::enterprise::entities::input_delivery::InputReceipt;

const REASON: &str = "O estoque não pôde dar entrada neste recebimento.";

pub struct RejectInputReceiptRequest {
    pub input_purchase_id: Uuid,
    pub input_receipt_id: Uuid,
    pub code: String,
    pub inbox: InboxEntry,
}

pub struct RejectInputReceiptResponse {
    pub data: Option<InputReceipt>,
}

/// None of the receipt's goods entered the stock, so they are missing again.
pub struct RejectInputReceiptUseCase {
    repositories: Repositories,
}

impl RejectInputReceiptUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RejectInputReceiptRequest,
    ) -> Result<RejectInputReceiptResponse, UseCaseError> {
        require_system(actor)?;

        let mut changes = Changes::received(request.inbox);
        let mut rejected = None;
        if let Some(purchase) = self
            .repositories
            .input_purchases
            .find(actor.company_id(), request.input_purchase_id)
            .await?
        {
            rejected = live_receipts(&self.repositories, &purchase)
                .await?
                .into_iter()
                .find(|receipt| receipt.id == request.input_receipt_id);
            if let Some(receipt) = &rejected {
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.input_receipt.reject",
                        "input_purchase",
                        purchase.id(),
                    )
                    .after(json!({
                        "input_receipt_id": receipt.id,
                        "received_on": receipt.received_on,
                        "code": request.code,
                    }))
                    .subject_ids([purchase.supplier_id()]),
                );
                changes.undone_receipts.push(UndoneReceipt {
                    company_id: purchase.company_id(),
                    input_purchase_id: purchase.id(),
                    id: receipt.id,
                    reason: REASON,
                });
                changes.input_purchases.push(Stored::Changed(purchase));
            }
        }
        let applied = self.repositories.unit_of_work.commit(changes).await?;

        Ok(RejectInputReceiptResponse {
            data: rejected.filter(|_| applied),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, inbox};
    use crate::enterprise::entities::input_delivery::Deliveries;
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseItem, InputPurchaseRecord,
    };
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

    fn received(kit: &Kit) -> (Uuid, Uuid) {
        let purchase = InputPurchase::restore(InputPurchaseRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-02-20"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 10_000).unwrap()],
            status: InputPurchaseStatus::Registered,
            purchase_request_id: None,
            freight_value: None,
            freight_id: None,
            awaits_delivery: true,
            undone: None,
            version: 3,
            created_at: Utc::now(),
        })
        .unwrap();
        let receipt = InputReceipt {
            id: Uuid::now_v7(),
            received_on: date("2026-03-05"),
            received_by: Uuid::now_v7(),
            created_at: Utc::now(),
            excess_reason: None,
            items: Vec::new(),
            undone: None,
        };
        let ids = (purchase.id(), receipt.id);
        kit.store.seed(|state| {
            state.input_deliveries.insert(
                purchase.id(),
                Deliveries {
                    receipts: vec![receipt],
                    closings: Vec::new(),
                },
            );
            state.input_purchases.push(purchase);
        });
        ids
    }

    async fn reject(kit: &Kit, actor: &Actor, ids: (Uuid, Uuid)) -> Result<bool, UseCaseError> {
        RejectInputReceiptUseCase::new(kit.repositories.clone())
            .handle(
                actor,
                RejectInputReceiptRequest {
                    input_purchase_id: ids.0,
                    input_receipt_id: ids.1,
                    code: "product_not_found".to_string(),
                    inbox: inbox("finance.InputReceiptRejected"),
                },
            )
            .await
            .map(|response| response.data.is_some())
    }

    #[tokio::test]
    async fn a_receipt_the_stock_refused_is_undone_once() {
        let kit = Kit::new();
        let ids = received(&kit);

        let first = reject(&kit, &kit.system(), ids).await.unwrap();
        let second = reject(&kit, &kit.system(), ids).await.unwrap();

        assert_eq!((first, second), (true, false));
        let state = kit.store.state();
        let undone = state.input_deliveries[&ids.0].receipts[0]
            .undone
            .clone()
            .unwrap();
        assert_eq!((undone.by, undone.reason.as_deref()), (None, Some(REASON)));
        assert_eq!(state.input_purchases[0].version(), 4);
        assert_eq!(
            state.input_purchases[0].status(),
            InputPurchaseStatus::Registered
        );
        drop(state);
        let actions = kit.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "finance.input_receipt.reject");
        assert_eq!(
            actions[0].after.as_ref().unwrap()["code"],
            "product_not_found"
        );
    }

    #[tokio::test]
    async fn an_unknown_receipt_or_another_company_s_changes_nothing() {
        let kit = Kit::new();
        let ids = received(&kit);
        let other = Actor::system(None, Uuid::now_v7());

        assert!(!reject(&kit, &other, ids).await.unwrap());
        assert!(
            !reject(&kit, &kit.system(), (ids.0, Uuid::now_v7()))
                .await
                .unwrap()
        );
        assert!(reject(&kit, &kit.owner(), ids).await.is_err());

        assert!(kit.store.actions().is_empty());
        assert!(
            kit.store.state().input_deliveries[&ids.0].receipts[0]
                .undone
                .is_none()
        );
    }
}
