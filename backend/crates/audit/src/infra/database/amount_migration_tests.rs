//! ADR 0015 Erratum 4 (E4-3): the data migration that marks `/amount` personal on the
//! employee-payment change records written before it was marked.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, CallerKind};
use sqlx::PgPool;
use uuid::Uuid;

use super::PURGES_LOCK;
use super::change_record_repository::PgChangeRecordRepository;
use super::purged_subject_repository::PgPurgedSubjectRepository;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::usecases::fixtures::{change_record_fields, inbox};
use crate::enterprise::entities::change_record::{ANONYMIZED, ChangeRecord};
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

const BEFORE: i64 = 20261027130000;
const UP: &str =
    include_str!("../../../migrations/20261105190000_mark_employee_payment_amount_personal.up.sql");
const DOWN: &str = include_str!(
    "../../../migrations/20261105190000_mark_employee_payment_amount_personal.down.sql"
);
const REGISTER: &str = "finance.employee_payment.register";
const CANCEL: &str = "finance.employee_payment.cancel";
const PERMISSION: &str = "employee_payment:read";

async fn migrate_to(pool: &PgPool, version: i64) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!().run_to(version, pool).await.unwrap();
}

async fn run_sql(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

fn payment(amount: i64, notes: Option<&str>, status: &str) -> Value {
    json!({
        "id": Uuid::now_v7(),
        "kind": "salary",
        "reference_month": "2026-10-01",
        "amount": amount,
        "days": null,
        "due_on": "2026-11-07",
        "notes": notes,
        "status": status,
    })
}

struct Seed {
    company_id: Uuid,
    actor: CallerKind,
    action: &'static str,
    entity: &'static str,
    before: Option<Value>,
    after: Option<Value>,
    personal_fields: &'static [&'static str],
    subject_id: Uuid,
    read_permission: Option<&'static str>,
    occurred_at: DateTime<Utc>,
}

impl Seed {
    fn register(company_id: Uuid, partner_id: Uuid, amount: i64, notes: Option<&str>) -> Self {
        Seed {
            company_id,
            actor: CallerKind::User(Uuid::now_v7()),
            action: REGISTER,
            entity: "employee_payment",
            before: None,
            after: Some(payment(amount, notes, "registered")),
            personal_fields: &["/notes"],
            subject_id: partner_id,
            read_permission: None,
            occurred_at: Utc::now() - TimeDelta::days(40),
        }
    }

    fn cancel(company_id: Uuid, partner_id: Uuid, amount: i64) -> Self {
        Seed {
            action: CANCEL,
            before: Some(payment(amount, None, "registered")),
            after: Some(payment(amount, None, "canceled")),
            occurred_at: Utc::now() - TimeDelta::minutes(5),
            ..Seed::register(company_id, partner_id, amount, None)
        }
    }

    fn record(self) -> ChangeRecord {
        let mut fields = change_record_fields(Some(self.company_id), self.actor, self.occurred_at);
        fields.action = self.action.to_string();
        fields.entity = self.entity.to_string();
        fields.before = self.before;
        fields.after = self.after;
        fields.personal_fields = self
            .personal_fields
            .iter()
            .map(|path| path.to_string())
            .collect();
        fields.subject_ids = vec![self.subject_id];
        fields.read_permission = self.read_permission.map(str::to_string);
        ChangeRecord::new(fields).unwrap()
    }
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
struct Row {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<Value>,
    after: Option<Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    read_permission: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl Row {
    fn marked(&self) -> Row {
        let mut row = self.clone();
        row.personal_fields.push("/amount".to_string());
        row.read_permission = Some(PERMISSION.to_string());
        row
    }

    fn with_amount_anonymized(mut self) -> Row {
        for state in [&mut self.before, &mut self.after].into_iter().flatten() {
            state["amount"] = json!(ANONYMIZED);
        }
        self
    }
}

struct Db {
    pool: PgPool,
    changes: PgChangeRecordRepository,
    subjects: PgPurgedSubjectRepository,
}

impl Db {
    async fn before_the_migration(pool: PgPool) -> Self {
        migrate_to(&pool, BEFORE).await;
        Db {
            changes: PgChangeRecordRepository::new(pool.clone()),
            subjects: PgPurgedSubjectRepository::new(pool.clone()),
            pool,
        }
    }

    async fn seed(&self, seed: Seed) -> Uuid {
        let record = seed.record();
        let id = record.id();
        self.changes
            .register(record, Utc::now(), &inbox())
            .await
            .unwrap();
        id
    }

    async fn purge(&self, subject: PurgedSubject) {
        self.subjects
            .anonymize(
                &subject,
                Utc::now(),
                &|subject, counts| {
                    ActionPerformed::new(
                        &Caller::system(None),
                        "audit.records.anonymize",
                        subject.kind().as_str(),
                        subject.replacement_id().unwrap_or(subject.subject_id()),
                    )
                    .after(json!({ "change_records": counts.change_records }))
                },
                &inbox(),
            )
            .await
            .unwrap()
            .unwrap();
    }

