use std::sync::Arc;

use chrono::{Duration, TimeZone, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry, RequestHandled};
use shared_kernel::{Caller, CallerKind, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::application::repositories::traits::change_record_repository::{
    ChangeRecordFilter, ChangeRecordRepository,
};
use crate::application::repositories::traits::partition_repository::PartitionRepository;
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::application::repositories::traits::{LateCheck, RegisterOutcome};
use crate::application::usecases::records::anonymize::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase,
};
use crate::application::usecases::request_record::register::{
    RegisterRequestRecordRequest, RegisterRequestRecordUseCase,
};
use crate::enterprise::entities::{
    ChangeRecord, ChangeRecordFields, PurgedSubject, RequestRecord, RequestRecordFields,
    change_record, request_record,
};
use crate::enterprise::value_objects::{ActorKind, SubjectKind};
use crate::{EnsurePartitionsRequest, ensure_partitions_usecase};

const NONE: LateCheck<'static> = LateCheck {
    ids: &[],
    purged: 0,
};

async fn create_outbox(pool: &PgPool) {
    sqlx::raw_sql(
        "CREATE SCHEMA IF NOT EXISTS outbox; \
         CREATE TABLE IF NOT EXISTS outbox.events ( \
           id UUID PRIMARY KEY, \
           event_type TEXT NOT NULL, \
           payload JSONB NOT NULL, \
           sensitive BOOLEAN NOT NULL DEFAULT false, \
           created_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
           attempts INT NOT NULL DEFAULT 0, \
           next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
           last_error TEXT, \
           failed_at TIMESTAMPTZ)",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn setup(pool: &PgPool) {
    create_outbox(pool).await;
    ensure_partitions_usecase(pool.clone())
        .handle(&Caller::system(None), EnsurePartitionsRequest)
        .await
        .unwrap();
}

fn request_by(company_id: Uuid, user_id: Uuid) -> RequestRecord {
    RequestRecord::new(RequestRecordFields {
        company_id: Some(company_id),
        ..request_record::tests::fields(ActorKind::User, Some(user_id))
    })
    .unwrap()
}

fn change_about(company_id: Uuid, actor_id: Uuid, subject_ids: &[Uuid]) -> ChangeRecord {
    ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        subject_ids: subject_ids.to_vec(),
        ..change_record::tests::fields(ActorKind::User, Some(actor_id))
    })
    .unwrap()
}

