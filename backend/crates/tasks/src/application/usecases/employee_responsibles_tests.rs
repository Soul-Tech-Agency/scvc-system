//! ADR 0021 (#77) slice 1: employees without login as responsibles, across the use cases.
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::fixtures::{World, days_from_today};
use crate::application::usecases::labels::ResponsibleStatus;
use crate::application::usecases::task::change_status::{
    ChangeTaskStatusRequest, ChangeTaskStatusUseCase,
};
use crate::application::usecases::task::get::{GetTaskRequest, GetTaskUseCase};
use crate::application::usecases::task::list::{ListTasksRequest, ListTasksUseCase};
use crate::application::usecases::task::list_mine::{ListMyTasksRequest, ListMyTasksUseCase};
use crate::application::usecases::task::register::{RegisterTaskRequest, RegisterTaskUseCase};
use crate::application::usecases::task::summary::{SummarizeTasksRequest, SummarizeTasksUseCase};
use crate::application::usecases::task::update::{UpdateTaskRequest, UpdateTaskUseCase};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::task::{NewTask, Task, UnnumberedTask};
use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::text::TASK_TITLE;

fn hire(world: &World, name: &str, user: Option<Uuid>) -> Uuid {
    let partner = Uuid::now_v7();
    world
        .employees
        .hire(world.company_id, partner, name, days_from_today(-30), user);
    partner
}

fn task_of(world: &World, area: &Area, people: &[PersonRef]) -> Task {
    let number = world.store.tasks().len() as i64 + 1;
    let task = UnnumberedTask::new(NewTask {
        company_id: world.company_id,
        title: &TASK_TITLE,
        title_text: "Consertar a cerca",
        description: None,
        notes: None,
        area_id: Some(area.id()),
        sector_id: None,
        requester_id: world.ana,
        rules: &RESPONSIBLES,
        responsibles: people,
        priority: Priority::Medium,
        deadline: None,
        origin: TaskOrigin::Manual,
    })
    .unwrap()
    .numbered(number);
    world.store.add_task(task.clone());
    task
}

fn register(
    area: &Area,
    responsibles: Option<Vec<PersonRef>>,
    ids: Option<Vec<Uuid>>,
) -> RegisterTaskRequest {
    RegisterTaskRequest {
        title: "Consertar a cerca".to_string(),
        description: None,
        notes: None,
        area_id: area.id(),
        sector_id: None,
        requester_id: None,
        responsibles,
        responsible_ids: ids,
        priority: None,
        deadline: None,
        retry: None,
    }
}

fn update(id: Uuid, responsibles: Vec<PersonRef>) -> UpdateTaskRequest {
    UpdateTaskRequest {
        id,
        title: None,
        description: None,
        notes: None,
        area_id: None,
        sector_id: None,
        requester_id: None,
        responsibles: Some(responsibles),
        responsible_ids: None,
        priority: None,
        deadline: None,
    }
}

fn invalid(result: Result<impl Sized, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
        Err(other) => panic!("expected invalid, got {other:?}"),
        Ok(_) => panic!("expected invalid, got success"),
    }
}

const NOT_CURRENT: &str = "Escolha um membro ou um funcionário atual da companhia.";

#[tokio::test]
async fn a_task_takes_a_current_employee_without_login_and_reads_him_back() {
    let world = World::new();
    let area = world.area("Geral");
    let pedro = hire(&world, "Pedro Peão", None);

    let response = RegisterTaskUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.member(world.ana, &["task:create"]),
            register(&area, Some(vec![PersonRef::Employee(pedro)]), None),
        )
        .await
        .unwrap();

    assert_eq!(response.data.responsibles(), [PersonRef::Employee(pedro)]);
    let shown = response.labels.responsibles(&response.data);
    assert_eq!(shown[0].name.as_deref(), Some("Pedro Peão"));
    assert!(!shown[0].access);
    assert_eq!(shown[0].status, ResponsibleStatus::Active);
    assert_eq!(shown[0].person.user_id(), None);
}

