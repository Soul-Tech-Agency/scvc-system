use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub struct UpdateDiscountAliasRequest {
    pub id: Uuid,
    pub moisture: Option<bool>,
    pub impurity: Option<bool>,
    /// The moisture mark also counts for the tickets already received: how many of them the person
    /// saw that would change.
    pub received_tickets: Option<u32>,
}

pub struct UpdateDiscountAliasResponse {
    pub data: DiscountAlias,
    pub labels: AliasLabels,
}

pub struct UpdateDiscountAliasUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
}

fn received_tickets_changed(tickets: i64) -> UseCaseError {
    let now = match tickets {
        0 => "nenhum ticket já lançado muda. Confira de novo.".to_string(),
        1 => "isto muda a secagem e a taxa de 1 ticket já lançado. Confirme de novo.".to_string(),
        tickets => format!(
            "isto muda a secagem e a taxa de {tickets} tickets já lançados. Confirme de novo."
        ),
    };
    UseCaseError::Conflict {
        code: "received_tickets_changed",
        message: format!("Os tickets mudaram enquanto você conferia: agora {now}"),
    }
}

impl UpdateDiscountAliasUseCase {
    pub fn new(
        discount_alias_repository: Arc<dyn DiscountAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
    ) -> Self {
        Self {
            discount_alias_repository,
            scale_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDiscountAliasRequest,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        actor.require("discount_alias:update")?;
        if request.received_tickets.is_some() {
            actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        }

        let mut alias = self
            .discount_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;
        let previous = alias.clone();
        alias.mark(
            request.moisture.unwrap_or(alias.moisture()),
            request.impurity.unwrap_or(alias.impurity()),
        )?;

        if alias != previous || request.received_tickets.is_some() {
            let mut after = alias_json(&alias);
            if let Some(received) = request.received_tickets {
                after["received_tickets"] = json!(received);
            }
            let action = ActionPerformed::new(
                actor,
                "weighing.discount_alias.update",
                "discount_alias",
                alias.id(),
            )
            .before(alias_json(&previous))
            .after(after);
            if let Some(now) = self
                .discount_alias_repository
                .save(&alias, &action, request.received_tickets)
                .await?
            {
                return Err(received_tickets_changed(now.tickets));
            }
        }

        let labels = labels(
            self.scale_repository.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;
        Ok(UpdateDiscountAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};

    fn usecase(world: &World) -> UpdateDiscountAliasUseCase {
        UpdateDiscountAliasUseCase::new(world.store.clone(), world.store.clone())
    }

    async fn mark(
        world: &World,
        alias: &DiscountAlias,
        moisture: Option<bool>,
        impurity: Option<bool>,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["discount_alias:update"]),
                UpdateDiscountAliasRequest {
                    id: alias.id(),
                    moisture,
                    impurity,
                    received_tickets: None,
                },
            )
            .await
    }

    #[tokio::test]
    async fn marks_a_code_as_moisture_and_unmarks_it_with_an_audit_record() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let marked = mark(&world, &alias, Some(true), None).await.unwrap();
        let unmarked = mark(&world, &alias, Some(false), None).await.unwrap();

        assert!(marked.data.moisture());
        assert_eq!(
            marked.labels.scale_name(world.scale.id()),
            Some("Balança da matriz")
        );
        assert!(!unmarked.data.moisture());
        assert!(!world.store.discount_aliases()[0].moisture());
        let actions: Vec<_> = world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "weighing.discount_alias.update")
            .collect();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].before.as_ref().unwrap()["moisture"], false);
        assert_eq!(actions[0].after.as_ref().unwrap()["moisture"], true);
    }

    #[tokio::test]
    async fn marks_a_code_as_impurity_and_never_together_with_moisture() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let marked = mark(&world, &alias, None, Some(true)).await.unwrap();
        let before = world.store.actions().len();
        let refused = mark(&world, &alias, Some(true), None).await;
        assert_eq!(world.store.actions().len(), before);
        let swapped = mark(&world, &alias, Some(true), Some(false)).await.unwrap();

        assert!(marked.data.impurity() && !marked.data.moisture());
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "discount_mark_conflict",
                ..
            }))
        ));
        assert!(swapped.data.moisture() && !swapped.data.impurity());
        let after = world.store.actions().last().unwrap().after.clone().unwrap();
        assert_eq!(after["moisture"], true);
        assert_eq!(after["impurity"], false);
    }

    #[tokio::test]
    async fn an_absent_or_unchanged_mark_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();
        let before = world.store.actions().len();

        mark(&world, &alias, None, None).await.unwrap();
        mark(&world, &alias, Some(false), None).await.unwrap();

        assert_eq!(world.store.actions().len(), before);
    }

    async fn mark_received(
        world: &World,
        actor: &Actor,
        moisture: bool,
        received_tickets: u32,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                actor,
                UpdateDiscountAliasRequest {
                    id: world.store.discount_aliases()[0].id(),
                    moisture: Some(moisture),
                    impurity: None,
                    received_tickets: Some(received_tickets),
                },
            )
            .await
    }

    #[tokio::test]
    async fn a_mark_for_the_received_tickets_records_how_many_changed() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let who = member(world.company_id, &["discount_alias:update"]);

        for moisture in [true, false] {
            let saved = mark_received(&world, &who, moisture, 1).await.unwrap();

            assert_eq!(saved.data.moisture(), moisture);
            let action = world.store.actions().pop().unwrap();
            assert_eq!(action.action, "weighing.discount_alias.update");
            assert_eq!(action.actor, *who.caller().kind());
            assert_eq!(action.before.unwrap()["moisture"], !moisture);
            let after = action.after.unwrap();
            assert_eq!(after["moisture"], moisture);
            assert_eq!(after["received_tickets"], 1);
        }
    }

    #[tokio::test]
    async fn another_number_of_received_tickets_is_refused_with_the_new_one_and_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let before = world.store.actions().len();

        let refused = mark_received(&world, &owner(world.company_id), true, 3).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Conflict { code: "received_tickets_changed", message })
                if message.contains("a secagem e a taxa de 1 ticket já lançado")
        ));
        assert!(!world.store.discount_aliases()[0].moisture());
        assert_eq!(world.store.actions().len(), before);
    }

    #[tokio::test]
    async fn an_integration_key_marks_only_for_the_next_tickets() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let key = integration(world.company_id, &["discount_alias:update"]);

        assert!(matches!(
            mark_received(&world, &key, true, 1).await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(!world.store.discount_aliases()[0].moisture());
    }

    #[tokio::test]
    async fn requires_discount_alias_update_in_the_active_company() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["discount_alias:read"]),
                    UpdateDiscountAliasRequest {
                        id: alias.id(),
                        moisture: Some(true),
                        impurity: None,
                        received_tickets: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("discount_alias:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateDiscountAliasRequest {
                        id: alias.id(),
                        moisture: Some(true),
                        impurity: None,
                        received_tickets: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