    async fn rows(&self) -> Vec<Row> {
        sqlx::query_as(
            "SELECT id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
               before, after, personal_fields, subject_ids, read_permission,
               assistant_connection_id, occurred_at, anonymized_at
             FROM audit.change_records ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn row(&self, id: Uuid) -> Row {
        self.rows()
            .await
            .into_iter()
            .find(|row| row.id == id)
            .unwrap()
    }
}

struct Seeded {
    manual: Uuid,
    canceled: Uuid,
    scheduled: Uuid,
    purged_register: Uuid,
    purged_cancel: Uuid,
    by_purged_actor: Uuid,
    company_purged: Uuid,
    answer: Uuid,
    partner_update: Uuid,
}

/// Every shape the production records can have before the migration.
async fn seed_every_shape(db: &Db) -> Seeded {
    let (farm, gone_farm) = (Uuid::now_v7(), Uuid::now_v7());
    let (jose, maria, ana, gone) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let clerk = Uuid::now_v7();

    let manual = db
        .seed(Seed::register(farm, jose, 150_000, Some("vale de outubro")))
        .await;
    let canceled = db.seed(Seed::cancel(farm, jose, 150_000)).await;
    let scheduled = db
        .seed(Seed {
            actor: CallerKind::System,
            after: Some({
                let mut after = payment(320_000, None, "registered");
                after["origin"] = json!("scheduled_salary");
                after
            }),
            personal_fields: &["/amount"],
            read_permission: Some(PERMISSION),
            ..Seed::register(farm, jose, 0, None)
        })
        .await;
    let purged_register = db
        .seed(Seed::register(farm, maria, 210_000, Some("rescisão")))
        .await;
    let purged_cancel = db.seed(Seed::cancel(farm, maria, 210_000)).await;
    let by_purged_actor = db
        .seed(Seed {
            actor: CallerKind::User(clerk),
            ..Seed::register(farm, ana, 99_000, Some("diária"))
        })
        .await;
    let company_purged = db.seed(Seed::cancel(gone_farm, gone, 80_000)).await;
    let answer = db
        .seed(Seed {
            actor: CallerKind::System,
            action: "finance.employee_payment.scheduled_salary_answer",
            after: Some(json!({ "launch_id": Uuid::now_v7(), "title_id": Uuid::now_v7() })),
            personal_fields: &[],
            ..Seed::register(farm, jose, 0, None)
        })
        .await;
    let partner_update = db
        .seed(Seed {
            action: "party.partner.update",
            entity: "partner",
            before: Some(json!({ "name": "João", "amount": 10 })),
            after: Some(json!({ "name": "João Silva", "amount": 10 })),
            personal_fields: &["/name"],
            ..Seed::register(farm, jose, 0, None)
        })
        .await;

    db.purge(PurgedSubject::partner(maria)).await;
    db.purge(PurgedSubject::user(clerk)).await;
    db.purge(PurgedSubject::company(gone_farm)).await;

    Seeded {
        manual,
        canceled,
        scheduled,
        purged_register,
        purged_cancel,
        by_purged_actor,
        company_purged,
        answer,
        partner_update,
    }
}

#[sqlx::test(migrations = false)]
async fn marks_the_amount_on_every_register_and_cancel_and_anonymizes_it_after_a_partner_purge(
    pool: PgPool,
) {
    let db = Db::before_the_migration(pool).await;
    let seeded = seed_every_shape(&db).await;
    let before = db.rows().await;
    let old = |id: Uuid| before.iter().find(|row| row.id == id).unwrap().clone();
    assert_eq!(
        old(seeded.purged_register).after.unwrap()["notes"],
        json!(ANONYMIZED)
    );
    assert_eq!(
        old(seeded.purged_register).after.unwrap()["amount"],
        json!(210_000)
    );
    assert!(old(seeded.by_purged_actor).anonymized_at.is_some());
    assert_eq!(old(seeded.company_purged).before, None);

    sqlx::migrate!().run(&db.pool).await.unwrap();

    assert_eq!(db.row(seeded.manual).await, old(seeded.manual).marked());
    assert_eq!(db.row(seeded.canceled).await, old(seeded.canceled).marked());
    assert_eq!(db.row(seeded.scheduled).await, old(seeded.scheduled));
    let purged_register = db.row(seeded.purged_register).await;
    assert_eq!(
        purged_register,
        old(seeded.purged_register)
            .marked()
            .with_amount_anonymized()
    );
    assert_eq!(
        purged_register.after.unwrap()["notes"],
        json!(ANONYMIZED),
        "the notes stay anonymized"
    );
    let purged_cancel = db.row(seeded.purged_cancel).await;
    assert_eq!(
        purged_cancel,
        old(seeded.purged_cancel).marked().with_amount_anonymized()
    );
    assert_eq!(
        purged_cancel.before.unwrap()["notes"],
        Value::Null,
        "a null stays null"
    );
    let by_purged_actor = db.row(seeded.by_purged_actor).await;
    assert_eq!(by_purged_actor, old(seeded.by_purged_actor).marked());
    assert_eq!(
        by_purged_actor.after.unwrap()["amount"],
        json!(99_000),
        "a purged actor is not a purged employee"
    );
    assert_eq!(
        db.row(seeded.company_purged).await,
        old(seeded.company_purged).marked()
    );
    assert_eq!(db.row(seeded.answer).await, old(seeded.answer));
    assert_eq!(
        db.row(seeded.partner_update).await,
        old(seeded.partner_update)
    );
    assert_eq!(db.rows().await.len(), before.len());
}

#[sqlx::test(migrations = false)]
async fn running_it_twice_changes_nothing_more(pool: PgPool) {
    let db = Db::before_the_migration(pool).await;
    seed_every_shape(&db).await;
    sqlx::migrate!().run(&db.pool).await.unwrap();
    let once = db.rows().await;

    run_sql(&db.pool, UP).await.unwrap();

    assert_eq!(db.rows().await, once);
}

#[sqlx::test(migrations = false)]
async fn down_removes_the_mark_but_keeps_the_anonymized_amounts_and_up_again_restores_it(
    pool: PgPool,
) {
    let db = Db::before_the_migration(pool).await;
    let seeded = seed_every_shape(&db).await;
    let before = db.rows().await;
    let old = |id: Uuid| before.iter().find(|row| row.id == id).unwrap().clone();
    let migrator = sqlx::migrate!();
    migrator.run(&db.pool).await.unwrap();
    let up = db.rows().await;

    migrator.undo(&db.pool, BEFORE).await.unwrap();

    assert_eq!(db.row(seeded.manual).await, old(seeded.manual));
    assert_eq!(db.row(seeded.canceled).await, old(seeded.canceled));
    assert_eq!(
        db.row(seeded.purged_register).await,
        old(seeded.purged_register).with_amount_anonymized(),
        "an anonymized amount can't be restored"
    );
    let mut scheduled = old(seeded.scheduled);
    scheduled.personal_fields.clear();
    scheduled.read_permission = None;
    assert_eq!(
        db.row(seeded.scheduled).await,
        scheduled,
        "down can't tell the records written with the mark"
    );
    assert_eq!(db.row(seeded.answer).await, old(seeded.answer));
    assert_eq!(
        db.row(seeded.partner_update).await,
        old(seeded.partner_update)
    );

    migrator.run(&db.pool).await.unwrap();

    assert_eq!(db.rows().await, up);
    run_sql(&db.pool, DOWN).await.unwrap();
    run_sql(&db.pool, DOWN).await.unwrap();
    run_sql(&db.pool, UP).await.unwrap();
    assert_eq!(db.rows().await, up);
}

#[sqlx::test(migrations = false)]
async fn runs_on_an_audit_without_employee_payments(pool: PgPool) {
    let db = Db::before_the_migration(pool).await;

    sqlx::migrate!().run(&db.pool).await.unwrap();

    assert!(db.rows().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn aborts_and_changes_nothing_when_a_record_has_another_read_permission(pool: PgPool) {
    let db = Db::before_the_migration(pool).await;
    let (farm, jose) = (Uuid::now_v7(), Uuid::now_v7());
    db.seed(Seed::register(farm, jose, 150_000, None)).await;
    db.seed(Seed {
        read_permission: Some("partner_payment_account:read"),
        ..Seed::cancel(farm, jose, 150_000)
    })
    .await;
    let before = db.rows().await;

    let refused = sqlx::migrate!()
        .run(&db.pool)
        .await
        .unwrap_err()
        .to_string();

    assert!(
        refused.contains("1 with another read_permission"),
        "{refused}"
    );
    assert_eq!(db.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn aborts_and_changes_nothing_when_the_amount_is_not_at_the_top(pool: PgPool) {
    let db = Db::before_the_migration(pool).await;
    let (farm, jose) = (Uuid::now_v7(), Uuid::now_v7());
    db.seed(Seed::register(farm, jose, 150_000, None)).await;
    db.seed(Seed {
        after: Some(json!({ "payment": { "amount": 150_000 } })),
        ..Seed::register(farm, jose, 0, None)
    })
    .await;
    db.seed(Seed {
        personal_fields: &["/notes", "/days"],
        ..Seed::register(farm, jose, 150_000, None)
    })
    .await;
    let before = db.rows().await;

    let refused = sqlx::migrate!()
        .run(&db.pool)
        .await
        .unwrap_err()
        .to_string();

    assert!(refused.contains("2 with an unexpected shape"), "{refused}");
    assert_eq!(db.rows().await, before);
}

#[test]
fn both_files_take_the_purges_lock() {
    for sql in [UP, DOWN] {
        assert!(
            sql.contains(&format!("pg_advisory_xact_lock({PURGES_LOCK})")),
            "{sql}"
        );
    }
}
