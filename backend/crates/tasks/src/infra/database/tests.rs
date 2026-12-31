use chrono::{Datelike, Days, Months, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::area_repository::PgAreaRepository;
use super::export::export_company_page;
use super::observation_repository::PgObservationRepository;
use super::queries::{find_task_responsibles, find_task_summaries};
use super::sector_repository::PgSectorRepository;
use super::task_comment_repository::PgTaskCommentRepository;
use super::task_repository::PgTaskRepository;
use super::task_step_repository::PgTaskStepRepository;
use super::task_timeline_repository::PAGE;
use super::testing::{actions, migrate};
use super::unit_of_work::PgUnitOfWork;
use crate::application::queries::task::{TaskResponsible, TaskSummary};
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::observation_repository::{
    ObservationFilter, ObservationRepository, RecordKind,
};
use crate::application::repositories::traits::sector_repository::{SectorFilter, SectorRepository};
use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
use crate::application::repositories::traits::task_repository::{TaskFilter, TaskRepository};
use crate::application::repositories::traits::task_step_repository::TaskStepRepository;
use crate::application::repositories::traits::unit_of_work::{
    Changes, Stored, TaskToNumber, UnitOfWork,
};
use crate::application::usecases::task::task_state;
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::{NewObservation, Observation};
use crate::enterprise::entities::sector::{NewSector, Sector};
use crate::enterprise::entities::task::{NewTask, Task, UnnumberedTask};
use crate::enterprise::entities::task_comment::TaskComment;
use crate::enterprise::entities::task_event::TaskEvent;
use crate::enterprise::entities::task_step::{MAX_STEPS, StepMove, TaskStep};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::people::{CARETAKERS, RESPONSIBLES};
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::text::TASK_TITLE;

struct Db {
    pool: PgPool,
    company_id: Uuid,
    areas: PgAreaRepository,
    sectors: PgSectorRepository,
    tasks: PgTaskRepository,
    observations: PgObservationRepository,
    unit_of_work: PgUnitOfWork,
}

fn day(offset: i64) -> NaiveDate {
    if offset >= 0 {
        today() + Days::new(offset.unsigned_abs())
    } else {
        today() - Days::new(offset.unsigned_abs())
    }
}

fn page() -> PageRequest {
    PageRequest::new(None, None).unwrap()
}

fn audit(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "tasks.test", "test", entity_id)
}

