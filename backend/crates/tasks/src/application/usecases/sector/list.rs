use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::sector_repository::SectorFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::page_request;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::value_objects::text::SEARCH;

pub struct ListSectorsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub area_id: Option<Uuid>,
    pub search: Option<String>,
    pub include_removed: bool,
}

pub struct ListSectorsResponse {
    pub data: Vec<Sector>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListSectorsUseCase {
    lookups: Lookups,
}

impl ListSectorsUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSectorsRequest,
    ) -> Result<ListSectorsResponse, UseCaseError> {
        actor.caller().require_user()?;
        let page = page_request(request.page, request.per_page)?;
        let filter = SectorFilter {
            area_id: request.area_id,
            search: SEARCH.optional(request.search.as_deref())?,
            include_removed: request.include_removed,
        };

        let sectors = self
            .lookups
            .sectors
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor.company_id(), &sectors.items).await?;
        Ok(ListSectorsResponse {
            data: sectors.items,
            meta: PageMeta::new(&page, sectors.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
    use crate::application::usecases::fixtures::World;

    fn request() -> ListSectorsRequest {
        ListSectorsRequest {
            page: None,
            per_page: None,
            area_id: None,
            search: None,
            include_removed: false,
        }
    }

    #[tokio::test]
    async fn lists_by_area_name_then_sector_name_with_filters() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let animais = world.area("Animais");
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        let deposito = world.sector(&barracao, "Depósito", 7, &[]);
        let galinheiro = world.sector(&animais, "Galinheiro", 1, &[]);
        let usecase = ListSectorsUseCase::new(world.lookups());

        let all = usecase
            .handle(&world.member(world.joao, &[]), request())
            .await
            .unwrap();
        let in_barracao = usecase
            .handle(
                &world.owner(),
                ListSectorsRequest {
                    area_id: Some(barracao.id()),
                    search: Some(" ofi ".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let elsewhere = usecase.handle(&world.stranger(), request()).await.unwrap();

        assert_eq!(all.data, [galinheiro, deposito, oficina.clone()]);
        assert_eq!(in_barracao.data, [oficina]);
        assert!(elsewhere.data.is_empty());
    }

    #[tokio::test]
    async fn removed_sectors_come_only_on_request_and_the_page_bounds_are_checked() {
        let world = World::new();
        let area = world.area("Barracão");
        let alive = world.sector(&area, "Oficina", 7, &[]);
        let mut gone = world.sector(&area, "Antigo", 7, &[]);
        gone.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(gone)],
                ..Changes::default()
            })
            .await
            .unwrap();
        let usecase = ListSectorsUseCase::new(world.lookups());
        let member = world.member(world.joao, &[]);

        let default = usecase.handle(&member, request()).await.unwrap();
        let with_removed = usecase
            .handle(
                &member,
                ListSectorsRequest {
                    include_removed: true,
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(default.data, [alive]);
        assert_eq!(default.meta.total, 1);
        assert_eq!(with_removed.meta.total, 2);
        for (page, per_page) in [(Some(0), None), (None, Some(0)), (None, Some(101))] {
            assert!(matches!(
                usecase
                    .handle(
                        &member,
                        ListSectorsRequest {
                            page,
                            per_page,
                            ..request()
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(
                    shared_kernel::DomainError::Invalid { .. }
                ))
            ));
        }
    }

    #[tokio::test]
    async fn a_search_of_more_than_200_characters_is_invalid_on_search() {
        let world = World::new();

        let result = ListSectorsUseCase::new(world.lookups())
            .handle(
                &world.owner(),
                ListSectorsRequest {
                    search: Some("s".repeat(201)),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "search",
                ..
            }))
        ));
    }
}
