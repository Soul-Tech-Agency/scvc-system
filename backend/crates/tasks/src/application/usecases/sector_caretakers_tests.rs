//! ADR 0021 Erratum 2 (E4): sector caretakers as `{kind, id}` and a finding's default responsibles.
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::fixtures::{World, days_from_today};
use crate::application::usecases::labels::ResponsibleStatus;
use crate::application::usecases::observation::ActionRequest;
use crate::application::usecases::observation::register::{
    RegisterObservationRequest, RegisterObservationUseCase,
};
use crate::application::usecases::sector::get::{GetSectorRequest, GetSectorUseCase};
use crate::application::usecases::sector::register::{
    RegisterSectorRequest, RegisterSectorUseCase,
};
use crate::application::usecases::sector::update::{UpdateSectorRequest, UpdateSectorUseCase};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::sector::{NewSector, Sector};
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::person_ref::PersonRef;

const NOT_CURRENT: &str = "Escolha um membro ou um funcionário atual da companhia.";

fn hire(world: &World, name: &str, user: Option<Uuid>) -> Uuid {
    let partner = Uuid::now_v7();
    world
        .employees
        .hire(world.company_id, partner, name, days_from_today(-30), user);
    partner
}

fn register(
    area: &Area,
    name: &str,
    caretakers: Option<Vec<PersonRef>>,
    ids: Option<Vec<Uuid>>,
) -> RegisterSectorRequest {
    RegisterSectorRequest {
        area_id: area.id(),
        name: name.to_string(),
        caretakers,
        caretaker_ids: ids,
        what_to_look_at: None,
        frequency_days: Some(7),
    }
}

fn update(sector: &Sector, caretakers: Vec<PersonRef>) -> UpdateSectorRequest {
    UpdateSectorRequest {
        id: sector.id(),
        area_id: None,
        name: None,
        caretakers: Some(caretakers),
        caretaker_ids: None,
        what_to_look_at: None,
        frequency_days: None,
    }
}

fn invalid(result: Result<impl Sized, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
        Err(other) => panic!("expected invalid, got {other:?}"),
        Ok(_) => panic!("expected invalid, got success"),
    }
}

fn finding(sector: &Sector) -> RegisterObservationRequest {
    RegisterObservationRequest {
        date: None,
        task_id: None,
        routine_run_id: None,
        sector_id: Some(sector.id()),
        point: None,
        text: "Correia solta".to_string(),
        situation: Some(ObservationSituation::Severe),
        action: Some(ActionRequest {
            title: "Fixar a correia".to_string(),
            responsibles: None,
            responsible_ids: None,
            deadline: Some(days_from_today(1)),
            priority: None,
        }),
        retry: None,
    }
}

/// A stored sector with more caretakers than the API accepts, to pin the default's filter on the
/// exact case of the erratum (rows written before a rule, or by a future import).
fn sector_with_many(world: &World, area: &Area, people: &[PersonRef]) -> Sector {
    let sector = Sector::new(NewSector {
        company_id: world.company_id,
        area_id: area.id(),
        name: "Silo 2",
        rules: &RESPONSIBLES,
        caretakers: people,
        what_to_look_at: None,
        frequency_days: Some(1),
    })
    .unwrap();
    world.store.add_sector(sector.clone());
    sector
}

#[tokio::test]
async fn caretakers_are_stored_canonical_and_audited_as_kind_and_id() {
    let world = World::new();
    let area = world.area("Barracão");
    let account = Uuid::now_v7();
    world.members.add(world.company_id, account, "Luiz");
    let luiz = hire(&world, "Luiz", Some(account));
    let pedro = hire(&world, "Pedro Peão", None);

    let response = RegisterSectorUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.owner(),
            register(
                &area,
                "Oficina",
                Some(vec![
                    PersonRef::Member(world.joao),
                    PersonRef::Employee(pedro),
                    PersonRef::Member(account),
                ]),
                None,
            ),
        )
        .await
        .unwrap();

    let expected = [
        PersonRef::Member(world.joao),
        PersonRef::Employee(pedro),
        PersonRef::Employee(luiz),
    ];
    assert_eq!(response.data.caretakers(), expected);
    let read = response.labels.caretakers(&response.data);
    assert_eq!(read[1].name.as_deref(), Some("Pedro Peão"));
    assert!(!read[1].access);
    assert!(read[2].access);
    let after = world.store.actions()[0].after.clone().unwrap();
    assert_eq!(
        after["caretakers"],
        serde_json::json!([
            {"kind": "member", "id": world.joao},
            {"kind": "employee", "id": pedro},
            {"kind": "employee", "id": luiz}
        ])
    );
    assert!(after.get("caretaker_ids").is_none());
}