#[tokio::test]
async fn an_employee_who_is_not_current_or_belongs_to_another_company_is_refused() {
    let world = World::new();
    let area = world.area("Geral");
    let gone = hire(&world, "Zé Antigo", None);
    world
        .employees
        .terminate(world.company_id, gone, days_from_today(-1));
    let foreign = Uuid::now_v7();
    world.employees.hire(
        Uuid::now_v7(),
        foreign,
        "De Outra",
        days_from_today(-30),
        None,
    );
    let usecase = RegisterTaskUseCase::new(world.lookups(), world.store.clone());
    let ana = world.member(world.ana, &["task:create"]);

    for refused in [gone, foreign, Uuid::now_v7()] {
        let result = usecase
            .handle(
                &ana,
                register(&area, Some(vec![PersonRef::Employee(refused)]), None),
            )
            .await;
        assert_eq!(invalid(result), ("responsibles", NOT_CURRENT.to_string()));
    }
    assert!(world.store.tasks().is_empty());
}

#[tokio::test]
async fn sending_both_responsible_fields_is_refused() {
    let world = World::new();
    let area = world.area("Geral");

    let result = RegisterTaskUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.member(world.ana, &["task:create"]),
            register(
                &area,
                Some(vec![PersonRef::Member(world.joao)]),
                Some(vec![world.joao]),
            ),
        )
        .await;

    assert_eq!(invalid(result).0, "responsibles");
}

#[tokio::test]
async fn a_member_linked_to_a_current_employee_is_stored_as_that_employee() {
    let world = World::new();
    let area = world.area("Geral");
    let partner = hire(&world, "João Funcionário", Some(world.joao));

    let response = RegisterTaskUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.member(world.ana, &["task:create"]),
            register(&area, None, Some(vec![world.joao])),
        )
        .await
        .unwrap();

    assert_eq!(response.data.responsibles(), [PersonRef::Employee(partner)]);
}

#[tokio::test]
async fn keeping_a_terminated_employee_is_accepted_but_adding_one_is_refused() {
    let world = World::new();
    let area = world.area("Geral");
    let gone = hire(&world, "Zé Antigo", None);
    let task = task_of(
        &world,
        &area,
        &[PersonRef::Employee(gone), PersonRef::Member(world.pedro)],
    );
    world
        .employees
        .terminate(world.company_id, gone, days_from_today(-1));
    let usecase = UpdateTaskUseCase::new(world.lookups(), world.store.clone());
    let ana = world.member(world.ana, &["task:update"]);

    let kept = usecase
        .handle(
            &ana,
            update(
                task.id(),
                vec![PersonRef::Employee(gone), PersonRef::Member(world.joao)],
            ),
        )
        .await
        .unwrap();
    assert!(
        kept.data
            .responsibles()
            .contains(&PersonRef::Employee(gone))
    );
    assert_eq!(
        kept.labels.responsible(PersonRef::Employee(gone)).status,
        ResponsibleStatus::Terminated
    );

    let other = task_of(&world, &area, &[PersonRef::Member(world.pedro)]);
    let refused = usecase
        .handle(&ana, update(other.id(), vec![PersonRef::Employee(gone)]))
        .await;
    assert_eq!(invalid(refused).0, "responsibles");
}

#[tokio::test]
async fn a_legacy_member_row_linked_later_counts_as_kept_when_sent_back_as_the_employee() {
    let world = World::new();
    let area = world.area("Geral");
    let task = task_of(&world, &area, &[PersonRef::Member(world.joao)]);
    let partner = hire(&world, "João Funcionário", Some(world.joao));

    let shown = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.ana, &["task:read"]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();
    assert_eq!(
        shown.labels.responsibles(&shown.data)[0].person,
        PersonRef::Employee(partner)
    );

    let sent_back = UpdateTaskUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.member(world.ana, &["task:update"]),
            update(task.id(), vec![PersonRef::Employee(partner)]),
        )
        .await;
    assert!(sent_back.is_ok());
}

#[tokio::test]
async fn the_linked_account_moves_and_sees_the_employees_task_until_the_link_ends() {
    let world = World::new();
    let area = world.area("Geral");
    let partner = hire(&world, "Pedro Peão", None);
    let task = task_of(&world, &area, &[PersonRef::Employee(partner)]);
    let status = |world: &World| {
        let usecase = ChangeTaskStatusUseCase::new(world.lookups(), world.store.clone());
        let request = ChangeTaskStatusRequest {
            id: task.id(),
            status: TaskStatus::InProgress,
            concluded_on: None,
            reason: None,
        };
        let joao = world.member(world.joao, &[]);
        async move { usecase.handle(&joao, request).await }
    };

    assert!(matches!(
        status(&world).await,
        Err(UseCaseError::Forbidden("task:update"))
    ));

    world
        .employees
        .link(world.company_id, partner, Some(world.joao));
    let moved = status(&world).await.unwrap();
    assert_eq!(moved.data.status(), TaskStatus::InProgress);
    assert!(moved.labels.caller_is_responsible(&moved.data));

    let mine = ListMyTasksUseCase::new(world.lookups())
        .handle(
            &world.member(world.joao, &[]),
            ListMyTasksRequest {
                page: None,
                per_page: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(mine.data.len(), 1);
    let read = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.joao, &[]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();
    assert!(read.labels.caller_is_responsible(&read.data));

    world.employees.link(world.company_id, partner, None);
    let after = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.joao, &[]),
            GetTaskRequest { id: task.id() },
        )
        .await;
    assert!(matches!(after, Err(UseCaseError::Forbidden("task:read"))));
}

