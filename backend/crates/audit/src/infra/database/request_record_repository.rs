use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox};
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::partitions::{self, Partitioned};
use super::{INBOX, corrupt, purged_among, wait_for_purges};
use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::enterprise::entities::request_record::{RequestRecord, RequestRecordFields};
use crate::enterprise::value_objects::actor_kind::ActorKind;

const SELECT: &str =
    "SELECT id, request_id, company_id, actor_kind, actor_id, method, route, params,
       status, duration_ms, ip, user_agent, assistant_connection_id, occurred_at, anonymized_at
FROM audit.request_records";

#[derive(FromRow)]
struct RequestRecordRow {
    id: Uuid,
    request_id: Uuid,
    company_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    method: String,
    route: String,
    params: serde_json::Value,
    status: i16,
    duration_ms: i32,
    ip: Option<String>,
    user_agent: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl RequestRecordRow {
    fn into_record(self) -> Result<RequestRecord, RepositoryError> {
        let actor = self
            .actor_kind
            .parse::<ActorKind>()
            .and_then(|kind| kind.with_id(self.actor_id))
            .map_err(corrupt)?;
        RequestRecord::restore(
            RequestRecordFields {
                id: self.id,
                request_id: self.request_id,
                company_id: self.company_id,
                actor,
                method: self.method,
                route: self.route,
                params: self.params,
                status: self.status,
                duration_ms: self.duration_ms,
                ip: self.ip,
                user_agent: self.user_agent,
                assistant_connection_id: self.assistant_connection_id,
                occurred_at: self.occurred_at,
            },
            self.anonymized_at,
        )
        .map_err(corrupt)
    }
}

fn push_filter(query: &mut QueryBuilder<Postgres>, company_id: Uuid, filter: &RequestRecordFilter) {
    query.push(" WHERE company_id = ").push_bind(company_id);
    if let Some(from) = filter.period.from() {
        query.push(" AND occurred_at >= ").push_bind(from);
    }
    if let Some(to) = filter.period.to() {
        query.push(" AND occurred_at <= ").push_bind(to);
    }
    if let Some(actor_id) = filter.actor_id {
        query.push(" AND actor_id = ").push_bind(actor_id);
    }
    if let Some(route) = &filter.route {
        query.push(" AND route = ").push_bind(route.clone());
    }
    if let Some(method) = &filter.method {
        query.push(" AND method = ").push_bind(method.clone());
    }
    if let Some(status) = filter.status {
        query.push(" AND status = ").push_bind(status);
    }
}

pub struct PgRequestRecordRepository {
    pool: PgPool,
}

impl PgRequestRecordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RequestRecordRepository for PgRequestRecordRepository {
    async fn register(
        &self,
        mut record: RequestRecord,
        at: DateTime<Utc>,
        entry: &InboxEntry,
    ) -> Result<Option<RequestRecord>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        wait_for_purges(&mut tx).await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        for subject in purged_among(&mut tx, &record.referenced_ids()).await? {
            record.apply_purge(&subject, at);
        }
        partitions::ensure_for(&mut tx, Partitioned::RequestRecords, record.occurred_at()).await?;

