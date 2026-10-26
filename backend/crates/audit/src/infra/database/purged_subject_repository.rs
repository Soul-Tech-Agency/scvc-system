use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::change_record_repository::{ChangeRecordRow, SELECT};
use super::{INBOX, hold_purges, purged_among};
use crate::application::repositories::traits::purged_subject_repository::{
    AnonymizationAction, AnonymizedCounts, PurgedSubjectRepository,
};
use crate::enterprise::entities::change_record::ChangeRecord;
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

const BATCH: usize = 500;

pub struct PgPurgedSubjectRepository {
    pool: PgPool,
}

impl PgPurgedSubjectRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurgedSubjectRepository for PgPurgedSubjectRepository {
    async fn anonymize(
        &self,
        subject: &PurgedSubject,
        at: DateTime<Utc>,
        action: &AnonymizationAction<'_>,
        entry: &InboxEntry,
    ) -> Result<Option<AnonymizedCounts>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        hold_purges(&mut tx).await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }

        sqlx::query(
            "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (subject_hash) DO NOTHING",
        )
        .bind(subject.hash())
        .bind(subject.kind().as_str())
        .bind(subject.replacement_id())
        .bind(at)
        .execute(&mut *tx)
        .await?;
        let subject = purged_among(&mut tx, &[subject.subject_id()])
            .await?
            .into_iter()
            .next()
            .unwrap_or(*subject);

        let counts = match subject {
            PurgedSubject::User {
                user_id,
                replacement_id,
            } => {
                let as_subject = anonymize_subject(&mut tx, &subject, at).await?;
                let as_actor = sqlx::query(
                    "UPDATE audit.change_records SET actor_id = $2, anonymized_at = $3
                     WHERE actor_kind = 'user' AND actor_id = $1",
                )
                .bind(user_id)
                .bind(replacement_id)
                .bind(at)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                let requests = sqlx::query(
                    "UPDATE audit.request_records
                     SET actor_id = $2, ip = NULL, user_agent = NULL, anonymized_at = $3
                     WHERE actor_kind = 'user' AND actor_id = $1",
                )
                .bind(user_id)
                .bind(replacement_id)
                .bind(at)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                AnonymizedCounts {
                    request_records: count(requests),
                    change_records: as_subject + count(as_actor),
                }
            }
            PurgedSubject::Partner { .. } => AnonymizedCounts {
                request_records: 0,
                change_records: anonymize_subject(&mut tx, &subject, at).await?,
            },
            PurgedSubject::Company { company_id } => {
                let cleared = sqlx::query(
                    "UPDATE audit.change_records SET before = NULL, after = NULL, anonymized_at = $2
                     WHERE company_id = $1 AND (before IS NOT NULL OR after IS NOT NULL)",
                )
                .bind(company_id)
                .bind(at)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                AnonymizedCounts {
                    request_records: 0,
                    change_records: count(cleared),
                }
            }
        };

        outbox::enqueue(&mut tx, &action(&subject, &counts), &[]).await?;
        tx.commit().await?;
        Ok(Some(counts))
    }
}

fn count(rows: u64) -> i64 {
    i64::try_from(rows).unwrap_or(i64::MAX)
}

