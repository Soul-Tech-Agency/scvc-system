use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, name_in_use, sector_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{require_active_area, responsibles};
use crate::enterprise::entities::sector::{NewSector, Sector};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::{CARETAKER_IDS, CARETAKERS};
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct RegisterSectorRequest {
    pub area_id: Uuid,
    pub name: String,
    /// `{kind, id}` references (ADR 0021 Erratum 2); absent = none.
    pub caretakers: Option<Vec<PersonRef>>,
    /// Legacy: member ids. Sending both fields is refused.
    pub caretaker_ids: Option<Vec<Uuid>>,
    pub what_to_look_at: Option<String>,
    pub frequency_days: Option<i32>,
}

pub struct RegisterSectorResponse {
    pub data: Sector,
    pub labels: Labels,
}

pub struct RegisterSectorUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RegisterSectorUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSectorRequest,
    ) -> Result<RegisterSectorResponse, UseCaseError> {
        actor.require("sector:create")?;

        let company_id = actor.company_id();
        let today = today();
        let (rules, people) = match responsibles::choice(
            request.caretakers,
            request.caretaker_ids,
            &CARETAKERS,
            &CARETAKER_IDS,
        )? {
            Some(choice) => (
                choice.rules,
                responsibles::chosen(&self.lookups, company_id, &choice, today).await?,
            ),
            None => (&CARETAKERS, Vec::new()),
        };
        let sector = Sector::new(NewSector {
            company_id,
            area_id: request.area_id,
            name: &request.name,
            rules,
            caretakers: &people,
            what_to_look_at: request.what_to_look_at.as_deref(),
            frequency_days: request.frequency_days,
        })?;
        require_active_area(&*self.lookups.areas, company_id, sector.area_id()).await?;
        responsibles::require_current(
            &self.lookups,
            company_id,
            sector.caretakers(),
            rules.field,
            today,
        )
        .await?;
        if self
            .lookups
            .sectors
            .name_taken(actor.company_id(), sector.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "tasks.sector.register", "sector", sector.id())
            .after(sector_state(&sector))
            .personal_fields(PERSONAL_FIELDS);
        self.unit_of_work
            .commit(Changes {
                sectors: vec![Stored::New(sector.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        let labels = labels_of(
            &self.lookups,
            actor.company_id(),
            std::slice::from_ref(&sector),
        )
        .await?;
        Ok(RegisterSectorResponse {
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

    fn usecase(world: &World) -> RegisterSectorUseCase {
        RegisterSectorUseCase::new(world.lookups(), world.store.clone())
    }

    fn request(
        area_id: Uuid,
        name: &str,
        caretakers: Vec<Uuid>,
        frequency: Option<i32>,
    ) -> RegisterSectorRequest {
        RegisterSectorRequest {
            area_id,
            name: name.to_string(),
            caretakers: None,
            caretaker_ids: Some(caretakers),
            what_to_look_at: Some("Telhado e goteiras".to_string()),
            frequency_days: frequency,
        }
    }

    fn invalid_field(
        result: Result<RegisterSectorResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a sector"),
        }
    }

    #[tokio::test]
    async fn registers_a_sector_with_its_caretakers_and_names_them() {
        let world = World::new();
        let area = world.area("Barracão");

        let response = usecase(&world)
            .handle(
                &world.owner(),
                request(area.id(), "Oficina", vec![world.joao], Some(7)),
            )
            .await
            .unwrap();

        assert_eq!(response.data.caretakers(), [PersonRef::Member(world.joao)]);
        assert_eq!(response.labels.area(area.id()).unwrap().name(), "Barracão");
        assert_eq!(
            response.labels.person(world.joao).name.as_deref(),
            Some("João")
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.sector.register");
        assert_eq!(action.personal_fields, ["/what_to_look_at"]);
    }

    #[tokio::test]
    async fn a_name_used_by_another_sector_of_the_company_is_a_conflict() {
        let world = World::new();
        let area = world.area("Barracão");
        let other = world.area("Animais");
        world.sector(&other, "Oficina", 7, &[]);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    request(area.id(), "oficina", vec![], Some(1))
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "sector_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn four_caretakers_or_a_zero_frequency_are_invalid() {
        let world = World::new();
        let area = world.area("Barracão");
        let four = vec![world.ana, world.joao, world.pedro, uuid::Uuid::now_v7()];

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&world.owner(), request(area.id(), "Oficina", four, Some(7)))
                    .await
            ),
            (
                "caretaker_ids",
                "Escolha no máximo 3 responsáveis pelo setor.".to_string()
            )
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        request(area.id(), "Oficina", vec![], Some(0))
                    )
                    .await
            ),
            (
                "frequency_days",
                "Informe de quantos em quantos dias o setor é vistoriado.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn a_caretaker_must_be_a_member_and_the_area_active() {
        let world = World::new();
        let area = world.area("Barracão");
        let mut removed =
            crate::enterprise::entities::area::Area::new(world.company_id, "Antiga").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed.clone());

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        request(area.id(), "Oficina", vec![Uuid::now_v7()], Some(7))
                    )
                    .await
            ),
            (
                "caretaker_ids",
                "Escolha um membro ou um funcionário atual da companhia.".to_string()
            )
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        request(removed.id(), "Oficina", vec![], Some(7))
                    )
                    .await
            ),
            ("area_id", "Escolha uma área ativa.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.stranger(),
                        request(area.id(), "Oficina", vec![], Some(7))
                    )
                    .await
            )
            .0,
            "area_id"
        );
    }

    #[tokio::test]
    async fn the_frequency_is_accepted_from_1_to_365_days_and_required() {
        let world = World::new();
        let area = world.area("Barracão");
        let register = |name: &str, frequency: Option<i32>| {
            let usecase = usecase(&world);
            let owner = world.owner();
            let request = request(area.id(), name, vec![], frequency);
            async move { usecase.handle(&owner, request).await }
        };

        assert!(register("Diário", Some(1)).await.is_ok());
        assert!(register("Anual", Some(365)).await.is_ok());
        for refused in [Some(366), Some(-1), None] {
            assert_eq!(
                invalid_field(register("Outro", refused).await),
                (
                    "frequency_days",
                    "Informe de quantos em quantos dias o setor é vistoriado.".to_string()
                )
            );
        }
        assert_eq!(world.store.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_name_and_what_to_look_at_obey_their_texts_rules() {
        let world = World::new();
        let area = world.area("Barracão");
        let named = |name: String| request(area.id(), &name, vec![], Some(7));

        let blank = usecase(&world)
            .handle(&world.owner(), named("  ".to_string()))
            .await;
        let long = usecase(&world)
            .handle(&world.owner(), named("n".repeat(201)))
            .await;
        let broken = usecase(&world)
            .handle(&world.owner(), named("Ofi\ncina".to_string()))
            .await;
        let long_look = usecase(&world)
            .handle(
                &world.owner(),
                RegisterSectorRequest {
                    what_to_look_at: Some("o".repeat(10_001)),
                    ..named("Oficina".to_string())
                },
            )
            .await;

        assert_eq!(
            invalid_field(blank),
            ("name", "Informe o nome do setor.".to_string())
        );
        assert_eq!(invalid_field(long).0, "name");
        assert_eq!(invalid_field(broken).0, "name");
        assert_eq!(invalid_field(long_look).0, "what_to_look_at");
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_sector_frees_its_name_and_the_name_is_compared_trimmed_and_without_case() {
        let world = World::new();
        let area = world.area("Barracão");
        let mut old = world.sector(&area, "Oficina", 7, &[]);
        let usecase = usecase(&world);

        let taken = usecase
            .handle(
                &world.owner(),
                request(area.id(), "  OFICINA ", vec![], Some(7)),
            )
            .await;
        old.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(old)],
                ..Changes::default()
            })
            .await
            .unwrap();
        let reused = usecase
            .handle(
                &world.owner(),
                request(area.id(), "Oficina", vec![], Some(7)),
            )
            .await;

        assert!(matches!(
            taken,
            Err(UseCaseError::Conflict {
                code: "sector_name_in_use",
                ..
            })
        ));
        assert!(reused.is_ok());
    }

    #[tokio::test]
    async fn repeated_caretakers_collapse_and_the_audit_marks_only_what_to_look_at_as_personal() {
        let world = World::new();
        let area = world.area("Barracão");

        let response = usecase(&world)
            .handle(
                &world.owner(),
                request(
                    area.id(),
                    "Oficina",
                    vec![world.pedro, world.joao, world.pedro],
                    Some(7),
                ),
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.caretakers(),
            PersonRef::members(&[world.pedro, world.joao])
        );
        let action = &world.store.actions()[0];
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["name"], "Oficina");
        assert_eq!(after["what_to_look_at"], "Telhado e goteiras");
        assert_eq!(after["frequency_days"], 7);
        assert_eq!(action.personal_fields, ["/what_to_look_at"]);
        assert!(action.subject_ids.is_empty());
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn needs_sector_create() {
        let world = World::new();
        let area = world.area("Barracão");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["observation:create"]),
                    request(area.id(), "Oficina", vec![], Some(7))
                )
                .await,
            Err(UseCaseError::Forbidden("sector:create"))
        ));
    }
}
