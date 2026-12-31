use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{board_price_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::sale_title_due_on;
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::sale::lousa::price_left_behind;
use crate::application::usecases::sale::sale_json;
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, find_product, load_labels, rule, system_category,
};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::value_objects::calendar::{date_of, first_of_month, today};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub const PRODUCT_NOT_GRAIN: &str =
    "A lousa e os contratos são só para produtos da categoria Grão.";

pub struct RegisterBoardPriceRequest {
    pub product_id: Uuid,
    pub effective_at: Option<DateTime<Utc>>,
    pub price_per_sack: i64,
}

pub struct RegisterBoardPriceResponse {
    pub data: BoardPrice,
    pub labels: Labels,
}

pub struct RegisterBoardPriceUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterBoardPriceUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterBoardPriceRequest,
    ) -> Result<RegisterBoardPriceResponse, UseCaseError> {
        actor.require("board_price:create")?;
        capped_money("price_per_sack", request.price_per_sack)?;

        let entry = BoardPrice::new(
            actor.company_id(),
            request.product_id,
            request.effective_at,
            request.price_per_sack,
        )?;
        let product = find_product(&self.ports, actor.company_id(), request.product_id).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }
        if self
            .repositories
            .board_prices
            .exists_at(actor.company_id(), product.id, entry.effective_at())
            .await?
        {
            return Err(conflict(
                "board_price_exists",
                "Já existe uma lousa deste produto valendo a partir desse momento.",
            ));
        }

        let waiting = self
            .repositories
            .sales
            .awaiting_board_price(actor.company_id(), product.id, entry.effective_at())
            .await?;
        let months: Vec<_> = waiting
            .iter()
            .map(|sale| first_of_month(sale.sold_on()))
            .collect();
        let closed = closed_months(&self.repositories, actor.company_id(), &months).await?;
        let waiting: Vec<_> = waiting
            .into_iter()
            .filter(|sale| !closed.contains(&first_of_month(sale.sold_on())))
            .collect();
        let mut priced = Vec::new();
        let mut changes = Changes::default();
        changes.periods.push(PeriodTouch::month(
            entry.company_id(),
            date_of(entry.effective_at()),
        ));
        if !waiting.is_empty() {
            let settings = self.repositories.settings.get(actor.company_id()).await?;
            let category =
                system_category(&self.repositories, actor, SystemCategory::GrainSale).await?;
            for stored in waiting {
                let current = self
                    .repositories
                    .board_prices
                    .in_effect_at(actor.company_id(), product.id, stored.occurred_at())
                    .await?;
                if current.is_some_and(|current| current.effective_at() > entry.effective_at()) {
                    continue;
                }
                let mut sale = stored.clone();
                sale.price_at_board(
                    entry.id(),
                    entry.price_per_sack(),
                    settings.withdrawal_markup_per_sack(),
                )?;
                let title = sale_title_due_on(
                    &sale,
                    None,
                    settings.sale_due(sale.sold_on(), today()),
                    Some(&product.name),
                    category.id(),
                )?;
                changes.actions.push(
                    ActionPerformed::new(actor, "finance.sale.price", "sale", sale.id())
                        .before(sale_json(&stored))
                        .after(json!({
                            "sale": sale_json(&sale),
                            "title_id": title.as_ref().map(|title| title.id()),
                        }))
                        .subject_ids(sale.buyer_id()),
                );
                if let Some(title) = title {
                    changes.titles.push(Stored::New(title));
                }
                changes
                    .periods
                    .push(PeriodTouch::month(sale.company_id(), sale.sold_on()));
                priced.push(sale.id());
                changes.sales.push(Stored::Changed(sale));
            }
        }

        changes.actions.insert(
            0,
            ActionPerformed::new(
                actor,
                "finance.board_price.register",
                "board_price",
                entry.id(),
            )
            .after(json!({
                "board_price": board_price_json(&entry),
                "priced_sale_ids": priced,
            })),
        );
        changes.board_prices.push(entry.clone());
        self.repositories.unit_of_work.commit(changes).await?;
        match self
            .repositories
            .sales
            .awaiting_contract_lousa(actor.company_id(), product.id)
            .await
        {
            Ok(waiting) => {
                price_left_behind(&self.repositories, &self.ports, actor, waiting).await;
            }
            Err(error) => {
                tracing::warn!(%error, "the loads waiting for the lousa could not be read");
            }
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&entry)),
        )
        .await?;
        Ok(RegisterBoardPriceResponse {
            data: entry,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, moment, sacks};
    use crate::enterprise::entities::sale::{Sale, SaleDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::payment_terms::add_business_days;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(product_id: Uuid, effective_at: Option<&str>) -> RegisterBoardPriceRequest {
        RegisterBoardPriceRequest {
            product_id,
            effective_at: effective_at.map(moment),
            price_per_sack: 12_000,
        }
    }

    #[tokio::test]
    async fn a_lousa_of_a_closed_month_is_not_posted() {
        let kit = Kit::new();
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    request(kit.soybean.id, Some("2026-03-10T11:00:00Z")),
                )
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert!(kit.store.state().board_prices.is_empty());
    }

    #[tokio::test]
    async fn posts_a_lousa_entry_for_a_grain() {
        let kit = Kit::new();

        let response = RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["board_price:create"]),
                request(kit.soybean.id, Some("2026-03-10T11:00:00Z")),
            )
            .await
            .unwrap();

        assert_eq!(response.data.price_per_sack(), 12_000);
        assert_eq!(
            response
                .labels
                .product(kit.soybean.id)
                .map(|product| product.name.as_str()),
            Some("Soja")
        );
        assert_eq!(kit.store.action_names(), ["finance.board_price.register"]);
    }

    #[tokio::test]
    async fn the_lousa_changes_several_times_a_day_but_never_twice_at_the_same_moment() {
        let kit = Kit::new();
        let usecase = RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase
            .handle(
                &kit.owner(),
                request(kit.soybean.id, Some("2026-03-10T11:00:00Z")),
            )
            .await
            .unwrap();
        usecase
            .handle(
                &kit.owner(),
                request(kit.soybean.id, Some("2026-03-10T17:00:00Z")),
            )
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request(kit.soybean.id, Some("2026-03-10T17:00:00Z"))
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "board_price_exists",
                ..
            })
        ));
        assert_eq!(kit.store.state().board_prices.len(), 2);
    }

    #[tokio::test]
    async fn rejects_the_future_and_a_product_outside_grain() {
        let kit = Kit::new();
        let usecase = RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterBoardPriceRequest {
                        effective_at: Some(Utc::now() + Duration::hours(1)),
                        ..request(kit.soybean.id, None)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "effective_at",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(kit.diesel.id, None))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_grain",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(Uuid::now_v7(), None))
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn prices_the_sales_to_producers_that_waited_for_a_lousa_at_their_moment() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), None);
        let waiting = Sale::new(SaleDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(kit.producer),
            product_id: kit.soybean.id,
            quantity: sacks(10),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        let earlier = Sale::new(SaleDraft {
            occurred_at: moment("2026-03-10T09:00:00Z"),
            movement_id: Uuid::now_v7(),
            company_id: kit.company_id,
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(kit.producer),
            product_id: kit.soybean.id,
            quantity: sacks(10),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store.seed(|state| {
            state.sales.push(waiting.clone());
            state.sales.push(earlier.clone());
        });

        RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                request(kit.soybean.id, Some("2026-03-10T11:00:00Z")),
            )
            .await
            .unwrap();

        let state = kit.store.state();
        let priced = state
            .sales
            .iter()
            .find(|sale| sale.id() == waiting.id())
            .unwrap();
        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(priced.items()[0].price_per_sack(), Some(13_000));
        assert_eq!(priced.value(), Some(130_000));
        let untouched = state
            .sales
            .iter()
            .find(|sale| sale.id() == earlier.id())
            .unwrap();
        assert_eq!(untouched.status(), CommercialStatus::Pending);
        let title = state
            .titles
            .iter()
            .find(|title| title.origin() == TitleOrigin::Sale(waiting.id()))
            .unwrap();
        assert_eq!(title.amount(), 130_000);
        assert_eq!(title.partner_id(), Some(kit.producer));
        assert_eq!(
            title.installments()[0].due_on(),
            add_business_days(today(), 2)
        );
        assert!(
            state
                .actions
                .iter()
                .any(|action| action.action == "finance.sale.price")
        );
    }

    #[tokio::test]
    async fn requires_board_price_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["board_price:read"]),
                    request(kit.soybean.id, None)
                )
                .await,
            Err(UseCaseError::Forbidden("board_price:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_a_sale_it_prices_names_the_producer_who_buys_it() {
        let kit = Kit::new();
        let waiting = Sale::new(SaleDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(kit.producer),
            product_id: kit.soybean.id,
            quantity: sacks(10),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store.seed(|state| state.sales.push(waiting));

        RegisterBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                request(kit.soybean.id, Some("2026-03-10T11:00:00Z")),
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let entry = actions
            .iter()
            .find(|action| action.action == "finance.board_price.register")
            .unwrap();
        let priced = actions
            .iter()
            .find(|action| action.action == "finance.sale.price")
            .unwrap();
        assert!(entry.subject_ids.is_empty());
        assert_eq!(priced.subject_ids, [kit.producer]);
        assert!(
            actions
                .iter()
                .all(|action| action.personal_fields.is_empty())
        );
    }
}
