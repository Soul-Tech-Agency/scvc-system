mod company_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use company_purged::CompanyPurgedSubscriber;

pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    vec![Arc::new(CompanyPurgedSubscriber::new(
        PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(pool)), file_storage),
    ))]
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::{CompanyPurged, EventEnvelope};
    use shared_kernel::idempotency::Attempt;
    use shared_kernel::storage::{MediaType, OriginalName};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
    use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
    use crate::application::repositories::traits::task_step_repository::TaskStepRepository;
    use crate::application::repositories::traits::unit_of_work::{
        Changes, Stored, TaskToNumber, UnitOfWork,
    };
    use crate::application::usecases::fixtures::integration;
    use crate::application::usecases::task::task_state;
    use crate::enterprise::entities::area::Area;
    use crate::enterprise::entities::observation::{NewObservation, Observation};
    use crate::enterprise::entities::routine::{NewRoutine, Routine};
    use crate::enterprise::entities::routine_run::RoutineRun;
    use crate::enterprise::entities::sector::{NewSector, Sector};
    use crate::enterprise::entities::task::{NewTask, UnnumberedTask};
    use crate::enterprise::entities::task_comment::TaskComment;
    use crate::enterprise::entities::task_file::{NewTaskFile, TaskFile};
    use crate::enterprise::entities::task_step::TaskStep;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
    use crate::enterprise::value_objects::people::RESPONSIBLES;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::record_of::RecordOf;
    use crate::enterprise::value_objects::recurrence::{Recurrence, RecurrenceKind};
    use crate::enterprise::value_objects::task_origin::TaskOrigin;
    use crate::enterprise::value_objects::text::TASK_TITLE;
    use crate::infra::database::task_comment_repository::PgTaskCommentRepository;
    use crate::infra::database::task_file_repository::PgTaskFileRepository;
    use crate::infra::database::task_step_repository::PgTaskStepRepository;
    use crate::infra::database::testing::{actions, migrate};
    use crate::infra::database::unit_of_work::PgUnitOfWork;
    use shared_kernel::events::ActionPerformed;

    async fn seed(pool: &PgPool, company_id: Uuid) {
        let area = Area::new(company_id, "Barracão").unwrap();
        let sector = Sector::new(NewSector {
            company_id,
            area_id: area.id(),
            name: "Oficina",
            rules: &crate::enterprise::value_objects::people::CARETAKERS,
            caretakers: &[
                crate::enterprise::value_objects::person_ref::PersonRef::Member(Uuid::now_v7()),
            ],
            what_to_look_at: None,
            frequency_days: Some(7),
        })
        .unwrap();
        let observation = Observation::new(
            NewObservation {
                company_id,
                date: None,
                record_of: RecordOf::Inspection,
                sector_id: Some(sector.id()),
                point: None,
                text: "Goteira",
                situation: ObservationSituation::Moderate,
                author_id: Uuid::now_v7(),
            },
            today(),
        )
        .unwrap();
        let task = UnnumberedTask::new(NewTask {
            company_id,
            title: &TASK_TITLE,
            title_text: "Consertar a goteira",
            description: None,
            notes: None,
            area_id: Some(area.id()),
            sector_id: Some(sector.id()),
            requester_id: Uuid::now_v7(),
            rules: &RESPONSIBLES,
            responsibles: &[PersonRef::Member(Uuid::now_v7())],
            priority: Priority::Medium,
            deadline: None,
            origin: TaskOrigin::Observation(observation.id()),
        })
        .unwrap();
        let routine = Routine::new(
            NewRoutine {
                company_id,
                title: "Limpar a moega",
                area_id: area.id(),
                sector_id: Some(sector.id()),
                responsibles: &[PersonRef::Member(Uuid::now_v7())],
                recurrence: Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap(),
                start_date: None,
                items: &[],
            },
            today(),
        )
        .unwrap();
        let actor = integration(company_id, &[]);
        let task_id = task.id();
        PgUnitOfWork::new(pool.clone())
            .commit(Changes {
                areas: vec![Stored::New(area)],
                sectors: vec![Stored::New(sector)],
                observations: vec![Stored::New(observation)],
                new_tasks: vec![TaskToNumber {
                    action: ActionPerformed::new(&actor, "tasks.task.register", "task", task.id()),
                    task,
                    state: task_state,
                }],
                new_runs: vec![RoutineRun::of(&routine, today())],
                routines: vec![Stored::New(routine)],
                ..Changes::default()
            })
            .await
            .unwrap();
        let step = TaskStep::new(company_id, task_id, "Medir", Uuid::now_v7()).unwrap();
        let added = PgTaskStepRepository::new(pool.clone())
            .add(
                &step,
                ActionPerformed::new(&actor, "tasks.task_step.register", "task_step", step.id()),
                None,
            )
            .await
            .unwrap();
        assert!(added);
        let comment =
            TaskComment::new(company_id, task_id, "Entrega na terça", Uuid::now_v7()).unwrap();
        let attempt = Attempt {
            company_id,
            caller_kind: "user",
            caller_id: Uuid::now_v7(),
            key: Uuid::now_v7(),
            request_hash: "0".repeat(64),
        };
        let action = ActionPerformed::new(
            &actor,
            "tasks.task_comment.register",
            "task_comment",
            comment.id(),
        );
        PgTaskCommentRepository::new(pool.clone())
            .add(&comment, action, Some(&attempt))
            .await
            .unwrap();
        let file = TaskFile::new(NewTaskFile {
            company_id,
            task_id,
            media: MediaType::Pdf,
            size_bytes: 4,
            sha256: "0".repeat(64),
            original_name: OriginalName::new("orcamento.pdf"),
            uploaded_by: Uuid::now_v7(),
        })
        .unwrap();
        let action = ActionPerformed::new(&actor, "tasks.task_file.send", "task_file", file.id);
        PgTaskFileRepository::new(pool.clone())
            .add(&file, action)
            .await
            .unwrap();
    }

    async fn rows(pool: &PgPool, company_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM tasks.areas WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.sectors WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.tasks WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.task_steps WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.task_comments WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.task_events WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.task_files WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.write_idempotency WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.observations WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.task_sequences WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.routines WHERE company_id = $1)
                  + (SELECT count(*) FROM tasks.routine_runs WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn company_purged_erases_the_companys_rows_once_with_one_audit_record(pool: PgPool) {
        migrate(&pool).await;
        let (purged, kept) = (Uuid::now_v7(), Uuid::now_v7());
        seed(&pool, purged).await;
        seed(&pool, kept).await;
        let storage = Arc::new(shared_kernel::storage::InMemoryFileStorage::default());
        let purged_key = format!("tasks/{purged}/{}", Uuid::now_v7());
        let kept_key = format!("tasks/{kept}/{}", Uuid::now_v7());
        storage.insert(&purged_key, b"photo");
        storage.insert(&kept_key, b"photo");
        let subscriber = &subscribers(pool.clone(), storage.clone())[0];
        let event =
            EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id: purged });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(subscriber.name(), "tasks.CompanyPurged");
        assert_eq!(storage.keys(), [kept_key]);
        assert_eq!(rows(&pool, purged).await, 0);
        assert_eq!(rows(&pool, kept).await, 12);
        let caretakers: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM tasks.sector_caretakers)
                  + (SELECT count(*) FROM tasks.task_responsibles)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(caretakers, 2);
        let purges: Vec<_> = actions(&pool)
            .await
            .into_iter()
            .filter(|action| action.action == "tasks.company_purged")
            .collect();
        assert_eq!(purges.len(), 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["observations"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["steps"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["comments"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["task_events"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["files"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["routines"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["routine_runs"], 1);
        assert!(purges[0].personal_fields.is_empty());
    }
}