#[tokio::test]
async fn an_employee_who_left_stops_giving_rights_even_if_linked() {
    let world = World::new();
    let area = world.area("Geral");
    let partner = hire(&world, "Pedro Peão", Some(world.joao));
    let task = task_of(&world, &area, &[PersonRef::Employee(partner)]);
    world
        .employees
        .terminate(world.company_id, partner, days_from_today(-1));

    let result = ChangeTaskStatusUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.member(world.joao, &[]),
            ChangeTaskStatusRequest {
                id: task.id(),
                status: TaskStatus::InProgress,
                concluded_on: None,
                reason: None,
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::Forbidden("task:update"))
    ));
}

#[tokio::test]
async fn the_summary_has_one_line_per_person_and_a_linked_member_counts_once() {
    let world = World::new();
    let area = world.area("Geral");
    let pedro = hire(&world, "Pedro Peão", None);
    let luiz = hire(&world, "João Funcionário", Some(world.joao));
    task_of(
        &world,
        &area,
        &[PersonRef::Employee(pedro), PersonRef::Member(world.joao)],
    );
    task_of(&world, &area, &[PersonRef::Employee(luiz)]);
    task_of(&world, &area, &[PersonRef::Member(world.pedro)]);

    let response = SummarizeTasksUseCase::new(world.lookups())
        .handle(
            &world.member(world.ana, &["task:read"]),
            SummarizeTasksRequest { month: None },
        )
        .await
        .unwrap();

    let lines: Vec<(PersonRef, i64)> = response
        .data
        .responsibles
        .iter()
        .map(|(person, figures)| (*person, figures.open))
        .collect();
    assert_eq!(response.data.total.open, 3);
    assert_eq!(lines.len(), 3);
    assert!(lines.contains(&(PersonRef::Employee(pedro), 1)));
    assert!(lines.contains(&(PersonRef::Employee(luiz), 2)));
    assert!(lines.contains(&(PersonRef::Member(world.pedro), 1)));
}

#[tokio::test]
async fn filtering_by_a_user_also_matches_the_employee_linked_to_him_and_by_employee_matches_his_user()
 {
    let world = World::new();
    let area = world.area("Geral");
    let partner = hire(&world, "João Funcionário", Some(world.joao));
    let by_employee = task_of(&world, &area, &[PersonRef::Employee(partner)]);
    let by_member = task_of(&world, &area, &[PersonRef::Member(world.joao)]);
    task_of(&world, &area, &[PersonRef::Member(world.pedro)]);
    let list = |id: Uuid, employee: bool| {
        let usecase = ListTasksUseCase::new(world.lookups());
        let ana = world.member(world.ana, &["task:read"]);
        async move {
            usecase
                .handle(
                    &ana,
                    ListTasksRequest {
                        page: None,
                        per_page: None,
                        statuses: Vec::new(),
                        situation: None,
                        area_id: None,
                        without_area: false,
                        sector_id: None,
                        responsible_id: Some(id),
                        responsible_employee: employee,
                        requester_id: None,
                        priority: None,
                        former_responsible: false,
                        from: None,
                        to: None,
                        search: None,
                    },
                )
                .await
                .unwrap()
                .data
                .into_iter()
                .map(|task| task.id())
                .collect::<std::collections::HashSet<_>>()
        }
    };
    let both = std::collections::HashSet::from([by_employee.id(), by_member.id()]);

    assert_eq!(list(world.joao, false).await, both);
    assert_eq!(list(partner, true).await, both);
    assert!(list(Uuid::now_v7(), true).await.is_empty());
}

