use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasRepository, ReceivedTickets,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub struct UpdateDiscountAliasRequest {
    pub id: Uuid,
    pub moisture: Option<bool>,
    pub impurity: Option<bool>,
    /// The moisture mark also counts for the tickets already received: how many of them the person
    /// saw that would change, and how many of these would have two moistures. Both or neither.
    pub received_tickets: Option<u32>,
    pub received_with_two_moistures: Option<u32>,
}

impl UpdateDiscountAliasRequest {
    fn received(&self) -> Result<Option<ReceivedTickets>, DomainError> {
        let missing = match (self.received_tickets, self.received_with_two_moistures) {
            (None, None) => return Ok(None),
            (Some(tickets), Some(with_two_moistures)) => {
                return Ok(Some(ReceivedTickets {
                    tickets: tickets.into(),
                    with_two_moistures: with_two_moistures.into(),
                }));
            }
            (None, Some(_)) => "received_tickets",
            (Some(_), None) => "received_with_two_moistures",
        };
        Err(DomainError::Invalid {
            field: missing,
            message:
                "Informe quantos tickets já lançados mudam e quantos deles ficam com duas umidades."
                    .to_string(),
        })
    }
}

pub struct UpdateDiscountAliasResponse {
    pub data: DiscountAlias,
    pub labels: AliasLabels,
}

pub struct UpdateDiscountAliasUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
}

fn received_tickets_changed(now: ReceivedTickets) -> UseCaseError {
    let unbilled = match (now.tickets, now.with_two_moistures) {
        (_, 0) => String::new(),
        (1, _) => " Ele fica com duas umidades e deixa de ser cobrado.".to_string(),
        (_, 1) => " 1 deles fica com duas umidades e deixa de ser cobrado.".to_string(),
        (_, tickets) => {
            format!(" {tickets} deles ficam com duas umidades e deixam de ser cobrados.")
        }
    };
    let now = match now.tickets {
        0 => "nenhum ticket já lançado muda. Confira de novo.".to_string(),
        1 => format!(
            "isto muda a secagem e a taxa de 1 ticket já lançado.{unbilled} Confirme de novo."
        ),
        tickets => format!(
            "isto muda a secagem e a taxa de {tickets} tickets já lançados.{unbilled} Confirme de novo."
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
        let received = request.received()?;
        if received.is_some() {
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

        if alias != previous || received.is_some() {
            let mut after = alias_json(&alias);
            if let Some(received) = received {
                after["received_tickets"] = json!(received.tickets);
                after["received_with_two_moistures"] = json!(received.with_two_moistures);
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
                .save(&alias, &action, received)
                .await?
            {
                return Err(received_tickets_changed(now));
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
                    received_with_two_moistures: None,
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
        (received_tickets, received_with_two_moistures): (Option<u32>, Option<u32>),
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                actor,
                UpdateDiscountAliasRequest {
                    id: world.store.discount_aliases()[0].id(),
                    moisture: Some(moisture),
                    impurity: None,
                    received_tickets,
                    received_with_two_moistures,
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
            let saved = mark_received(&world, &who, moisture, (Some(1), Some(0)))
                .await
                .unwrap();

            assert_eq!(saved.data.moisture(), moisture);
            let action = world.store.actions().pop().unwrap();
            assert_eq!(action.action, "weighing.discount_alias.update");
            assert_eq!(action.actor, *who.caller().kind());
            assert_eq!(action.before.unwrap()["moisture"], !moisture);
            let after = action.after.unwrap();
            assert_eq!(after["moisture"], moisture);
            assert_eq!(after["received_tickets"], 1);
            assert_eq!(after["received_with_two_moistures"], 0);
        }
    }

    #[tokio::test]
    async fn another_number_of_received_tickets_is_refused_with_the_new_one_and_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let before = world.store.actions().len();

        for seen in [(Some(3), Some(0)), (Some(1), Some(1))] {
            let refused = mark_received(&world, &owner(world.company_id), true, seen).await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Conflict { code: "received_tickets_changed", message })
                    if message.contains("a secagem e a taxa de 1 ticket já lançado. Confirme")
            ));
        }
        assert!(!world.store.discount_aliases()[0].moisture());
        assert_eq!(world.store.actions().len(), before);
    }

    #[tokio::test]
    async fn one_of_the_two_numbers_without_the_other_is_invalid_and_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let before = world.store.actions().len();

        for (seen, missing) in [
            ((Some(1), None), "received_with_two_moistures"),
            ((None, Some(0)), "received_tickets"),
        ] {
            let refused = mark_received(&world, &owner(world.company_id), true, seen).await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == missing
            ));
        }
        assert!(!world.store.discount_aliases()[0].moisture());
        assert_eq!(world.store.actions().len(), before);
    }

    #[test]
    fn the_refusal_says_how_many_are_left_with_two_moistures() {
        for (tickets, with_two_moistures, said) in [
            (
                0,
                0,
                "agora nenhum ticket já lançado muda. Confira de novo.",
            ),
            (
                1,
                1,
                "1 ticket já lançado. Ele fica com duas umidades e deixa de ser cobrado. Confirme de novo.",
            ),
            (
                200,
                1,
                "200 tickets já lançados. 1 deles fica com duas umidades e deixa de ser cobrado. Confirme de novo.",
            ),
            (
                200,
                3,
                "200 tickets já lançados. 3 deles ficam com duas umidades e deixam de ser cobrados. Confirme de novo.",
            ),
        ] {
            let refused = received_tickets_changed(ReceivedTickets {
                tickets,
                with_two_moistures,
            });

            assert!(
                matches!(&refused, UseCaseError::Conflict { message, .. } if message.ends_with(said)),
                "{refused:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_integration_key_marks_only_for_the_next_tickets() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let key = integration(world.company_id, &["discount_alias:update"]);

        assert!(matches!(
            mark_received(&world, &key, true, (Some(1), Some(0))).await,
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
                        received_tickets: None,
                        received_with_two_moistures: None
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
                        received_tickets: None,
                        received_with_two_moistures: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
