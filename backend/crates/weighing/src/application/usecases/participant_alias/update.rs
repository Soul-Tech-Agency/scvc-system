use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::participant_alias_repository::ParticipantAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::{AliasLabels, unique};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::value_objects::participant_link::ParticipantLink;

pub struct UpdateParticipantAliasRequest {
    pub id: Uuid,
    pub partner_id: Option<Option<Uuid>>,
    pub own_stock: Option<bool>,
}

pub struct UpdateParticipantAliasResponse {
    pub data: ParticipantAlias,
    pub labels: AliasLabels,
}

pub struct UpdateParticipantAliasUseCase {
    participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

fn next_link(
    current: ParticipantLink,
    partner_id: Option<Option<Uuid>>,
    own_stock: Option<bool>,
) -> Result<ParticipantLink, DomainError> {
    match (partner_id, own_stock) {
        (Some(Some(_)), Some(true)) => Err(DomainError::Invalid {
            field: "own_stock",
            message: "Escolha um parceiro ou o estoque da companhia, não os dois.".to_string(),
        }),
        (Some(Some(partner_id)), _) => Ok(ParticipantLink::Partner(partner_id)),
        (_, Some(true)) => Ok(ParticipantLink::OwnStock),
        (Some(None), _) | (_, Some(false)) => {
            let keeps = match current {
                ParticipantLink::Partner(_) => partner_id.is_none(),
                ParticipantLink::OwnStock => own_stock.is_none(),
                ParticipantLink::Unlinked => false,
            };
            Ok(if keeps {
                current
            } else {
                ParticipantLink::Unlinked
            })
        }
        (None, None) => Ok(current),
    }
}

impl UpdateParticipantAliasUseCase {
    pub fn new(
        participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            participant_alias_repository,
            scale_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateParticipantAliasRequest,
    ) -> Result<UpdateParticipantAliasResponse, UseCaseError> {
        actor.require("participant_alias:update")?;

        let mut alias = self
            .participant_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("participant_alias"))?;
        let previous = alias.clone();
        let link = next_link(alias.link(), request.partner_id, request.own_stock)?;

        if link != previous.link() {
            if let ParticipantLink::Partner(partner_id) = link
                && !self
                    .partner_directory
                    .exists(actor.company_id(), partner_id)
                    .await?
            {
                return Err(UseCaseError::NotFound("partner"));
            }
            alias.relink(link)?;
            let action = ActionPerformed::new(
                actor,
                "weighing.participant_alias.update",
                "participant_alias",
                alias.id(),
            )
            .before(alias_json(&previous))
            .after(alias_json(&alias))
            .personal_fields(["/external_id", "/name"])
            .subject_ids(unique(
                previous.partner_id().into_iter().chain(alias.partner_id()),
            ));
            self.participant_alias_repository
                .save(&alias, &action)
                .await?;
        }

        let labels = labels(
            self.scale_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;
        Ok(UpdateParticipantAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> UpdateParticipantAliasUseCase {
        UpdateParticipantAliasUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
        )
    }

    async fn relink(
        world: &World,
        alias: &ParticipantAlias,
        partner_id: Option<Option<Uuid>>,
        own_stock: Option<bool>,
    ) -> Result<ParticipantAlias, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["participant_alias:update"]),
                UpdateParticipantAliasRequest {
                    id: alias.id(),
                    partner_id,
                    own_stock,
                },
            )
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn links_a_producer_to_a_partner_and_then_to_the_company_own_stock_and_unlinks_it() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.alias_of(PartnerType::Producer, "15");

        let linked = relink(&world, &alias, Some(Some(world.marco)), None)
            .await
            .unwrap();
        let own = relink(&world, &alias, None, Some(true)).await.unwrap();
        let unlinked = relink(&world, &alias, Some(None), Some(false))
            .await
            .unwrap();