#[tokio::test]
async fn caller_is_responsible_is_false_for_an_integration_key_and_for_an_unlinked_employee() {
    let world = World::new();
    let area = world.area("Geral");
    let partner = hire(&world, "Pedro Peão", None);
    let task = task_of(&world, &area, &[PersonRef::Employee(partner)]);

    let by_key = GetTaskUseCase::new(world.lookups())
        .handle(
            &crate::application::usecases::fixtures::integration(world.company_id, &["task:read"]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();
    let unlinked = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.ana, &["task:read"]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();
    world
        .employees
        .link(world.company_id, partner, Some(world.joao));
    let linked = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.joao, &[]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();

    assert!(!by_key.labels.caller_is_responsible(&by_key.data));
    assert!(!unlinked.labels.caller_is_responsible(&unlinked.data));
    assert!(linked.labels.caller_is_responsible(&linked.data));
}

#[tokio::test]
async fn d4_ac9_status_is_terminated_for_a_removed_record_and_removed_for_a_purged_partner() {
    let world = World::new();
    let area = world.area("Geral");
    let (left, removed, purged) = (
        hire(&world, "Zé Desligado", None),
        hire(&world, "Rui Removido", None),
        hire(&world, "Edu Expurgado", None),
    );
    let active = hire(&world, "Pedro Peão", None);
    let people = [left, removed, purged, active].map(PersonRef::Employee);
    let task = task_of(&world, &area, &people);
    world
        .employees
        .terminate(world.company_id, left, days_from_today(-1));
    world.employees.remove(world.company_id, removed);
    world.employees.purge(world.company_id, purged);

    let shown = GetTaskUseCase::new(world.lookups())
        .handle(
            &world.member(world.ana, &["task:read"]),
            GetTaskRequest { id: task.id() },
        )
        .await
        .unwrap();

    let lines = shown.labels.responsibles(&shown.data);
    let statuses: Vec<ResponsibleStatus> = lines.iter().map(|line| line.status).collect();
    assert_eq!(
        statuses,
        [
            ResponsibleStatus::Terminated,
            ResponsibleStatus::Terminated,
            ResponsibleStatus::Removed,
            ResponsibleStatus::Active,
        ]
    );
    assert_eq!(lines[1].name.as_deref(), Some("Rui Removido"));
    assert_eq!(lines[2].name, None);
}

#[tokio::test]
async fn a_member_who_became_an_employee_does_not_get_his_task_as_new_when_it_is_edited() {
    let world = World::new();
    let area = world.area("Geral");
    let task = task_of(&world, &area, &[PersonRef::Member(world.joao)]);
    let joao = hire(&world, "João", Some(world.joao));

    let response = UpdateTaskUseCase::new(world.lookups(), world.store.clone())
        .handle(
            &world.owner(),
            update(
                task.id(),
                vec![PersonRef::Employee(joao), PersonRef::Member(world.pedro)],
            ),
        )
        .await
        .unwrap();
    let is_new = async |user_id: Uuid| {
        let response = GetTaskUseCase::new(world.lookups())
            .handle(
                &world.member(user_id, &[]),
                GetTaskRequest { id: task.id() },
            )
            .await
            .unwrap();
        response.labels.is_new(&response.data)
    };

    assert_eq!(
        response.data.responsibles(),
        [PersonRef::Employee(joao), PersonRef::Member(world.pedro)]
    );
    assert!(!is_new(world.joao).await);
    assert!(is_new(world.pedro).await);
}

#[tokio::test]
async fn who_leaves_a_task_and_comes_back_gets_it_as_new_only_if_he_had_a_login_then() {
    let world = World::new();
    let area = world.area("Geral");
    let task = task_of(&world, &area, &[PersonRef::Member(world.ana)]);
    let luiz = hire(&world, "Luiz", None);
    let usecase = UpdateTaskUseCase::new(world.lookups(), world.store.clone());
    let give = async |people: Vec<PersonRef>| {
        usecase
            .handle(&world.owner(), update(task.id(), people))
            .await
            .unwrap();
    };
    let is_new = async || {
        let response = GetTaskUseCase::new(world.lookups())
            .handle(
                &world.member(world.joao, &[]),
                GetTaskRequest { id: task.id() },
            )
            .await
            .unwrap();
        response.labels.is_new(&response.data)
    };

    give(vec![PersonRef::Employee(luiz)]).await;
    world
        .employees
        .link(world.company_id, luiz, Some(world.joao));
    let without_login = is_new().await;
    give(vec![PersonRef::Member(world.ana)]).await;
    give(vec![PersonRef::Employee(luiz)]).await;

    assert!(!without_login);
    assert!(is_new().await);
}
