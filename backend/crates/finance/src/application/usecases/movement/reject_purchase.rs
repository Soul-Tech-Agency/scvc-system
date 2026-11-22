use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{
    Changes, OperationWriter, PurchaseRepository, TitleRepository, Write,
};
use crate::application::usecases::operations::undo_title;
use crate::application::usecases::{accepted, require_system, snapshot};
use crate::enterprise::value_objects::TitleOrigin;

pub(crate) struct RejectPurchaseRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) purchase_id: Uuid,
    pub(crate) code: String,
}

pub(crate) struct RejectPurchaseResponse {
    pub(crate) applied: bool,
}

pub(crate) struct RejectPurchaseUseCase {
    purchases: Arc<dyn PurchaseRepository>,
    titles: Arc<dyn TitleRepository>,
    writer: Arc<dyn OperationWriter>,
}

impl RejectPurchaseUseCase {
    pub(crate) fn new(
        purchases: Arc<dyn PurchaseRepository>,
        titles: Arc<dyn TitleRepository>,
        writer: Arc<dyn OperationWriter>,
    ) -> Self {
        Self {
            purchases,
            titles,
            writer,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RejectPurchaseRequest,
    ) -> Result<RejectPurchaseResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let mut purchase = self
            .purchases
            .find(company_id, request.purchase_id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        let expected = purchase.status();
        let existing = self
            .titles
            .find_by_origin(company_id, TitleOrigin::Purchase(purchase.id()))
            .await?;
        let (keeps, title) = undo_title(existing, Utc::now());
        let before = snapshot::purchase(&purchase);
        let mut changes = Changes {
            inbox: Some(request.inbox),
            ..Changes::default()
        };
        if purchase.reject(keeps, &request.code) {
            changes.titles.extend(title);
            changes.actions.push(
                ActionPerformed::new(actor, "finance.purchase.reject", "purchase", purchase.id())
                    .before(before)
                    .after(serde_json::json!({
                        "purchase": snapshot::purchase(&purchase),
                        "code": request.code,
                    }))
                    .subject_ids([purchase.producer_id()]),
            );
            changes.purchases.push(Write::Update(purchase, expected));
        }
        let applied = accepted(self.writer.commit(changes).await?)?;
        Ok(RejectPurchaseResponse { applied })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::SpotPrice;
    use crate::enterprise::entities::purchase::tests::purchase;
    use crate::enterprise::value_objects::CommercialStatus;

    fn request(purchase_id: Uuid) -> RejectPurchaseRequest {
        RejectPurchaseRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "finance.PurchaseRejected",
            },
            purchase_id,
            code: "insufficient_stock".into(),
        }
    }

    #[tokio::test]
    async fn cancels_the_purchase_and_removes_its_payable_once() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let mut bought = purchase(company_id, 1_000);
        bought
            .set_spot_price(Some(SpotPrice::new(Uuid::now_v7(), 100, 0).unwrap()))
            .unwrap();
        fake.add_purchase(bought.clone());
        stored_title(
            &fake,
            company_id,
            TitleOrigin::Purchase(bought.id()),
            &[("2026-03-10", 2)],
        )
        .await;
        let usecase = RejectPurchaseUseCase::new(fake.clone(), fake.clone(), fake.clone());
        let first = request(bought.id());
        let repeated = RejectPurchaseRequest {
            inbox: first.inbox.clone(),
            ..request(bought.id())
        };

        assert!(
            usecase
                .handle(&Actor::system(None, company_id), first)
                .await
                .unwrap()
                .applied
        );
        assert!(
            !usecase
                .handle(&Actor::system(None, company_id), repeated)
                .await
                .unwrap()
                .applied
        );

        assert_eq!(
            fake.purchase(bought.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert_eq!(
            fake.purchase(bought.id()).unwrap().rejection_code(),
            Some("insufficient_stock")
        );
        assert!(fake.title_of(TitleOrigin::Purchase(bought.id())).is_none());
        assert_eq!(fake.operation_actions().len(), 1);
    }

    #[tokio::test]
    async fn a_settled_payable_stays_and_the_purchase_is_reverted() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let bought = purchase(company_id, 1_000);
        fake.add_purchase(bought.clone());
        let mut title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Purchase(bought.id()),
            &[("2026-03-10", 2)],
        )
        .await;
        title.settle(1, 1).unwrap();
        fake.state().titles.retain(|t| t.id() != title.id());
        fake.add_title(title);

        RejectPurchaseUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(&Actor::system(None, company_id), request(bought.id()))
            .await
            .unwrap();

        assert_eq!(
            fake.purchase(bought.id()).unwrap().status(),
            CommercialStatus::Reverted
        );
        assert_eq!(
            fake.title_of(TitleOrigin::Purchase(bought.id()))
                .map(|t| t.version()),
            Some(1)
        );
    }

    #[tokio::test]
    async fn an_unknown_purchase_is_retried() {
        let result =
            RejectPurchaseUseCase::new(FakeFinance::new(), FakeFinance::new(), FakeFinance::new())
                .handle(
                    &Actor::system(None, Uuid::now_v7()),
                    request(Uuid::now_v7()),
                )
                .await;
        assert!(matches!(result, Err(UseCaseError::NotFound("purchase"))));
    }

    #[tokio::test]
    async fn only_the_system_rejects_a_purchase() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let bought = purchase(company_id, 1_000);
        fake.add_purchase(bought.clone());

        let result = RejectPurchaseUseCase::new(fake.clone(), fake.clone(), fake.clone())
            .handle(
                &crate::application::usecases::support::owner(company_id),
                request(bought.id()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
        assert_eq!(
            fake.purchase(bought.id()).unwrap().status(),
            CommercialStatus::Pending
        );
    }
}
