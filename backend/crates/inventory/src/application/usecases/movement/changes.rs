use std::collections::HashMap;
use std::sync::Arc;

use chrono::TimeDelta;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::stock_change_directory::{StockChange, StockChangeDirectory};
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::product_repository::ProductRepository;

const SHOWN_DAYS: i64 = 7;
const MAX_SHOWN: i64 = 20;

pub struct NamedStockChange {
    pub change: StockChange,
    pub product_name: Option<String>,
    pub registered_by_name: Option<String>,
}

pub struct ListStockChangesResponse {
    pub data: Vec<NamedStockChange>,
    pub total: i64,
}

/// What the bell tells an owner: the losses, adjustments and corrections someone else registered.
pub struct ListStockChangesUseCase {
    stock_changes: Arc<dyn StockChangeDirectory>,
    product_repository: Arc<dyn ProductRepository>,
    user_directory: Arc<dyn UserDirectory>,
}

impl ListStockChangesUseCase {
    pub fn new(
        stock_changes: Arc<dyn StockChangeDirectory>,
        product_repository: Arc<dyn ProductRepository>,
        user_directory: Arc<dyn UserDirectory>,
    ) -> Self {
        Self {
            stock_changes,
            product_repository,
            user_directory,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListStockChangesResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        actor.require_owner()?;
        let company_id = actor.company_id();
        let changes = self
            .stock_changes
            .registered_since(
                company_id,
                shared_kernel::now() - TimeDelta::days(SHOWN_DAYS),
                user_id,
                MAX_SHOWN,
            )
            .await?;
        let (changes, total) = (changes.items, changes.total);
        if changes.is_empty() {
            return Ok(ListStockChangesResponse {
                data: Vec::new(),
                total,
            });
        }

        let products: Vec<Uuid> = changes.iter().map(|change| change.product_id).collect();
        let users: Vec<Uuid> = changes
            .iter()
            .filter_map(|change| user_of(change.registered_by))
            .collect();
        let product_names: HashMap<Uuid, String> = self
            .product_repository
            .find_many(company_id, &products)
            .await?
            .into_iter()
            .map(|product| (product.id(), product.name().to_string()))
            .collect();
        let user_names = self.user_directory.names(company_id, &users).await?;

        Ok(ListStockChangesResponse {
            data: changes
                .into_iter()
                .map(|change| NamedStockChange {
                    product_name: product_names.get(&change.product_id).cloned(),
                    registered_by_name: user_of(change.registered_by)
                        .and_then(|id| user_names.get(&id).cloned()),
                    change,
                })
                .collect(),
            total,
        })
    }
}

fn user_of(caller: CallerKind) -> Option<Uuid> {
    match caller {
        CallerKind::User(id) => Some(id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::ports::fakes::stock_change_directory::FakeStockChangeDirectory;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{member, owner, soybean};

    fn change(product_id: Uuid, registered_by: CallerKind, days_ago: i64) -> StockChange {
        StockChange {
            movement_id: Uuid::now_v7(),
            kind: MovementKind::Loss,
            without_charge: false,
            product_id,
            reason: Some("Quebra".to_string()),
            registered_by,
            registered_at: shared_kernel::now() - TimeDelta::days(days_ago),
        }
    }

    #[tokio::test]
    async fn tells_the_owner_what_others_changed_in_the_last_week_with_the_names() {
        let company_id = Uuid::now_v7();
        let owner = owner(company_id);
        let soybean = soybean(company_id);
        let ana = Uuid::now_v7();
        let by_ana = change(soybean.id(), CallerKind::User(ana), 1);
        let by_a_key = change(soybean.id(), CallerKind::Integration(Uuid::now_v7()), 2);
        let changes = FakeStockChangeDirectory::default()
            .with(company_id, by_a_key.clone())
            .with(company_id, by_ana.clone())
            .with(company_id, change(soybean.id(), *owner.caller().kind(), 1))
            .with(company_id, change(soybean.id(), CallerKind::User(ana), 8))
            .with(
                Uuid::now_v7(),
                change(soybean.id(), CallerKind::User(ana), 1),
            );
        let usecase = ListStockChangesUseCase::new(
            Arc::new(changes),
            Arc::new(FakeProductRepository::with(vec![soybean])),
            Arc::new(FakeUserDirectory::default().with(company_id, ana, "Ana")),
        );

        let response = usecase.handle(&owner).await.unwrap();

        assert_eq!(response.total, 2);
        let shown = response.data;
        let rows: Vec<_> = shown
            .iter()
            .map(|named| {
                (
                    named.change.clone(),
                    named.product_name.as_deref(),
                    named.registered_by_name.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (by_ana, Some("Soja"), Some("Ana")),
                (by_a_key, Some("Soja"), None)
            ]
        );
    }

    #[tokio::test]
    async fn shows_the_newest_twenty_and_tells_how_many_there_are() {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let batch = (0..23).fold(FakeStockChangeDirectory::default(), |changes, _| {
            let by_a_former_member = CallerKind::User(Uuid::now_v7());
            changes.with(company_id, change(soybean.id(), by_a_former_member, 1))
        });
        let usecase = ListStockChangesUseCase::new(
            Arc::new(batch),
            Arc::new(FakeProductRepository::with(vec![soybean])),
            Arc::new(FakeUserDirectory::default()),
        );

        let response = usecase.handle(&owner(company_id)).await.unwrap();

        assert_eq!((response.data.len(), response.total), (20, 23));
        assert!(
            response
                .data
                .iter()
                .all(|named| named.registered_by_name.is_none())
        );
    }

    #[tokio::test]
    async fn only_an_owner_in_person_is_told() {
        let company_id = Uuid::now_v7();
        let usecase = ListStockChangesUseCase::new(
            Arc::new(FakeStockChangeDirectory::default()),
            Arc::new(FakeProductRepository::with(Vec::new())),
            Arc::new(FakeUserDirectory::default()),
        );

        for refused in [
            member(company_id, crate::PERMISSIONS),
            owner(company_id).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase.handle(&refused).await,
                Err(UseCaseError::Forbidden("owner"))
            ));
        }
    }
}
