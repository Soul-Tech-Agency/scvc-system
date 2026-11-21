use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::FinancePorts;
use crate::application::repositories::{
    CategoryRepository, Changes, OperationWriter, SaleRepository, SettingsRepository, TitleChange,
    Write,
};
use crate::application::usecases::operations::sale_title;
use crate::application::usecases::{
    accepted, grain, product, settings_seed, snapshot, system_category,
};
use crate::enterprise::entities::BoardPrice;
use crate::enterprise::value_objects::{CommercialStatus, SystemCategory};

pub(crate) struct RegisterBoardPriceRequest {
    pub(crate) product_id: Uuid,
    pub(crate) effective_at: Option<DateTime<Utc>>,
    pub(crate) price_per_sack: i64,
}

pub(crate) struct RegisterBoardPriceResponse {
    pub(crate) data: BoardPrice,
}

pub(crate) struct RegisterBoardPriceUseCase {
    writer: Arc<dyn OperationWriter>,
    sales: Arc<dyn SaleRepository>,
    settings: Arc<dyn SettingsRepository>,
    categories: Arc<dyn CategoryRepository>,
    ports: FinancePorts,
}

impl RegisterBoardPriceUseCase {
    pub(crate) fn new(
        writer: Arc<dyn OperationWriter>,
        sales: Arc<dyn SaleRepository>,
        settings: Arc<dyn SettingsRepository>,
        categories: Arc<dyn CategoryRepository>,
        ports: FinancePorts,
    ) -> Self {
        Self {
            writer,
            sales,
            settings,
            categories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterBoardPriceRequest,
    ) -> Result<RegisterBoardPriceResponse, UseCaseError> {
        actor.require("board_price:create")?;

        let company_id = actor.company_id();
        let now = Utc::now();
        let board_price = BoardPrice::new(
            company_id,
            request.product_id,
            request.effective_at,
            request.price_per_sack,
            now,
        )?;
        let product = product(self.ports.products.as_ref(), company_id, request.product_id).await?;
        grain(&product)?;

        let settings = self.settings.get(company_id, &settings_seed(actor)).await?;
        let markup = settings.withdrawal_markup_per_sack();
        let mut changes = Changes {
            settings_read: Some(settings),
            board_price: Some(board_price.clone()),
            actions: vec![
                ActionPerformed::new(
                    actor,
                    "finance.board_price.register",
                    "board_price",
                    board_price.id(),
                )
                .after(snapshot::board_price(&board_price)),
            ],
            ..Changes::default()
        };
        let waiting = self
            .sales
            .waiting_for_board(company_id, request.product_id, board_price.effective_at())
            .await?;
        if !waiting.is_empty() {
            let category_id =
                system_category(self.categories.as_ref(), actor, SystemCategory::GrainSale).await?;
            for mut sale in waiting {
                let before = snapshot::sale(&sale);
                sale.price_at_board(board_price.id(), board_price.price_per_sack(), markup)?;
                changes.titles.extend(
                    sale_title(&sale, &product.name, category_id, now)?.map(TitleChange::Insert),
                );
                changes.actions.push(
                    ActionPerformed::new(actor, "finance.sale.price", "sale", sale.id())
                        .before(before)
                        .after(snapshot::sale(&sale))
                        .subject_ids(sale.buyer_id()),
                );
                changes
                    .sales
                    .push(Write::Update(sale, CommercialStatus::Pending));
            }
        }
        accepted(self.writer.commit(changes).await?)?;

        Ok(RegisterBoardPriceResponse { data: board_price })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::{FakePorts, at};
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, owner, rule_code};
    use crate::enterprise::entities::{Sale, SaleDraft};
    use crate::enterprise::value_objects::{SaleSource, TitleOrigin};

    #[tokio::test]
    async fn a_new_entry_prices_the_sales_to_producers_waiting_for_it() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        let producer = Uuid::now_v7();
        let sale_at = |occurred_at: &str| {
            Sale::new(
                company_id,
                SaleDraft {
                    movement_id: Uuid::now_v7(),
                    source: SaleSource::Transfer,
                    ticket_id: None,
                    buyer_id: Some(producer),
                    product_id: corn,
                    quantity: 6_000_000,
                    occurred_at: at(occurred_at),
                    harvest_id: None,
                },
                Utc::now(),
            )
            .unwrap()
        };
        let waiting = sale_at("2026-03-10T10:00:00-03:00");
        let earlier = sale_at("2026-03-10T07:00:00-03:00");
        fake.add_sale(waiting.clone());
        fake.add_sale(earlier.clone());
        let usecase = RegisterBoardPriceUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );

