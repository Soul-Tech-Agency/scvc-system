use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, PurchaseRegistered};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::SpotFields;
use crate::FinancePorts;
use crate::application::repositories::{
    BoardPriceRepository, CategoryRepository, Changes, OperationWriter, TitleChange, Write,
};
use crate::application::usecases::operations::{board_price_on, purchase_title};
use crate::application::usecases::title::{InstallmentFields, plan};
use crate::application::usecases::{
    accepted, grain, installments_total, product, snapshot, system_category,
};
use crate::enterprise::entities::{Purchase, PurchaseDraft, SpotPrice};
use crate::enterprise::value_objects::rules::{
    harvest_crop_mismatch, installments_total_mismatch, insufficient_stock,
};
use crate::enterprise::value_objects::{SystemCategory, brasilia};

pub(crate) struct RegisterPurchaseRequest {
    pub(crate) producer_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) quantity: i64,
    pub(crate) purchased_on: NaiveDate,
    pub(crate) spot_price: Option<SpotFields>,
    pub(crate) installments: Option<Vec<InstallmentFields>>,
}

pub(crate) struct RegisterPurchaseResponse {
    pub(crate) data: Purchase,
}

pub(crate) struct RegisterPurchaseUseCase {
    writer: Arc<dyn OperationWriter>,
    board_prices: Arc<dyn BoardPriceRepository>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl RegisterPurchaseUseCase {
    pub(crate) fn new(
        writer: Arc<dyn OperationWriter>,
        board_prices: Arc<dyn BoardPriceRepository>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            writer,
            board_prices,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPurchaseRequest,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        actor.require("purchase:create")?;

        let company_id = actor.company_id();
        let now = Utc::now();
        let mut purchase = Purchase::new(
            company_id,
            PurchaseDraft {
                producer_id: request.producer_id,
                product_id: request.product_id,
                quantity: request.quantity,
                purchased_on: request.purchased_on,
                harvest_id: request.harvest_id,
            },
            brasilia::today(),
            now,
        )?;
        if !self
            .ports
            .partners
            .exists(company_id, request.producer_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        let product = product(self.ports.products.as_ref(), company_id, request.product_id).await?;
        grain(&product)?;
        if let Some(harvest_id) = request.harvest_id {
            let crops = self.ports.harvests.find(company_id, &[harvest_id]).await?;
            let crop = crops
                .get(&harvest_id)
                .ok_or(UseCaseError::NotFound("harvest"))?;
            if product.subcategory.as_deref() != Some(crop.as_str()) {
                return Err(harvest_crop_mismatch().into());
            }
        }
        let available = self
            .ports
            .stock
            .quantity(
                company_id,
                request.product_id,
                Some(request.producer_id),
                request.harvest_id,
            )
            .await?;
        if available < request.quantity {
            return Err(insufficient_stock().into());
        }
        if let Some(spot) = request.spot_price {
            let board = board_price_on(
                self.board_prices.as_ref(),
                company_id,
                request.product_id,
                &product.name,
                request.purchased_on,
                spot.board_price_id,
            )
            .await?;
            purchase.set_spot_price(Some(SpotPrice::new(
                board.id(),
                board.price_per_sack(),
                spot.premium,
            )?))?;
        }
        let installments = match (request.installments, purchase.value()) {
            (None, _) => None,
            (Some(_), None) => {
                return Err(DomainError::invalid(
                    "installments",
                    "Só informe parcelas para uma compra com preço.",
                )
                .into());
            }
            (Some(installments), Some(value)) => {
                let plan = plan(installments);
                if installments_total(&plan)? != value {
                    return Err(installments_total_mismatch().into());
                }
                Some(plan)
            }
        };
        let title = match purchase.value() {
            Some(_) => {
                let category_id = system_category(
                    self.categories.as_ref(),
                    actor,
                    SystemCategory::GrainPurchase,
                )
                .await?;
                purchase_title(&purchase, &product.name, category_id, installments, now)?
            }
            None => None,
        };

        let event = EventEnvelope::new(
            actor,
            &PurchaseRegistered {
                purchase_id: purchase.id(),
                company_id,
                producer_id: purchase.producer_id(),
                product_id: purchase.product_id(),
                harvest_id: purchase.harvest_id(),
                quantity: purchase.quantity(),
                occurred_at: brasilia::start_of(purchase.purchased_on()),
            },
        );
        let action = ActionPerformed::new(
            actor,
            "finance.purchase.register",
            "purchase",
            purchase.id(),
        )
        .after(snapshot::purchase(&purchase))
        .subject_ids([purchase.producer_id()]);
        accepted(
            self.writer
                .commit(Changes {
                    purchases: vec![Write::Insert(purchase.clone())],
                    titles: title.into_iter().map(TitleChange::Insert).collect(),
                    actions: vec![action],
                    events: vec![event],
                    ..Changes::default()
                })
                .await?,
        )?;

        Ok(RegisterPurchaseResponse { data: purchase })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::application::ports::fakes::{FakePorts, at};
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, is_not_found, owner, rule_code};
    use crate::enterprise::entities::BoardPrice;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::{CommercialStatus, TitleOrigin};

    pub(crate) struct Setup {
        pub(crate) fake: Arc<FakeFinance>,
        pub(crate) ports: Arc<FakePorts>,
        pub(crate) company_id: Uuid,
        pub(crate) producer: Uuid,
        pub(crate) corn: Uuid,
        pub(crate) board: BoardPrice,
    }

    pub(crate) fn setup() -> Setup {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let producer = ports.add_partner(company_id);
        let corn = ports.add_grain(company_id);
        ports.set_stock(company_id, corn, Some(producer), None, 36_000_000);
        let board = BoardPrice::restore(
            Uuid::now_v7(),
            company_id,
            corn,
            at("2026-03-01T08:00:00-03:00"),
            5_900,
            Utc::now(),
        )
        .unwrap();
        fake.add_board_price(board.clone());
        Setup {
            fake,
            ports,
            company_id,
            producer,
            corn,
            board,
        }
    }

    fn request(
        s: &Setup,
        quantity: i64,
        spot: bool,
        installments: Option<&[(&str, i64)]>,
    ) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            producer_id: s.producer,
            product_id: s.corn,
            harvest_id: None,
            quantity,
            purchased_on: date("2026-03-10"),
            spot_price: spot.then_some(SpotFields {
                board_price_id: None,
                premium: 200,
            }),
            installments: installments.map(|plan| {
                plan.iter()
                    .map(|(d, a)| InstallmentFields {
                        due_on: date(d),
                        amount: *a,
                    })
                    .collect()
            }),
        }
    }

