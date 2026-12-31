use std::collections::HashSet;

use super::*;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::repositories::traits::routine_repository::{
    RoutineFilter, RoutineRepository,
};
use crate::application::repositories::traits::routine_run_repository::{
    RoutineRunFilter, RoutineRunRepository,
};
use crate::application::repositories::traits::unit_of_work::ROUTINE_LIMIT_CONFLICT;
use crate::enterprise::entities::routine::{ItemInput, MAX_ACTIVE_ROUTINES, NewRoutine, Routine};
use crate::enterprise::entities::routine_run::{Conclusion, RoutineRun};
use crate::enterprise::value_objects::recurrence::{Recurrence, RecurrenceKind};
use crate::enterprise::value_objects::run_situation::RunSituation;
use crate::infra::create_routine_runs;
use crate::infra::database::export::count_export_rows;
use crate::infra::database::routine_repository::PgRoutineRepository;
use crate::infra::database::routine_run_repository::PgRoutineRunRepository;

impl Db {
    /// Every day from today on.
    fn draft(&self, area: &Area, title: &str, people: &[PersonRef], items: &[&str]) -> Routine {
        let items: Vec<ItemInput> = items.iter().map(|text| new_item(text)).collect();
        Routine::new(
            NewRoutine {
                company_id: self.company_id,
                title,
                area_id: area.id(),
                sector_id: None,
                responsibles: people,
                recurrence: Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap(),
                start_date: None,
                items: &items,
            },
            today(),
        )
        .unwrap()
    }

    async fn save(&self, change: Stored<Routine>) -> Result<(), RepositoryError> {
        self.commit(Changes {
            routines: vec![change],
            ..Changes::default()
        })
        .await
    }

    async fn routine(
        &self,
        area: &Area,
        title: &str,
        people: &[PersonRef],
        items: &[&str],
    ) -> Routine {
        let routine = self.draft(area, title, people, items);
        self.save(Stored::New(routine.clone())).await.unwrap();
        routine
    }

    async fn make(&self, runs: &[RoutineRun]) {
        self.commit(Changes {
            new_runs: runs.to_vec(),
            ..Changes::default()
        })
        .await
        .unwrap();
    }

    fn routines(&self) -> PgRoutineRepository {
        PgRoutineRepository::new(self.pool.clone())
    }

    fn runs(&self) -> PgRoutineRunRepository {
        PgRoutineRunRepository::new(self.pool.clone())
    }

    async fn titles(&self, filter: RoutineFilter) -> Vec<String> {
        self.routines()
            .list(self.company_id, &filter, &page())
            .await
            .unwrap()
            .items
            .iter()
            .map(|routine| routine.title().to_string())
            .collect()
    }

    async fn days(&self, filter: RoutineRunFilter) -> Vec<(String, NaiveDate)> {
        self.runs()
            .list(self.company_id, &filter, &page())
            .await
            .unwrap()
            .items
            .into_iter()
            .map(|run| (run.title, run.day))
            .collect()
    }
}

fn new_item(text: &str) -> ItemInput {
    ItemInput {
        id: None,
        text: text.to_string(),
    }
}

fn someone() -> [PersonRef; 1] {
    [PersonRef::Member(Uuid::now_v7())]
}

fn every_run() -> RoutineRunFilter {
    RoutineRunFilter {
        today: today(),
        routine_id: None,
        from: None,
        to: None,
        situation: None,
        responsible_of: None,
    }
}

async fn run_the_job(pool: &PgPool) -> Result<usize, shared_kernel::UseCaseError> {
    let companies = std::sync::Arc::new(FakeCompanyDirectory::default());
    create_routine_runs(pool.clone(), companies, None).await
}

fn now_by_someone() -> Conclusion {
    Conclusion {
        by: Uuid::now_v7(),
        at: shared_kernel::now(),
    }
}

