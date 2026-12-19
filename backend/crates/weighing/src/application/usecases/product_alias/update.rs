use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::traits::product_alias_repository::ProductAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::{AliasLabels, rule};
use crate::enterprise::entities::product_alias::ProductAlias;

pub struct UpdateProductAliasRequest {
    pub id: Uuid,
    pub product_id: Option<Option<Uuid>>,
    pub no_stock: Option<bool>,
}

pub struct UpdateProductAliasResponse {
    pub data: ProductAlias,
    pub labels: AliasLabels,
}

pub struct UpdateProductAliasUseCase {
    product_alias_repository: Arc<dyn ProductAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    product_catalog: Arc<dyn ProductCatalog>,
}

impl UpdateProductAliasUseCase {
    pub fn new(
        product_alias_repository: Arc<dyn ProductAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
        product_catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            product_alias_repository,
            scale_repository,
            product_catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProductAliasRequest,
    ) -> Result<UpdateProductAliasResponse, UseCaseError> {
        actor.require("product_alias:update")?;

        let mut alias = self
            .product_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product_alias"))?;
        let previous = alias.clone();
        if request.product_id.is_some() && request.no_stock.is_some() {
            return Err(DomainError::Invalid {
                field: "no_stock",
                message: "Vincule um produto ou marque como não vai ao estoque, não os dois."
                    .to_string(),
            }
            .into());
        }
        let product_id = request.product_id.unwrap_or(alias.product_id());

        if let Some(no_stock) = request.no_stock
            && no_stock != previous.no_stock()
        {
            alias.mark_no_stock(no_stock)?;
            let action = ActionPerformed::new(
                actor,
                "weighing.product_alias.update",
                "product_alias",
                alias.id(),
            )
            .before(alias_json(&previous))
            .after(alias_json(&alias));
            self.product_alias_repository.save(&alias, &action).await?;
        } else if product_id != previous.product_id() {
            if let Some(product_id) = product_id {
                let product = self
                    .product_catalog
                    .find(actor.company_id(), &[product_id])
                    .await?
                    .into_iter()
                    .find(|product| product.id == product_id)
                    .ok_or(UseCaseError::NotFound("product"))?;
                if !product.measured_in_kilograms {
                    return Err(rule(
                        "product_not_in_kilograms",
                        "Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos.",
                    ));
                }
            }
            alias.relink(product_id)?;
            let action = ActionPerformed::new(
                actor,
                "weighing.product_alias.update",
                "product_alias",
                alias.id(),
            )
            .before(alias_json(&previous))
            .after(alias_json(&alias));
            self.product_alias_repository.save(&alias, &action).await?;
        }

        let labels = labels(
            self.scale_repository.as_ref(),
            self.product_catalog.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;
        Ok(UpdateProductAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use shared_kernel::value_objects::PartnerType;

    fn usecase(world: &World) -> UpdateProductAliasUseCase {
        UpdateProductAliasUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.products()),
        )
    }

    async fn relink(
        world: &World,
        alias: &ProductAlias,
        product_id: Option<Option<Uuid>>,
    ) -> Result<UpdateProductAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["product_alias:update"]),
                UpdateProductAliasRequest {
                    id: alias.id(),
                    product_id,
                    no_stock: None,
                },
            )
            .await
    }

    #[tokio::test]
    async fn links_a_code_to_a_product_in_kilograms_and_unlinks_it() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");

        let linked = relink(&world, &alias, Some(Some(world.soybean)))
            .await
            .unwrap();
        let unlinked = relink(&world, &alias, Some(None)).await.unwrap();

        assert_eq!(linked.data.product_id(), Some(world.soybean));
        assert_eq!(linked.labels.link_name(world.soybean), Some("Soja"));
        assert_eq!(unlinked.data.product_id(), None);
        let actions: Vec<_> = world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "weighing.product_alias.update")
            .collect();
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["product_id"],
            world.soybean.to_string()
        );
    }

    #[tokio::test]
    async fn the_answer_carries_the_product_details_after_linking_and_none_after_unlinking() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");

        let linked = relink(&world, &alias, Some(Some(world.soybean)))
            .await
            .unwrap();
        let unlinked = relink(&world, &alias, Some(None)).await.unwrap();

        let product = linked.labels.product(world.soybean).unwrap();
        assert_eq!(product.category, "grain");
        assert_eq!(product.subcategory.as_deref(), Some("soybean"));
        assert_eq!(product.unit, "kilogram");
        assert_eq!(unlinked.data.product_id(), None);
        assert_eq!(unlinked.labels.product(world.soybean), None);
    }

    #[tokio::test]
    async fn a_product_not_in_kilograms_is_refused_and_an_unknown_one_is_not_found() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");

        assert!(matches!(
            relink(&world, &alias, Some(Some(world.diesel))).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_in_kilograms",
                ..
            }))
        ));
        assert!(matches!(
            relink(&world, &alias, Some(Some(Uuid::now_v7()))).await,
            Err(UseCaseError::NotFound("product"))
        ));
        assert_eq!(world.product_alias_of("3").product_id(), None);
    }

    #[tokio::test]
    async fn an_absent_product_changes_nothing() {
        let world = World::new().linked();
        let alias = world.product_alias_of("3");

        let response = relink(&world, &alias, None).await.unwrap();

        assert_eq!(response.data.product_id(), Some(world.soybean));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_product_alias_update_in_the_active_company() {
        let world = World::new().linked();
        let alias = world.product_alias_of("3");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["product_alias:read"]),
                    UpdateProductAliasRequest {
                        id: alias.id(),
                        product_id: Some(None),
                        no_stock: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("product_alias:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateProductAliasRequest {
                        id: alias.id(),
                        product_id: Some(None),
                        no_stock: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("product_alias"))
        ));
    }

    async fn mark(
        world: &World,
        alias: &ProductAlias,
        no_stock: bool,
    ) -> Result<UpdateProductAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["product_alias:update"]),
                UpdateProductAliasRequest {
                    id: alias.id(),
                    product_id: None,
                    no_stock: Some(no_stock),
                },
            )
            .await
    }

    #[tokio::test]
    async fn marking_skips_the_tickets_awaiting_links_keeps_the_posted_ones_and_audits() {
        let world = World::new();
        let waiting = world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");
        world.store.update_product_alias(alias.id(), |alias| {
            alias.relink(Some(world.soybean)).unwrap()
        });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        let mut request = world.request();
        request.external_id = "8000".to_string();
        let posted = world.import_request(request).await;
        world.store.update_ticket(posted.id(), |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
        });
        world
            .store
            .update_product_alias(alias.id(), |alias| alias.relink(None).unwrap());
        let other_company = World::new();
        let foreign = other_company.import(&owner(other_company.company_id)).await;
        let alias = world.product_alias_of("3");

        let response = mark(&world, &alias, true).await.unwrap();

        assert!(response.data.no_stock());
        let waiting = world.store.ticket(waiting.id()).unwrap();
        assert_eq!(waiting.stock().status(), StockStatus::Skipped);
        assert_eq!(waiting.net_weight_kg(), 18_000);
        assert_eq!(
            world.store.ticket(posted.id()).unwrap().stock().status(),
            StockStatus::Posted
        );
        assert_eq!(
            other_company
                .store
                .ticket(foreign.id())
                .unwrap()
                .stock()
                .status(),
            StockStatus::AwaitingLinks
        );
        let actions = world.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "weighing.product_alias.update")
            .unwrap();
        assert_eq!(action.before.as_ref().unwrap()["no_stock"], false);
        assert_eq!(action.after.as_ref().unwrap()["no_stock"], true);
    }

    #[tokio::test]
    async fn unmarking_leaves_the_skipped_tickets_as_they_are_and_repeating_is_a_no_op() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");
        mark(&world, &alias, true).await.unwrap();
        world.store.forget_writes();

        let unmarked = mark(&world, &alias, false).await.unwrap();
        let again = mark(&world, &alias, false).await.unwrap();

        assert!(!unmarked.data.no_stock());
        assert!(!again.data.no_stock());
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Skipped
        );
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_ticket_of_a_marked_code_arrives_skipped_even_with_the_links_complete() {
        let world = World::new().linked();
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(None).unwrap();
                alias.mark_no_stock(true).unwrap();
            });

        let ticket = world.import(&owner(world.company_id)).await;

        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
    }

    #[tokio::test]
    async fn marking_and_linking_exclude_each_other() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");
        let rule = |result: Result<UpdateProductAliasResponse, UseCaseError>| {
            matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "no_stock_with_product",
                    ..
                }))
            )
        };

        relink(&world, &alias, Some(Some(world.soybean)))
            .await
            .unwrap();
        assert!(rule(mark(&world, &alias, true).await));
        relink(&world, &alias, Some(None)).await.unwrap();
        mark(&world, &alias, true).await.unwrap();
        assert!(rule(
            relink(&world, &alias, Some(Some(world.soybean))).await
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["product_alias:update"]),
                    UpdateProductAliasRequest {
                        id: alias.id(),
                        product_id: Some(Some(world.soybean)),
                        no_stock: Some(false),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "no_stock",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn marking_requires_the_permission_and_stays_in_the_company() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.product_alias_of("3");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["product_alias:read"]),
                    UpdateProductAliasRequest {
                        id: alias.id(),
                        product_id: None,
                        no_stock: Some(true),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("product_alias:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateProductAliasRequest {
                        id: alias.id(),
                        product_id: None,
                        no_stock: Some(true),
                    }
                )
                .await,
            Err(UseCaseError::NotFound("product_alias"))
        ));
        assert!(!world.product_alias_of("3").no_stock());
    }
}