#[tokio::test]
async fn sending_both_fields_or_a_fourth_caretaker_is_refused_on_the_field_used() {
    let world = World::new();
    let area = world.area("Barracão");
    let usecase = RegisterSectorUseCase::new(world.lookups(), world.store.clone());
    let four: Vec<PersonRef> = (0..4)
        .map(|i| PersonRef::Employee(hire(&world, &format!("Peão {i}"), None)))
        .collect();

    let both = usecase
        .handle(
            &world.owner(),
            register(&area, "Oficina", Some(vec![]), Some(vec![world.joao])),
        )
        .await;
    let fourth = usecase
        .handle(&world.owner(), register(&area, "Oficina", Some(four), None))
        .await;
    let fourth_ids = usecase
        .handle(
            &world.owner(),
            register(
                &area,
                "Oficina",
                None,
                Some(vec![world.ana, world.joao, world.pedro, Uuid::now_v7()]),
            ),
        )
        .await;

    assert_eq!(
        invalid(both),
        (
            "caretakers",
            "Envie os responsáveis em um só campo.".to_string()
        )
    );
    assert_eq!(
        invalid(fourth),
        (
            "caretakers",
            "Escolha no máximo 3 responsáveis pelo setor.".to_string()
        )
    );
    assert_eq!(invalid(fourth_ids).0, "caretaker_ids");
    assert!(world.store.actions().is_empty());
}

#[tokio::test]
async fn c4_a_partner_of_another_company_is_refused_and_nothing_is_stored() {
    let world = World::new();
    let area = world.area("Barracão");
    let theirs = Uuid::now_v7();
    world.employees.hire(
        Uuid::now_v7(),
        theirs,
        "Carlos de Fora",
        days_from_today(-30),
        None,
    );
    let kept = world.sector(&area, "Oficina", 7, &[world.joao]);

    let registered = RegisterSectorUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.owner(),
            register(
                &area,
                "Depósito",
                Some(vec![PersonRef::Employee(theirs)]),
                None,
            ),
        )
        .await;
    let updated = UpdateSectorUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.owner(),
            update(
                &kept,
                vec![PersonRef::Member(world.joao), PersonRef::Employee(theirs)],
            ),
        )
        .await;

    assert_eq!(invalid(registered), ("caretakers", NOT_CURRENT.to_string()));
    assert_eq!(invalid(updated), ("caretakers", NOT_CURRENT.to_string()));
    assert!(world.store.actions().is_empty());
    assert_eq!(
        world.store.sector(kept.id()).unwrap().caretakers(),
        [PersonRef::Member(world.joao)]
    );
}

#[tokio::test]
async fn d3_a_terminated_caretaker_is_kept_but_never_added() {
    let world = World::new();
    let area = world.area("Barracão");
    let gone = hire(&world, "Zé Desligado", None);
    let removed = hire(&world, "Tião Removido", None);
    let sector = world.sector_of(&area, "Oficina", 7, &[PersonRef::Employee(gone)]);
    world
        .employees
        .terminate(world.company_id, gone, days_from_today(-1));
    world.employees.remove(world.company_id, removed);
    let usecase = UpdateSectorUseCase::new(world.lookups(), world.store.clone());

    let kept = usecase
        .handle(
            &world.owner(),
            update(
                &sector,
                vec![PersonRef::Employee(gone), PersonRef::Member(world.pedro)],
            ),
        )
        .await
        .unwrap();
    let added_removed = usecase
        .handle(
            &world.owner(),
            update(&kept.data, vec![PersonRef::Employee(removed)]),
        )
        .await;
    let added_gone = RegisterSectorUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.owner(),
            register(
                &area,
                "Depósito",
                Some(vec![PersonRef::Employee(gone)]),
                None,
            ),
        )
        .await;

    assert_eq!(
        kept.labels.caretakers(&kept.data)[0].status,
        ResponsibleStatus::Terminated
    );
    assert_eq!(
        invalid(added_removed),
        ("caretakers", NOT_CURRENT.to_string())
    );
    assert_eq!(invalid(added_gone), ("caretakers", NOT_CURRENT.to_string()));
}