#[sqlx::test(migrations = false)]
async fn a_routine_round_trips_in_order_and_a_change_replaces_it(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let sector = db.sector(&area, "Galinheiro", 7, &[]).await;
    let joao = PersonRef::Member(Uuid::now_v7());
    let luiz = PersonRef::Employee(Uuid::now_v7());
    let mut routine = db.draft(
        &area,
        "Tratar as galinhas",
        &[luiz, joao],
        &["Ração", "Água", "Ovos"],
    );
    routine.place(area.id(), Some(sector.id()));
    routine.set_recurrence(Recurrence::new(RecurrenceKind::Weekly, None, &[4, 1]).unwrap());

    db.save(Stored::New(routine.clone())).await.unwrap();
    let stored = db.routines().find(db.company_id, routine.id()).await;
    let elsewhere = db.routines().find(Uuid::now_v7(), routine.id()).await;
    let mut changed = routine.clone();
    changed.rename("Tratar as aves").unwrap();
    changed.place(area.id(), None);
    changed.set_responsibles(&[joao]).unwrap();
    changed.set_recurrence(Recurrence::new(RecurrenceKind::EveryNDays, Some(3), &[]).unwrap());
    changed.set_start_date(day(2));
    changed
        .set_items(&[
            ItemInput {
                id: Some(routine.items()[2].id),
                text: "Ovos".to_string(),
            },
            new_item("Cama"),
        ])
        .unwrap();
    changed.changed_on(today());
    db.save(Stored::Changed(changed.clone())).await.unwrap();
    changed.bump_version();
    let after = db.routines().find(db.company_id, changed.id()).await;

    assert_eq!(stored.unwrap(), Some(routine));
    assert_eq!(elsewhere.unwrap(), None);
    assert_eq!(after.unwrap(), Some(changed));
}