        sqlx::query(
            "INSERT INTO audit.request_records
               (id, request_id, company_id, actor_kind, actor_id, method, route, params,
                status, duration_ms, ip, user_agent, assistant_connection_id, occurred_at, anonymized_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(record.id())
        .bind(record.request_id())
        .bind(record.company_id())
        .bind(record.actor_kind().as_str())
        .bind(record.actor_id())
        .bind(record.method())
        .bind(record.route())
        .bind(record.params())
        .bind(record.status())
        .bind(record.duration_ms())
        .bind(record.ip())
        .bind(record.user_agent())
        .bind(record.assistant_connection_id())
        .bind(record.occurred_at())
        .bind(record.anonymized_at())
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(Some(record))
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RequestRecord>, RepositoryError> {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        query
            .push(" WHERE id = ")
            .push_bind(id)
            .push(" AND company_id = ")
            .push_bind(company_id);

        query
            .build_query_as::<RequestRecordRow>()
            .fetch_optional(&self.pool)
            .await?
            .map(RequestRecordRow::into_record)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RequestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<RequestRecord>, RepositoryError> {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        push_filter(&mut query, company_id, filter);
        query
            .push(" ORDER BY occurred_at DESC, id DESC LIMIT ")
            .push_bind(page.limit())
            .push(" OFFSET ")
            .push_bind(page.offset());
        let items = query
            .build_query_as::<RequestRecordRow>()
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(RequestRecordRow::into_record)
            .collect::<Result<_, _>>()?;

        let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM audit.request_records");
        push_filter(&mut count, company_id, filter);
        let total: i64 = count.build_query_scalar().fetch_one(&self.pool).await?;

        Ok(Page { items, total })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
    use crate::application::usecases::fixtures::{inbox, minutes_ago, request_record};
    use crate::enterprise::value_objects::period::Period;
    use crate::enterprise::value_objects::purged_subject::PurgedSubject;
    use crate::infra::database::purged_subject_repository::PgPurgedSubjectRepository;
    use crate::infra::database::testing::migrate;

    async fn repository(pool: &PgPool) -> PgRequestRecordRepository {
        migrate(pool).await;
        PgRequestRecordRepository::new(pool.clone())
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_back_a_record_of_the_company(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let record = request_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );

        let registered = repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        assert_eq!(registered.as_ref(), Some(&record));
        let found = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), record.id());
        assert_eq!(found.actor(), record.actor());
        assert_eq!(found.params(), record.params());
        assert_eq!(found.ip(), record.ip());
        assert_eq!(
            found.occurred_at().timestamp_micros(),
            record.occurred_at().timestamp_micros()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_inbox_entry_registers_once(pool: PgPool) {
        let repository = repository(&pool).await;
        let entry = inbox();
        let record = request_record(None, CallerKind::Anonymous, minutes_ago(1));

        assert!(
            repository
                .register(record.clone(), Utc::now(), &entry)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .register(record, Utc::now(), &entry)
                .await
                .unwrap()
                .is_none()
        );
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.request_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_of_a_month_without_a_partition_gets_one(pool: PgPool) {
        let repository = repository(&pool).await;
        let long_ago = "2024-02-10T12:00:00Z".parse().unwrap();

        repository
            .register(
                request_record(None, CallerKind::Anonymous, long_ago),
                Utc::now(),
                &inbox(),
            )
            .await
            .unwrap();

        let partition: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('audit.request_records_2024_02')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(partition.as_deref(), Some("audit.request_records_2024_02"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_goes_to_the_partition_of_its_utc_month(pool: PgPool) {
        let repository = repository(&pool).await;
        let cases = [
            (
                "2026-10-31T23:59:59.999999Z",
                "audit.request_records_2026_10",
            ),
            ("2026-11-01T00:00:00Z", "audit.request_records_2026_11"),
            ("2026-10-31T21:00:00-03:00", "audit.request_records_2026_11"),
            ("2026-12-31T23:30:00-03:00", "audit.request_records_2027_01"),
        ];

        for (at, partition) in cases {
            let record = request_record(None, CallerKind::Anonymous, at.parse().unwrap());
            repository
                .register(record.clone(), Utc::now(), &inbox())
                .await
                .unwrap();

            let stored: String = sqlx::query_scalar(
                "SELECT tableoid::regclass::text FROM audit.request_records WHERE id = $1",
            )
            .bind(record.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(stored, partition, "{at}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_of_a_user_purged_before_it_arrived_is_stored_anonymized(pool: PgPool) {
        let repository = repository(&pool).await;
        let user_id = Uuid::now_v7();
        let subject = PurgedSubject::user(user_id);
        PgPurgedSubjectRepository::new(pool.clone())
            .anonymize(&subject, Utc::now(), &|_, _| action(), &inbox())
            .await
            .unwrap();
        let company_id = Uuid::now_v7();
        let record = request_record(Some(company_id), CallerKind::User(user_id), minutes_ago(1));

        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        let stored = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.actor_id(), subject.replacement_id());
        assert_eq!(stored.ip(), None);
        assert_eq!(stored.user_agent(), None);
        assert!(stored.anonymized_at().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_company_records_filtered_and_newest_first(pool: PgPool) {
        let repository = repository(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let older = request_record(Some(company_id), CallerKind::User(ana), minutes_ago(20));
        let newer = request_record(Some(company_id), CallerKind::User(ana), minutes_ago(5));
        let anonymous = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(4));
        let elsewhere = request_record(Some(Uuid::now_v7()), CallerKind::User(ana), minutes_ago(3));
        for record in [&older, &newer, &anonymous, &elsewhere] {
            repository
                .register(record.clone(), Utc::now(), &inbox())
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();

        let all = repository
            .list(company_id, &RequestRecordFilter::default(), &page)
            .await
            .unwrap();
        let by_ana_lately = repository
            .list(
                company_id,
                &RequestRecordFilter {
                    period: Period::new(Some(minutes_ago(10)), None).unwrap(),
                    actor_id: Some(ana),
                    route: Some("/partners".to_string()),
                    method: Some("GET".to_string()),
                    status: Some(200),
                },
                &page,
            )
            .await
            .unwrap();
        let until = repository
            .list(
                company_id,
                &RequestRecordFilter {
                    period: Period::new(None, Some(older.occurred_at())).unwrap(),
                    ..RequestRecordFilter::default()
                },
                &page,
            )
            .await
            .unwrap();

        let ids = |page: &Page<RequestRecord>| -> Vec<Uuid> {
            page.items.iter().map(RequestRecord::id).collect()
        };
        assert_eq!(ids(&all), [anonymous.id(), newer.id(), older.id()]);
        assert_eq!(all.total, 3);
        assert_eq!(ids(&by_ana_lately), [newer.id()]);
        assert_eq!(by_ana_lately.total, 1);
        assert_eq!(ids(&until), [older.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn pages_through_records_across_months(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let now = Utc::now();
        let records: Vec<RequestRecord> = [0, 40, 80]
            .iter()
            .map(|days| {
                request_record(
                    Some(company_id),
                    CallerKind::Anonymous,
                    now - TimeDelta::days(*days),
                )
            })
            .collect();
        for record in &records {
            repository
                .register(record.clone(), Utc::now(), &inbox())
                .await
                .unwrap();
        }

        let mut seen = Vec::new();
        for number in 1..=2 {
            let page = PageRequest::new(Some(number), Some(2)).unwrap();
            let listed = repository
                .list(company_id, &RequestRecordFilter::default(), &page)
                .await
                .unwrap();
            assert_eq!(listed.total, 3);
            seen.extend(listed.items.iter().map(RequestRecord::id));
        }

        assert_eq!(
            seen,
            records.iter().map(RequestRecord::id).collect::<Vec<_>>()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_without_a_company_or_of_another_is_not_found(pool: PgPool) {
        let repository = repository(&pool).await;
        let without_company = request_record(None, CallerKind::Anonymous, minutes_ago(1));
        let elsewhere = request_record(Some(Uuid::now_v7()), CallerKind::Anonymous, minutes_ago(1));
        for record in [&without_company, &elsewhere] {
            repository
                .register(record.clone(), Utc::now(), &inbox())
                .await
                .unwrap();
        }

        for record in [without_company, elsewhere] {
            assert!(
                repository
                    .find_by_id(Uuid::now_v7(), record.id())
                    .await
                    .unwrap()
                    .is_none()
            );
        }
    }

    fn action() -> shared_kernel::events::ActionPerformed {
        shared_kernel::events::ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "audit.records.anonymize",
            "user",
            Uuid::now_v7(),
        )
    }
}
