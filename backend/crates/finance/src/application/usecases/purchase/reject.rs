use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::purchase_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{title_of, undo_title};
use crate::application::usecases::{Repositories, require_system};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RejectPurchaseRequest {
    pub purchase_id: Uuid,
    pub code: String,
    pub inbox: InboxEntry,
}

pub struct RejectPurchaseResponse {
    pub data: Option<Purchase>,
}

pub struct RejectPurchaseUseCase {
    repositories: Repositories,
}

impl RejectPurchaseUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RejectPurchaseRequest,
    ) -> Result<RejectPurchaseResponse, UseCaseError> {
        require_system(actor)?;

        let stored = self
            .repositories
            .purchases
            .find(actor.company_id(), request.purchase_id)
            .await?;
        let Some(stored) = stored.filter(|purchase| !purchase.is_undone()) else {
            self.repositories
                .unit_of_work
                .commit(Changes::received(request.inbox))
                .await?;
            return Ok(RejectPurchaseResponse { data: None });
        };

        let mut changes = Changes::received(request.inbox);
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Purchase(stored.id()),
        )
        .await?;
        let title_id = title.as_ref().map(|title| title.id());
        let kept = undo_title(title, &mut changes);
        let mut purchase = stored.clone();
        purchase.undo(kept, Some(&request.code));
        changes.actions.push(
            ActionPerformed::new(actor, "finance.purchase.reject", "purchase", purchase.id())
                .before(purchase_json(&stored))
                .after(json!({
                    "purchase": purchase_json(&purchase),
                    "title_id": title_id,
                    "title_kept": kept,
                }))
                .subject_ids([purchase.producer_id()]),
        );
        changes.purchases.push(Stored::Changed(purchase.clone()));
        let applied = self.repositories.unit_of_work.commit(changes).await?;

        Ok(RejectPurchaseResponse {
            data: applied.then_some(purchase),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn priced(kit: &Kit) -> (Purchase, Title) {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            harvest_id: None,
        })
        .unwrap();
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: kit.producer,
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 60_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| {
            state.purchases.push(purchase.clone());
            state.titles.push(title.clone());
        });
        (purchase, title)
    }

    fn request(purchase_id: Uuid, code: &str) -> RejectPurchaseRequest {
        RejectPurchaseRequest {
            purchase_id,
            code: code.to_string(),
            inbox: inbox("finance.PurchaseRejected"),
        }
    }

    #[tokio::test]
    async fn a_rejected_purchase_is_canceled_and_its_payable_removed() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Canceled);
        assert_eq!(rejected.rejection_code(), Some("insufficient_stock"));
        assert!(kit.store.live_titles().is_empty());
        assert_eq!(kit.store.action_names(), ["finance.purchase.reject"]);
    }

    #[tokio::test]
    async fn every_rejection_code_cancels_including_invalid() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "invalid"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Canceled);
        assert_eq!(rejected.rejection_code(), Some("invalid"));
    }

    #[tokio::test]
    async fn a_payable_already_settled_is_kept_and_the_purchase_reverted() {
        let kit = Kit::new();
        let (purchase, mut title) = priced(&kit);
        title.settle(1, 1_000).unwrap();
        kit.store_title(&title);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Reverted);
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_changes_nothing_more() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);
        let usecase = RejectPurchaseUseCase::new(kit.repositories.clone());
        let entry = inbox("finance.PurchaseRejected");
        let event = || RejectPurchaseRequest {
            purchase_id: purchase.id(),
            code: "insufficient_stock".to_string(),
            inbox: entry,
        };

        usecase.handle(&kit.system(), event()).await.unwrap();
        let again = usecase.handle(&kit.system(), event()).await.unwrap();

        assert!(again.data.is_none());
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_rejects() {
        let kit = Kit::new();

        assert!(matches!(
            RejectPurchaseUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request(Uuid::now_v7(), "invalid"))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.purchase.reject");
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }
}