#[sqlx::test(migrations = false)]
async fn a_stale_routine_and_a_place_that_is_not_active_conflict(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let other_area = db.area("Geral").await;
    let sector = db.sector(&other_area, "Pátio", 7, &[]).await;
    let routine = db.routine(&area, "Tratar", &someone(), &[]).await;

    db.save(Stored::Changed(routine.clone())).await.unwrap();
    let stale = db.save(Stored::Changed(routine.clone())).await;
    let mut misplaced = db.draft(&area, "Limpar", &someone(), &[]);
    misplaced.place(area.id(), Some(sector.id()));
    let misplaced = db.save(Stored::New(misplaced)).await;
    let mut removed = area.clone();
    removed.remove(Utc::now());
    db.commit(Changes {
        areas: vec![Stored::Changed(removed)],
        ..Changes::default()
    })
    .await
    .unwrap();
    let in_removed = db.draft(&area, "Limpar", &someone(), &[]);
    let in_removed = db.save(Stored::New(in_removed)).await;
    let kept = db.routines().find(db.company_id, routine.id()).await;
    let mut kept = kept.unwrap().unwrap();
    kept.rename("Tratar as aves").unwrap();
    let renamed = db.save(Stored::Changed(kept)).await;

    for refused in [stale, misplaced, in_removed] {
        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    }
    renamed.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_routines_are_listed_by_title_with_their_filters(pool: PgPool) {
    let db = Db::new(&pool).await;
    let (birds, general) = (db.area("Criações").await, db.area("Geral").await);
    let sector = db.sector(&birds, "Galinheiro", 7, &[]).await;
    let joao = PersonRef::Member(Uuid::now_v7());
    let luiz = PersonRef::Employee(Uuid::now_v7());
    let mut feed = db.draft(&birds, "tratar as galinhas", &[joao], &[]);
    feed.place(birds.id(), Some(sector.id()));
    db.save(Stored::New(feed)).await.unwrap();
    db.routine(&general, "Limpar a moega", &[luiz], &[]).await;
    let mut removed = db.routine(&general, "Varrer", &[joao], &[]).await;
    removed.remove(Utc::now());
    db.save(Stored::Changed(removed)).await.unwrap();
    let other = db.other();
    let theirs = other.area("Geral").await;
    other.routine(&theirs, "Aferir", &[joao], &[]).await;

    for (filter, expected) in [
        (
            RoutineFilter::default(),
            vec!["Limpar a moega", "tratar as galinhas"],
        ),
        (
            RoutineFilter {
                include_removed: true,
                ..RoutineFilter::default()
            },
            vec!["Limpar a moega", "tratar as galinhas", "Varrer"],
        ),
        (
            RoutineFilter {
                area_id: Some(general.id()),
                ..RoutineFilter::default()
            },
            vec!["Limpar a moega"],
        ),
        (
            RoutineFilter {
                sector_id: Some(sector.id()),
                ..RoutineFilter::default()
            },
            vec!["tratar as galinhas"],
        ),
        (
            RoutineFilter {
                responsible_of: Some(vec![PersonRef::Member(Uuid::now_v7()), luiz]),
                ..RoutineFilter::default()
            },
            vec!["Limpar a moega"],
        ),
        (
            RoutineFilter {
                responsible_of: Some(Vec::new()),
                ..RoutineFilter::default()
            },
            Vec::new(),
        ),
    ] {
        assert_eq!(db.titles(filter.clone()).await, expected, "{filter:?}");
    }
    let second = db
        .routines()
        .list(
            db.company_id,
            &RoutineFilter::default(),
            &PageRequest::new(Some(2), Some(1)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.total, 2);
    assert_eq!(second.items[0].title(), "tratar as galinhas");
}

#[sqlx::test(migrations = false)]
async fn a_day_is_made_once_with_a_copy_of_the_routine_and_never_after_it_is_removed(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let people = [
        PersonRef::Employee(Uuid::now_v7()),
        PersonRef::Member(Uuid::now_v7()),
    ];
    let mut routine = db
        .routine(&area, "Tratar as galinhas", &people, &["Ração", "Água"])
        .await;
    let first = RoutineRun::of(&routine, today());

    db.make(&[first.clone(), RoutineRun::of(&routine, day(-1))])
        .await;
    db.make(&[RoutineRun::of(&routine, today())]).await;
    routine.remove(Utc::now());
    db.save(Stored::Changed(routine.clone())).await.unwrap();
    db.make(&[RoutineRun::of(&routine, day(1))]).await;

    let made = db.runs().made(db.company_id, day(-1)).await.unwrap();
    assert_eq!(
        made,
        HashSet::from([(routine.id(), today()), (routine.id(), day(-1))])
    );
    let stored = db.runs().find(db.company_id, first.id).await.unwrap();
    assert_eq!(stored, Some(first));
    let copies: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tasks.routine_run_responsibles),
                (SELECT count(*) FROM tasks.routine_run_items)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(copies, (4, 4));
}

#[sqlx::test(migrations = false)]
async fn a_removal_keeps_the_runs_that_come_with_it(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let mut routine = db.routine(&area, "Tratar", &someone(), &["Ração"]).await;
    let missing = [
        RoutineRun::of(&routine, day(-1)),
        RoutineRun::of(&routine, today()),
    ];
    routine.remove(shared_kernel::now());

    db.commit(Changes {
        routines: vec![Stored::Changed(routine.clone())],
        new_runs: missing.to_vec(),
        ..Changes::default()
    })
    .await
    .unwrap();

    let removed = db.routines().find(db.company_id, routine.id()).await;
    assert_eq!(removed.unwrap().unwrap().deleted_at(), routine.deleted_at());
    for run in missing {
        let stored = db.runs().find(db.company_id, run.id).await.unwrap();
        assert_eq!(stored, Some(run));
    }
}

#[sqlx::test(migrations = false)]
async fn the_runs_are_read_by_id_and_by_day(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let feed = db
        .routine(&area, "Tratar as galinhas", &someone(), &["Ração"])
        .await;
    let clean = db.routine(&area, "limpar a moega", &someone(), &[]).await;
    let fed = RoutineRun::of(&feed, day(-1));
    let cleaned = RoutineRun::of(&clean, day(-1));
    let fed_today = RoutineRun::of(&feed, today());
    db.make(&[fed.clone(), cleaned.clone(), fed_today.clone()])
        .await;
    let other = db.other();

    let yesterday = db.runs().on_day(db.company_id, day(-1)).await.unwrap();
    let ids = [fed_today.id, Uuid::now_v7()];
    let by_id = db.runs().find_many(db.company_id, &ids).await.unwrap();

    assert_eq!(yesterday, [cleaned, fed]);
    assert_eq!(by_id, [fed_today]);
    for theirs in [
        other.runs().on_day(other.company_id, day(-1)).await,
        other.runs().find_many(other.company_id, &ids).await,
    ] {
        assert!(theirs.unwrap().is_empty());
    }
}

#[sqlx::test(migrations = false)]
async fn an_observation_on_a_run_is_stored_as_an_inspection_and_read_on_its_run(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let sector = db.sector(&area, "Galinheiro", 7, &[]).await;
    let routine = db.routine(&area, "Tratar", &someone(), &[]).await;
    let run = RoutineRun::of(&routine, today());
    db.make(std::slice::from_ref(&run)).await;
    let on_run = RecordOf::RoutineRun(run.id);
    let done = ObservationSituation::Done;
    let mut on_run = db.observe(on_run, Some(&sector), day(0), None, done).await;
    let inspected = db
        .observe(RecordOf::Inspection, Some(&sector), day(0), None, done)
        .await;

    on_run.set_text("Galinheiro limpo").unwrap();
    db.commit(Changes {
        observations: vec![Stored::Changed(on_run.clone())],
        ..Changes::default()
    })
    .await
    .unwrap();
    on_run.bump_version();

    let stored: (String, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT o.record_of, o.record_of_id, ro.run_id
         FROM tasks.observations o
         JOIN tasks.routine_run_observations ro ON ro.observation_id = o.id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, ("inspection".to_string(), None, run.id));
    let found = db.observations.find(db.company_id, on_run.id()).await;
    assert_eq!(found.unwrap(), Some(on_run.clone()));
    let of_kind = |kind: RecordKind| ObservationFilter {
        record_of: Some(kind),
        ..ObservationFilter::default()
    };
    let of_run = ObservationFilter {
        routine_run_id: Some(run.id),
        ..ObservationFilter::default()
    };
    for (filter, expected) in [
        (of_run, &on_run),
        (of_kind(RecordKind::RoutineRun), &on_run),
        (of_kind(RecordKind::Inspection), &inspected),
    ] {
        let listed = db.observations.list(db.company_id, &filter, &page()).await;
        let listed = listed.unwrap();
        assert_eq!(listed.items, std::slice::from_ref(expected), "{filter:?}");
        assert_eq!(listed.total, 1, "{filter:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_the_routines_their_runs_and_who_is_responsible(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let sector = db.sector(&area, "Galinheiro", 7, &[]).await;
    let joao = [PersonRef::Member(Uuid::now_v7())];
    let feed = db
        .routine(&area, "Tratar", &joao, &["Ração", "Água", "Ovos"])
        .await;
    let mut clean = db.draft(&area, "Limpar", &joao, &[]);
    clean.place(area.id(), Some(sector.id()));
    clean.set_recurrence(Recurrence::new(RecurrenceKind::Weekly, None, &[4, 1]).unwrap());
    db.save(Stored::New(clean.clone())).await.unwrap();
    let mut weigh = db.draft(&area, "Aferir", &joao, &[]);
    weigh.set_recurrence(Recurrence::new(RecurrenceKind::EveryNDays, Some(3), &[]).unwrap());
    db.save(Stored::New(weigh)).await.unwrap();
    let mut done = RoutineRun::of(&feed, day(-1));
    let pending = RoutineRun::of(&feed, today());
    db.make(&[
        done.clone(),
        RoutineRun::of(&clean, day(-1)),
        pending.clone(),
    ])
    .await;
    let checked = [done.items[0].item_id, done.items[1].item_id];
    done.conclude(&checked, now_by_someone()).unwrap();
    db.commit(Changes {
        runs: vec![done.clone()],
        ..Changes::default()
    })
    .await
    .unwrap();
    db.observe(
        RecordOf::RoutineRun(done.id),
        Some(&sector),
        day(0),
        None,
        ObservationSituation::Done,
    )
    .await;
    let yard = db.area("Pátio").await;
    let mut moved = feed.clone();
    moved.place(yard.id(), None);
    db.save(Stored::Changed(moved)).await.unwrap();
    let other = db.other();
    let theirs = other.area("Geral").await;
    let theirs = other.routine(&theirs, "Alheia", &joao, &["Alheio"]).await;
    other.make(&[RoutineRun::of(&theirs, today())]).await;

    let (entries, _) = export_company_page(&pool, db.company_id, 1).await.unwrap();

    let routines = text_of(&entries, "tarefas/rotinas.csv");
    assert!(routines.contains(";Pátio;;;Todo dia;"), "{routines}");
    assert!(routines.contains(";Ração | Água | Ovos;"), "{routines}");
    assert!(routines.contains(&format!("{};Galinheiro;Semanal: seg, qui;", sector.id())));
    assert!(routines.contains(";A cada 3 dias;"), "{routines}");
    let runs = text_of(&entries, "tarefas/execucoes_das_rotinas.csv");
    let (in_area, in_sector) = (area.id(), sector.id());
    for expected in [
        format!(";Tratar;{in_area};Criações;;;Feita;"),
        ";Ração | Água;Ovos".to_string(),
        format!(";Limpar;{in_area};Criações;{in_sector};Galinheiro;Não feita;;;;"),
        format!(";Tratar;{in_area};Criações;;;Pendente;;;;Ração | Água | Ovos"),
    ] {
        assert!(runs.contains(&expected), "{expected}: {runs}");
    }
    let responsibles = text_of(&entries, "tarefas/responsaveis.csv");
    let user_id = joao[0].id();
    assert!(responsibles.contains(&format!("Rotina;{};{user_id};membro;", feed.id())));
    assert!(responsibles.contains(&format!(
        "Execução da rotina;{};{user_id};membro;",
        pending.id
    )));
    let observations = text_of(&entries, "tarefas/observacoes.csv");
    assert!(observations.contains(&format!(
        ";Rotina;{};{};Criações;Galinheiro;",
        done.id,
        sector.id()
    )));
    for csv in [routines, runs, responsibles] {
        assert!(!csv.contains("Alhei"), "{csv}");
        assert!(!csv.contains(&theirs.id().to_string()), "{csv}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_export_counts_a_row_once_and_again_for_each_kb_it_holds(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    db.task(&area, "Varrer", &[Uuid::now_v7()], None, Priority::Low)
        .await;
    let items: Vec<String> = (10..20)
        .map(|n| format!("{n}{}", "a".repeat(198)))
        .collect();
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let routine = db.routine(&area, "Tratar", &someone(), &items).await;
    assert_eq!(count_export_rows(&pool, db.company_id).await.unwrap(), 1);

    db.make(&[RoutineRun::of(&routine, today())]).await;
    assert_eq!(count_export_rows(&pool, db.company_id).await.unwrap(), 4);

    sqlx::query("UPDATE tasks.tasks SET description = repeat('a', 10000)")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(count_export_rows(&pool, db.company_id).await.unwrap(), 14);
    let elsewhere = db.other().company_id;
    assert_eq!(count_export_rows(&pool, elsewhere).await.unwrap(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_run_waits_for_the_change_of_its_routine_that_makes_the_same_day(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let routine = db.routine(&area, "Tratar", &someone(), &[]).await;
    let run = RoutineRun::of(&routine, today());
    let mut change = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks.routines WHERE id = $1 FOR UPDATE")
        .bind(routine.id())
        .execute(&mut *change)
        .await
        .unwrap();

    let job = tokio::spawn({
        let unit_of_work = PgUnitOfWork::new(pool.clone());
        async move {
            unit_of_work
                .commit(Changes {
                    new_runs: vec![run],
                    ..Changes::default()
                })
                .await
        }
    });
    assert_eq!(db.waiting_for_a_lock().await, 1);
    sqlx::query(
        "INSERT INTO tasks.routine_runs
           (id, company_id, routine_id, day, title, area_id, status, created_at)
         SELECT gen_random_uuid(), company_id, id, $2, title, area_id, 'pending', now()
         FROM tasks.routines WHERE id = $1",
    )
    .bind(routine.id())
    .bind(today())
    .execute(&mut *change)
    .await
    .unwrap();
    change.commit().await.unwrap();

    job.await.unwrap().unwrap();
    assert_eq!(db.days(every_run()).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_concluded_run_keeps_what_was_checked_and_is_not_concluded_again(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let routine = db
        .routine(&area, "Tratar", &someone(), &["Ração", "Água", "Ovos"])
        .await;
    let mut run = RoutineRun::of(&routine, day(-1));
    db.make(std::slice::from_ref(&run)).await;
    let checked = [run.items[0].item_id, run.items[1].item_id];
    run.conclude(&checked, now_by_someone()).unwrap();
    let concluded = Changes {
        runs: vec![run.clone()],
        ..Changes::default()
    };

    db.commit(concluded.clone()).await.unwrap();
    let again = db.commit(concluded).await;

    assert!(matches!(again, Err(RepositoryError::Conflict(_))));
    let stored = db.runs().find(db.company_id, run.id).await.unwrap();
    assert_eq!(
        stored,
        Some(RoutineRun {
            version: run.version + 1,
            ..run
        })
    );
}

#[sqlx::test(migrations = false)]
async fn the_runs_are_listed_from_the_newest_day_with_their_filters(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let joao = PersonRef::Member(Uuid::now_v7());
    let luiz = PersonRef::Employee(Uuid::now_v7());
    let feed = db.routine(&area, "Tratar as galinhas", &[joao], &[]).await;
    let clean = db.routine(&area, "limpar a moega", &[luiz], &[]).await;
    let mut done = RoutineRun::of(&clean, day(-1));
    db.make(&[
        RoutineRun::of(&feed, day(-1)),
        RoutineRun::of(&feed, today()),
        done.clone(),
        RoutineRun::of(&clean, today()),
    ])
    .await;
    done.conclude(&[], now_by_someone()).unwrap();
    db.commit(Changes {
        runs: vec![done],
        ..Changes::default()
    })
    .await
    .unwrap();
    let of = |title: &str, offset: i64| (title.to_string(), day(offset));
    let (feed_title, clean_title) = ("Tratar as galinhas", "limpar a moega");

    for (filter, expected) in [
        (
            every_run(),
            vec![
                of(clean_title, 0),
                of(feed_title, 0),
                of(clean_title, -1),
                of(feed_title, -1),
            ],
        ),
        (
            RoutineRunFilter {
                situation: Some(RunSituation::Pending),
                ..every_run()
            },
            vec![of(clean_title, 0), of(feed_title, 0)],
        ),
        (
            RoutineRunFilter {
                situation: Some(RunSituation::NotDone),
                ..every_run()
            },
            vec![of(feed_title, -1)],
        ),
        (
            RoutineRunFilter {
                situation: Some(RunSituation::Done),
                ..every_run()
            },
            vec![of(clean_title, -1)],
        ),
        (
            RoutineRunFilter {
                from: Some(day(-1)),
                to: Some(day(-1)),
                ..every_run()
            },
            vec![of(clean_title, -1), of(feed_title, -1)],
        ),
        (
            RoutineRunFilter {
                routine_id: Some(feed.id()),
                ..every_run()
            },
            vec![of(feed_title, 0), of(feed_title, -1)],
        ),
        (
            RoutineRunFilter {
                responsible_of: Some(vec![PersonRef::Member(Uuid::now_v7()), luiz]),
                ..every_run()
            },
            vec![of(clean_title, 0), of(clean_title, -1)],
        ),
    ] {
        assert_eq!(db.days(filter.clone()).await, expected, "{filter:?}");
    }
    assert!(db.other().days(every_run()).await.is_empty());
    let first = db
        .runs()
        .list(
            db.company_id,
            &every_run(),
            &PageRequest::new(None, Some(1)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!((first.items.len(), first.total), (1, 4));
}

#[sqlx::test(migrations = false)]
async fn the_job_makes_the_runs_of_every_company_once_with_one_record_each(pool: PgPool) {
    let db = Db::new(&pool).await;
    let other = db.other();
    for db in [&db, &other] {
        let area = db.area("Geral").await;
        db.routine(&area, "Limpar", &someone(), &["Moega"]).await;
        db.routine(&area, "Varrer", &someone(), &[]).await;
    }

    let first = run_the_job(&pool).await.unwrap();
    let second = run_the_job(&pool).await.unwrap();

    assert_eq!((first, second), (4, 0));
    assert_eq!(db.days(every_run()).await.len(), 2);
    let records: Vec<_> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action == "tasks.routine_run.create_due")
        .map(|action| (action.company_id, action.after.unwrap()["runs"].clone()))
        .collect();
    assert_eq!(records.len(), 2);
    for company_id in [db.company_id, other.company_id] {
        assert!(records.contains(&(Some(company_id), serde_json::json!(2))));
    }
}

#[sqlx::test(migrations = false)]
async fn the_companies_whose_newest_run_is_the_oldest_come_first(pool: PgPool) {
    let db = Db::new(&pool).await;
    let mut companies = Vec::new();
    for newest in [Some(0), Some(-1), None, Some(-1)] {
        let db = db.other();
        let area = db.area("Geral").await;
        let routine = db.routine(&area, "Limpar", &someone(), &[]).await;
        if let Some(newest) = newest {
            let of = |offset| RoutineRun::of(&routine, day(offset));
            db.make(&[of(newest), of(-3)]).await;
        }
        companies.push(db.company_id);
    }
    let removed = db.other();
    let area = removed.area("Geral").await;
    let mut routine = removed.routine(&area, "Limpar", &someone(), &[]).await;
    routine.remove(shared_kernel::now());
    removed.save(Stored::Changed(routine)).await.unwrap();

    let order = db.routines().companies().await.unwrap();

    assert_eq!(
        order,
        [companies[2], companies[1], companies[3], companies[0]]
    );
}

#[sqlx::test(migrations = false)]
async fn two_registered_at_once_do_not_take_the_same_last_place(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Criações").await;
    let draft = |title: &str| Stored::New(db.draft(&area, title, &someone(), &[]));
    db.commit(Changes {
        routines: (1..MAX_ACTIVE_ROUTINES)
            .map(|number| draft(&format!("Rotina {number}")))
            .collect(),
        ..Changes::default()
    })
    .await
    .unwrap();

    let (one, two) = tokio::join!(db.save(draft("Limpar")), db.save(draft("Varrer")));

    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert!(
        matches!(refused.as_slice(), [RepositoryError::Conflict(what)] if what == ROUTINE_LIMIT_CONFLICT),
        "{refused:?}"
    );
    let mut removed = db.routines().active(db.company_id).await.unwrap().remove(0);
    removed.remove(shared_kernel::now());
    db.save(Stored::Changed(removed)).await.unwrap();
    db.save(draft("Pintar")).await.unwrap();
    let other = db.other();
    let theirs = other.area("Criações").await;
    other.routine(&theirs, "Limpar", &someone(), &[]).await;
}

#[sqlx::test(migrations = false)]
async fn a_company_whose_runs_fail_does_not_hold_the_others(pool: PgPool) {
    let db = Db::new(&pool).await;
    let other = db.other();
    for db in [&db, &other] {
        let area = db.area("Geral").await;
        db.routine(&area, "Limpar", &someone(), &[]).await;
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION tasks.refuse() RETURNS trigger LANGUAGE plpgsql AS
           $$ BEGIN RAISE EXCEPTION 'refused'; END $$;
         CREATE TRIGGER refuse BEFORE INSERT ON tasks.routine_runs FOR EACH ROW
           WHEN (NEW.company_id = '{}') EXECUTE FUNCTION tasks.refuse();",
        db.company_id
    )))
    .execute(&pool)
    .await
    .unwrap();

    let result = run_the_job(&pool).await;

    assert!(result.is_err());
    assert!(db.days(every_run()).await.is_empty());
    assert_eq!(other.days(every_run()).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn each_responsible_row_of_a_routine_and_of_a_run_names_one_person_once(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let routine = db.routine(&area, "Limpar", &someone(), &[]).await;
    let run = RoutineRun::of(&routine, today());
    db.make(std::slice::from_ref(&run)).await;

    for (table, column, id) in [
        ("routine_responsibles", "routine_id", routine.id()),
        ("routine_run_responsibles", "run_id", run.id),
    ] {
        let insert = |user: Option<Uuid>, partner: Option<Uuid>| {
            let pool = pool.clone();
            let statement = format!(
                "INSERT INTO tasks.{table} ({column}, user_id, partner_id, position)
                 VALUES ($1, $2, $3, 9)"
            );
            async move {
                sqlx::query(sqlx::AssertSqlSafe(statement))
                    .bind(id)
                    .bind(user)
                    .bind(partner)
                    .execute(&pool)
                    .await
                    .is_ok()
            }
        };
        let (user, partner) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));

        assert!(!insert(None, None).await, "{table}: nobody");
        assert!(!insert(user, partner).await, "{table}: two people");
        assert!(insert(user, None).await, "{table}: a member");
        assert!(!insert(user, None).await, "{table}: the same member");
        assert!(insert(None, partner).await, "{table}: an employee");
        assert!(!insert(None, partner).await, "{table}: the same employee");
    }
}

#[sqlx::test(migrations = false)]
async fn deleting_a_companys_areas_deletes_its_routines_and_runs(pool: PgPool) {
    let db = Db::new(&pool).await;
    let area = db.area("Geral").await;
    let sector = db.sector(&area, "Pátio", 7, &[]).await;
    let mut routine = db.draft(&area, "Limpar", &someone(), &["Moega"]);
    routine.place(area.id(), Some(sector.id()));
    db.save(Stored::New(routine.clone())).await.unwrap();
    let run = RoutineRun::of(&routine, today());
    db.make(std::slice::from_ref(&run)).await;
    db.observe(
        RecordOf::RoutineRun(run.id),
        Some(&sector),
        today(),
        None,
        ObservationSituation::Done,
    )
    .await;

    for statement in [
        "DELETE FROM tasks.observations WHERE company_id = $1",
        "DELETE FROM tasks.sectors WHERE company_id = $1",
        "DELETE FROM tasks.areas WHERE company_id = $1",
    ] {
        sqlx::query(statement)
            .bind(db.company_id)
            .execute(&pool)
            .await
            .unwrap();
    }

    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM tasks.routines)
              + (SELECT count(*) FROM tasks.routine_responsibles)
              + (SELECT count(*) FROM tasks.routine_items)
              + (SELECT count(*) FROM tasks.routine_runs)
              + (SELECT count(*) FROM tasks.routine_run_responsibles)
              + (SELECT count(*) FROM tasks.routine_run_items)
              + (SELECT count(*) FROM tasks.routine_run_observations)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}