    fn usecase(s: &Setup) -> RegisterPurchaseUseCase {
        RegisterPurchaseUseCase::new(
            s.fake.clone(),
            s.fake.clone(),
            s.fake.clone(),
            s.ports.ports(),
        )
    }

    #[tokio::test]
    async fn rejects_a_purchase_from_a_producer_with_a_negative_balance() {
        let s = setup();
        s.ports
            .set_stock(s.company_id, s.corn, Some(s.producer), None, -6_000_000);

        let result = usecase(&s)
            .handle(&owner(s.company_id), request(&s, 1_000, true, None))
            .await;

        assert_eq!(rule_code(&result), Some("insufficient_stock"));
        assert!(s.fake.events().is_empty());
    }

    #[tokio::test]
    async fn a_spot_purchase_generates_its_payable_and_asks_inventory_to_move_the_grain() {
        let s = setup();

        let purchase = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    21_600_000,
                    true,
                    Some(&[("2026-04-09", 1_098_000), ("2026-05-09", 1_098_000)]),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.status(), CommercialStatus::Priced);
        assert_eq!(purchase.value(), Some(2_196_000));
        let title = s
            .fake
            .title_of(TitleOrigin::Purchase(purchase.id()))
            .unwrap();
        assert_eq!(title.amount(), 2_196_000);
        assert_eq!(title.installments().len(), 2);
        assert!(
            title
                .description()
                .starts_with("Compra de Milho em 10/03/2026")
        );
        let event = s.fake.events()[0].decode::<PurchaseRegistered>().unwrap();
        assert_eq!(event.quantity, 21_600_000);
        assert_eq!(event.occurred_at, at("2026-03-10T00:00:00-03:00"));
    }

    #[tokio::test]
    async fn an_unpriced_purchase_waits_without_a_title() {
        let s = setup();

        let purchase = usecase(&s)
            .handle(&owner(s.company_id), request(&s, 1_000, false, None))
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.status(), CommercialStatus::Pending);
        assert!(
            s.fake
                .title_of(TitleOrigin::Purchase(purchase.id()))
                .is_none()
        );
        assert_eq!(s.fake.events().len(), 1);
    }

    #[tokio::test]
    async fn refuses_more_than_the_producer_has_wrong_installments_and_unknowns() {
        let s = setup();
        let soy_harvest = s.ports.add_harvest(s.company_id, "soybean");
        let usecase = usecase(&s);

        let stock = usecase
            .handle(&owner(s.company_id), request(&s, 36_000_001, true, None))
            .await;
        let total = usecase
            .handle(
                &owner(s.company_id),
                request(&s, 1_000, true, Some(&[("2026-04-01", 1)])),
            )
            .await;
        let unpriced = usecase
            .handle(
                &owner(s.company_id),
                request(&s, 1_000, false, Some(&[("2026-04-01", 1)])),
            )
            .await;
        let crop = usecase
            .handle(
                &owner(s.company_id),
                RegisterPurchaseRequest {
                    harvest_id: Some(soy_harvest),
                    ..request(&s, 1_000, false, None)
                },
            )
            .await;
        let harvest = usecase
            .handle(
                &owner(s.company_id),
                RegisterPurchaseRequest {
                    harvest_id: Some(Uuid::now_v7()),
                    ..request(&s, 1_000, false, None)
                },
            )
            .await;
        let diesel = s
            .ports
            .add_product(s.company_id, "Diesel", "fuel", Some("diesel_s10"));
        let not_grain = usecase
            .handle(
                &owner(s.company_id),
                RegisterPurchaseRequest {
                    product_id: diesel,
                    ..request(&s, 1_000, false, None)
                },
            )
            .await;

        assert_eq!(rule_code(&stock), Some("insufficient_stock"));
        assert_eq!(rule_code(&total), Some("installments_total_mismatch"));
        assert_eq!(invalid_field(&unpriced), Some("installments"));
        assert_eq!(rule_code(&crop), Some("harvest_crop_mismatch"));
        assert!(is_not_found(&harvest));
        assert_eq!(rule_code(&not_grain), Some("product_not_grain"));
        assert!(s.fake.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_product_is_not_found() {
        let s = setup();
        s.ports.remove_product(s.company_id, s.corn);

        let result = usecase(&s)
            .handle(&owner(s.company_id), request(&s, 1_000, false, None))
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn installments_that_overflow_are_invalid() {
        let s = setup();

        let result = usecase(&s)
            .handle(
                &owner(s.company_id),
                request(
                    &s,
                    1_000,
                    true,
                    Some(&[("2026-04-09", i64::MAX), ("2026-05-09", i64::MAX)]),
                ),
            )
            .await;

        assert_eq!(invalid_field(&result), Some("installments"));
    }
}
