use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, name_in_use, sector_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{require_active_area, responsibles};
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::{CARETAKER_IDS, CARETAKERS};
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct UpdateSectorRequest {
    pub id: Uuid,
    pub area_id: Option<Uuid>,
    pub name: Option<String>,
    /// `{kind, id}` references; absent = unchanged, `[]` clears.
    pub caretakers: Option<Vec<PersonRef>>,
    /// Legacy: member ids. Sending both fields is refused.
    pub caretaker_ids: Option<Vec<Uuid>>,
    pub what_to_look_at: Option<Option<String>>,
    pub frequency_days: Option<i32>,
}

pub struct UpdateSectorResponse {
    pub data: Sector,
    pub labels: Labels,
}

pub struct UpdateSectorUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl UpdateSectorUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSectorRequest,
    ) -> Result<UpdateSectorResponse, UseCaseError> {
        actor.require("sector:update")?;

        let company_id = actor.company_id();
        let before = self
            .lookups
            .sectors
            .find(company_id, request.id)
            .await?
            .filter(|sector| !sector.is_removed())
            .ok_or(UseCaseError::NotFound("sector"))?;
        let mut sector = before.clone();
        if let Some(name) = request.name.as_deref() {
            sector.rename(name)?;
        }
        let today = today();
        let mut field = CARETAKERS.field;
        if let Some(choice) = responsibles::choice(
            request.caretakers,
            request.caretaker_ids,
            &CARETAKERS,
            &CARETAKER_IDS,
        )? {
            field = choice.rules.field;
            let people = responsibles::chosen(&self.lookups, company_id, &choice, today).await?;
            sector.set_caretakers(choice.rules, &people)?;
        }
        if let Some(what_to_look_at) = request.what_to_look_at.as_ref() {
            sector.set_what_to_look_at(what_to_look_at.as_deref())?;
        }
        if let Some(frequency_days) = request.frequency_days {
            sector.set_frequency_days(frequency_days)?;
        }
        if let Some(area_id) = request.area_id {
            sector.move_to(area_id);
        }

        if sector != before {
            if sector.area_id() != before.area_id() {
                require_active_area(&*self.lookups.areas, company_id, sector.area_id()).await?;
            }
            // D-3: a caretaker already on the sector (read-normalized) is kept even if they left;
            // only the added ones must be current members or employees of the company (C4).
            let kept =
                responsibles::canonical(&self.lookups, company_id, before.caretakers(), today)
                    .await?;
            responsibles::require_current(
                &self.lookups,
                company_id,
                &responsibles::added(&kept, sector.caretakers()),
                field,
                today,
            )
            .await?;
            if self
                .lookups
                .sectors
                .name_taken(company_id, sector.name(), Some(sector.id()))
                .await?
            {
                return Err(name_in_use());
            }

            let action = ActionPerformed::new(actor, "tasks.sector.update", "sector", sector.id())
                .before(sector_state(&before))
                .after(sector_state(&sector))
                .personal_fields(PERSONAL_FIELDS);
            self.unit_of_work
                .commit(Changes {
                    sectors: vec![Stored::Changed(sector.clone())],
                    actions: vec![action],
                    ..Changes::default()
                })
                .await?;
        }

        let labels = labels_of(&self.lookups, company_id, std::slice::from_ref(&sector)).await?;
        Ok(UpdateSectorResponse {
            data: sector,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> UpdateSectorUseCase {
        UpdateSectorUseCase::new(world.lookups(), world.store.clone())
    }

    fn change(id: Uuid) -> UpdateSectorRequest {
        UpdateSectorRequest {
            id,
            area_id: None,
            name: None,
            caretakers: None,
            caretaker_ids: None,
            what_to_look_at: None,
            frequency_days: None,
        }
    }

    #[tokio::test]
    async fn moves_the_sector_and_changes_any_field() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let animais = world.area("Animais");
        let sector = world.sector(&barracao, "Galinheiro", 7, &[world.joao]);

        let response = usecase(&world)
            .handle(
                &world.owner(),
                UpdateSectorRequest {
                    area_id: Some(animais.id()),
                    caretaker_ids: Some(vec![world.pedro]),
                    what_to_look_at: Some(Some("Água e ração".to_string())),
                    frequency_days: Some(1),
                    ..change(sector.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.area_id(), animais.id());
        assert_eq!(response.data.caretakers(), [PersonRef::Member(world.pedro)]);
        assert_eq!(response.data.what_to_look_at(), Some("Água e ração"));
        assert_eq!(response.data.frequency_days(), 1);
        let stored = world.store.sector(sector.id()).unwrap();
        assert_eq!(stored.version(), sector.version() + 1);
        assert_eq!(
            (
                stored.area_id(),
                stored.caretakers(),
                stored.frequency_days()
            ),
            (animais.id(), &[PersonRef::Member(world.pedro)][..], 1)
        );
        assert_eq!(world.store.actions()[0].action, "tasks.sector.update");
    }

    #[tokio::test]
    async fn keeps_a_caretaker_who_left_but_refuses_a_new_one_who_is_not_a_member() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        world.members.leave(world.company_id, world.pedro);

        let kept = usecase(&world)
            .handle(
                &world.owner(),
                UpdateSectorRequest {
                    caretaker_ids: Some(vec![world.pedro, world.joao]),
                    ..change(sector.id())
                },
            )
            .await;
        let refused = usecase(&world)
            .handle(
                &world.owner(),
                UpdateSectorRequest {
                    caretaker_ids: Some(vec![Uuid::now_v7()]),
                    ..change(sector.id())
                },
            )
            .await;

        assert!(kept.is_ok());
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "caretaker_ids",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn clears_what_to_look_at_and_an_unchanged_sector_writes_nothing() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateSectorRequest {
                    name: Some("Oficina".to_string()),
                    what_to_look_at: Some(None),
                    ..change(sector.id())
                },
            )
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_area_or_a_name_in_use_is_refused() {
        let world = World::new();
        let area = world.area("Barracão");
        world.sector(&area, "Depósito", 7, &[]);
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let mut removed =
            crate::enterprise::entities::area::Area::new(world.company_id, "Antiga").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed.clone());

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateSectorRequest {
                        area_id: Some(removed.id()),
                        ..change(sector.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "area_id",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateSectorRequest {
                        name: Some("DEPÓSITO".to_string()),
                        ..change(sector.id())
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "sector_name_in_use",
                ..
            })
        ));
    }

    fn invalid_of(result: Result<UpdateSectorResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a sector"),
        }
    }

    #[tokio::test]
    async fn a_removed_sector_and_another_companys_are_not_found() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let mut gone = world.sector(&area, "Antigo", 7, &[]);
        gone.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(gone.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();
        let rename = |id: Uuid| UpdateSectorRequest {
            name: Some("Outro".to_string()),
            ..change(id)
        };

        let removed = usecase(&world)
            .handle(&world.owner(), rename(gone.id()))
            .await;
        let foreign = usecase(&world)
            .handle(&world.stranger(), rename(sector.id()))
            .await;

        assert!(matches!(removed, Err(UseCaseError::NotFound("sector"))));
        assert!(matches!(foreign, Err(UseCaseError::NotFound("sector"))));
        assert_eq!(world.store.sector(sector.id()).unwrap().name(), "Oficina");
    }

    #[tokio::test]
    async fn the_frequency_and_the_texts_keep_their_limits_on_update() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let edit = |request: UpdateSectorRequest| {
            let usecase = usecase(&world);
            let owner = world.owner();
            async move { usecase.handle(&owner, request).await }
        };

        let zero = edit(UpdateSectorRequest {
            frequency_days: Some(0),
            ..change(sector.id())
        })
        .await;
        let too_many_days = edit(UpdateSectorRequest {
            frequency_days: Some(366),
            ..change(sector.id())
        })
        .await;
        let blank = edit(UpdateSectorRequest {
            name: Some("   ".to_string()),
            ..change(sector.id())
        })
        .await;
        let four = edit(UpdateSectorRequest {
            caretaker_ids: Some(vec![world.ana, world.joao, world.pedro, Uuid::now_v7()]),
            ..change(sector.id())
        })
        .await;
        let every_day = edit(UpdateSectorRequest {
            frequency_days: Some(1),
            ..change(sector.id())
        })
        .await
        .unwrap();
        let every_year = edit(UpdateSectorRequest {
            frequency_days: Some(365),
            ..change(sector.id())
        })
        .await
        .unwrap();

        assert_eq!(
            invalid_of(zero),
            (
                "frequency_days",
                "Informe de quantos em quantos dias o setor é vistoriado.".to_string()
            )
        );
        assert_eq!(invalid_of(too_many_days).0, "frequency_days");
        assert_eq!(
            invalid_of(blank),
            ("name", "Informe o nome do setor.".to_string())
        );
        assert_eq!(
            invalid_of(four),
            (
                "caretaker_ids",
                "Escolha no máximo 3 responsáveis pelo setor.".to_string()
            )
        );
        assert_eq!(every_day.data.frequency_days(), 1);
        assert_eq!(every_year.data.frequency_days(), 365);
        assert_eq!(world.store.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_audit_keeps_before_and_after_and_marks_what_to_look_at_as_personal() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.joao]);

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateSectorRequest {
                    what_to_look_at: Some(Some("Telhado".to_string())),
                    caretaker_ids: Some(vec![world.pedro]),
                    ..change(sector.id())
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.sector.update");
        let (before, after) = (
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        );
        assert_eq!(before["what_to_look_at"], serde_json::Value::Null);
        assert_eq!(after["what_to_look_at"], "Telhado");
        assert_eq!(
            before["caretakers"],
            serde_json::json!([{"kind": "member", "id": world.joao}])
        );
        assert_eq!(
            after["caretakers"],
            serde_json::json!([{"kind": "member", "id": world.pedro}])
        );
        assert_eq!(action.personal_fields, ["/what_to_look_at"]);
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn needs_sector_update() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:create"]),
                    change(sector.id())
                )
                .await,
            Err(UseCaseError::Forbidden("sector:update"))
        ));
    }
}