impl Db {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            company_id: Uuid::now_v7(),
            areas: PgAreaRepository::new(pool.clone()),
            sectors: PgSectorRepository::new(pool.clone()),
            tasks: PgTaskRepository::new(pool.clone()),
            observations: PgObservationRepository::new(pool.clone()),
            unit_of_work: PgUnitOfWork::new(pool.clone()),
        }
    }

    fn other(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            company_id: Uuid::now_v7(),
            areas: PgAreaRepository::new(self.pool.clone()),
            sectors: PgSectorRepository::new(self.pool.clone()),
            tasks: PgTaskRepository::new(self.pool.clone()),
            observations: PgObservationRepository::new(self.pool.clone()),
            unit_of_work: PgUnitOfWork::new(self.pool.clone()),
        }
    }

    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError> {
        self.unit_of_work.commit(changes).await
    }

    async fn area(&self, name: &str) -> Area {
        let area = Area::new(self.company_id, name).unwrap();
        self.commit(Changes {
            areas: vec![Stored::New(area.clone())],
            ..Changes::default()
        })
        .await
        .unwrap();
        area
    }

    async fn sector(&self, area: &Area, name: &str, frequency: i32, caretakers: &[Uuid]) -> Sector {
        let people: Vec<PersonRef> = caretakers.iter().copied().map(PersonRef::Member).collect();
        self.sector_of(area, name, frequency, &people).await
    }

    async fn sector_of(
        &self,
        area: &Area,
        name: &str,
        frequency: i32,
        caretakers: &[PersonRef],
    ) -> Sector {
        let sector = Sector::new(NewSector {
            company_id: self.company_id,
            area_id: area.id(),
            name,
            rules: &CARETAKERS,
            caretakers,
            what_to_look_at: Some("Telhado"),
            frequency_days: Some(frequency),
        })
        .unwrap();
        self.commit(Changes {
            sectors: vec![Stored::New(sector.clone())],
            ..Changes::default()
        })
        .await
        .unwrap();
        sector
    }

    fn new_task(
        &self,
        area: &Area,
        title: &str,
        responsibles: &[Uuid],
        deadline: Option<NaiveDate>,
        priority: Priority,
    ) -> TaskToNumber {
        let task = UnnumberedTask::new(NewTask {
            company_id: self.company_id,
            title: &TASK_TITLE,
            title_text: title,
            description: Some("Descrição"),
            notes: None,
            area_id: Some(area.id()),
            sector_id: None,
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &PersonRef::members(responsibles),
            priority,
            deadline,
            origin: TaskOrigin::Manual,
        })
        .unwrap();
        TaskToNumber {
            action: audit(task.id()),
            task,
            state: task_state,
        }
    }

    async fn task(
        &self,
        area: &Area,
        title: &str,
        responsibles: &[Uuid],
        deadline: Option<NaiveDate>,
        priority: Priority,
    ) -> Task {
        let new = self.new_task(area, title, responsibles, deadline, priority);
        let id = new.task.id();
        self.commit(Changes {
            new_tasks: vec![new],
            ..Changes::default()
        })
        .await
        .unwrap();
        self.tasks.find(self.company_id, id).await.unwrap().unwrap()
    }

    async fn observe(
        &self,
        record_of: RecordOf,
        sector: Option<&Sector>,
        date: NaiveDate,
        point: Option<&str>,
        situation: ObservationSituation,
    ) -> Observation {
        let observation = Observation::new(
            NewObservation {
                company_id: self.company_id,
                date: Some(date),
                record_of,
                sector_id: sector.map(Sector::id),
                point,
                text: "Goteira sobre os sacos",
                situation,
                author_id: Uuid::now_v7(),
            },
            today(),
        )
        .unwrap();
        self.commit(Changes {
            observations: vec![Stored::New(observation.clone())],
            ..Changes::default()
        })
        .await
        .unwrap();
        observation
    }

    async fn list_tasks(&self, filter: TaskFilter) -> Vec<i64> {
        self.tasks
            .list(self.company_id, &filter, &page())
            .await
            .unwrap()
            .items
            .iter()
            .map(Task::number)
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn areas_round_trip_list_by_name_and_free_the_name_of_a_removed_one(pool: PgPool) {
    let db = Db::new(&pool).await;
    let silos = db.area("Silos e Armazenagem").await;
    let balanca = db.area("balança e Recepção").await;
    let mut old = db.area("Antiga").await;
    old.remove(Utc::now());
    db.commit(Changes {
        areas: vec![Stored::Changed(old.clone())],
        actions: vec![audit(old.id())],
        ..Changes::default()
    })
    .await
    .unwrap();
    db.other().area("Outra").await;

    let active = db.areas.list(db.company_id, false, &page()).await.unwrap();
    let all = db.areas.list(db.company_id, true, &page()).await.unwrap();

    assert_eq!(active.items, [balanca.clone(), silos.clone()]);
    assert_eq!(active.total, 2);
    assert_eq!(all.total, 3);
    assert_eq!(
        db.areas.find(db.company_id, silos.id()).await.unwrap(),
        Some(silos.clone())
    );
    assert_eq!(
        db.areas.find(Uuid::now_v7(), silos.id()).await.unwrap(),
        None
    );
    assert!(
        db.areas
            .name_taken(db.company_id, "SILOS E ARMAZENAGEM", None)
            .await
            .unwrap()
    );
    assert!(
        !db.areas
            .name_taken(db.company_id, "silos e armazenagem", Some(silos.id()))
            .await
            .unwrap()
    );
    assert!(
        !db.areas
            .name_taken(db.company_id, "antiga", None)
            .await
            .unwrap()
    );
    db.area("Antiga").await;
    assert_eq!(actions(&pool).await[0].action, "tasks.test");
}

#[sqlx::test(migrations = false)]
async fn a_repeated_area_name_is_a_conflict_in_the_database(pool: PgPool) {
    let db = Db::new(&pool).await;
    db.area("Geral").await;

    let repeated = db
        .commit(Changes {
            areas: vec![Stored::New(Area::new(db.company_id, "GERAL").unwrap())],
            ..Changes::default()
        })
        .await;

    assert!(
        matches!(repeated, Err(RepositoryError::Conflict(constraint)) if constraint == "areas_name_key")
    );
}

#[sqlx::test(migrations = false)]
async fn sectors_keep_their_caretakers_in_order_and_list_by_area_then_name(pool: PgPool) {
    let db = Db::new(&pool).await;
    let barracao = db.area("Barracão").await;
    let animais = db.area("Animais").await;
    let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    let oficina = db.sector(&barracao, "Oficina", 7, &[pedro, joao]).await;
    let deposito = db.sector(&barracao, "Depósito", 7, &[]).await;
    let galinheiro = db.sector(&animais, "Galinheiro", 1, &[joao]).await;
    let mut changed = oficina.clone();
    changed
        .set_caretakers(&CARETAKERS, &[PersonRef::Member(joao)])
        .unwrap();
    changed.set_what_to_look_at(None).unwrap();
    db.commit(Changes {
        sectors: vec![Stored::Changed(changed.clone())],
        ..Changes::default()
    })
    .await
    .unwrap();

    let all = db
        .sectors
        .list(db.company_id, &SectorFilter::default(), &page())
        .await
        .unwrap();
    let searched = db
        .sectors
        .list(
            db.company_id,
            &SectorFilter {
                area_id: Some(barracao.id()),
                search: Some("ofi".to_string()),
                include_removed: false,
            },
            &page(),
        )
        .await
        .unwrap();

    let changed = db
        .sectors
        .find(db.company_id, oficina.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(changed.version(), 1);
    assert_eq!(all.items, [galinheiro, deposito, changed.clone()]);
    assert_eq!(searched.items, [changed]);
    assert_eq!(
        db.sectors
            .find(db.company_id, oficina.id())
            .await
            .unwrap()
            .unwrap()
            .caretakers(),
        [PersonRef::Member(joao)]
    );
    assert!(
        db.sectors
            .has_active_in_area(db.company_id, barracao.id())
            .await
            .unwrap()
    );
    assert_eq!(db.sectors.active(db.company_id).await.unwrap().len(), 3);
    assert!(
        db.sectors
            .name_taken(db.company_id, "OFICINA", None)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrations = false)]
async fn an_area_with_active_sectors_is_not_removed_and_a_removed_area_takes_no_sector(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let barracao = db.area("Barracão").await;
    db.sector(&barracao, "Oficina", 7, &[]).await;
    let mut removed = barracao.clone();
    removed.remove(Utc::now());

    let in_use = db
        .commit(Changes {
            areas: vec![Stored::Changed(removed)],
            ..Changes::default()
        })
        .await;
    let mut empty = db.area("Geral").await;
    empty.remove(Utc::now());
    db.commit(Changes {
        areas: vec![Stored::Changed(empty.clone())],
        ..Changes::default()
    })
    .await
    .unwrap();
    let in_removed = db
        .commit(Changes {
            sectors: vec![Stored::New(
                Sector::new(NewSector {
                    company_id: db.company_id,
                    area_id: empty.id(),
                    name: "Pátio",
                    rules: &CARETAKERS,
                    caretakers: &[],
                    what_to_look_at: None,
                    frequency_days: Some(1),
                })
                .unwrap(),
            )],
            ..Changes::default()
        })
        .await;

    assert!(matches!(in_use, Err(RepositoryError::Conflict(_))));
    assert!(matches!(in_removed, Err(RepositoryError::Conflict(_))));
}

#[sqlx::test(migrations = false)]
async fn tasks_take_the_companys_next_number_when_saved_and_a_stale_version_conflicts(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let joao = Uuid::now_v7();
    let first = db
        .task(&area, "Primeira", &[joao], None, Priority::High)
        .await;
    let built_earlier = db.new_task(&area, "Montada antes", &[joao], None, Priority::Low);
    let built_earlier_id = built_earlier.task.id();
    let second = db
        .task(
            &area,
            "Segunda",
            &[joao, Uuid::now_v7()],
            None,
            Priority::Low,
        )
        .await;
    let elsewhere = db.other();
    let other_area = elsewhere.area("Geral").await;
    let others = elsewhere
        .task(&other_area, "Outra", &[joao], None, Priority::Low)
        .await;

    db.commit(Changes {
        new_tasks: vec![built_earlier],
        ..Changes::default()
    })
    .await
    .unwrap();
    let mut done = first.clone();
    done.change_status(TaskStatus::Done, None, None, today())
        .unwrap();
    db.commit(Changes {
        tasks: vec![done.clone()],
        ..Changes::default()
    })
    .await
    .unwrap();
    let outdated = db
        .commit(Changes {
            tasks: vec![done.clone()],
            ..Changes::default()
        })
        .await;

    assert_eq!(
        (first.number(), second.number(), others.number()),
        (1, 2, 1)
    );
    assert!(matches!(outdated, Err(RepositoryError::Conflict(_))));
    let stored = db
        .tasks
        .find(db.company_id, first.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status(), TaskStatus::Done);
    assert_eq!(stored.concluded_on(), Some(today()));
    assert_eq!(stored.version(), 1);
    assert_eq!(
        db.tasks
            .find(db.company_id, second.id())
            .await
            .unwrap()
            .unwrap()
            .responsible_ids(),
        second.responsible_ids()
    );
    let saved_later = db
        .tasks
        .find(db.company_id, built_earlier_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved_later.number(), 3);
}

#[sqlx::test(migrations = false)]
async fn the_task_list_filters_by_every_criterion(pool: PgPool) {
    let db = Db::new(&pool).await;
    let geral = db.area("Geral").await;
    let barracao = db.area("Barracão").await;
    let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    db.task(
        &geral,
        "Trocar lâmpada da moega",
        &[joao],
        Some(day(1)),
        Priority::High,
    )
    .await;
    db.task(
        &geral,
        "Varrer o pátio",
        &[pedro],
        Some(day(0)),
        Priority::Low,
    )
    .await;
    let overdue = db
        .task(
            &barracao,
            "Consertar portão",
            &[joao, pedro],
            Some(day(-2)),
            Priority::Medium,
        )
        .await;
    let mut canceled = db
        .task(&barracao, "Pintar", &[joao], Some(day(-5)), Priority::Low)
        .await;
    canceled
        .change_status(TaskStatus::Canceled, None, Some("Duplicada"), today())
        .unwrap();
    db.commit(Changes {
        tasks: vec![canceled],
        ..Changes::default()
    })
    .await
    .unwrap();
    let filter = TaskFilter::on(today());

    assert_eq!(db.list_tasks(filter.clone()).await, [4, 3, 2, 1]);
    assert_eq!(
        db.list_tasks(TaskFilter {
            statuses: vec![TaskStatus::ToDo, TaskStatus::Canceled],
            ..filter.clone()
        })
        .await,
        [4, 3, 2, 1]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            statuses: vec![TaskStatus::Canceled],
            ..filter.clone()
        })
        .await,
        [4]
    );
    for (situation, expected) in [
        (TaskSituation::OnSchedule, vec![1]),
        (TaskSituation::DueToday, vec![2]),
        (TaskSituation::Overdue, vec![3]),
    ] {
        assert_eq!(
            db.list_tasks(TaskFilter {
                situation: Some(situation),
                ..filter.clone()
            })
            .await,
            expected
        );
    }
    assert_eq!(
        db.list_tasks(TaskFilter {
            area_id: Some(barracao.id()),
            responsible_of: Some(vec![PersonRef::Member(pedro)]),
            ..filter.clone()
        })
        .await,
        [3]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            priority: Some(Priority::High),
            ..filter.clone()
        })
        .await,
        [1]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            any_responsible_of: Some(vec![PersonRef::Member(pedro)]),
            ..filter.clone()
        })
        .await,
        [3, 2]
    );
    assert!(
        db.list_tasks(TaskFilter {
            any_responsible_of: Some(Vec::new()),
            ..filter.clone()
        })
        .await
        .is_empty()
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            search: Some("MOEGA".to_string()),
            ..filter.clone()
        })
        .await,
        [1]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            search: Some("3".to_string()),
            ..filter.clone()
        })
        .await,
        [3]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            created_from: Some(day(1)),
            ..filter.clone()
        })
        .await,
        Vec::<i64>::new()
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            created_from: Some(today()),
            created_to: Some(today()),
            requester_id: Some(overdue.requester_id()),
            ..filter.clone()
        })
        .await,
        [3]
    );
    assert!(db.other().list_tasks(filter).await.is_empty());
    let mut responsibles = PersonRef::members(&[joao, pedro]);
    responsibles.sort();
    assert_eq!(
        db.tasks.responsibles(db.company_id).await.unwrap(),
        responsibles
    );
}

#[sqlx::test(migrations = false)]
async fn mine_lists_his_open_tasks_overdue_first_then_due_today_on_schedule_and_without_deadline(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let joao = Uuid::now_v7();
    db.task(&area, "Sem prazo", &[joao], None, Priority::High)
        .await;
    db.task(&area, "Depois", &[joao], Some(day(4)), Priority::High)
        .await;
    db.task(&area, "Hoje baixa", &[joao], Some(day(0)), Priority::Low)
        .await;
    db.task(&area, "Hoje alta", &[joao], Some(day(0)), Priority::High)
        .await;
    db.task(&area, "Atrasada 1", &[joao], Some(day(-1)), Priority::High)
        .await;
    db.task(&area, "Atrasada 3", &[joao], Some(day(-3)), Priority::Low)
        .await;
    db.task(
        &area,
        "De outro",
        &[Uuid::now_v7()],
        Some(day(-9)),
        Priority::High,
    )
    .await;

    let mine = db
        .tasks
        .list_mine(
            db.company_id,
            &Me {
                user_id: joao,
                partner_id: None,
            },
            &page(),
        )
        .await
        .unwrap();

    let titles: Vec<&str> = mine.items.iter().map(Task::title).collect();
    assert_eq!(
        titles,
        [
            "Atrasada 3",
            "Atrasada 1",
            "Hoje alta",
            "Hoje baixa",
            "Depois",
            "Sem prazo"
        ]
    );
    assert_eq!(mine.total, 6);
}