        usecase
            .handle(
                &owner(company_id),
                RegisterBoardPriceRequest {
                    product_id: corn,
                    effective_at: Some(at("2026-03-10T08:00:00-03:00")),
                    price_per_sack: 5_900,
                },
            )
            .await
            .unwrap();

        assert_eq!(
            fake.sale(waiting.id()).unwrap().status(),
            CommercialStatus::Priced
        );
        assert_eq!(
            fake.title_of(TitleOrigin::Sale(waiting.id()))
                .map(|t| t.amount()),
            Some(690_000)
        );
        assert_eq!(
            fake.sale(earlier.id()).unwrap().status(),
            CommercialStatus::Pending
        );
    }

    #[tokio::test]
    async fn refuses_a_product_outside_grain_and_the_future() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let diesel = ports.add_product(company_id, "Diesel", "fuel", Some("diesel_s10"));
        let corn = ports.add_grain(company_id);
        let usecase = RegisterBoardPriceUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );

        let not_grain = usecase
            .handle(
                &owner(company_id),
                RegisterBoardPriceRequest {
                    product_id: diesel,
                    effective_at: None,
                    price_per_sack: 1,
                },
            )
            .await;
        let future = usecase
            .handle(
                &owner(company_id),
                RegisterBoardPriceRequest {
                    product_id: corn,
                    effective_at: Some(Utc::now() + chrono::Duration::hours(1)),
                    price_per_sack: 1,
                },
            )
            .await;

        assert_eq!(rule_code(&not_grain), Some("product_not_grain"));
        assert_eq!(invalid_field(&future), Some("effective_at"));
    }

    #[tokio::test]
    async fn a_removed_product_is_not_found() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        ports.remove_product(company_id, corn);

        let result = RegisterBoardPriceUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        )
        .handle(
            &owner(company_id),
            RegisterBoardPriceRequest {
                product_id: corn,
                effective_at: None,
                price_per_sack: 1,
            },
        )
        .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
    }

    #[tokio::test]
    async fn a_new_entry_carries_the_settings_it_read_and_conflicts_when_they_changed() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        let waiting = Sale::new(
            company_id,
            SaleDraft {
                movement_id: Uuid::now_v7(),
                source: SaleSource::Transfer,
                ticket_id: None,
                buyer_id: Some(Uuid::now_v7()),
                product_id: corn,
                quantity: 6_000_000,
                occurred_at: at("2026-03-10T10:00:00-03:00"),
                harvest_id: None,
            },
            Utc::now(),
        )
        .unwrap();
        fake.add_sale(waiting.clone());
        let writer = Arc::new(
            crate::application::repositories::fakes::SettingsChangedBeforeCommit::new(
                fake.clone(),
                company_id,
            ),
        );
        let usecase = RegisterBoardPriceUseCase::new(
            writer.clone(),
            fake.clone(),
            fake.clone(),
            fake.clone(),
            ports.ports(),
        );

        let result = usecase
            .handle(
                &owner(company_id),
                RegisterBoardPriceRequest {
                    product_id: corn,
                    effective_at: Some(at("2026-03-10T08:00:00-03:00")),
                    price_per_sack: 5_900,
                },
            )
            .await;

        assert_eq!(writer.carried_settings(), Some(true));
        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(fake.state().board_prices.is_empty());
        assert_eq!(
            fake.sale(waiting.id()).unwrap().status(),
            CommercialStatus::Pending
        );
        assert!(fake.title_of(TitleOrigin::Sale(waiting.id())).is_none());
    }
}