fn page() -> PageRequest {
    PageRequest::new(None, None).unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn partitions_are_created_once_from_november_2026(pool: PgPool) {
    create_outbox(&pool).await;
    let usecase = ensure_partitions_usecase(pool.clone());

    let first = usecase
        .handle(&Caller::system(None), EnsurePartitionsRequest)
        .await
        .unwrap();
    let second = usecase
        .handle(&Caller::system(None), EnsurePartitionsRequest)
        .await
        .unwrap();

    let existing = PgPartitionRepository::new(pool.clone())
        .existing()
        .await
        .unwrap();
    assert_eq!(first.created, existing.len() as u64);
    assert!(first.created >= 6);
    assert_eq!(second.created, 0);
    for name in ["request_records_2026_11", "change_records_2026_11"] {
        assert!(existing.contains(&name.to_string()), "{name}");
    }
    let defaults: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_partitioned_table pt JOIN pg_class c ON c.oid = pt.partrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'audit' AND pt.partdefid <> 0",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(defaults, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn partitions_inherit_the_indexes_of_their_parent(pool: PgPool) {
    setup(&pool).await;

    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes \
         WHERE schemaname = 'audit' AND tablename = 'change_records_2026_11' ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(indexes.len(), 6);
    assert!(
        indexes
            .iter()
            .any(|index| index.contains("gin (subject_ids)"))
    );
    assert!(indexes.iter().any(|index| {
        index.contains("(other_company_id, occurred_at, id)")
            && index.contains("WHERE (other_company_id IS NOT NULL)")
    }));
    assert!(
        indexes
            .iter()
            .any(|index| index.contains("(company_id, occurred_at, id)"))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_record_whose_month_has_no_partition_fails(pool: PgPool) {
    setup(&pool).await;
    let record = RequestRecord::new(RequestRecordFields {
        occurred_at: Utc.with_ymd_and_hms(2026, 10, 31, 23, 59, 59).unwrap(),
        ..request_record::tests::fields(ActorKind::Anonymous, None)
    })
    .unwrap();

    let result = PgRequestRecordRepository::new(pool)
        .register(&record, NONE)
        .await;

    assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_request_record_is_registered_once_and_read_only_by_its_company(pool: PgPool) {
    setup(&pool).await;
    let repository = PgRequestRecordRepository::new(pool);
    let company_id = Uuid::now_v7();
    let record = request_by(company_id, Uuid::now_v7());

    assert_eq!(
        repository.register(&record, NONE).await.unwrap(),
        RegisterOutcome::Inserted
    );
    assert_eq!(
        repository.register(&record, NONE).await.unwrap(),
        RegisterOutcome::Duplicate
    );

    assert_eq!(
        repository.find(company_id, record.id()).await.unwrap(),
        Some(record.clone())
    );
    assert!(
        repository
            .find(Uuid::now_v7(), record.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn request_records_are_filtered_ordered_and_paged(pool: PgPool) {
    setup(&pool).await;
    let repository = PgRequestRecordRepository::new(pool);
    let company_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let now = Utc::now();
    let mut records = Vec::new();
    for (minutes, status, method) in [(30, 200, "GET"), (20, 500, "POST"), (10, 200, "GET")] {
        let record = RequestRecord::new(RequestRecordFields {
            company_id: Some(company_id),
            status,
            method: method.into(),
            occurred_at: now - Duration::minutes(minutes),
            ..request_record::tests::fields(ActorKind::User, Some(user_id))
        })
        .unwrap();
        repository.register(&record, NONE).await.unwrap();
        records.push(record);
    }
    repository
        .register(&request_by(Uuid::now_v7(), user_id), NONE)
        .await
        .unwrap();

    let all = repository
        .list(company_id, &RequestRecordFilter::default(), &page())
        .await
        .unwrap();
    assert_eq!(all.total, 3);
    assert_eq!(
        all.items.iter().map(RequestRecord::id).collect::<Vec<_>>(),
        vec![records[2].id(), records[1].id(), records[0].id()]
    );

    let filtered = repository
        .list(
            company_id,
            &RequestRecordFilter {
                from: Some(now - Duration::minutes(25)),
                to: Some(now - Duration::minutes(10)),
                actor_id: Some(user_id),
                route: Some("/partners/{id}".into()),
                method: Some("POST".into()),
                status: Some(500),
                request_id: Some(records[1].request_id()),
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.items[0].id(), records[1].id());

    let by_request = repository
        .list(
            company_id,
            &RequestRecordFilter {
                request_id: Some(records[0].request_id()),
                ..RequestRecordFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(by_request.total, 1);
    assert_eq!(by_request.items[0].id(), records[0].id());

    let second_page = repository
        .list(
            company_id,
            &RequestRecordFilter::default(),
            &PageRequest::new(Some(2), Some(2)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second_page.total, 3);
    assert_eq!(second_page.items.len(), 1);
    assert_eq!(second_page.items[0].id(), records[0].id());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_change_record_round_trips_and_is_filtered(pool: PgPool) {
    setup(&pool).await;
    let repository = PgChangeRecordRepository::new(pool);
    let company_id = Uuid::now_v7();
    let record = change_about(
        company_id,
        Uuid::now_v7(),
        &[Uuid::now_v7(), Uuid::now_v7()],
    );
    let system = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        before: None,
        after: None,
        personal_fields: Vec::new(),
        ..change_record::tests::fields(ActorKind::System, None)
    })
    .unwrap();

    assert_eq!(
        repository.register(&record, NONE).await.unwrap(),
        RegisterOutcome::Inserted
    );
    assert_eq!(
        repository.register(&record, NONE).await.unwrap(),
        RegisterOutcome::Duplicate
    );
    repository.register(&system, NONE).await.unwrap();

    assert_eq!(
        repository.find(company_id, record.id()).await.unwrap(),
        Some(record.clone())
    );
    assert_eq!(
        repository.find(company_id, system.id()).await.unwrap(),
        Some(system.clone())
    );
    let filtered = repository
        .list(
            company_id,
            &ChangeRecordFilter {
                actor_id: record.actor_id(),
                action: Some("party.partner.update".into()),
                entity: Some("partner".into()),
                entity_id: Some(record.entity_id()),
                request_id: record.request_id(),
                ..ChangeRecordFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.items[0].id(), record.id());
    assert_eq!(
        repository
            .list(Uuid::now_v7(), &ChangeRecordFilter::default(), &page())
            .await
            .unwrap()
            .total,
        0
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purged_subject_keeps_its_first_record_and_only_its_hash(pool: PgPool) {
    setup(&pool).await;
    let repository = PgPurgedSubjectRepository::new(pool.clone());
    let user_id = Uuid::now_v7();

    let first = repository
        .record(&PurgedSubject::new(SubjectKind::User, user_id, Utc::now()))
        .await
        .unwrap();
    let again = repository
        .record(&PurgedSubject::new(SubjectKind::User, user_id, Utc::now()))
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(
        repository.find(&[user_id, Uuid::now_v7()]).await.unwrap(),
        vec![first.clone()]
    );
    let stored: (String, String, Option<Uuid>) =
        sqlx::query_as("SELECT subject_hash, kind, replacement_id FROM audit.purged_subjects")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored.0, subject_hash(user_id));
    assert_eq!(stored.0.len(), 64);
    assert_ne!(stored.0, user_id.to_string());
    assert_eq!(stored.1, "user");
    assert_eq!(stored.2, None);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_purged_subjects_check_rejects_a_replacement_for_a_company_only(pool: PgPool) {
    setup(&pool).await;

    for (kind, replacement, accepted) in [
        ("user", None, true),
        ("partner", None, true),
        ("user", Some(Uuid::now_v7()), true),
        ("company", None, true),
        ("company", Some(Uuid::now_v7()), false),
    ] {
        let result = sqlx::query(
            "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
             VALUES ($1, $2, $3, now())",
        )
        .bind(subject_hash(Uuid::now_v7()))
        .bind(kind)
        .bind(replacement)
        .execute(&pool)
        .await;
        assert_eq!(result.is_ok(), accepted, "{kind}");
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn registering_is_stale_when_a_subject_was_purged_after_the_check(pool: PgPool) {
    setup(&pool).await;
    let user_id = Uuid::now_v7();
    PgPurgedSubjectRepository::new(pool.clone())
        .record(&PurgedSubject::new(SubjectKind::User, user_id, Utc::now()))
        .await
        .unwrap();
    let repository = PgRequestRecordRepository::new(pool);
    let record = request_by(Uuid::now_v7(), user_id);

    let outcome = repository
        .register(
            &record,
            LateCheck {
                ids: &[user_id],
                purged: 0,
            },
        )
        .await
        .unwrap();

    assert_eq!(outcome, RegisterOutcome::Stale);
    assert!(
        repository
            .anonymizable(user_id, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

fn anonymize_usecase(pool: &PgPool) -> AnonymizeRecordsUseCase {
    AnonymizeRecordsUseCase::new(
        Arc::new(PgRequestRecordRepository::new(pool.clone())),
        Arc::new(PgChangeRecordRepository::new(pool.clone())),
        Arc::new(PgPurgedSubjectRepository::new(pool.clone())),
    )
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purged_user_is_anonymized_in_the_database_once(pool: PgPool) {
    setup(&pool).await;
    let requests = PgRequestRecordRepository::new(pool.clone());
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let other = Uuid::now_v7();
    let by_user = request_by(company_id, user_id);
    let by_other = request_by(company_id, other);
    let about_user = change_about(company_id, other, &[user_id, other]);
    let done_by_user = change_about(company_id, user_id, &[other]);
    for record in [&by_user, &by_other] {
        requests.register(record, NONE).await.unwrap();
    }
    for record in [&about_user, &done_by_user] {
        changes.register(record, NONE).await.unwrap();
    }
    let inbox = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "audit.UserPurged",
    };

    let response = anonymize_usecase(&pool)
        .handle(
            &Caller::system(None),
            AnonymizeRecordsRequest {
                kind: SubjectKind::User,
                subject_id: user_id,
                inbox: inbox.clone(),
            },
        )
        .await
        .unwrap();

    assert!(response.data.is_some());
    assert_eq!(response.request_records, 1);
    assert_eq!(response.change_records, 2);

    let stored = requests
        .find(company_id, by_user.id())
        .await
        .unwrap()
        .unwrap();
    let request_replacement = stored.actor_id().unwrap();
    assert_ne!(request_replacement, user_id);
    assert!(stored.ip().is_none() && stored.user_agent().is_none());
    assert!(stored.anonymized_at().is_some());
    assert_eq!(
        requests.find(company_id, by_other.id()).await.unwrap(),
        Some(by_other)
    );

    let stored = changes
        .find(company_id, about_user.id())
        .await
        .unwrap()
        .unwrap();
    let about_replacement = stored.subject_ids()[0];
    assert_eq!(stored.subject_ids(), &[about_replacement, other]);
    assert_eq!(
        stored.before(),
        Some(&json!({ "name": "[anonymized]", "phone": "[anonymized]", "types": ["producer"] }))
    );
    assert_eq!(stored.actor_id(), Some(other));

    let stored = changes
        .find(company_id, done_by_user.id())
        .await
        .unwrap()
        .unwrap();
    let done_replacement = stored.actor_id().unwrap();
    let mut replacements = vec![request_replacement, about_replacement, done_replacement];
    replacements.sort();
    replacements.dedup();
    assert_eq!(replacements.len(), 3);
    assert!(!replacements.contains(&user_id));
    assert_eq!(stored.before(), done_by_user.before());
    assert_eq!(stored.subject_ids(), &[other]);

    let events: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0]["payload"]["action"],
        json!("audit.records.anonymize")
    );
    assert!(!events[0].to_string().contains(&user_id.to_string()));

    let again = anonymize_usecase(&pool)
        .handle(
            &Caller::system(None),
            AnonymizeRecordsRequest {
                kind: SubjectKind::User,
                subject_id: user_id,
                inbox,
            },
        )
        .await
        .unwrap();
    assert!(again.data.is_none());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_late_change_about_a_purged_partner_is_stored_anonymized(pool: PgPool) {
    setup(&pool).await;
    let partner_id = Uuid::now_v7();
    let company_id = Uuid::now_v7();
    anonymize_usecase(&pool)
        .handle(
            &Caller::system(None),
            AnonymizeRecordsRequest {
                kind: SubjectKind::Partner,
                subject_id: partner_id,
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "audit.PartnerPurged",
                },
            },
        )
        .await
        .unwrap();
    let actor = shared_kernel::Actor::system(None, company_id);
    let action = ActionPerformed::new(&actor, "party.partner.purge", "partner", partner_id)
        .before(json!({ "name": "Ana" }))
        .personal_fields(["/name"])
        .subject_ids([partner_id]);
    let envelope = action.envelope();
    let changes = Arc::new(PgChangeRecordRepository::new(pool.clone()));
    let purged = Arc::new(PgPurgedSubjectRepository::new(pool.clone()));

    crate::application::usecases::change_record::register::RegisterChangeRecordUseCase::new(
        changes.clone(),
        purged,
    )
    .handle(
        &Caller::system(None),
        crate::application::usecases::change_record::register::RegisterChangeRecordRequest {
            id: envelope.id,
            occurred_at: envelope.occurred_at,
            actor: envelope.actor,
            event: action,
        },
    )
    .await
    .unwrap();

    let stored = changes
        .find(company_id, envelope.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.before(), Some(&json!({ "name": "[anonymized]" })));
    assert!(!stored.subject_ids().contains(&partner_id));
    assert!(stored.anonymized_at().is_some());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn records_registered_while_the_user_is_purged_never_keep_the_users_id(pool: PgPool) {
    setup(&pool).await;
    let mut warm = Vec::new();
    for _ in 0..5 {
        warm.push(pool.acquire().await.unwrap());
    }
    drop(warm);
    let user_id = Uuid::now_v7();
    let company_id = Uuid::now_v7();
    let start = Arc::new(tokio::sync::Barrier::new(21));
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let usecase = RegisterRequestRecordUseCase::new(
            Arc::new(PgRequestRecordRepository::new(pool.clone())),
            Arc::new(PgPurgedSubjectRepository::new(pool.clone())),
        );
        let start = start.clone();
        tasks.push(tokio::spawn(async move {
            start.wait().await;
            usecase
                .handle(
                    &Caller::system(None),
                    RegisterRequestRecordRequest {
                        id: Uuid::now_v7(),
                        occurred_at: Utc::now(),
                        actor: CallerKind::User(user_id),
                        event: RequestHandled {
                            request_id: Uuid::now_v7(),
                            actor: CallerKind::User(user_id),
                            company_id: Some(company_id),
                            method: "GET".into(),
                            route: "/me".into(),
                            params: json!({}),
                            status: 200,
                            duration_ms: 1,
                            ip: Some("10.0.0.1".into()),
                            user_agent: None,
                        },
                    },
                )
                .await
                .map(|_| ())
        }));
    }
    let anonymize = anonymize_usecase(&pool);
    let purge = tokio::spawn({
        let start = start.clone();
        async move {
            start.wait().await;
            anonymize
                .handle(
                    &Caller::system(None),
                    AnonymizeRecordsRequest {
                        kind: SubjectKind::User,
                        subject_id: user_id,
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "audit.UserPurged",
                        },
                    },
                )
                .await
                .map(|_| ())
        }
    });

    for task in tasks {
        task.await.unwrap().unwrap();
    }
    purge.await.unwrap().unwrap();

    let raw: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.request_records WHERE actor_id = $1 OR ip IS NOT NULL",
    )
    .bind(user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.request_records")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 20);
    assert_eq!(raw, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn recording_a_purge_waits_for_a_registration_in_progress(pool: PgPool) {
    setup(&pool).await;
    let user_id = Uuid::now_v7();
    let mut registering = pool.begin().await.unwrap();
    assert!(
        passes_late_check(
            &mut registering,
            LateCheck {
                ids: &[user_id],
                purged: 0,
            },
        )
        .await
        .unwrap()
    );
    let repository = PgPurgedSubjectRepository::new(pool.clone());
    let purge = tokio::spawn(async move {
        repository
            .record(&PurgedSubject::new(SubjectKind::User, user_id, Utc::now()))
            .await
            .unwrap()
    });

    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!purge.is_finished());
    registering.commit().await.unwrap();

    let recorded = tokio::time::timeout(std::time::Duration::from_secs(5), purge)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recorded.subject_id(), user_id);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_registration_waits_for_a_purge_being_recorded_and_then_sees_it(pool: PgPool) {
    setup(&pool).await;
    let user_id = Uuid::now_v7();
    let mut purging = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('audit.subject:' || $1::text, 0))")
        .bind(user_id)
        .execute(&mut *purging)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
         VALUES ($1, 'user', $2, now())",
    )
    .bind(subject_hash(user_id))
    .bind(Uuid::now_v7())
    .execute(&mut *purging)
    .await
    .unwrap();
    let repository = PgRequestRecordRepository::new(pool.clone());
    let record = request_by(Uuid::now_v7(), user_id);
    let register = tokio::spawn(async move {
        repository
            .register(
                &record,
                LateCheck {
                    ids: &[user_id],
                    purged: 0,
                },
            )
            .await
            .unwrap()
    });

    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!register.is_finished());
    purging.commit().await.unwrap();

    let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), register)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(outcome, RegisterOutcome::Stale);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purged_ids_are_replaced_in_the_entity_id_and_inside_the_json(pool: PgPool) {
    setup(&pool).await;
    let changes = Arc::new(PgChangeRecordRepository::new(pool.clone()));
    let purged = Arc::new(PgPurgedSubjectRepository::new(pool.clone()));
    let company_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let partner_id = Uuid::now_v7();
    let other = Uuid::now_v7();
    let about_user = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        entity: "member".into(),
        entity_id: user_id,
        before: Some(json!({ "user_id": user_id, "added_by": other })),
        after: Some(json!({ "user_id": user_id, "roles": { user_id.to_string(): "owner" } })),
        personal_fields: Vec::new(),
        subject_ids: vec![user_id],
        ..change_record::tests::fields(ActorKind::User, Some(other))
    })
    .unwrap();
    let by_user = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        before: None,
        after: Some(json!({ "created_by": user_id })),
        personal_fields: Vec::new(),
        subject_ids: Vec::new(),
        ..change_record::tests::fields(ActorKind::User, Some(user_id))
    })
    .unwrap();
    let about_partner = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        entity_id: partner_id,
        before: Some(json!({ "id": partner_id, "name": "Ana" })),
        after: None,
        personal_fields: vec!["/name".into()],
        subject_ids: vec![partner_id],
        ..change_record::tests::fields(ActorKind::User, Some(other))
    })
    .unwrap();
    for record in [&about_user, &by_user, &about_partner] {
        changes.register(record, NONE).await.unwrap();
    }
    let anonymize = |kind, subject_id, subscriber| {
        let usecase = anonymize_usecase(&pool);
        async move {
            usecase
                .handle(
                    &Caller::system(None),
                    AnonymizeRecordsRequest {
                        kind,
                        subject_id,
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber,
                        },
                    },
                )
                .await
                .unwrap()
                .data
                .unwrap()
        }
    };

    anonymize(SubjectKind::User, user_id, "audit.UserPurged").await;
    anonymize(SubjectKind::Partner, partner_id, "audit.PartnerPurged").await;

    let stored = changes
        .find(company_id, about_user.id())
        .await
        .unwrap()
        .unwrap();
    let user_replacement = stored.entity_id();
    assert_ne!(user_replacement, user_id);
    assert_eq!(stored.subject_ids(), &[user_replacement]);
    assert_eq!(
        stored.before(),
        Some(&json!({ "user_id": user_replacement, "added_by": other }))
    );
    assert_eq!(
        stored.after(),
        Some(
            &json!({ "user_id": user_replacement, "roles": { user_replacement.to_string(): "owner" } })
        )
    );
    let stored = changes
        .find(company_id, by_user.id())
        .await
        .unwrap()
        .unwrap();
    let by_user_replacement = stored.actor_id().unwrap();
    assert_ne!(by_user_replacement, user_id);
    assert_ne!(by_user_replacement, user_replacement);
    assert_eq!(
        stored.after(),
        Some(&json!({ "created_by": by_user_replacement }))
    );
    let stored = changes
        .find(company_id, about_partner.id())
        .await
        .unwrap()
        .unwrap();
    let partner_replacement = stored.entity_id();
    assert_ne!(partner_replacement, partner_id);
    assert_eq!(
        stored.before(),
        Some(&json!({ "id": partner_replacement, "name": "[anonymized]" }))
    );

    let actor = shared_kernel::Actor::system(None, company_id);
    let late = ActionPerformed::new(&actor, "party.member.purge", "member", user_id)
        .before(json!({ "user_id": user_id }));
    let envelope = late.envelope();
    crate::application::usecases::change_record::register::RegisterChangeRecordUseCase::new(
        changes.clone(),
        purged,
    )
    .handle(
        &Caller::system(None),
        crate::application::usecases::change_record::register::RegisterChangeRecordRequest {
            id: envelope.id,
            occurred_at: envelope.occurred_at,
            actor: envelope.actor,
            event: late,
        },
    )
    .await
    .unwrap();
    let stored = changes
        .find(company_id, envelope.id)
        .await
        .unwrap()
        .unwrap();
    let late_replacement = stored.entity_id();
    assert_ne!(late_replacement, user_id);
    assert_ne!(late_replacement, user_replacement);
    assert_eq!(
        stored.before(),
        Some(&json!({ "user_id": late_replacement }))
    );

    let leftovers: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records \
         WHERE entity_id = ANY($1) OR before::text LIKE ANY($2) OR after::text LIKE ANY($2)",
    )
    .bind(vec![user_id, partner_id])
    .bind(vec![format!("%{user_id}%"), format!("%{partner_id}%")])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leftovers, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_partner_purge_ignores_the_actor_and_replaces_every_personal_field(pool: PgPool) {
    setup(&pool).await;
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let partner_id = Uuid::now_v7();
    let acting_with_the_same_id = change_about(company_id, partner_id, &[]);
    let about_partner = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        before: Some(json!({
            "name": "Ana",
            "phone": "+5514999999999",
            "document": "52998224725",
            "drivers": [{ "name": "Bia" }, { "name": "Caio" }],
            "types": ["producer"],
        })),
        after: Some(
            json!({ "name": "Ana Souza", "phone": "+5514988888888", "types": ["producer"] }),
        ),
        personal_fields: vec![
            "/name".into(),
            "/phone".into(),
            "/document".into(),
            "/drivers/0/name".into(),
            "/drivers/1/name".into(),
        ],
        subject_ids: vec![partner_id],
        ..change_record::tests::fields(ActorKind::System, None)
    })
    .unwrap();
    for record in [&acting_with_the_same_id, &about_partner] {
        changes.register(record, NONE).await.unwrap();
    }

    let response = anonymize_usecase(&pool)
        .handle(
            &Caller::system(None),
            AnonymizeRecordsRequest {
                kind: SubjectKind::Partner,
                subject_id: partner_id,
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "audit.PartnerPurged",
                },
            },
        )
        .await
        .unwrap();

    assert_eq!(response.change_records, 1);
    assert_eq!(
        changes
            .find(company_id, acting_with_the_same_id.id())
            .await
            .unwrap(),
        Some(acting_with_the_same_id)
    );
    let stored = changes
        .find(company_id, about_partner.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.before(),
        Some(&json!({
            "name": "[anonymized]",
            "phone": "[anonymized]",
            "document": "[anonymized]",
            "drivers": [{ "name": "[anonymized]" }, { "name": "[anonymized]" }],
            "types": ["producer"],
        }))
    );
    assert_eq!(
        stored.after(),
        Some(&json!({ "name": "[anonymized]", "phone": "[anonymized]", "types": ["producer"] }))
    );
}

mod qa_tests {
    use super::*;

    #[sqlx::test(migrator = "crate::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_period_includes_from_and_excludes_to(pool: PgPool) {
        setup(&pool).await;
        let requests = PgRequestRecordRepository::new(pool.clone());
        let changes = PgChangeRecordRepository::new(pool);
        let company_id = Uuid::now_v7();
        let from = Utc::now() - Duration::hours(1);
        let to = from + Duration::minutes(30);
        let mut request_ids = Vec::new();
        let mut change_ids = Vec::new();
        for at in [
            from - Duration::microseconds(1),
            from,
            to - Duration::microseconds(1),
            to,
        ] {
            let request = RequestRecord::new(RequestRecordFields {
                company_id: Some(company_id),
                occurred_at: at,
                ..request_record::tests::fields(ActorKind::Anonymous, None)
            })
            .unwrap();
            requests.register(&request, NONE).await.unwrap();
            request_ids.push(request.id());
            let change = ChangeRecord::new(ChangeRecordFields {
                company_id: Some(company_id),
                occurred_at: at,
                ..change_record::tests::fields(ActorKind::System, None)
            })
            .unwrap();
            changes.register(&change, NONE).await.unwrap();
            change_ids.push(change.id());
        }

        let listed_requests = requests
            .list(
                company_id,
                &RequestRecordFilter {
                    from: Some(from),
                    to: Some(to),
                    ..RequestRecordFilter::default()
                },
                &page(),
            )
            .await
            .unwrap();
        let listed_changes = changes
            .list(
                company_id,
                &ChangeRecordFilter {
                    from: Some(from),
                    to: Some(to),
                    ..ChangeRecordFilter::default()
                },
                &page(),
            )
            .await
            .unwrap();

        assert_eq!(
            listed_requests
                .items
                .iter()
                .map(RequestRecord::id)
                .collect::<Vec<_>>(),
            vec![request_ids[2], request_ids[1]]
        );
        assert_eq!(listed_requests.total, 2);
        assert_eq!(
            listed_changes
                .items
                .iter()
                .map(ChangeRecord::id)
                .collect::<Vec<_>>(),
            vec![change_ids[2], change_ids[1]]
        );
        assert_eq!(listed_changes.total, 2);
    }

    #[sqlx::test(migrator = "crate::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_record_lands_in_the_partition_of_its_utc_month(pool: PgPool) {
        setup(&pool).await;
        let requests = PgRequestRecordRepository::new(pool.clone());
        let changes = PgChangeRecordRepository::new(pool.clone());
        let first_of_december = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
        let cases = [
            (first_of_december - Duration::microseconds(1), "2026_11"),
            (first_of_december, "2026_12"),
        ];
        for (at, month) in cases {
            let request = RequestRecord::new(RequestRecordFields {
                occurred_at: at,
                ..request_record::tests::fields(ActorKind::Anonymous, None)
            })
            .unwrap();
            requests.register(&request, NONE).await.unwrap();
            let change = ChangeRecord::new(ChangeRecordFields {
                occurred_at: at,
                ..change_record::tests::fields(ActorKind::System, None)
            })
            .unwrap();
            changes.register(&change, NONE).await.unwrap();

            let request_partition: String = sqlx::query_scalar(
                "SELECT tableoid::regclass::text FROM audit.request_records WHERE id = $1",
            )
            .bind(request.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            let change_partition: String = sqlx::query_scalar(
                "SELECT tableoid::regclass::text FROM audit.change_records WHERE id = $1",
            )
            .bind(change.id())
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(request_partition, format!("audit.request_records_{month}"));
            assert_eq!(change_partition, format!("audit.change_records_{month}"));
        }
    }

    #[sqlx::test(migrator = "crate::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn records_without_a_company_are_never_listed(pool: PgPool) {
        setup(&pool).await;
        let requests = PgRequestRecordRepository::new(pool);
        let record = RequestRecord::new(RequestRecordFields {
            company_id: None,
            ..request_record::tests::fields(ActorKind::Anonymous, None)
        })
        .unwrap();
        requests.register(&record, NONE).await.unwrap();

        let listed = requests
            .list(Uuid::nil(), &RequestRecordFilter::default(), &page())
            .await
            .unwrap();

        assert_eq!(listed.total, 0);
        assert!(
            requests
                .find(Uuid::nil(), record.id())
                .await
                .unwrap()
                .is_none()
        );
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn every_request_partition_inherits_the_request_id_index(pool: PgPool) {
    setup(&pool).await;

    let missing: Vec<String> = sqlx::query_scalar(
        "SELECT c.relname::text FROM pg_inherits i \
         JOIN pg_class c ON c.oid = i.inhrelid \
         JOIN pg_class p ON p.oid = i.inhparent \
         JOIN pg_namespace n ON n.oid = p.relnamespace \
         WHERE n.nspname = 'audit' AND p.relname = 'request_records' \
           AND NOT EXISTS (SELECT 1 FROM pg_indexes x \
             WHERE x.schemaname = 'audit' AND x.tablename = c.relname \
               AND x.indexdef LIKE '%(request_id)')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let partitions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_inherits i JOIN pg_class p ON p.oid = i.inhparent \
         WHERE p.relname = 'request_records'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(partitions >= 3);
    assert!(missing.is_empty(), "{missing:?}");
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_request_id_filter_never_crosses_companies(pool: PgPool) {
    setup(&pool).await;
    let repository = PgRequestRecordRepository::new(pool);
    let company_id = Uuid::now_v7();
    let ours = request_by(company_id, Uuid::now_v7());
    let theirs = RequestRecord::new(RequestRecordFields {
        company_id: Some(Uuid::now_v7()),
        request_id: ours.request_id(),
        ..request_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap();
    repository.register(&ours, NONE).await.unwrap();
    repository.register(&theirs, NONE).await.unwrap();

    let found = repository
        .list(
            company_id,
            &RequestRecordFilter {
                request_id: Some(ours.request_id()),
                ..RequestRecordFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    let unknown = repository
        .list(
            company_id,
            &RequestRecordFilter {
                request_id: Some(Uuid::now_v7()),
                ..RequestRecordFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();

    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].id(), ours.id());
    assert_eq!(unknown.total, 0);
    assert!(unknown.items.is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purged_user_clears_the_ip_and_browser_of_their_sign_up_requests(pool: PgPool) {
    setup(&pool).await;
    let requests = PgRequestRecordRepository::new(pool.clone());
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let anonymous = |request_id| {
        RequestRecord::new(RequestRecordFields {
            company_id: Some(company_id),
            request_id,
            ..request_record::tests::fields(ActorKind::Anonymous, None)
        })
        .unwrap()
    };
    let sign_up = anonymous(Uuid::now_v7());
    let unrelated = anonymous(Uuid::now_v7());
    for record in [&sign_up, &unrelated] {
        requests.register(record, NONE).await.unwrap();
    }
    let registered = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        request_id: Some(sign_up.request_id()),
        subject_ids: vec![user_id],
        ..change_record::tests::fields(ActorKind::Anonymous, None)
    })
    .unwrap();
    changes.register(&registered, NONE).await.unwrap();

    let response = anonymize_usecase(&pool)
        .handle(
            &Caller::system(None),
            AnonymizeRecordsRequest {
                kind: SubjectKind::User,
                subject_id: user_id,
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "audit.UserPurged",
                },
            },
        )
        .await
        .unwrap();

    assert_eq!(response.request_records, 1);
    let stored = requests
        .find(company_id, sign_up.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.ip().is_none() && stored.user_agent().is_none());
    assert!(stored.anonymized_at().is_some());
    assert_eq!(stored.actor_id(), None);
    assert_eq!(
        requests.find(company_id, unrelated.id()).await.unwrap(),
        Some(unrelated)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_transfer_between_companies_is_read_by_both_companies(pool: PgPool) {
    setup(&pool).await;
    let changes = PgChangeRecordRepository::new(pool.clone());
    let origin = Uuid::now_v7();
    let destination = Uuid::now_v7();
    let transfer = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(origin),
        other_company_id: Some(destination),
        ..change_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap();
    let only_origin = change_about(origin, Uuid::now_v7(), &[]);
    let elsewhere = change_about(Uuid::now_v7(), Uuid::now_v7(), &[]);
    for record in [&transfer, &only_origin, &elsewhere] {
        changes.register(record, NONE).await.unwrap();
    }
    let page = PageRequest::new(None, None).unwrap();

    let at_destination = changes
        .list(destination, &ChangeRecordFilter::default(), &page)
        .await
        .unwrap();
    let at_origin = changes
        .list(origin, &ChangeRecordFilter::default(), &page)
        .await
        .unwrap();

    assert_eq!(at_destination.total, 1);
    assert_eq!(at_destination.items, vec![transfer.clone()]);
    assert_eq!(at_origin.total, 2);
    assert_eq!(
        changes.find(destination, transfer.id()).await.unwrap(),
        Some(transfer.clone())
    );
    assert_eq!(
        changes.find(destination, only_origin.id()).await.unwrap(),
        None
    );
    assert_eq!(
        changes.find(origin, transfer.id()).await.unwrap(),
        Some(transfer)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn records_grouped_under_one_replacement_get_one_new_id_each_once(pool: PgPool) {
    setup(&pool).await;
    let requests = PgRequestRecordRepository::new(pool.clone());
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let grouped = Uuid::now_v7();
    let other = Uuid::now_v7();
    let hash = subject_hash(Uuid::now_v7());
    sqlx::query(
        "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
         VALUES ($1, 'user', $2, now())",
    )
    .bind(&hash)
    .bind(grouped)
    .execute(&pool)
    .await
    .unwrap();
    let first_request = request_by(company_id, grouped);
    let second_request = request_by(company_id, grouped);
    let about = change_about(company_id, other, &[grouped, other]);
    let by = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        after: Some(json!({ "created_by": grouped })),
        personal_fields: Vec::new(),
        ..change_record::tests::fields(ActorKind::User, Some(grouped))
    })
    .unwrap();
    let unrelated = change_about(company_id, other, &[other]);
    for record in [&first_request, &second_request] {
        requests.register(record, NONE).await.unwrap();
    }
    for record in [&about, &by, &unrelated] {
        changes.register(record, NONE).await.unwrap();
    }
    let usecase = crate::ungroup_purged_users_usecase(pool.clone());

    let response = usecase.handle(&Caller::system(None)).await.unwrap();

    assert_eq!(
        response,
        crate::UngroupPurgedUsersResponse {
            users: 1,
            request_records: 2,
            change_records: 2,
            ..Default::default()
        }
    );
    let first = requests
        .find(company_id, first_request.id())
        .await
        .unwrap()
        .unwrap()
        .actor_id()
        .unwrap();
    let second = requests
        .find(company_id, second_request.id())
        .await
        .unwrap()
        .unwrap()
        .actor_id()
        .unwrap();
    let stored_about = changes.find(company_id, about.id()).await.unwrap().unwrap();
    let stored_by = changes.find(company_id, by.id()).await.unwrap().unwrap();
    let by_id = stored_by.actor_id().unwrap();
    assert_eq!(stored_by.after(), Some(&json!({ "created_by": by_id })));
    assert_eq!(stored_about.subject_ids()[1], other);
    let mut ids = vec![first, second, stored_about.subject_ids()[0], by_id];
    assert!(!ids.contains(&grouped));
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 4);
    assert_eq!(
        changes.find(company_id, unrelated.id()).await.unwrap(),
        Some(unrelated)
    );
    let replacement: Option<Uuid> = sqlx::query_scalar(
        "SELECT replacement_id FROM audit.purged_subjects WHERE subject_hash = $1",
    )
    .bind(&hash)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(replacement, None);
    let leftovers: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM audit.request_records WHERE actor_id = $1) + \
                (SELECT count(*) FROM audit.change_records \
                 WHERE actor_id = $1 OR subject_ids @> ARRAY[$1] OR after::text LIKE $2)",
    )
    .bind(grouped)
    .bind(format!("%{grouped}%"))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leftovers, 0);

    let again = usecase.handle(&Caller::system(None)).await.unwrap();
    assert_eq!(again, crate::UngroupPurgedUsersResponse::default());
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(events, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn ungrouping_handles_every_grouped_user_and_partner(pool: PgPool) {
    setup(&pool).await;
    let requests = PgRequestRecordRepository::new(pool.clone());
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let (ana, bia, partner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for (kind, replacement) in [("user", ana), ("user", bia), ("partner", partner)] {
        sqlx::query(
            "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
             VALUES ($1, $2, $3, now())",
        )
        .bind(subject_hash(Uuid::now_v7()))
        .bind(kind)
        .bind(replacement)
        .execute(&pool)
        .await
        .unwrap();
    }
    for replacement in [ana, bia] {
        for _ in 0..3 {
            requests
                .register(&request_by(company_id, replacement), NONE)
                .await
                .unwrap();
        }
    }
    let shared = change_about(company_id, ana, &[ana, bia]);
    let about_partner = change_about(company_id, Uuid::now_v7(), &[partner]);
    for record in [&shared, &about_partner] {
        changes.register(record, NONE).await.unwrap();
    }

    let response = crate::ungroup_purged_users_usecase(pool.clone())
        .handle(&Caller::system(None))
        .await
        .unwrap();

    assert_eq!(response.users, 2);
    assert_eq!(response.partners, 1);
    assert_eq!(response.request_records, 6);
    let actors: Vec<Option<Uuid>> =
        sqlx::query_scalar("SELECT DISTINCT actor_id FROM audit.request_records")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(actors.len(), 6);
    assert!(!actors.contains(&Some(ana)) && !actors.contains(&Some(bia)));
    let stored = changes
        .find(company_id, shared.id())
        .await
        .unwrap()
        .unwrap();
    assert!(!stored.subject_ids().contains(&ana) && !stored.subject_ids().contains(&bia));
    assert_eq!(stored.actor_id(), Some(stored.subject_ids()[0]));
    assert_ne!(stored.subject_ids()[0], stored.subject_ids()[1]);
    let stored_partner_change = changes
        .find(company_id, about_partner.id())
        .await
        .unwrap()
        .unwrap();
    assert!(!stored_partner_change.subject_ids().contains(&partner));
    assert_eq!(stored_partner_change.subject_ids().len(), 1);
    let still_grouped: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.purged_subjects WHERE replacement_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(still_grouped, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn ungrouping_goes_past_one_round_of_users_and_partners(pool: PgPool) {
    setup(&pool).await;
    for (kind, count) in [("user", 130), ("partner", 120)] {
        sqlx::query(
            "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
             SELECT md5(random()::text || n::text), $1, gen_random_uuid(), now() - n * interval '1 second' \
             FROM generate_series(1, $2) AS n",
        )
        .bind(kind)
        .bind(count)
        .execute(&pool)
        .await
        .unwrap();
    }
    let usecase = crate::ungroup_purged_users_usecase(pool.clone());

    let first = usecase.handle(&Caller::system(None)).await.unwrap();
    let second = usecase.handle(&Caller::system(None)).await.unwrap();

    assert_eq!((first.users, first.partners, first.skipped), (130, 120, 0));
    assert_eq!(second, crate::UngroupPurgedUsersResponse::default());
    let grouped: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.purged_subjects WHERE replacement_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(grouped, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_truncation_migration_keeps_only_the_month_of_each_anonymization(pool: PgPool) {
    setup(&pool).await;
    let requests = PgRequestRecordRepository::new(pool.clone());
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let exact = Utc.with_ymd_and_hms(2026, 11, 22, 15, 42, 7).unwrap();
    let month = Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap();
    let anonymized_request = RequestRecord::restore(RequestRecordFields {
        company_id: Some(company_id),
        anonymized_at: Some(exact),
        ..request_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap();
    let plain_request = request_by(company_id, Uuid::now_v7());
    let anonymized_change = ChangeRecord::restore(ChangeRecordFields {
        anonymized_at: Some(exact),
        ..change_record::tests::change_fields_of(&change_about(company_id, Uuid::now_v7(), &[]))
    })
    .unwrap();
    let plain_change = change_about(company_id, Uuid::now_v7(), &[]);
    for record in [&anonymized_request, &plain_request] {
        requests.register(record, NONE).await.unwrap();
    }
    for record in [&anonymized_change, &plain_change] {
        changes.register(record, NONE).await.unwrap();
    }
    let migration =
        include_str!("../../../migrations/20261124025000_truncate_anonymized_at.up.sql");

    for _ in 0..2 {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }

    let stored_request = requests
        .find(company_id, anonymized_request.id())
        .await
        .unwrap()
        .unwrap();
    let stored_change = changes
        .find(company_id, anonymized_change.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_request.anonymized_at(), Some(month));
    assert_eq!(stored_change.anonymized_at(), Some(month));
    assert_eq!(
        requests
            .find(company_id, plain_request.id())
            .await
            .unwrap()
            .unwrap()
            .anonymized_at(),
        None
    );
    assert_eq!(
        changes
            .find(company_id, plain_change.id())
            .await
            .unwrap()
            .unwrap()
            .anonymized_at(),
        None
    );
}

async fn purged(
    pool: &PgPool,
    hash: &str,
    kind: &str,
    replacement: Option<Uuid>,
    minutes_ago: i64,
) {
    sqlx::query(
        "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
         VALUES ($1, $2, $3, now() - make_interval(mins => $4::int))",
    )
    .bind(hash)
    .bind(kind)
    .bind(replacement)
    .bind(minutes_ago as i32)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn grouped_returns_users_and_partners_in_order_after_the_cursor(pool: PgPool) {
    let repository = PgPurgedSubjectRepository::new(pool.clone());
    let user = Uuid::now_v7();
    let partner = Uuid::now_v7();
    purged(&pool, "hash-user", "user", Some(user), 10).await;
    purged(&pool, "hash-partner", "partner", Some(partner), 5).await;
    purged(&pool, "hash-company", "company", None, 1).await;
    purged(&pool, "hash-new-user", "user", None, 1).await;

    let all = repository.grouped(None, 10).await.unwrap();
    let after_first = repository.grouped(all.first(), 10).await.unwrap();

    assert_eq!(all.len(), 2);
    assert_eq!(
        (all[0].kind, all[0].replacement_id),
        (SubjectKind::User, user)
    );
    assert_eq!(
        (all[1].kind, all[1].replacement_id),
        (SubjectKind::Partner, partner)
    );
    assert_eq!(after_first, vec![all[1].clone()]);
    assert!(repository.grouped(all.last(), 10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_record_naming_its_own_company_as_the_other_is_listed_and_counted_once(pool: PgPool) {
    setup(&pool).await;
    let changes = PgChangeRecordRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let odd = ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        other_company_id: Some(company_id),
        ..change_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap();
    changes.register(&odd, NONE).await.unwrap();

    let listed = changes
        .list(company_id, &ChangeRecordFilter::default(), &page())
        .await
        .unwrap();

    assert_eq!(listed.total, 1);
    assert_eq!(listed.items, vec![odd]);
}