#[sqlx::test(migrations = false)]
async fn for_month_takes_open_tasks_and_those_created_or_concluded_in_it(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let joao = Uuid::now_v7();
    db.task(&area, "Aberta", &[joao], None, Priority::Low).await;
    let mut concluded = db
        .task(&area, "Concluída", &[joao], None, Priority::Low)
        .await;
    concluded
        .change_status(TaskStatus::Done, None, None, today())
        .unwrap();
    db.commit(Changes {
        tasks: vec![concluded],
        ..Changes::default()
    })
    .await
    .unwrap();
    let first = today().with_day0(0).unwrap();
    let next = first.checked_add_months(Months::new(1)).unwrap();
    let long_ago = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();

    let this_month = db
        .tasks
        .for_month(db.company_id, first, next)
        .await
        .unwrap();
    let another = db
        .tasks
        .for_month(
            db.company_id,
            long_ago,
            NaiveDate::from_ymd_opt(2020, 2, 1).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(this_month.len(), 2);
    assert_eq!(another.len(), 1);
    assert_eq!(another[0].title(), "Aberta");
}

#[sqlx::test(migrations = false)]
async fn observations_are_listed_with_filters_by_day_and_by_last_visit(pool: PgPool) {
    let db = Db::new(&pool).await;
    let barracao = db.area("Barracão").await;
    let geral = db.area("Geral").await;
    let oficina = db.sector(&barracao, "Oficina", 7, &[]).await;
    let task = db
        .task(
            &geral,
            "Trocar lâmpada",
            &[Uuid::now_v7()],
            None,
            Priority::Low,
        )
        .await;
    let old = db
        .observe(
            RecordOf::Inspection,
            Some(&oficina),
            day(-3),
            Some("telhado"),
            ObservationSituation::Minor,
        )
        .await;
    let recent = db
        .observe(
            RecordOf::Inspection,
            Some(&oficina),
            day(0),
            None,
            ObservationSituation::Severe,
        )
        .await;
    let on_task = db
        .observe(
            RecordOf::Task(task.id()),
            None,
            day(0),
            None,
            ObservationSituation::Done,
        )
        .await;
    let list = |filter: ObservationFilter| {
        let observations = &db.observations;
        let company_id = db.company_id;
        async move {
            observations
                .list(company_id, &filter, &page())
                .await
                .unwrap()
                .items
                .iter()
                .map(Observation::id)
                .collect::<Vec<_>>()
        }
    };

    assert_eq!(
        list(ObservationFilter::default()).await,
        [on_task.id(), recent.id(), old.id()]
    );
    assert_eq!(
        list(ObservationFilter {
            area_id: Some(geral.id()),
            ..ObservationFilter::default()
        })
        .await,
        [on_task.id()]
    );
    assert_eq!(
        list(ObservationFilter {
            area_id: Some(barracao.id()),
            situations: vec![ObservationSituation::Minor, ObservationSituation::Ok],
            ..ObservationFilter::default()
        })
        .await,
        [old.id()]
    );
    assert_eq!(
        list(ObservationFilter {
            task_id: Some(task.id()),
            ..ObservationFilter::default()
        })
        .await,
        [on_task.id()]
    );
    assert_eq!(
        list(ObservationFilter {
            record_of: Some(RecordKind::Inspection),
            from: Some(day(-1)),
            sector_id: Some(oficina.id()),
            author_id: Some(recent.author_id()),
            ..ObservationFilter::default()
        })
        .await,
        [recent.id()]
    );
    let stored = db
        .observations
        .find(db.company_id, old.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored, old);
    assert_eq!(
        db.observations.on_day(db.company_id, day(0)).await.unwrap(),
        [recent, on_task]
    );
    let last = db
        .observations
        .last_observed(db.company_id, day(-1))
        .await
        .unwrap();
    assert_eq!(last.get(&oficina.id()), Some(&day(-3)));
    assert_eq!(last.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_observation_and_the_task_it_opens_are_saved_together_and_found_by_origin(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Silos e Armazenagem").await;
    let silo = db.sector(&area, "Silo 2", 1, &[]).await;
    let observation = Observation::new(
        NewObservation {
            company_id: db.company_id,
            date: None,
            record_of: RecordOf::Inspection,
            sector_id: Some(silo.id()),
            point: Some("escada"),
            text: "Escada do silo 2 solta",
            situation: ObservationSituation::Severe,
            author_id: Uuid::now_v7(),
        },
        today(),
    )
    .unwrap();
    let opened = UnnumberedTask::new(NewTask {
        origin: TaskOrigin::Observation(observation.id()),
        ..NewTask {
            company_id: db.company_id,
            title: &TASK_TITLE,
            title_text: "Fixar a escada",
            description: None,
            notes: None,
            area_id: Some(area.id()),
            sector_id: Some(silo.id()),
            requester_id: observation.author_id(),
            rules: &RESPONSIBLES,
            responsibles: &PersonRef::members(&[Uuid::now_v7()]),
            priority: Priority::High,
            deadline: Some(day(1)),
            origin: TaskOrigin::Manual,
        }
    })
    .unwrap();
    db.commit(Changes {
        observations: vec![Stored::New(observation.clone())],
        new_tasks: vec![TaskToNumber {
            action: audit(opened.id()),
            task: opened.clone(),
            state: task_state,
        }],
        actions: vec![audit(observation.id())],
        ..Changes::default()
    })
    .await
    .unwrap();
    let mut edited = observation.clone();
    edited.set_text("Escada solta e torta").unwrap();
    db.commit(Changes {
        observations: vec![Stored::Changed(edited.clone())],
        ..Changes::default()
    })
    .await
    .unwrap();
    let stale = db
        .commit(Changes {
            observations: vec![Stored::Changed(edited)],
            ..Changes::default()
        })
        .await;

    assert_eq!(
        db.tasks
            .opened_by(db.company_id, &[observation.id()])
            .await
            .unwrap()
            .iter()
            .map(|task| (task.id(), task.number()))
            .collect::<Vec<_>>(),
        [(opened.id(), 1)]
    );
    assert_eq!(actions(&pool).await.len(), 2);
    assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
    let stored = db
        .observations
        .find(db.company_id, observation.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.text(), "Escada solta e torta");
    assert_eq!(stored.version(), 1);
}

fn text_of(entries: &[shared_kernel::export::ExportEntry], path: &str) -> String {
    let entry = entries
        .iter()
        .find(|entry| entry.path() == path)
        .unwrap_or_else(|| panic!("{path} missing"));
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_areas_sectors_responsibles_tasks_and_observations(pool: PgPool) {
    let db = Db::new(&pool).await;
    let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    let area = db.area("Silos e Armazenagem").await;
    let sector = db.sector(&area, "Silo 2", 7, &[pedro]).await;
    let task = db
        .task(
            &area,
            "=Trocar lâmpada",
            &[joao, pedro],
            Some(day(-2)),
            Priority::High,
        )
        .await;
    db.observe(
        RecordOf::Inspection,
        Some(&sector),
        day(0),
        Some("escada"),
        ObservationSituation::Moderate,
    )
    .await;
    db.observe(
        RecordOf::Task(task.id()),
        None,
        day(0),
        None,
        ObservationSituation::Done,
    )
    .await;

    let (entries, has_more) = export_company_page(&pool, db.company_id, 1).await.unwrap();
    let (later, _) = export_company_page(&pool, db.company_id, 2).await.unwrap();
    let (empty, _) = export_company_page(&pool, Uuid::now_v7(), 1).await.unwrap();

    let paths: Vec<&str> = entries.iter().map(|entry| entry.path()).collect();
    assert_eq!(
        paths,
        [
            "tarefas/areas.csv",
            "tarefas/setores.csv",
            "tarefas/responsaveis.csv",
            "tarefas/tarefas.csv",
            "tarefas/passos.csv",
            "tarefas/comentarios.csv",
            "tarefas/mudancas_de_situacao.csv",
            "tarefas/observacoes.csv",
            "tarefas/fotos_e_videos.csv",
            "tarefas/arquivos.csv",
        ]
    );
    assert!(!has_more);
    assert!(later.is_empty());
    assert!(empty.is_empty());
    let responsibles = text_of(&entries, "tarefas/responsaveis.csv");
    assert!(responsibles.contains(&format!("Setor;{};{pedro}", sector.id())));
    assert!(responsibles.contains(&format!("Tarefa;{};{joao}", task.id())));
    let tasks = text_of(&entries, "tarefas/tarefas.csv");
    assert!(tasks.contains("'=Trocar lâmpada"));
    assert!(tasks.contains(";Alta;"));
    assert!(tasks.contains(";A fazer;"));
    assert!(tasks.contains(";Atrasada;2;Manual;"));
    let observations = text_of(&entries, "tarefas/observacoes.csv");
    assert!(observations.contains(";Vistoria;;"));
    assert!(observations.contains(";Silos e Armazenagem;Silo 2;escada;Média;"));
    assert!(observations.contains(&format!(
        ";Tarefa;{};;Silos e Armazenagem;;;Feito;",
        task.id()
    )));
    let sectors = text_of(&entries, "tarefas/setores.csv");
    assert!(sectors.contains(";Silos e Armazenagem;Silo 2;Telhado;7;"));
    assert!(matches!(
        export_company_page(&pool, db.company_id, 0).await,
        Err(RepositoryError::Unexpected(_))
    ));
}

impl Db {
    async fn canceled_task_created_at(&self, area: &Area, created_at: &str) -> Task {
        let mut task = self
            .task(
                area,
                "Pintar o muro",
                &[Uuid::now_v7()],
                None,
                Priority::Low,
            )
            .await;
        task.change_status(TaskStatus::Canceled, None, Some("Duplicada"), today())
            .unwrap();
        self.commit(Changes {
            tasks: vec![task.clone()],
            ..Changes::default()
        })
        .await
        .unwrap();
        sqlx::query("UPDATE tasks.tasks SET created_at = $2 WHERE id = $1")
            .bind(task.id())
            .bind(chrono::DateTime::parse_from_rfc3339(created_at).unwrap())
            .execute(&self.pool)
            .await
            .unwrap();
        self.tasks
            .find(self.company_id, task.id())
            .await
            .unwrap()
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_month_and_the_created_filters_follow_the_brasilia_day_not_the_utc_one(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let last_evening_of_october = db
        .canceled_task_created_at(&area, "2026-11-01T02:30:00Z")
        .await;
    let first_minute_of_october = db
        .canceled_task_created_at(&area, "2026-10-01T03:00:00Z")
        .await;
    let last_minute_of_september = db
        .canceled_task_created_at(&area, "2026-10-01T02:59:00Z")
        .await;
    let on = |year: i32, month: u32, day: u32| NaiveDate::from_ymd_opt(year, month, day).unwrap();
    let month = |first: NaiveDate| {
        let tasks = &db.tasks;
        let company_id = db.company_id;
        async move {
            let next = first.checked_add_months(Months::new(1)).unwrap();
            let mut numbers: Vec<i64> = tasks
                .for_month(company_id, first, next)
                .await
                .unwrap()
                .iter()
                .map(Task::number)
                .collect();
            numbers.sort();
            numbers
        }
    };

    assert_eq!(
        month(on(2026, 10, 1)).await,
        [
            last_evening_of_october.number(),
            first_minute_of_october.number()
        ]
    );
    assert_eq!(
        month(on(2026, 9, 1)).await,
        [last_minute_of_september.number()]
    );
    assert!(month(on(2026, 11, 1)).await.is_empty());
    let created_on = |from: Option<NaiveDate>, to: Option<NaiveDate>| {
        db.list_tasks(TaskFilter {
            created_from: from,
            created_to: to,
            ..TaskFilter::on(today())
        })
    };
    assert_eq!(
        created_on(Some(on(2026, 10, 31)), Some(on(2026, 10, 31))).await,
        [last_evening_of_october.number()]
    );
    assert!(created_on(Some(on(2026, 11, 1)), None).await.is_empty());
    assert_eq!(
        created_on(None, Some(on(2026, 9, 30))).await,
        [last_minute_of_september.number()]
    );
    assert_eq!(
        created_on(Some(on(2026, 10, 1)), Some(on(2026, 10, 1))).await,
        [first_minute_of_october.number()]
    );
}

#[sqlx::test(migrations = false)]
async fn the_search_takes_percent_and_underscore_literally(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let joao = Uuid::now_v7();
    let percent = db
        .task(&area, "Reparo 100% concluído", &[joao], None, Priority::Low)
        .await;
    let underscore = db
        .task(&area, "Ver o silo_2", &[joao], None, Priority::Low)
        .await;
    let plain = db
        .task(&area, "Reparo geral", &[joao], None, Priority::Low)
        .await;
    let backslash = db
        .task(&area, "Pasta C:\\dados", &[joao], None, Priority::Low)
        .await;
    let search = |text: &str| {
        db.list_tasks(TaskFilter {
            search: Some(text.to_string()),
            ..TaskFilter::on(today())
        })
    };

    assert_eq!(search("%").await, [percent.number()]);
    assert_eq!(search("_").await, [underscore.number()]);
    assert_eq!(search("100%").await, [percent.number()]);
    assert_eq!(search("\\").await, [backslash.number()]);
    assert_eq!(search("reparo").await, [plain.number(), percent.number()]);
    assert!(search("silo%2").await.is_empty());
    assert!(search("silo__").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_export_keeps_removed_records_with_their_dates_and_never_shows_another_company(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let elsewhere = db.other();
    let joao = Uuid::now_v7();
    let old_area = db.area("Antiga").await;
    let area = db.area("Barracão").await;
    let mut old_sector = db.sector(&old_area, "Galpão velho", 3, &[joao]).await;
    old_sector.remove(chrono::Utc::now());
    db.commit(Changes {
        sectors: vec![Stored::Changed(old_sector.clone())],
        ..Changes::default()
    })
    .await
    .unwrap();
    let mut removed_area = old_area.clone();
    removed_area.remove(chrono::Utc::now());
    db.commit(Changes {
        areas: vec![Stored::Changed(removed_area)],
        ..Changes::default()
    })
    .await
    .unwrap();
    db.task(&area, "Varrer o pátio", &[joao], None, Priority::Low)
        .await;
    let foreign_area = elsewhere.area("Área alheia").await;
    let foreign_sector = elsewhere
        .sector(&foreign_area, "Setor alheio", 1, &[joao])
        .await;
    elsewhere
        .task(&foreign_area, "Tarefa alheia", &[joao], None, Priority::Low)
        .await;
    elsewhere
        .observe(
            RecordOf::Inspection,
            Some(&foreign_sector),
            day(0),
            Some("ponto alheio"),
            ObservationSituation::Moderate,
        )
        .await;

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let areas = text_of(&entries, "tarefas/areas.csv");
    let sectors = text_of(&entries, "tarefas/setores.csv");
    let all: String = entries
        .iter()
        .map(|entry| String::from_utf8(entry.bytes().to_vec()).unwrap())
        .collect();
    let removed_at = |csv: &str, name: &str| {
        csv.lines()
            .find(|line| line.contains(name))
            .unwrap_or_else(|| panic!("{name} missing"))
            .rsplit(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    assert!(!removed_at(&areas, "Antiga").is_empty());
    assert!(!removed_at(&sectors, "Galpão velho").is_empty());
    assert!(removed_at(&areas, "Barracão").is_empty());
    for foreign in [
        "Área alheia",
        "Setor alheio",
        "Tarefa alheia",
        "ponto alheio",
    ] {
        assert!(!all.contains(foreign), "{foreign}");
    }
    assert!(!all.contains(&foreign_area.id().to_string()));
    assert!(!all.contains(&foreign_sector.id().to_string()));
    assert!(text_of(&entries, "tarefas/responsaveis.csv").contains(&joao.to_string()));
}

#[sqlx::test(migrations = false)]
async fn simultaneous_registers_all_succeed_with_consecutive_numbers(pool: PgPool) {
    use std::sync::Arc;

    use crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory;
    use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
    use crate::application::usecases::labels::Lookups;
    use crate::application::usecases::task::register::{RegisterTaskRequest, RegisterTaskUseCase};

    migrate(&pool).await;
    let members = Arc::new(FakeMemberDirectory::default());
    let company_id = Uuid::now_v7();
    let (ana, joao) = (Uuid::now_v7(), Uuid::now_v7());
    members.add(company_id, ana, "Ana");
    members.add(company_id, joao, "João");
    let areas = Arc::new(PgAreaRepository::new(pool.clone()));
    let area = Area::new(company_id, "Geral").unwrap();
    PgUnitOfWork::new(pool.clone())
        .commit(Changes {
            areas: vec![Stored::New(area.clone())],
            ..Changes::default()
        })
        .await
        .unwrap();
    let register = || {
        RegisterTaskUseCase::new(
            Lookups {
                areas: areas.clone(),
                sectors: Arc::new(PgSectorRepository::new(pool.clone())),
                tasks: Arc::new(PgTaskRepository::new(pool.clone())),
                attachments: Arc::new(
                    crate::infra::database::attachment_repository::PgAttachmentRepository::new(
                        pool.clone(),
                    ),
                ),
                steps: Arc::new(PgTaskStepRepository::new(pool.clone())),
                members: members.clone(),
                employees: Arc::new(FakeEmployeeDirectory::default()),
            },
            Arc::new(PgUnitOfWork::new(pool.clone())),
        )
    };
    let owner = shared_kernel::Actor::user(None, ana, company_id, true, Default::default());
    let request = || RegisterTaskRequest {
        title: "Trocar lâmpada".to_string(),
        description: None,
        notes: None,
        area_id: area.id(),
        sector_id: None,
        requester_id: None,
        responsibles: None,
        responsible_ids: Some(vec![joao]),
        priority: None,
        deadline: None,
        retry: None,
    };
    let usecase = Arc::new(register());
    let owner = Arc::new(owner);

    let mut running = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let (usecase, owner) = (usecase.clone(), owner.clone());
        let request = request();
        running.spawn(async move { usecase.handle(&owner, request).await });
    }
    let mut numbers = Vec::new();
    while let Some(finished) = running.join_next().await {
        numbers.push(
            finished
                .unwrap()
                .map(|response| response.data.number())
                .map_err(|error| error.to_string()),
        );
    }

    let mut won: Vec<i64> = numbers
        .iter()
        .filter_map(|number| number.as_ref().ok().copied())
        .collect();
    won.sort();
    assert_eq!(won, (1..=8).collect::<Vec<i64>>(), "{numbers:?}");
}

#[sqlx::test(migrations = false)]
async fn a_stale_sector_update_does_not_undo_a_removal(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Barracão").await;
    let sector = db.sector(&area, "Oficina", 7, &[]).await;
    let mut removed = sector.clone();
    removed.remove(chrono::Utc::now());
    db.commit(Changes {
        sectors: vec![Stored::Changed(removed)],
        ..Changes::default()
    })
    .await
    .unwrap();
    let mut stale = sector.clone();
    stale.rename("Oficina mecânica").unwrap();

    let result = db
        .commit(Changes {
            sectors: vec![Stored::Changed(stale)],
            ..Changes::default()
        })
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let stored = db
        .sectors
        .find(db.company_id, sector.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.is_removed());
}

#[sqlx::test(migrations = false)]
async fn two_sector_edits_from_the_same_version_do_not_both_win(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Barracão").await;
    let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    let sector = db.sector(&area, "Oficina", 7, &[]).await;
    let mut first = sector.clone();
    first
        .set_caretakers(&CARETAKERS, &[PersonRef::Member(joao)])
        .unwrap();
    let mut second = sector.clone();
    second
        .set_caretakers(&CARETAKERS, &[PersonRef::Member(pedro)])
        .unwrap();
    db.commit(Changes {
        sectors: vec![Stored::Changed(first)],
        ..Changes::default()
    })
    .await
    .unwrap();

    let result = db
        .commit(Changes {
            sectors: vec![Stored::Changed(second)],
            ..Changes::default()
        })
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
}

fn task_with(db: &Db, area: &Area, title: &str, people: &[PersonRef]) -> TaskToNumber {
    let task = UnnumberedTask::new(NewTask {
        company_id: db.company_id,
        title: &TASK_TITLE,
        title_text: title,
        description: None,
        notes: None,
        area_id: Some(area.id()),
        sector_id: None,
        requester_id: Uuid::now_v7(),
        rules: &RESPONSIBLES,
        responsibles: people,
        priority: Priority::Medium,
        deadline: None,
        origin: TaskOrigin::Manual,
    })
    .unwrap();
    TaskToNumber {
        action: audit(task.id()),
        task,
        state: task_state,
    }
}

#[sqlx::test(migrations = false)]
async fn an_employee_reference_round_trips_in_order_and_is_found_by_partner_and_by_mine(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let (joao, partner, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let people = [PersonRef::Employee(partner), PersonRef::Member(joao)];
    let new = task_with(&db, &area, "Com funcionário", &people);
    let id = new.task.id();
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();
    let new = task_with(&db, &area, "De outro", &[PersonRef::Employee(other)]);
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();

    let found = db.tasks.find(db.company_id, id).await.unwrap().unwrap();
    assert_eq!(found.responsibles(), people);
    assert_eq!(
        db.list_tasks(TaskFilter {
            responsible_of: Some(vec![PersonRef::Employee(partner)]),
            ..TaskFilter::on(today())
        })
        .await,
        [1]
    );
    assert_eq!(
        db.list_tasks(TaskFilter {
            any_responsible_of: Some(vec![PersonRef::Employee(other)]),
            ..TaskFilter::on(today())
        })
        .await,
        [2]
    );
    let by_partner = Me {
        user_id: Uuid::now_v7(),
        partner_id: Some(partner),
    };
    let mine = db
        .tasks
        .list_mine(db.company_id, &by_partner, &page())
        .await
        .unwrap();
    assert_eq!(mine.total, 1);
    assert_eq!(mine.items[0].id(), id);
    let nobody = Me {
        user_id: Uuid::now_v7(),
        partner_id: None,
    };
    assert_eq!(
        db.tasks
            .list_mine(db.company_id, &nobody, &page())
            .await
            .unwrap()
            .total,
        0
    );
    assert!(
        db.other()
            .tasks
            .list_mine(Uuid::now_v7(), &by_partner, &page())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let named = db.tasks.responsibles(db.company_id).await.unwrap();
    assert!(
        named.contains(&PersonRef::Employee(partner)) && named.contains(&PersonRef::Member(joao))
    );

    let mut changed = found.clone();
    changed
        .set_responsibles(&RESPONSIBLES, &[PersonRef::Member(joao)])
        .unwrap();
    db.commit(Changes {
        tasks: vec![changed],
        ..Changes::default()
    })
    .await
    .unwrap();
    let after = db.tasks.find(db.company_id, id).await.unwrap().unwrap();
    assert_eq!(after.responsibles(), [PersonRef::Member(joao)]);
}

#[sqlx::test(migrations = false)]
async fn the_schema_holds_exactly_one_person_per_responsible_row(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "T", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let insert = |user: Option<Uuid>, partner: Option<Uuid>| {
        let pool = pool.clone();
        let task_id = task.id();
        async move {
            sqlx::query(
                "INSERT INTO tasks.task_responsibles (task_id, user_id, partner_id, position)
                 VALUES ($1, $2, $3, 9)",
            )
            .bind(task_id)
            .bind(user)
            .bind(partner)
            .execute(&pool)
            .await
        }
    };

    assert!(insert(None, None).await.is_err());
    assert!(
        insert(Some(Uuid::now_v7()), Some(Uuid::now_v7()))
            .await
            .is_err()
    );
    let partner = Uuid::now_v7();
    assert!(insert(None, Some(partner)).await.is_ok());
    assert!(insert(None, Some(partner)).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_export_names_the_kind_and_the_partner_of_an_employee_responsible(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let (joao, partner) = (Uuid::now_v7(), Uuid::now_v7());
    let new = task_with(
        &db,
        &area,
        "Cerca",
        &[PersonRef::Member(joao), PersonRef::Employee(partner)],
    );
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let text = text_of(&entries, "tarefas/responsaveis.csv");
    assert!(text.contains("Tipo") && text.contains("Id do funcionário"));
    let line_of = |id: Uuid| {
        text.lines()
            .find(|line| line.contains(&id.to_string()))
            .unwrap_or_else(|| panic!("no line for {id} in {text}"))
            .to_string()
    };
    let (member, employee) = (line_of(joao), line_of(partner));
    assert!(member.contains("membro") && !member.contains(&partner.to_string()));
    assert!(employee.contains("funcionário") && !employee.contains(&joao.to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_responsibles_migration_goes_up_down_up_and_down_refuses_employee_rows(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let down =
        include_str!("../../../migrations/20261108200000_task_responsibles_employee_refs.down.sql");
    let up =
        include_str!("../../../migrations/20261108200000_task_responsibles_employee_refs.up.sql");
    let run = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
                .execute(&pool)
                .await
        }
    };

    db.task(&area, "Com membro", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let new = task_with(
        &db,
        &area,
        "Com funcionário",
        &[PersonRef::Employee(Uuid::now_v7())],
    );
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();

    assert!(
        run(down).await.is_err(),
        "down must refuse once an employee row exists"
    );
    sqlx::query("DELETE FROM tasks.task_responsibles WHERE partner_id IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    run(down).await.unwrap();
    run(up).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.task_responsibles")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(count >= 1);
}

// ---- QA (independent) ----

#[sqlx::test(migrations = false)]
async fn qa_the_responsibles_migration_keeps_member_rows_and_returns_the_same_schema(pool: PgPool) {
    async fn signature(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT s FROM (
               SELECT 'col ' || column_name || ' ' || data_type || ' ' || is_nullable AS s
                 FROM information_schema.columns
                WHERE table_schema = 'tasks' AND table_name = 'task_responsibles'
               UNION ALL
               SELECT 'con ' || conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint
                WHERE conrelid = 'tasks.task_responsibles'::regclass
               UNION ALL
               SELECT 'idx ' || indexname || ' ' || indexdef FROM pg_indexes
                WHERE schemaname = 'tasks' AND tablename = 'task_responsibles'
             ) t ORDER BY s",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }
    async fn members(pool: &PgPool) -> Vec<(Uuid, Uuid)> {
        sqlx::query_as(
            "SELECT task_id, user_id FROM tasks.task_responsibles ORDER BY task_id, user_id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let down =
        include_str!("../../../migrations/20261108200000_task_responsibles_employee_refs.down.sql");
    let up =
        include_str!("../../../migrations/20261108200000_task_responsibles_employee_refs.up.sql");
    for title in ["A", "B", "C"] {
        db.task(
            &area,
            title,
            &[Uuid::now_v7(), Uuid::now_v7()],
            None,
            Priority::Low,
        )
        .await;
    }
    let schema_up = signature(&pool).await;
    let rows = members(&pool).await;
    assert_eq!(rows.len(), 6);

    // A refused down (employee row present) must leave the schema and the rows untouched.
    let new = task_with(&db, &area, "Func", &[PersonRef::Employee(Uuid::now_v7())]);
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();
    assert!(
        sqlx::raw_sql(sqlx::AssertSqlSafe(down.to_string()))
            .execute(&pool)
            .await
            .is_err()
    );
    assert_eq!(signature(&pool).await, schema_up);
    sqlx::query("DELETE FROM tasks.task_responsibles WHERE partner_id IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(sqlx::AssertSqlSafe(down.to_string()))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        members(&pool).await,
        rows,
        "down must keep every member row"
    );
    let has_partner: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
          WHERE table_schema='tasks' AND table_name='task_responsibles' AND column_name='partner_id'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(has_partner, 0);
    sqlx::raw_sql(sqlx::AssertSqlSafe(up.to_string()))
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(members(&pool).await, rows, "up must keep every member row");
    assert_eq!(signature(&pool).await, schema_up);
}

/// DBA F1 (ADR 0021 E2): with the primary key gone, a lookup of a task's responsibles by
/// `task_id` alone (the task select, the rewrite's DELETE, the cascade) still has an index.
#[sqlx::test(migrations = false)]
async fn a_tasks_responsibles_are_found_by_task_id_through_an_index(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    for setting in ["SET enable_seqscan = off", "SET jit = off"] {
        sqlx::query(setting).execute(&mut *conn).await.unwrap();
    }

    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT user_id, partner_id FROM tasks.task_responsibles
         WHERE task_id = '00000000-0000-0000-0000-000000000001'::uuid ORDER BY position",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();

    let plan = plan.join("\n");
    assert!(
        plan.contains("task_responsibles_task_user_key"),
        "no index on task_id:\n{plan}"
    );
}

fn to(place: usize) -> Option<StepMove> {
    Some(StepMove {
        place,
        seen_place: None,
        seen_neighbour: None,
    })
}

impl Db {
    /// Runs `write` while another transaction holds the task, proves it waits for the lock, runs
    /// `meanwhile` in that transaction, and only then lets `write` go on.
    async fn behind_the_lock<T: Send + 'static>(
        &self,
        task: &Task,
        meanwhile: &'static str,
        write: impl Future<Output = T> + Send + 'static,
    ) -> T {
        let mut holder = self.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM tasks.tasks WHERE id = $1 FOR UPDATE")
            .bind(task.id())
            .execute(&mut *holder)
            .await
            .unwrap();
        let running = tokio::spawn(write);
        let mut waiting = 0_i64;
        for _ in 0..500 {
            waiting = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&self.pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(waiting, 1, "the write doesn't wait for the task's lock");
        sqlx::query(meanwhile)
            .bind(task.id())
            .execute(&mut *holder)
            .await
            .unwrap();
        holder.commit().await.unwrap();
        running.await.unwrap()
    }

    async fn step(&self, task: &Task, text: &str) -> TaskStep {
        let step = TaskStep::new(self.company_id, task.id(), text, Uuid::now_v7()).unwrap();
        let added = PgTaskStepRepository::new(self.pool.clone())
            .add(&step, audit(step.id()), None)
            .await
            .unwrap();
        assert!(added);
        step
    }

    async fn step_texts(&self, task: &Task) -> Vec<String> {
        PgTaskStepRepository::new(self.pool.clone())
            .of_task(self.company_id, task.id())
            .await
            .unwrap()
            .iter()
            .map(|step| step.text().to_string())
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn steps_keep_their_order_and_a_stale_one_conflicts_without_changing_anything(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let steps = PgTaskStepRepository::new(pool.clone());
    let first = db.step(&task, "Um").await;
    db.step(&task, "Dois").await;
    let mut last = db.step(&task, "Três").await;
    let joao = Uuid::now_v7();
    last.mark(true, joao);

    steps.update(&last, to(1), audit(last.id())).await.unwrap();
    let stale_update = steps.update(&last, to(3), audit(last.id())).await;
    let stale_removal = steps.remove(&last, audit(last.id())).await;

    assert!(matches!(stale_update, Err(RepositoryError::Conflict(_))));
    assert!(matches!(stale_removal, Err(RepositoryError::Conflict(_))));
    assert_eq!(db.step_texts(&task).await, ["Três", "Um", "Dois"]);
    let stored = steps.of_task(db.company_id, task.id()).await.unwrap();
    assert_eq!(stored[0].done().unwrap().by, joao);
    assert_eq!(stored[0].version(), 1);
    steps.remove(&first, audit(first.id())).await.unwrap();
    assert_eq!(db.step_texts(&task).await, ["Três", "Dois"]);
    db.step(&task, "Quatro").await;
    assert_eq!(db.step_texts(&task).await, ["Três", "Dois", "Quatro"]);
    assert!(
        steps
            .of_task(db.other().company_id, task.id())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn two_simultaneous_steps_never_pass_the_limit(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    for _ in 1..MAX_STEPS {
        db.step(&task, "Passo").await;
    }
    let steps = PgTaskStepRepository::new(pool.clone());
    let last = TaskStep::new(db.company_id, task.id(), "Último", Uuid::now_v7()).unwrap();

    let added = db
        .behind_the_lock(
            &task,
            "INSERT INTO tasks.task_steps
               (id, company_id, task_id, text, position, created_by, created_at)
             SELECT gen_random_uuid(), company_id, id, 'Outro', 1000, requester_id, now()
             FROM tasks.tasks WHERE id = $1",
            async move { steps.add(&last, audit(last.id()), None).await },
        )
        .await;

    assert!(!added.unwrap());
    assert_eq!(db.step_texts(&task).await.len(), MAX_STEPS);
}

#[sqlx::test(migrations = false)]
async fn two_simultaneous_moves_are_made_one_after_the_other(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let first = db.step(&task, "Um").await;
    let second = db.step(&task, "Dois").await;
    let third = db.step(&task, "Três").await;
    const FIRST_GOES_LAST: &str = "UPDATE tasks.task_steps
         SET position = CASE text WHEN 'Um' THEN 3 WHEN 'Dois' THEN 1 ELSE 2 END
         WHERE task_id = $1";
    let up = |seen_neighbour: Option<Uuid>| {
        let steps = PgTaskStepRepository::new(pool.clone());
        let (third, action) = (third.clone(), audit(third.id()));
        let step_move = StepMove {
            place: 2,
            seen_place: seen_neighbour.map(|_| 3),
            seen_neighbour,
        };
        async move { steps.update(&third, Some(step_move), action).await }
    };

    let stale = db
        .behind_the_lock(&task, FIRST_GOES_LAST, up(Some(second.id())))
        .await;

    assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
    assert_eq!(db.step_texts(&task).await, ["Dois", "Três", "Um"]);
    let moves = PgTaskStepRepository::new(pool.clone());
    let (one, two) = tokio::join!(
        moves.update(&first, to(1), audit(first.id())),
        moves.update(&second, to(3), audit(second.id()))
    );
    one.unwrap();
    two.unwrap();
    assert_eq!(db.step_texts(&task).await, ["Um", "Três", "Dois"]);
    let places: Vec<i32> = sqlx::query_scalar(
        "SELECT position FROM tasks.task_steps WHERE task_id = $1 ORDER BY position",
    )
    .bind(task.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(places, [1, 2, 3]);
}

#[sqlx::test(migrations = false)]
async fn the_steps_of_a_task_are_read_through_an_index(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    sqlx::query(
        "INSERT INTO tasks.tasks
           (id, company_id, number, title, area_id, requester_id, priority, status, origin,
            created_at)
         SELECT gen_random_uuid(), company_id, number + n, title, area_id, requester_id, priority,
                status, origin, created_at
         FROM tasks.tasks, generate_series(1, 2000) AS n WHERE id = $1",
    )
    .bind(task.id())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO tasks.task_steps
           (id, company_id, task_id, text, position, created_by, created_at)
         SELECT gen_random_uuid(), company_id, id, 'Passo ' || n, n, requester_id, created_at
         FROM tasks.tasks, generate_series(1, 10) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("ANALYZE tasks.task_steps")
        .execute(&pool)
        .await
        .unwrap();

    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN (ANALYZE, BUFFERS)
         SELECT id, company_id, task_id, text, done_by, done_at, created_by, created_at, version
         FROM tasks.task_steps
         WHERE company_id = $1 AND task_id = $2
         ORDER BY position, id",
    )
    .bind(db.company_id)
    .bind(task.id())
    .fetch_all(&pool)
    .await
    .unwrap();

    let plan = plan.join("\n");
    println!("{plan}");
    assert!(plan.contains("task_steps_task_position_idx"), "{plan}");
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_the_steps_of_the_company_only(pool: PgPool) {
    let db = Db::new(&pool).await;
    let elsewhere = db.other();
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    db.step(&task, "=Medir").await;
    db.step(&task, "Cotar").await;
    let foreign_area = elsewhere.area("Alheia").await;
    let foreign = elsewhere
        .task(
            &foreign_area,
            "Alheia",
            &[Uuid::now_v7()],
            None,
            Priority::Low,
        )
        .await;
    elsewhere.step(&foreign, "Passo alheio").await;

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let steps = text_of(&entries, "tarefas/passos.csv");
    assert!(
        steps.contains(&format!(";{};1;1;'=Medir;;;", task.id())),
        "{steps}"
    );
    assert!(steps.contains(";1;2;Cotar;;;"), "{steps}");
    assert!(!steps.contains("Passo alheio"));
}

impl Db {
    async fn comment(&self, task: &Task, text: &str) -> TaskComment {
        let comment = TaskComment::new(self.company_id, task.id(), text, Uuid::now_v7()).unwrap();
        PgTaskCommentRepository::new(self.pool.clone())
            .add(&comment, audit(comment.id()), None)
            .await
            .unwrap();
        comment
    }

    async fn events(&self, task: &Task) -> Vec<(Option<String>, String)> {
        sqlx::query_as(
            "SELECT from_status, to_status FROM tasks.task_events
             WHERE task_id = $1 ORDER BY changed_at, id",
        )
        .bind(task.id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_of_status_that_loses_the_race_leaves_no_event(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let changes = |status: TaskStatus| {
        let mut changed = task.clone();
        changed.change_status(status, None, None, today()).unwrap();
        Changes {
            task_events: vec![TaskEvent::changed(task.status(), &changed, None)],
            tasks: vec![changed],
            ..Changes::default()
        }
    };

    let unit_of_work = PgUnitOfWork::new(pool.clone());
    unit_of_work
        .commit(changes(TaskStatus::InProgress))
        .await
        .unwrap();
    let late = unit_of_work.commit(changes(TaskStatus::Done)).await;

    assert!(matches!(late, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        db.events(&task).await,
        [
            (None, "to_do".to_string()),
            (Some("to_do".to_string()), "in_progress".to_string())
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_comment_changed_since_it_was_read_conflicts(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let mut comment = db.comment(&task, "Terça").await;
    comment.correct("Quarta").unwrap();
    let comments = PgTaskCommentRepository::new(pool.clone());

    comments
        .update(&comment, audit(comment.id()))
        .await
        .unwrap();
    let stale = comments.update(&comment, audit(comment.id())).await;

    assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
    let stored = comments
        .find(db.company_id, task.id(), comment.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.text(), "Quarta");
    assert_eq!(stored.version(), 1);
    assert!(
        comments
            .find(db.other().company_id, task.id(), comment.id())
            .await
            .unwrap()
            .is_none()
    );
}

/// ADR 0054 D6: each source gives at most one page, through its index by task.
#[sqlx::test(migrations = false)]
async fn a_page_of_the_timeline_reads_only_its_task_through_the_indexes(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let task = db
        .task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    for statement in [
        "INSERT INTO tasks.tasks
           (id, company_id, number, title, area_id, requester_id, priority, status, origin,
            concluded_on, created_at)
         SELECT gen_random_uuid(), company_id, number + n, title, area_id, requester_id, priority,
                'done', origin, '2026-10-17', created_at
         FROM tasks.tasks, generate_series(1, 2000) AS n",
        "INSERT INTO tasks.task_comments (id, company_id, task_id, text, author_id, created_at)
         SELECT gen_random_uuid(), company_id, id, 'Comentário ' || n, requester_id,
                created_at + n * interval '1 minute'
         FROM tasks.tasks, generate_series(1, 20) AS n",
        "INSERT INTO tasks.task_events
           (id, company_id, task_id, from_status, to_status, changed_by, changed_at)
         SELECT gen_random_uuid(), company_id, id, 'to_do', 'in_progress', requester_id,
                created_at + n * interval '1 hour'
         FROM tasks.tasks, generate_series(1, 5) AS n",
        "INSERT INTO tasks.observations
           (id, company_id, date, record_of, record_of_id, text, situation, author_id, created_at)
         SELECT gen_random_uuid(), company_id, '2026-10-17', 'task', id, 'Visto', 'ok',
                requester_id, created_at + n * interval '1 day'
         FROM tasks.tasks, generate_series(1, 5) AS n",
        "INSERT INTO tasks.task_files
           (id, company_id, task_id, kind, content_type, size_bytes, sha256, uploaded_by,
            uploaded_at, removed_by, removed_at)
         SELECT gen_random_uuid(), company_id, id, 'pdf', 'application/pdf', 1, repeat('0', 64),
                requester_id, created_at + n * interval '1 hour',
                CASE WHEN n = 5 THEN requester_id END,
                CASE WHEN n = 5 THEN created_at + interval '6 hours' END
         FROM tasks.tasks, generate_series(1, 5) AS n",
        "ANALYZE tasks.task_files",
        "ANALYZE tasks.tasks",
        "ANALYZE tasks.task_comments",
        "ANALYZE tasks.task_events",
        "ANALYZE tasks.observations",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }

    for after in [None, Some(chrono::Utc::now() + chrono::TimeDelta::hours(2))] {
        let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS) {PAGE}"
        )))
        .bind(db.company_id)
        .bind(task.id())
        .bind(after)
        .bind(after.map(|_| "status"))
        .bind(after.map(|_| Uuid::now_v7()))
        .bind(31_i64)
        .fetch_all(&pool)
        .await
        .unwrap();

        let plan = plan.join("\n");
        println!("{plan}");
        for index in [
            "task_comments_task_created_at_idx",
            "task_events_task_changed_at_idx",
            "observations_record_of_id_idx",
            "task_files_task_uploaded_at_idx",
            "task_files_task_removed_at_idx",
        ] {
            assert!(plan.contains(index), "no {index}:\n{plan}");
        }
        assert!(!plan.contains("Seq Scan"), "{plan}");
        assert!(!plan.contains("tasks_company_id_status_idx"), "{plan}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_the_comments_and_the_changes_of_status_of_the_company_only(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let elsewhere = db.other();
    let area = db.area("Geral").await;
    let people = [Uuid::now_v7()];
    let task = db.task(&area, "Varrer", &people, None, Priority::Low).await;
    db.comment(&task, "=Terça").await;
    let mut started = task.clone();
    started
        .change_status(TaskStatus::InProgress, None, None, today())
        .unwrap();
    db.commit(Changes {
        task_events: vec![TaskEvent::changed(task.status(), &started, Some(people[0]))],
        tasks: vec![started],
        ..Changes::default()
    })
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO tasks.task_events
           (id, company_id, task_id, from_status, to_status, changed_by, changed_at)
         VALUES ($1, $2, $3, 'done', 'done', NULL, now())",
    )
    .bind(Uuid::now_v7())
    .bind(db.company_id)
    .bind(task.id())
    .execute(&pool)
    .await
    .unwrap();
    let foreign_area = elsewhere.area("Alheia").await;
    let foreign = elsewhere
        .task(&foreign_area, "Alheia", &people, None, Priority::Low)
        .await;
    elsewhere.comment(&foreign, "Comentário alheio").await;

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let comments = text_of(&entries, "tarefas/comentarios.csv");
    assert!(
        comments.contains(&format!(";{};1;'=Terça;", task.id())),
        "{comments}"
    );
    assert!(!comments.contains("alheio"));
    let changes = text_of(&entries, "tarefas/mudancas_de_situacao.csv");
    assert!(changes.contains(";1;;A fazer;;"), "{changes}");
    assert!(
        changes.contains(&format!(";1;A fazer;Em andamento;{};", people[0])),
        "{changes}"
    );
    let approximate: Vec<&str> = changes
        .lines()
        .filter(|line| line.trim_end().ends_with(";Sim"))
        .collect();
    assert_eq!(approximate.len(), 1, "{changes}");
    assert!(approximate[0].contains(";1;;Concluída;;"), "{changes}");
    assert!(!changes.contains(&foreign.id().to_string()));
}

/// ADR 0021 Erratum 2 (E4): a sector's caretakers round-trip as member and employee references,
/// in order, and the export writes an employee caretaker's line.
#[sqlx::test(migrations = false)]
async fn a_sectors_employee_caretakers_round_trip_in_order(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Barracão").await;
    let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());
    let people = [PersonRef::Employee(pedro), PersonRef::Member(joao)];
    let sector = db.sector_of(&area, "Oficina", 7, &people).await;
    let mut changed = sector.clone();
    changed
        .set_caretakers(
            &CARETAKERS,
            &[PersonRef::Member(joao), PersonRef::Employee(pedro)],
        )
        .unwrap();

    let stored = db
        .sectors
        .find(db.company_id, sector.id())
        .await
        .unwrap()
        .unwrap();
    db.commit(Changes {
        sectors: vec![Stored::Changed(changed)],
        ..Changes::default()
    })
    .await
    .unwrap();
    let rows: Vec<(Option<Uuid>, Option<Uuid>, i16)> = sqlx::query_as(
        "SELECT user_id, partner_id, position FROM tasks.sector_caretakers
         WHERE sector_id = $1 ORDER BY position",
    )
    .bind(sector.id())
    .fetch_all(&pool)
    .await
    .unwrap();

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();
    let text = text_of(&entries, "tarefas/responsaveis.csv");
    let employee = text
        .lines()
        .find(|line| line.contains(&pedro.to_string()))
        .unwrap_or_else(|| panic!("no line for the employee caretaker in {text}"));

    assert_eq!(stored.caretakers(), people);
    assert_eq!(rows, [(Some(joao), None, 0), (None, Some(pedro), 1)]);
    assert!(employee.contains("funcionário") && employee.contains(&sector.id().to_string()));
}

/// ADR 0021 Erratum 2 (E4), Delta 1 C1/C3: the caretakers migration keeps the member rows, holds
/// exactly one person per row, and its down refuses while an employee caretaker exists.
#[sqlx::test(migrations = false)]
async fn the_caretakers_migration_goes_up_down_up_and_down_refuses_employee_rows(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let down = include_str!("../../../migrations/20261110100000_add_sector_caretakers.down.sql");
    let up = include_str!("../../../migrations/20261110100000_add_sector_caretakers.up.sql");
    let run = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
                .execute(&pool)
                .await
        }
    };
    let joao = Uuid::now_v7();
    let member = db.sector(&area, "Com membro", 7, &[joao]).await;
    let employee = db
        .sector_of(
            &area,
            "Com funcionário",
            7,
            &[PersonRef::Employee(Uuid::now_v7())],
        )
        .await;
    let insert = |user_id: Option<Uuid>, partner_id: Option<Uuid>| {
        let pool = pool.clone();
        let sector_id = employee.id();
        async move {
            sqlx::query(
                "INSERT INTO tasks.sector_caretakers (sector_id, user_id, partner_id, position)
                 VALUES ($1, $2, $3, 9)",
            )
            .bind(sector_id)
            .bind(user_id)
            .bind(partner_id)
            .execute(&pool)
            .await
        }
    };

    assert!(insert(None, None).await.is_err(), "nobody");
    assert!(
        insert(Some(Uuid::now_v7()), Some(Uuid::now_v7()))
            .await
            .is_err(),
        "both"
    );
    assert!(
        run(down).await.is_err(),
        "down must refuse once an employee row exists"
    );
    sqlx::query("DELETE FROM tasks.sector_caretakers WHERE partner_id IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    run(down).await.unwrap();
    run(up).await.unwrap();
    let kept: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT user_id, partner_id FROM tasks.sector_caretakers WHERE sector_id = $1",
    )
    .bind(member.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, [(Some(joao), None)]);
}

/// DBA F1, for E4: with the primary key gone, a lookup of a sector's caretakers by `sector_id`
/// alone still has an index.
#[sqlx::test(migrations = false)]
async fn a_sectors_caretakers_are_found_by_sector_id_through_an_index(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    for setting in ["SET enable_seqscan = off", "SET jit = off"] {
        sqlx::query(setting).execute(&mut *conn).await.unwrap();
    }

    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT user_id, partner_id FROM tasks.sector_caretakers
         WHERE sector_id = '00000000-0000-0000-0000-000000000001'::uuid ORDER BY position",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();

    let plan = plan.join("\n");
    assert!(
        plan.contains("sector_caretakers_sector_user_key"),
        "no index on sector_id:\n{plan}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_public_queries_answer_the_companys_tasks_and_their_responsibles(pool: PgPool) {
    let db = Db::new(&pool).await;
    let other = db.other();
    let area = db.area("Geral").await;
    let (joao, partner) = (Uuid::now_v7(), Uuid::now_v7());
    let cameras = db
        .task(
            &area,
            "Cotação das câmeras",
            &[joao],
            None,
            Priority::Medium,
        )
        .await;
    let new = task_with(&db, &area, "Trocar a lona", &[PersonRef::Employee(partner)]);
    let tarp = new.task.id();
    db.commit(Changes {
        new_tasks: vec![new],
        ..Changes::default()
    })
    .await
    .unwrap();
    let theirs = other
        .task(
            &other.area("Geral").await,
            "De outra companhia",
            &[joao],
            None,
            Priority::Medium,
        )
        .await;
    let ids = [tarp, theirs.id(), cameras.id(), Uuid::now_v7()];

    let summaries = find_task_summaries(&pool, db.company_id, &ids)
        .await
        .unwrap();
    let responsibles = find_task_responsibles(&pool, db.company_id, &ids)
        .await
        .unwrap();

    assert_eq!(
        summaries,
        [
            TaskSummary {
                id: cameras.id(),
                number: 1,
                title: "Cotação das câmeras".to_string(),
            },
            TaskSummary {
                id: tarp,
                number: 2,
                title: "Trocar a lona".to_string(),
            },
        ]
    );
    assert_eq!(
        responsibles,
        [
            TaskResponsible::Member {
                task_id: cameras.id(),
                user_id: joao,
            },
            TaskResponsible::Employee {
                task_id: tarp,
                partner_id: partner,
            },
        ]
    );
    assert!(
        find_task_summaries(&pool, db.company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
}

impl Db {
    async fn unseen(&self, me: &Me) -> i64 {
        self.tasks
            .notice(self.company_id, me, today())
            .await
            .unwrap()
            .new
    }

    async fn given(&self, area: &Area, people: &[PersonRef]) -> Task {
        let new = task_with(self, area, "Cerca", people);
        let id = new.task.id();
        self.commit(Changes {
            new_tasks: vec![new],
            ..Changes::default()
        })
        .await
        .unwrap();
        self.tasks.find(self.company_id, id).await.unwrap().unwrap()
    }

    async fn open(&self, task: &Task, me: &Me) {
        self.tasks
            .mark_seen(self.company_id, task.id(), me, audit(task.id()))
            .await
            .unwrap();
    }

    async fn change(&self, task: &Task, by: Uuid, edit: impl FnOnce(&mut Task)) {
        let mut changed = self.stored(task).await;
        edit(&mut changed);
        self.commit(Changes {
            tasks: vec![changed],
            assigned_by: Some(by),
            ..Changes::default()
        })
        .await
        .unwrap();
    }

    async fn stored(&self, task: &Task) -> Task {
        self.tasks
            .find(self.company_id, task.id())
            .await
            .unwrap()
            .unwrap()
    }
}

fn member(user_id: Uuid) -> Me {
    Me {
        user_id,
        partner_id: None,
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_keeps_the_notice_of_who_stays_and_gives_one_to_who_comes(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let (joao, pedro, ana) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let task = db.given(&area, &PersonRef::members(&[joao, pedro])).await;
    db.open(&task, &member(joao)).await;
    db.change(&task, ana, |task| task.set_title("Cerca nova").unwrap())
        .await;
    db.change(&task, ana, |task| {
        task.change_status(TaskStatus::InProgress, None, None, today())
            .unwrap();
    })
    .await;
    let kept = [
        db.unseen(&member(joao)).await,
        db.unseen(&member(pedro)).await,
    ];
    let order = PersonRef::members(&[ana, pedro, joao]);
    db.change(&task, ana, |task| {
        task.set_responsibles(&RESPONSIBLES, &order).unwrap()
    })
    .await;

    assert_eq!(kept, [0, 1]);
    assert_eq!(db.stored(&task).await.responsibles(), order);
    assert_eq!(db.unseen(&member(joao)).await, 0);
    assert_eq!(db.unseen(&member(pedro)).await, 1);
    assert_eq!(db.unseen(&member(ana)).await, 0);

    db.change(&task, ana, |task| {
        task.set_responsibles(&RESPONSIBLES, &order[..1]).unwrap();
    })
    .await;
    db.change(&task, ana, |task| {
        task.set_responsibles(&RESPONSIBLES, &order).unwrap()
    })
    .await;

    assert_eq!(db.unseen(&member(joao)).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_member_who_became_an_employee_keeps_one_row_and_its_notice(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let (joao, partner) = (Uuid::now_v7(), Uuid::now_v7());
    let me = Me {
        user_id: joao,
        partner_id: Some(partner),
    };
    let once = db.given(&area, &[PersonRef::Member(joao)]).await;
    db.open(&once, &member(joao)).await;
    let twice = db
        .given(
            &area,
            &[PersonRef::Member(joao), PersonRef::Employee(partner)],
        )
        .await;
    db.open(&twice, &me).await;

    for task in [&once, &twice] {
        let mut changed = db.stored(task).await;
        changed
            .set_responsibles(&RESPONSIBLES, &[PersonRef::Employee(partner)])
            .unwrap();
        db.commit(Changes {
            tasks: vec![changed],
            linked: vec![(joao, partner)],
            ..Changes::default()
        })
        .await
        .unwrap();
        assert_eq!(
            db.stored(task).await.responsibles(),
            [PersonRef::Employee(partner)]
        );
    }

    assert_eq!(db.unseen(&me).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_notice_migration_keeps_the_rows_makes_none_new_and_down_refuses_a_task_without_area(
    pool: PgPool,
) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let joao = Uuid::now_v7();
    let task = db.given(&area, &[PersonRef::Member(joao)]).await;
    let down =
        include_str!("../../../migrations/20261228120200_tasks_without_area_and_notice.down.sql");
    let up =
        include_str!("../../../migrations/20261228120200_tasks_without_area_and_notice.up.sql");
    let run = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
                .execute(&pool)
                .await
        }
    };
    let before = db.unseen(&member(joao)).await;

    run(down).await.unwrap();
    run(up).await.unwrap();

    assert_eq!(before, 1);
    assert_eq!(db.stored(&task).await, task);
    assert_eq!(db.unseen(&member(joao)).await, 0);
    sqlx::query("UPDATE tasks.tasks SET area_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert!(run(down).await.is_err());
    assert_eq!(db.stored(&task).await.area_id(), None);
}

#[sqlx::test(migrations = false)]
async fn the_export_keeps_a_task_without_area_and_the_photo_of_its_observation(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let mut task = db.given(&area, &[PersonRef::Member(Uuid::now_v7())]).await;
    task.place(None, None).unwrap();
    db.commit(Changes {
        tasks: vec![task.clone()],
        ..Changes::default()
    })
    .await
    .unwrap();
    let observation = db
        .observe(
            RecordOf::Task(task.id()),
            None,
            day(0),
            None,
            ObservationSituation::Done,
        )
        .await;
    sqlx::query(
        "INSERT INTO tasks.attachments
           (id, company_id, observation_id, kind, content_type, size_bytes, sha256, uploaded_by,
            uploaded_at)
         VALUES ($1, $2, $3, 'photo', 'image/jpeg', 1, repeat('a', 64), $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(db.company_id)
    .bind(observation.id())
    .execute(&pool)
    .await
    .unwrap();

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let tasks = text_of(&entries, "tarefas/tarefas.csv");
    assert!(
        tasks.contains(&format!("{};1;Cerca;;;;;;;", task.id())),
        "{tasks}"
    );
    let photos = text_of(&entries, "tarefas/fotos_e_videos.csv");
    assert!(
        photos.contains("/sem-area/sem-setor/sem-ponto/"),
        "{photos}"
    );
}
