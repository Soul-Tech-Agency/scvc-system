use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::SpotFields;
use crate::FinancePorts;
use crate::application::repositories::{
    BoardPriceRepository, CategoryRepository, Changes, OperationWriter, PurchaseRepository,
    TitleChange, Write,
};
use crate::application::usecases::operations::{board_price_on, purchase_title};
use crate::application::usecases::{accepted, product_name, snapshot, system_category};
use crate::enterprise::entities::{Purchase, SpotPrice};
use crate::enterprise::value_objects::SystemCategory;
use crate::enterprise::value_objects::rules::purchase_not_pending;

pub(crate) struct UpdatePurchaseRequest {
    pub(crate) id: Uuid,
    pub(crate) spot_price: Option<SpotFields>,
}

pub(crate) struct UpdatePurchaseResponse {
    pub(crate) data: Purchase,
}

pub(crate) struct UpdatePurchaseUseCase {
    purchases: Arc<dyn PurchaseRepository>,
    writer: Arc<dyn OperationWriter>,
    board_prices: Arc<dyn BoardPriceRepository>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl UpdatePurchaseUseCase {
    pub(crate) fn new(
        purchases: Arc<dyn PurchaseRepository>,
        writer: Arc<dyn OperationWriter>,
        board_prices: Arc<dyn BoardPriceRepository>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            purchases,
            writer,
            board_prices,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePurchaseRequest,
    ) -> Result<UpdatePurchaseResponse, UseCaseError> {
        actor.require("purchase:update")?;

        let company_id = actor.company_id();
        let mut purchase = self
            .purchases
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        let expected = purchase.status();
        if expected != crate::enterprise::value_objects::CommercialStatus::Pending {
            return Err(purchase_not_pending().into());
        }
        let before = snapshot::purchase(&purchase);
        let name = product_name(
            self.ports.products.as_ref(),
            company_id,
            purchase.product_id(),
        )
        .await?;
        let spot = match request.spot_price {
            Some(spot) => {
                let board = board_price_on(
                    self.board_prices.as_ref(),
                    company_id,
                    purchase.product_id(),
                    &name,
                    purchase.purchased_on(),
                    spot.board_price_id,
                )
                .await?;
                Some(SpotPrice::new(
                    board.id(),
                    board.price_per_sack(),
                    spot.premium,
                )?)
            }
            None => None,
        };
        purchase.set_spot_price(spot)?;
        let now = Utc::now();
        let title = match purchase.value() {
            Some(_) => {
                let category_id = system_category(
                    self.categories.as_ref(),
                    company_id,
                    SystemCategory::GrainPurchase,
                )
                .await?;
                purchase_title(&purchase, &name, category_id, None, now)?
            }
            None => None,
        };

        let action =
            ActionPerformed::new(actor, "finance.purchase.update", "purchase", purchase.id())
                .before(before)
                .after(snapshot::purchase(&purchase))
                .subject_ids([purchase.producer_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    purchases: vec![Write::Update(purchase.clone(), expected)],
                    titles: title.into_iter().map(TitleChange::Insert).collect(),
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(UpdatePurchaseResponse { data: purchase })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::purchase::register::tests::setup;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::PurchaseDraft;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::{CommercialStatus, TitleOrigin};

    #[tokio::test]
    async fn pricing_a_pending_purchase_generates_its_payable_once() {
        let s = setup();
        let pending = Purchase::new(
            s.company_id,
            PurchaseDraft {
                producer_id: s.producer,
                product_id: s.corn,
                quantity: 6_000_000,
                purchased_on: date("2026-03-10"),
                harvest_id: None,
            },
            date("2026-03-10"),
            Utc::now(),
        )
        .unwrap();
        s.fake.add_purchase(pending.clone());
        let usecase = UpdatePurchaseUseCase::new(
            s.fake.clone(),
            s.fake.clone(),
            s.fake.clone(),
            s.fake.clone(),
            s.ports.ports(),
        );
        let request = || UpdatePurchaseRequest {
            id: pending.id(),
            spot_price: Some(SpotFields {
                board_price_id: Some(s.board.id()),
                premium: 100,
            }),
        };

        let priced = usecase
            .handle(&owner(s.company_id), request())
            .await
            .unwrap()
            .data;
        let again = usecase.handle(&owner(s.company_id), request()).await;

        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(
            s.fake
                .title_of(TitleOrigin::Purchase(pending.id()))
                .map(|t| t.amount()),
            Some(600_000)
        );
        assert_eq!(rule_code(&again), Some("purchase_not_pending"));
    }
}