#[tokio::test]
async fn a_legacy_member_caretaker_reads_as_his_current_employee() {
    let world = World::new();
    let area = world.area("Barracão");
    let sector = world.sector(&area, "Oficina", 7, &[world.joao]);
    let joao = hire(&world, "João", Some(world.joao));

    let read = GetSectorUseCase::new(world.lookups())
        .handle(&world.owner(), GetSectorRequest { id: sector.id() })
        .await
        .unwrap();

    let caretakers = read.labels.caretakers(&read.data);
    assert_eq!(caretakers.len(), 1);
    assert_eq!(caretakers[0].person, PersonRef::Employee(joao));
    assert_eq!(read.data.caretakers(), [PersonRef::Member(world.joao)]);
}

#[tokio::test]
async fn ac14_the_default_takes_the_active_caretakers_in_order() {
    let world = World::new();
    let area = world.area("Silos");
    let left = Uuid::now_v7();
    world.members.add(world.company_id, left, "Saiu");
    let gone = hire(&world, "Zé Desligado", None);
    let pedro = hire(&world, "Pedro Peão", None);
    let sector = sector_with_many(
        &world,
        &area,
        &[
            PersonRef::Member(left),
            PersonRef::Employee(gone),
            PersonRef::Employee(pedro),
            PersonRef::Member(world.joao),
        ],
    );
    world.members.leave(world.company_id, left);
    world
        .employees
        .terminate(world.company_id, gone, days_from_today(-1));

    let response =
        RegisterObservationUseCase::new(world.lookups(), world.store.clone(), world.store.clone())
            .handle(&world.owner(), finding(&sector))
            .await
            .unwrap();

    let task = response.labels.opened_by(response.data.id()).unwrap();
    assert_eq!(
        task.responsibles(),
        [PersonRef::Employee(pedro), PersonRef::Member(world.joao)]
    );
}

#[tokio::test]
async fn ac14_no_active_caretaker_answers_on_action_responsibles() {
    let world = World::new();
    let area = world.area("Silos");
    let gone = hire(&world, "Zé Desligado", None);
    let sector = world.sector_of(&area, "Silo 2", 1, &[PersonRef::Employee(gone)]);
    world
        .employees
        .terminate(world.company_id, gone, days_from_today(-1));

    let result =
        RegisterObservationUseCase::new(world.lookups(), world.store.clone(), world.store.clone())
            .handle(&world.owner(), finding(&sector))
            .await;

    assert_eq!(
        invalid(result),
        (
            "action.responsibles",
            "Escolha pelo menos um responsável.".to_string()
        )
    );
    assert!(world.store.observations().is_empty());
}

#[tokio::test]
async fn ac14_a_legacy_member_caretaker_linked_to_an_employee_is_stored_as_the_employee() {
    let world = World::new();
    let area = world.area("Silos");
    let sector = world.sector(&area, "Silo 2", 1, &[world.joao]);
    let joao = hire(&world, "João", Some(world.joao));

    let response =
        RegisterObservationUseCase::new(world.lookups(), world.store.clone(), world.store.clone())
            .handle(&world.owner(), finding(&sector))
            .await
            .unwrap();

    let task = response.labels.opened_by(response.data.id()).unwrap();
    assert_eq!(task.responsibles(), [PersonRef::Employee(joao)]);
}
