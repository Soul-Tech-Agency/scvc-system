use std::sync::Arc;

use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::participant_alias_repository::{
    ParticipantAliasFilter, ParticipantAliasRepository,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::{AliasLabels, name_search};
use crate::enterprise::entities::participant_alias::ParticipantAlias;

#[derive(Default)]
pub struct ListParticipantAliasesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub scale_id: Option<Uuid>,
    pub partner_type: Option<String>,
    pub linked: Option<bool>,
    pub partner_id: Option<Uuid>,
    pub search: Option<String>,
}

pub struct ListParticipantAliasesResponse {
    pub data: Vec<ParticipantAlias>,
    pub labels: AliasLabels,
    pub meta: PageMeta,
}

pub struct ListParticipantAliasesUseCase {
    participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl ListParticipantAliasesUseCase {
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
        request: ListParticipantAliasesRequest,
    ) -> Result<ListParticipantAliasesResponse, UseCaseError> {
        actor.require("participant_alias:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = ParticipantAliasFilter {
            scale_id: request.scale_id,
            partner_type: request
                .partner_type
                .as_deref()
                .map(str::parse::<PartnerType>)
                .transpose()?,
            linked: request.linked,
            partner_id: request.partner_id,
            search: name_search(request.search.as_deref())?,
        };

        let aliases = self
            .participant_alias_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let references: Vec<&ParticipantAlias> = aliases.items.iter().collect();
        let labels = labels(
            self.scale_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            &references,
        )
        .await?;

        Ok(ListParticipantAliasesResponse {
            data: aliases.items,
            labels,
            meta: PageMeta::new(&page, aliases.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::value_objects::participant_link::ParticipantLink;

    fn usecase(world: &World) -> ListParticipantAliasesUseCase {
        ListParticipantAliasesUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
        )
    }

    async fn codes(world: &World, request: ListParticipantAliasesRequest) -> Vec<String> {
        usecase(world)
            .handle(
                &member(world.company_id, &["participant_alias:read"]),
                request,
            )
            .await
            .unwrap()
            .data
            .iter()
            .map(|alias| alias.external_id().to_string())
            .collect()
    }

    #[tokio::test]
    async fn filters_by_link_role_partner_and_a_search_without_accents() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.participants[0].external_id = "87".to_string();
        request.participants[0].name = "MARCO ANTÔNIO".to_string();
        world.import_request(request).await;
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "87").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::Partner(world.marco)).unwrap()
            });

        assert_eq!(
            codes(
                &world,
                ListParticipantAliasesRequest {
                    linked: Some(false),
                    ..ListParticipantAliasesRequest::default()
                }
            )
            .await,
            ["7"]
        );
        assert_eq!(
            codes(
                &world,
                ListParticipantAliasesRequest {
                    linked: Some(true),
                    partner_type: Some("producer".to_string()),
                    ..ListParticipantAliasesRequest::default()
                }
            )
            .await,
            ["87", "15"]
        );
        assert_eq!(
            codes(
                &world,
                ListParticipantAliasesRequest {
                    partner_id: Some(world.marco),
                    ..ListParticipantAliasesRequest::default()
                }
            )
            .await,
            ["15"]
        );
        assert_eq!(
            codes(
                &world,
                ListParticipantAliasesRequest {
                    search: Some("marco antonio".to_string()),
                    ..ListParticipantAliasesRequest::default()
                }
            )
            .await,
            ["87"]
        );
        assert!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    ListParticipantAliasesRequest::default()
                )
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_search_also_matches_the_code_without_capitals_or_punctuation() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.participants[0].external_id = "PRD-087".to_string();
        request.participants[0].name = String::new();
        world.import_request(request).await;

        for (search, expected) in [("prd087", "PRD-087"), ("Prd-08", "PRD-087"), ("15", "15")] {
            assert_eq!(
                codes(
                    &world,
                    ListParticipantAliasesRequest {
                        search: Some(search.to_string()),
                        ..ListParticipantAliasesRequest::default()
                    }
                )
                .await,
                [expected],
                "{search}"
            );
        }
    }

    #[tokio::test]
    async fn the_code_search_matches_inside_the_code_and_keeps_the_other_filters() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.participants[0].external_id = "PRD-087".to_string();
        request.participants[0].name = "Silo 15".to_string();
        request.participants[1].external_id = "PRD-087".to_string();
        request.participants[1].name = String::new();
        world.import_request(request).await;
        world.store.update_participant_alias(
            world.alias_of(PartnerType::Driver, "PRD-087").id(),
            |alias| alias.relink(ParticipantLink::Partner(world.joao)).unwrap(),
        );
        let list = |request: ListParticipantAliasesRequest| {
            let usecase = usecase(&world);
            let actor = member(world.company_id, &["participant_alias:read"]);
            async move {
                let mut found: Vec<(PartnerType, String)> = usecase
                    .handle(&actor, request)
                    .await
                    .unwrap()
                    .data
                    .iter()
                    .map(|alias| (alias.partner_type(), alias.external_id().to_string()))
                    .collect();
                found.sort_by_key(|(partner_type, code)| (partner_type.as_str(), code.clone()));
                found
            }
        };
        let search = |text: &str| ListParticipantAliasesRequest {
            search: Some(text.to_string()),
            ..ListParticipantAliasesRequest::default()
        };

        assert_eq!(
            list(search("087")).await,
            [
                (PartnerType::Driver, "PRD-087".to_string()),
                (PartnerType::Producer, "PRD-087".to_string())
            ]
        );
        assert_eq!(
            list(ListParticipantAliasesRequest {
                partner_type: Some("driver".to_string()),
                ..search("prd087")
            })
            .await,
            [(PartnerType::Driver, "PRD-087".to_string())]
        );
        assert_eq!(
            list(ListParticipantAliasesRequest {
                linked: Some(false),
                ..search("prd087")
            })
            .await,
            [(PartnerType::Producer, "PRD-087".to_string())]
        );
        assert_eq!(
            list(ListParticipantAliasesRequest {
                partner_id: Some(world.joao),
                ..search("prd087")
            })
            .await,
            [(PartnerType::Driver, "PRD-087".to_string())]
        );
        assert_eq!(
            list(search("15")).await,
            [
                (PartnerType::Producer, "15".to_string()),
                (PartnerType::Producer, "PRD-087".to_string())
            ]
        );
        assert!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), search("prd087"))
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn requires_participant_alias_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    ListParticipantAliasesRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden("participant_alias:read"))
        ));
    }

    #[tokio::test]
    async fn pages_come_newest_first_and_stay_between_one_and_a_hundred() {
        let world = World::new();
        for (index, code) in ["15", "87", "99"].into_iter().enumerate() {
            let mut request = world.request();
            request.external_id = format!("{}", 9000 + index);
            request.participants.truncate(1);
            request.participants[0].external_id = code.to_string();
            request.participants[0].name = format!("Produtor {code}");
            world.import_request(request).await;
        }
        let reader = owner(world.company_id);
        let list = usecase(&world);
        let page = |page: Option<u32>, per_page: Option<u32>| {
            list.handle(
                &reader,
                ListParticipantAliasesRequest {
                    page,
                    per_page,
                    ..ListParticipantAliasesRequest::default()
                },
            )
        };
        let codes = |response: &ListParticipantAliasesResponse| {
            response
                .data
                .iter()
                .map(|alias| alias.external_id().to_string())
                .collect::<Vec<_>>()
        };

        let first = page(Some(1), Some(2)).await.unwrap();
        let second = page(Some(2), Some(2)).await.unwrap();
        let defaults = page(None, None).await.unwrap();

        assert_eq!(codes(&first), ["99", "87"]);
        assert_eq!(codes(&second), ["15"]);
        assert_eq!(
            (first.meta.page, first.meta.per_page, first.meta.total),
            (1, 2, 3)
        );
        assert_eq!((defaults.meta.page, defaults.meta.per_page), (1, 20));
        for (bad_page, bad_per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            match page(bad_page, bad_per_page).await {
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                    field: actual,
                    ..
                })) => assert_eq!(actual, field),
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }
}