async fn anonymize_subject(
    conn: &mut PgConnection,
    subject: &PurgedSubject,
    at: DateTime<Utc>,
) -> Result<i64, RepositoryError> {
    let (subject_id, Some(replacement_id)) = (subject.subject_id(), subject.replacement_id())
    else {
        return Ok(0);
    };
    let mut anonymized = 0;
    let mut last: Option<(DateTime<Utc>, Uuid)> = None;

    loop {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        query
            .push(" WHERE subject_ids @> ARRAY[")
            .push_bind(subject_id)
            .push("]::uuid[]");
        if let Some((occurred_at, id)) = last {
            query
                .push(" AND (occurred_at, id) > (")
                .push_bind(occurred_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        query
            .push(" ORDER BY occurred_at, id LIMIT ")
            .push_bind(i64::try_from(BATCH).unwrap_or(i64::MAX));
        let mut records = query
            .build_query_as::<ChangeRecordRow>()
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(ChangeRecordRow::into_record)
            .collect::<Result<Vec<ChangeRecord>, _>>()?;
        let Some(newest) = records.last() else {
            break;
        };
        last = Some((newest.occurred_at(), newest.id()));
        for record in &mut records {
            record.apply_purge(subject, at);
        }

        sqlx::query(
            "UPDATE audit.change_records AS c SET
               actor_id = u.actor_id,
               before = u.before,
               after = u.after,
               subject_ids = array_replace(c.subject_ids, $7, $8),
               anonymized_at = u.anonymized_at
             FROM UNNEST($1::uuid[], $2::timestamptz[], $3::uuid[], $4::jsonb[], $5::jsonb[], $6::timestamptz[])
               AS u(id, occurred_at, actor_id, before, after, anonymized_at)
             WHERE c.id = u.id AND c.occurred_at = u.occurred_at",
        )
        .bind(records.iter().map(ChangeRecord::id).collect::<Vec<_>>())
        .bind(records.iter().map(ChangeRecord::occurred_at).collect::<Vec<_>>())
        .bind(records.iter().map(ChangeRecord::actor_id).collect::<Vec<_>>())
        .bind(
            records
                .iter()
                .map(|record| record.before().cloned())
                .collect::<Vec<_>>(),
        )
        .bind(
            records
                .iter()
                .map(|record| record.after().cloned())
                .collect::<Vec<_>>(),
        )
        .bind(
            records
                .iter()
                .map(ChangeRecord::anonymized_at)
                .collect::<Vec<_>>(),
        )
        .bind(subject_id)
        .bind(replacement_id)
        .execute(&mut *conn)
        .await?;

        anonymized += records.len();
        if records.len() < BATCH {
            break;
        }
    }

    Ok(i64::try_from(anonymized).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use serde_json::{Value, json};
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::{Caller, CallerKind, PageRequest};

    use super::*;
    use crate::application::repositories::traits::change_record_repository::{
        ChangeRecordFilter, ChangeRecordRepository,
    };
    use crate::application::repositories::traits::request_record_repository::{
        RequestRecordFilter, RequestRecordRepository,
    };
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, inbox, minutes_ago, request_record,
        request_record_fields,
    };
    use crate::enterprise::entities::change_record::ANONYMIZED;
    use crate::enterprise::entities::request_record::RequestRecord;
    use crate::infra::database::change_record_repository::PgChangeRecordRepository;
    use crate::infra::database::request_record_repository::PgRequestRecordRepository;
    use crate::infra::database::testing::{migrate, outbox_payloads};

    struct Db {
        pool: PgPool,
        requests: PgRequestRecordRepository,
        changes: PgChangeRecordRepository,
        subjects: PgPurgedSubjectRepository,
    }

    impl Db {
        async fn new(pool: PgPool) -> Self {
            migrate(&pool).await;
            Self {
                requests: PgRequestRecordRepository::new(pool.clone()),
                changes: PgChangeRecordRepository::new(pool.clone()),
                subjects: PgPurgedSubjectRepository::new(pool.clone()),
                pool,
            }
        }

        async fn change(&self, record: ChangeRecord) {
            self.changes
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap();
        }

        async fn changes_of(&self, company_id: Uuid) -> Vec<ChangeRecord> {
            self.changes
                .list(
                    company_id,
                    &ChangeRecordFilter::default(),
                    &PageRequest::new(None, Some(100)).unwrap(),
                )
                .await
                .unwrap()
                .items
        }

        async fn anonymize(&self, subject: PurgedSubject) -> Option<AnonymizedCounts> {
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
                        .after(json!({
                            "request_records": counts.request_records,
                            "change_records": counts.change_records,
                        }))
                    },
                    &inbox(),
                )
                .await
                .unwrap()
        }

        async fn stored_hashes(&self) -> Vec<(Vec<u8>, String, Option<Uuid>)> {
            sqlx::query_as("SELECT subject_hash, kind, replacement_id FROM audit.purged_subjects")
                .fetch_all(&self.pool)
                .await
                .unwrap()
        }
    }

    fn about(company_id: Uuid, actor: CallerKind, subject_ids: Vec<Uuid>) -> ChangeRecord {
        let mut fields = change_record_fields(Some(company_id), actor, minutes_ago(1));
        fields.subject_ids = subject_ids;
        ChangeRecord::new(fields).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_user_is_replaced_in_requests_and_changes_by_one_random_id(pool: PgPool) {
        let db = Db::new(pool).await;
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        for record in [
            request_record(Some(company_id), CallerKind::User(user_id), minutes_ago(2)),
            request_record(None, CallerKind::User(user_id), minutes_ago(1)),
            request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1)),
        ] {
            db.requests
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap();
        }
        db.change(about(company_id, CallerKind::User(user_id), Vec::new()))
            .await;
        db.change(about(company_id, CallerKind::User(user_id), vec![user_id]))
            .await;
        db.change(about(company_id, CallerKind::System, vec![user_id]))
            .await;
        db.change(about(company_id, CallerKind::System, Vec::new()))
            .await;

        let counts = db.anonymize(PurgedSubject::user(user_id)).await.unwrap();

        assert_eq!(
            counts,
            AnonymizedCounts {
                request_records: 2,
                change_records: 3
            }
        );
        let stored = db.stored_hashes().await;
        assert_eq!(stored.len(), 1);
        let replacement = stored[0].2.unwrap();
        assert_eq!(stored[0].1, "user");
        assert_ne!(stored[0].0, user_id.as_bytes().to_vec());
        let requests = db
            .requests
            .list(
                company_id,
                &RequestRecordFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items;
        let by_user: Vec<_> = requests
            .iter()
            .filter(|record| record.actor_kind().as_str() == "user")
            .collect();
        assert_eq!(by_user.len(), 1);
        assert_eq!(by_user[0].actor_id(), Some(replacement));
        assert_eq!(by_user[0].ip(), None);
        assert_eq!(by_user[0].user_agent(), None);
        let anonymous = requests
            .iter()
            .find(|record| record.actor_kind().as_str() == "anonymous")
            .unwrap();
        assert!(anonymous.ip().is_some());
        let mentions: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM audit.request_records WHERE actor_id = $1)
                  + (SELECT count(*) FROM audit.change_records
                     WHERE actor_id = $1 OR subject_ids @> ARRAY[$1]::uuid[])",
        )
        .bind(user_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(mentions, 0);
        let changes = db.changes_of(company_id).await;
        let with_subject: Vec<_> = changes
            .iter()
            .filter(|record| !record.subject_ids().is_empty())
            .collect();
        for record in &with_subject {
            assert_eq!(record.subject_ids(), [replacement]);
            assert_eq!(record.after().unwrap()["name"], ANONYMIZED);
            assert!(record.anonymized_at().is_some());
        }
        let untouched = changes
            .iter()
            .find(|record| {
                record.actor_kind().as_str() == "system" && record.subject_ids().is_empty()
            })
            .unwrap();
        assert_eq!(untouched.anonymized_at(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_user_keeps_the_assistant_connection_of_its_records(pool: PgPool) {
        let db = Db::new(pool).await;
        let (company_id, user_id, connection_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut request =
            request_record_fields(Some(company_id), CallerKind::User(user_id), minutes_ago(2));
        request.assistant_connection_id = Some(connection_id);
        db.requests
            .register(RequestRecord::new(request).unwrap(), Utc::now(), &inbox())
            .await
            .unwrap();
        let mut change =
            change_record_fields(Some(company_id), CallerKind::User(user_id), minutes_ago(1));
        change.assistant_connection_id = Some(connection_id);
        db.change(ChangeRecord::new(change).unwrap()).await;

        let counts = db.anonymize(PurgedSubject::user(user_id)).await.unwrap();

        assert_eq!(counts.request_records, 1);
        assert_eq!(counts.change_records, 1);
        let kept: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM audit.request_records
                     WHERE assistant_connection_id = $1 AND anonymized_at IS NOT NULL)
                  + (SELECT count(*) FROM audit.change_records
                     WHERE assistant_connection_id = $1 AND anonymized_at IS NOT NULL)",
        )
        .bind(connection_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(kept, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_partner_is_anonymized_in_batches_across_months(pool: PgPool) {
        let db = Db::new(pool).await;
        let (company_id, partner_id, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let mut expected = 0;
        for index in 0..(BATCH + 3) {
            let mut fields = change_record_fields(
                Some(company_id),
                CallerKind::System,
                now - TimeDelta::days(i64::try_from(index % 3).unwrap() * 35),
            );
            fields.subject_ids = vec![partner_id, other];
            fields.personal_fields = vec!["/name".to_string(), "/participants/1/name".to_string()];
            fields.after = Some(json!({
                "name": "João",
                "participants": [{ "name": "Ana" }, { "name": "Bia" }]
            }));
            db.change(ChangeRecord::new(fields).unwrap()).await;
            expected += 1;
        }
        db.change(about(company_id, CallerKind::System, vec![other]))
            .await;

        let counts = db
            .anonymize(PurgedSubject::partner(partner_id))
            .await
            .unwrap();

        assert_eq!(counts.change_records, expected);
        assert_eq!(counts.request_records, 0);
        let remaining: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.change_records WHERE subject_ids @> ARRAY[$1]::uuid[]",
        )
        .bind(partner_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(remaining, 0);
        let anonymized: (Value, Vec<Uuid>) = sqlx::query_as(
            "SELECT after, subject_ids FROM audit.change_records
             WHERE cardinality(subject_ids) = 2 LIMIT 1",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(
            anonymized.0,
            json!({ "name": ANONYMIZED, "participants": [{ "name": "Ana" }, { "name": ANONYMIZED }] })
        );
        assert_eq!(anonymized.1[1], other);
        assert_ne!(anonymized.1[0], partner_id);
        let untouched: Value = sqlx::query_scalar(
            "SELECT after FROM audit.change_records WHERE subject_ids = ARRAY[$1]::uuid[]",
        )
        .bind(other)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(untouched["name"], "João Silva");
    }

    async fn stored_nulls_stay_json_nulls_after(pool: PgPool, purged: PurgedSubject) {
        let db = Db::new(pool).await;
        let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
        let mut records = Vec::new();
        for (before, after) in [
            (
                json!({ "name": "João", "notes": null, "participants": [{ "phone": null }] }),
                json!({ "name": "João", "notes": "Cliente", "participants": [{ "phone": "1" }] }),
            ),
            (
                json!({ "name": "João", "notes": null, "participants": [{ "phone": null }] }),
                json!({ "name": "João", "notes": null, "participants": [{ "phone": null }] }),
            ),
        ] {
            let mut fields =
                change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
            fields.before = Some(before);
            fields.after = Some(after);
            fields.personal_fields = vec![
                "/name".to_string(),
                "/notes".to_string(),
                "/participants/0/phone".to_string(),
            ];
            fields.subject_ids = vec![purged.subject_id(), other];
            records.push(ChangeRecord::new(fields).unwrap());
        }
        let untouched = records[0].clone();
        let mut unrelated =
            change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        unrelated.before = untouched.before().cloned();
        unrelated.after = untouched.after().cloned();
        unrelated.personal_fields = untouched.personal_fields().to_vec();
        unrelated.subject_ids = vec![other];
        let unrelated = ChangeRecord::new(unrelated).unwrap();
        let (first_id, second_id, unrelated_id) =
            (records[0].id(), records[1].id(), unrelated.id());
        for record in records {
            db.change(record).await;
        }
        db.change(unrelated).await;

        let counts = db.anonymize(purged).await.unwrap();

        assert_eq!(counts.change_records, 2);
        let state = |id: Uuid| {
            let pool = db.pool.clone();
            async move {
                sqlx::query_as::<_, (Value, Value, bool, bool)>(
                    "SELECT before, after,
                            jsonb_typeof(before->'notes') = 'null',
                            jsonb_typeof(after->'participants'->0->'phone') = 'null'
                     FROM audit.change_records WHERE id = $1",
                )
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let first = state(first_id).await;
        assert_eq!(
            first.0,
            json!({ "name": ANONYMIZED, "notes": null, "participants": [{ "phone": null }] })
        );
        assert_eq!(
            first.1,
            json!({ "name": ANONYMIZED, "notes": ANONYMIZED, "participants": [{ "phone": ANONYMIZED }] })
        );
        assert!(first.2);
        let second = state(second_id).await;
        assert_eq!(
            second.1,
            json!({ "name": ANONYMIZED, "notes": null, "participants": [{ "phone": null }] })
        );
        assert!(second.2 && second.3);
        let unrelated = state(unrelated_id).await;
        assert_eq!(unrelated.0["name"], "João");
        assert_eq!(unrelated.1["notes"], "Cliente");
        let marked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.change_records
             WHERE anonymized_at IS NOT NULL AND id = ANY($1)",
        )
        .bind(vec![first_id, second_id])
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(marked, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_partner_keeps_the_stored_nulls_at_its_marked_paths(pool: PgPool) {
        stored_nulls_stay_json_nulls_after(pool, PurgedSubject::partner(Uuid::now_v7())).await;
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_user_keeps_the_stored_nulls_at_its_marked_paths(pool: PgPool) {
        stored_nulls_stay_json_nulls_after(pool, PurgedSubject::user(Uuid::now_v7())).await;
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_company_has_the_states_of_its_changes_cleared(pool: PgPool) {
        let db = Db::new(pool).await;
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        db.change(about(company_id, CallerKind::User(user_id), Vec::new()))
            .await;
        let mut empty = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        empty.before = None;
        empty.after = None;
        db.change(ChangeRecord::new(empty).unwrap()).await;
        let other_company = Uuid::now_v7();
        db.change(about(other_company, CallerKind::System, Vec::new()))
            .await;

        let counts = db
            .anonymize(PurgedSubject::company(company_id))
            .await
            .unwrap();

        assert_eq!(counts.change_records, 1);
        for record in db.changes_of(company_id).await {
            assert_eq!(record.before(), None);
            assert_eq!(record.after(), None);
        }
        let kept = db.changes_of(company_id).await;
        assert!(kept.iter().any(|record| record.actor_id() == Some(user_id)));
        assert!(db.changes_of(other_company).await[0].after().is_some());
        assert_eq!(db.stored_hashes().await[0].2, None);
    }

    #[sqlx::test(migrations = false)]
    async fn records_the_action_and_the_inbox_in_the_same_transaction_once(pool: PgPool) {
        let db = Db::new(pool).await;
        let entry = inbox();
        let subject = PurgedSubject::partner(Uuid::now_v7());
        let action = |_: &PurgedSubject, counts: &AnonymizedCounts| {
            ActionPerformed::new(
                &Caller::system(None),
                "audit.records.anonymize",
                "partner",
                Uuid::now_v7(),
            )
            .after(json!({ "change_records": counts.change_records }))
        };

        let first = db
            .subjects
            .anonymize(&subject, Utc::now(), &action, &entry)
            .await
            .unwrap();
        let again = db
            .subjects
            .anonymize(&subject, Utc::now(), &action, &entry)
            .await
            .unwrap();

        assert!(first.is_some());
        assert!(again.is_none());
        let actions = outbox_payloads(&db.pool, "ActionPerformed").await;
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0]["action"], "audit.records.anonymize");
        assert_eq!(actions[0]["after"], json!({ "change_records": 0 }));
    }

    #[sqlx::test(migrations = false)]
    async fn a_subject_purged_twice_keeps_its_first_replacement_id(pool: PgPool) {
        let db = Db::new(pool).await;
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        db.anonymize(PurgedSubject::user(user_id)).await;
        let first = db.stored_hashes().await[0].2;
        db.change(change_record(
            Some(company_id),
            CallerKind::User(user_id),
            minutes_ago(1),
        ))
        .await;

        db.anonymize(PurgedSubject::user(user_id)).await;

        assert_eq!(db.stored_hashes().await[0].2, first);
        assert_eq!(db.changes_of(company_id).await[0].actor_id(), first);
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_sha256_of_each_purged_id_is_stored(pool: PgPool) {
        let db = Db::new(pool).await;
        let (user_id, partner_id, company_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        db.anonymize(PurgedSubject::user(user_id)).await;
        db.anonymize(PurgedSubject::partner(partner_id)).await;
        db.anonymize(PurgedSubject::company(company_id)).await;

        for id in [user_id, partner_id, company_id] {
            let hashed: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM audit.purged_subjects WHERE subject_hash = sha256(uuid_send($1))",
            )
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
            let in_plain_text: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM audit.purged_subjects p WHERE p::text LIKE '%' || $1::text || '%'",
            )
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
            assert_eq!(hashed, 1, "{id}");
            assert_eq!(in_plain_text, 0, "{id}");
        }
        assert_eq!(db.stored_hashes().await.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn changes_arriving_after_a_user_and_a_company_were_purged_are_stored_anonymized(
        pool: PgPool,
    ) {
        let db = Db::new(pool).await;
        let (company_id, other_company, user_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        db.anonymize(PurgedSubject::user(user_id)).await;
        db.anonymize(PurgedSubject::company(company_id)).await;
        let replacement = db
            .stored_hashes()
            .await
            .iter()
            .find(|row| row.1 == "user")
            .and_then(|row| row.2)
            .unwrap();

        db.change(about(company_id, CallerKind::User(user_id), vec![user_id]))
            .await;
        db.change(about(company_id, CallerKind::System, Vec::new()))
            .await;
        db.change(about(other_company, CallerKind::User(user_id), Vec::new()))
            .await;

        let in_company = db.changes_of(company_id).await;
        assert_eq!(in_company.len(), 2);
        for record in &in_company {
            assert_eq!(record.before(), None);
            assert_eq!(record.after(), None);
            assert!(record.anonymized_at().is_some());
        }
        let by_user = in_company
            .iter()
            .find(|record| !record.subject_ids().is_empty())
            .unwrap();
        assert_eq!(by_user.actor_id(), Some(replacement));
        assert_eq!(by_user.subject_ids(), [replacement]);
        let elsewhere = &db.changes_of(other_company).await[0];
        assert_eq!(elsewhere.actor_id(), Some(replacement));
        assert_eq!(elsewhere.after().unwrap()["name"], "João Silva");
    }

    #[sqlx::test(migrations = false)]
    async fn records_registered_while_the_purge_runs_are_anonymized_whatever_the_order(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let requests = std::sync::Arc::new(PgRequestRecordRepository::new(pool.clone()));
        let changes = std::sync::Arc::new(PgChangeRecordRepository::new(pool.clone()));
        let subjects = std::sync::Arc::new(PgPurgedSubjectRepository::new(pool.clone()));

        for round in 0..3 {
            let user_id = Uuid::now_v7();
            let mut tasks = Vec::new();
            for index in 0..30 {
                if index == 10 + round * 5 {
                    let subjects = subjects.clone();
                    tasks.push(tokio::spawn(async move {
                        subjects
                            .anonymize(
                                &PurgedSubject::user(user_id),
                                Utc::now(),
                                &|subject, counts| {
                                    ActionPerformed::new(
                                        &Caller::system(None),
                                        "audit.records.anonymize",
                                        subject.kind().as_str(),
                                        subject.replacement_id().unwrap_or(subject.subject_id()),
                                    )
                                    .after(json!({
                                        "request_records": counts.request_records,
                                        "change_records": counts.change_records,
                                    }))
                                },
                                &inbox(),
                            )
                            .await
                            .unwrap();
                    }));
                }
                let (requests, changes) = (requests.clone(), changes.clone());
                tasks.push(tokio::spawn(async move {
                    requests
                        .register(
                            request_record(None, CallerKind::User(user_id), minutes_ago(1)),
                            Utc::now(),
                            &inbox(),
                        )
                        .await
                        .unwrap();
                    let mut fields =
                        change_record_fields(None, CallerKind::User(user_id), minutes_ago(1));
                    fields.subject_ids = vec![user_id];
                    changes
                        .register(ChangeRecord::new(fields).unwrap(), Utc::now(), &inbox())
                        .await
                        .unwrap();
                }));
            }
            for task in tasks {
                task.await.unwrap();
            }

            let leaked: (i64, i64, i64, i64) = sqlx::query_as(
                "SELECT
                   (SELECT count(*) FROM audit.request_records WHERE actor_id = $1),
                   (SELECT count(*) FROM audit.change_records
                    WHERE actor_id = $1 OR subject_ids @> ARRAY[$1]::uuid[]),
                   (SELECT count(*) FROM audit.request_records
                    WHERE ip IS NOT NULL OR user_agent IS NOT NULL OR anonymized_at IS NULL),
                   (SELECT count(*) FROM audit.change_records
                    WHERE anonymized_at IS NULL OR after->>'name' <> '[anonymized]')",
            )
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(leaked, (0, 0, 0, 0), "round {round}");

            sqlx::query("DELETE FROM audit.request_records")
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("DELETE FROM audit.change_records")
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    async fn wait_for_a_purge_lock_waiter(pool: &PgPool) {
        let waiting = async {
            loop {
                let waiters: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiters > 0 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(20), waiting)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_register_waits_while_a_purge_holds_the_lock(pool: PgPool) {
        migrate(&pool).await;
        let mut purge = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(crate::infra::database::PURGES_LOCK)
            .execute(&mut *purge)
            .await
            .unwrap();
        let repository = PgRequestRecordRepository::new(pool.clone());
        let record = request_record(None, CallerKind::Anonymous, minutes_ago(1));
        let registering = tokio::spawn({
            let record = record.clone();
            async move { repository.register(record, Utc::now(), &inbox()).await }
        });

        wait_for_a_purge_lock_waiter(&pool).await;

        assert!(!registering.is_finished());
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.request_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, 0);
        purge.commit().await.unwrap();
        let registered = registering.await.unwrap().unwrap();
        assert_eq!(registered.map(|stored| stored.id()), Some(record.id()));
    }

    #[sqlx::test(migrations = false)]
    async fn registers_do_not_wait_for_each_other(pool: PgPool) {
        migrate(&pool).await;
        let mut in_flight = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
            .bind(crate::infra::database::PURGES_LOCK)
            .execute(&mut *in_flight)
            .await
            .unwrap();
        let repository = PgRequestRecordRepository::new(pool.clone());

        let registered = repository
            .register(
                request_record(None, CallerKind::Anonymous, minutes_ago(1)),
                Utc::now(),
                &inbox(),
            )
            .await
            .unwrap();

        assert!(registered.is_some());
        in_flight.commit().await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_waits_for_a_register_in_flight_and_anonymizes_its_record(pool: PgPool) {
        let db = Db::new(pool.clone()).await;
        let user_id = Uuid::now_v7();
        db.requests
            .register(
                request_record(None, CallerKind::Anonymous, minutes_ago(1)),
                Utc::now(),
                &inbox(),
            )
            .await
            .unwrap();
        let mut in_flight = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
            .bind(crate::infra::database::PURGES_LOCK)
            .execute(&mut *in_flight)
            .await
            .unwrap();
        let late = request_record(None, CallerKind::User(user_id), minutes_ago(1));
        sqlx::query(
            "INSERT INTO audit.request_records
               (id, request_id, company_id, actor_kind, actor_id, method, route, params,
                status, duration_ms, ip, user_agent, occurred_at)
             VALUES ($1, $2, NULL, 'user', $3, 'GET', '/partners', '{}', 200, 1,
                     '203.0.113.7', 'Mozilla/5.0', $4)",
        )
        .bind(late.id())
        .bind(late.request_id())
        .bind(user_id)
        .bind(late.occurred_at())
        .execute(&mut *in_flight)
        .await
        .unwrap();
        let purging = tokio::spawn({
            let subjects = PgPurgedSubjectRepository::new(pool.clone());
            async move {
                subjects
                    .anonymize(
                        &PurgedSubject::user(user_id),
                        Utc::now(),
                        &|subject, _| {
                            ActionPerformed::new(
                                &Caller::system(None),
                                "audit.records.anonymize",
                                subject.kind().as_str(),
                                subject.replacement_id().unwrap_or(subject.subject_id()),
                            )
                        },
                        &inbox(),
                    )
                    .await
            }
        });

        wait_for_a_purge_lock_waiter(&pool).await;

        assert!(!purging.is_finished());
        in_flight.commit().await.unwrap();
        let counts = purging.await.unwrap().unwrap().unwrap();
        assert_eq!(counts.request_records, 1);
        let (actor_id, ip, user_agent): (Uuid, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT actor_id, ip, user_agent FROM audit.request_records WHERE id = $1",
        )
        .bind(late.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_ne!(actor_id, user_id);
        assert_eq!((ip, user_agent), (None, None));
    }
}