        assert_eq!(linked.link(), ParticipantLink::Partner(world.marco));
        assert_eq!(own.link(), ParticipantLink::OwnStock);
        assert_eq!(unlinked.link(), ParticipantLink::Unlinked);
        assert_eq!(unlinked.name(), alias.name());
        let actions = world.store.actions();
        let first = actions
            .iter()
            .find(|action| action.action == "weighing.participant_alias.update")
            .unwrap();
        assert_eq!(first.subject_ids, [world.marco]);
        assert_eq!(first.personal_fields, ["/external_id", "/name"]);
        assert_eq!(
            first.after.as_ref().unwrap()["partner_id"],
            world.marco.to_string()
        );
    }

    #[tokio::test]
    async fn relinking_lists_the_partner_before_and_after_as_subjects() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");

        relink(&world, &alias, Some(Some(world.joao)), None)
            .await
            .unwrap();
        relink(&world, &alias, None, Some(true)).await.unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].subject_ids, unique([world.marco, world.joao]));
        assert_eq!(actions[1].subject_ids, [world.joao]);
        for action in &actions {
            assert_eq!(action.action, "weighing.participant_alias.update");
            assert_eq!(action.entity, "participant_alias");
            assert_eq!(action.entity_id, alias.id());
            assert_eq!(action.personal_fields, ["/external_id", "/name"]);
            for state in [&action.before, &action.after] {
                assert_eq!(state.as_ref().unwrap()["name"], "Marco");
            }
        }
        assert_eq!(
            actions[0].before.as_ref().unwrap()["partner_id"],
            world.marco.to_string()
        );
        assert_eq!(
            actions[0].after.as_ref().unwrap()["partner_id"],
            world.joao.to_string()
        );
        assert!(actions[1].after.as_ref().unwrap()["partner_id"].is_null());
    }

    #[tokio::test]
    async fn the_code_of_the_alias_is_personal_because_a_scale_may_use_a_cpf_or_cnpj() {
        let world = World::new();
        let alias = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            PartnerType::Producer,
            "123.456.789-09",
            Some("Marco"),
        )
        .unwrap();
        world.store.add_participant_alias(alias.clone());

        relink(&world, &alias, Some(Some(world.marco)), None)
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert!(
            actions[0]
                .personal_fields
                .contains(&"/external_id".to_string())
        );
        for state in [&actions[0].before, &actions[0].after] {
            assert_eq!(
                state.as_ref().unwrap().pointer("/external_id"),
                Some(&serde_json::Value::from("123.456.789-09"))
            );
        }
    }

    #[tokio::test]
    async fn only_ids_types_and_times_stay_unmarked_in_the_audited_alias() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");
        let allowed = [
            "company_id",
            "created_at",
            "id",
            "partner_id",
            "partner_type",
            "scale_id",
        ];

        relink(&world, &alias, Some(Some(world.joao)), None)
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        for state in [
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        ] {
            for (key, value) in state.as_object().unwrap() {
                if value.is_string() {
                    assert!(
                        action.personal_fields.contains(&format!("/{key}"))
                            || allowed.contains(&key.as_str()),
                        "/{key} is text and not declared personal"
                    );
                }
            }
            for pointer in &action.personal_fields {
                assert!(state.pointer(pointer).is_some(), "{pointer}");
            }
        }
    }

    #[tokio::test]
    async fn linking_never_changes_a_ticket() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let alias = world.alias_of(PartnerType::Producer, "15");

        relink(&world, &alias, Some(Some(world.marco)), None)
            .await
            .unwrap();

        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.alias_of(PartnerType::Producer, "15");

        assert!(matches!(
            relink(&world, &alias, Some(Some(Uuid::now_v7())), None).await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_eq!(
            world.alias_of(PartnerType::Producer, "15").link(),
            ParticipantLink::Unlinked
        );
    }

    #[tokio::test]
    async fn only_a_producer_goes_to_the_own_stock_and_never_with_a_partner() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let driver = world.alias_of(PartnerType::Driver, "7");
        let producer = world.alias_of(PartnerType::Producer, "15");

        assert!(matches!(
            relink(&world, &driver, None, Some(true)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "own_stock_not_producer",
                ..
            }))
        ));
        assert!(matches!(
            relink(&world, &producer, Some(Some(world.marco)), Some(true)).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "own_stock",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_same_link_writes_nothing() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");

        relink(&world, &alias, Some(Some(world.marco)), Some(false))
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_participant_alias_update_in_the_active_company() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["participant_alias:read"]),
                    UpdateParticipantAliasRequest {
                        id: alias.id(),
                        partner_id: Some(None),
                        own_stock: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("participant_alias:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateParticipantAliasRequest {
                        id: alias.id(),
                        partner_id: Some(None),
                        own_stock: None,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("participant_alias"))
        ));
    }

    #[test]
    fn a_partial_body_keeps_what_it_does_not_mention() {
        let partner = Uuid::now_v7();

        assert_eq!(
            next_link(ParticipantLink::OwnStock, Some(None), None).unwrap(),
            ParticipantLink::OwnStock
        );
        assert_eq!(
            next_link(ParticipantLink::Partner(partner), None, Some(false)).unwrap(),
            ParticipantLink::Partner(partner)
        );
        assert_eq!(
            next_link(ParticipantLink::Partner(partner), Some(None), None).unwrap(),
            ParticipantLink::Unlinked
        );
        assert_eq!(
            next_link(ParticipantLink::OwnStock, None, Some(false)).unwrap(),
            ParticipantLink::Unlinked
        );
    }
}
