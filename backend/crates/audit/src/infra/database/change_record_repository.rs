use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox};
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::partitions::{self, Partitioned};
use super::{INBOX, corrupt, purged_among, wait_for_purges};
use crate::application::repositories::traits::change_record_repository::{
    ChangeRecordFilter, ChangeRecordRepository,
};
use crate::enterprise::entities::change_record::{ChangeRecord, ChangeRecordFields};
use crate::enterprise::value_objects::actor_kind::ActorKind;

pub(super) const SELECT: &str =
    "SELECT id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
       before, after, personal_fields, subject_ids, read_permission, assistant_connection_id, occurred_at, anonymized_at
FROM audit.change_records";

#[derive(FromRow)]
pub(super) struct ChangeRecordRow {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    read_permission: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl ChangeRecordRow {
    pub(super) fn into_record(self) -> Result<ChangeRecord, RepositoryError> {
        let actor = self
            .actor_kind
            .parse::<ActorKind>()
            .and_then(|kind| kind.with_id(self.actor_id))
            .map_err(corrupt)?;
        ChangeRecord::restore(
            ChangeRecordFields {
                id: self.id,
                request_id: self.request_id,
                company_id: self.company_id,
                actor,
                action: self.action,
                entity: self.entity,
                entity_id: self.entity_id,
                before: self.before,
                after: self.after,
                personal_fields: self.personal_fields,
                subject_ids: self.subject_ids,
                read_permission: self.read_permission,
                assistant_connection_id: self.assistant_connection_id,
                occurred_at: self.occurred_at,
            },
            self.anonymized_at,
        )
        .map_err(corrupt)
    }
}

fn push_filter(query: &mut QueryBuilder<Postgres>, company_id: Uuid, filter: &ChangeRecordFilter) {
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
    if let Some(action) = &filter.action {
        query.push(" AND action = ").push_bind(action.clone());
    }
    if let Some(entity) = &filter.entity {
        query.push(" AND entity = ").push_bind(entity.clone());
    }
    if let Some(entity_id) = filter.entity_id {
        query.push(" AND entity_id = ").push_bind(entity_id);
    }
    if let Some(request_id) = filter.request_id {
        query.push(" AND request_id = ").push_bind(request_id);
    }
    if let Some(connection_id) = filter.assistant_connection_id {
        query
            .push(" AND assistant_connection_id = ")
            .push_bind(connection_id);
    }
    if filter.without_documents {
        query.push(" AND action NOT LIKE 'finance.document.%'");
    }
}

pub struct PgChangeRecordRepository {
    pool: PgPool,
}

impl PgChangeRecordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChangeRecordRepository for PgChangeRecordRepository {
    async fn register(
        &self,
        mut record: ChangeRecord,
        at: DateTime<Utc>,
        entry: &InboxEntry,
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        wait_for_purges(&mut tx).await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        for subject in purged_among(&mut tx, &record.referenced_ids()).await? {
            record.apply_purge(&subject, at);
        }
        partitions::ensure_for(&mut tx, Partitioned::ChangeRecords, record.occurred_at()).await?;

        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, read_permission, assistant_connection_id,
                occurred_at, anonymized_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        )
        .bind(record.id())
        .bind(record.request_id())
        .bind(record.company_id())
        .bind(record.actor_kind().as_str())
        .bind(record.actor_id())
        .bind(record.action())
        .bind(record.entity())
        .bind(record.entity_id())
        .bind(record.before())
        .bind(record.after())
        .bind(record.personal_fields())
        .bind(record.subject_ids())
        .bind(record.read_permission())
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
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        query
            .push(" WHERE id = ")
            .push_bind(id)
            .push(" AND company_id = ")
            .push_bind(company_id);

        query
            .build_query_as::<ChangeRecordRow>()
            .fetch_optional(&self.pool)
            .await?
            .map(ChangeRecordRow::into_record)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ChangeRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<ChangeRecord>, RepositoryError> {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        push_filter(&mut query, company_id, filter);
        query
            .push(" ORDER BY occurred_at DESC, id DESC LIMIT ")
            .push_bind(page.limit())
            .push(" OFFSET ")
            .push_bind(page.offset());
        let items = query
            .build_query_as::<ChangeRecordRow>()
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(ChangeRecordRow::into_record)
            .collect::<Result<_, _>>()?;

        let mut count = QueryBuilder::<Postgres>::new("SELECT count(*) FROM audit.change_records");
        push_filter(&mut count, company_id, filter);
        let total: i64 = count.build_query_scalar().fetch_one(&self.pool).await?;

        Ok(Page { items, total })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, inbox, minutes_ago,
    };
    use crate::enterprise::entities::change_record::ANONYMIZED;
    use crate::enterprise::value_objects::period::Period;
    use crate::enterprise::value_objects::purged_subject::PurgedSubject;
    use crate::infra::database::purged_subject_repository::PgPurgedSubjectRepository;
    use crate::infra::database::testing::migrate;

    async fn repository(pool: &PgPool) -> PgChangeRecordRepository {
        migrate(pool).await;
        PgChangeRecordRepository::new(pool.clone())
    }

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "audit.records.anonymize",
            "partner",
            Uuid::now_v7(),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_back_every_field(pool: PgPool) {
        let repository = repository(&pool).await;
        let (company_id, partner_id, connection_id) =
            (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::Integration(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.subject_ids = vec![partner_id];
        fields.after = Some(json!({ "name": "João", "participants": [{ "name": "Ana" }] }));
        fields.read_permission = Some("partner_payment_account:read".to_string());
        fields.assistant_connection_id = Some(connection_id);
        let record = ChangeRecord::new(fields).unwrap();

        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        let found = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.actor(), record.actor());
        assert_eq!(found.request_id(), record.request_id());
        assert_eq!(found.action(), record.action());
        assert_eq!(found.entity(), record.entity());
        assert_eq!(found.entity_id(), record.entity_id());
        assert_eq!(found.before(), record.before());
        assert_eq!(found.after(), record.after());
        assert_eq!(found.personal_fields(), record.personal_fields());
        assert_eq!(found.subject_ids(), [partner_id]);
        assert_eq!(
            found.read_permission(),
            Some("partner_payment_account:read")
        );
        assert_eq!(found.assistant_connection_id(), Some(connection_id));
        assert_eq!(found.anonymized_at(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_only_the_changes_of_one_assistant_connection(pool: PgPool) {
        let repository = repository(&pool).await;
        let (company_id, connection_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.assistant_connection_id = Some(connection_id);
        let marked = ChangeRecord::new(fields).unwrap();
        let plain = change_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(2),
        );
        for item in [marked.clone(), plain] {
            repository
                .register(item, Utc::now(), &inbox())
                .await
                .unwrap();
        }

        let only = repository
            .list(
                company_id,
                &ChangeRecordFilter {
                    assistant_connection_id: Some(connection_id),
                    ..ChangeRecordFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(only.total, 1);
        assert_eq!(only.items[0].id(), marked.id());
    }

    #[sqlx::test(migrations = false)]
    async fn the_connection_filter_never_crosses_companies_on_changes(pool: PgPool) {
        let repository = repository(&pool).await;
        let (mine, theirs, connection_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        for company_id in [mine, theirs] {
            let mut fields = change_record_fields(
                Some(company_id),
                CallerKind::User(Uuid::now_v7()),
                minutes_ago(1),
            );
            fields.assistant_connection_id = Some(connection_id);
            repository
                .register(ChangeRecord::new(fields).unwrap(), Utc::now(), &inbox())
                .await
                .unwrap();
        }
        let filter = ChangeRecordFilter {
            assistant_connection_id: Some(connection_id),
            ..ChangeRecordFilter::default()
        };

        let found = repository
            .list(mine, &filter, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();

        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].company_id(), Some(mine));
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_by_the_system_without_states_is_stored_with_nulls(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        fields.request_id = None;
        fields.before = None;
        fields.after = None;
        fields.personal_fields = Vec::new();
        let record = ChangeRecord::new(fields).unwrap();

        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        let found = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.actor(), &CallerKind::System);
        assert_eq!(found.request_id(), None);
        assert_eq!(found.before(), None);
        assert_eq!(found.after(), None);
        assert!(found.personal_fields().is_empty());
        assert_eq!(found.read_permission(), None);
        assert_eq!(found.assistant_connection_id(), None);
    }

    const READ_PERMISSION_VERSION: i64 = 20261017210000;

    #[sqlx::test(migrations = false)]
    async fn the_change_records_before_the_read_permission_keep_every_value_and_have_none(
        pool: PgPool,
    ) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(&pool).await.unwrap();
        sqlx::migrate!()
            .run_to(READ_PERMISSION_VERSION - 1, &pool)
            .await
            .unwrap();
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let at = minutes_ago(1);
        let mut conn = pool.acquire().await.unwrap();
        partitions::ensure_for(&mut conn, Partitioned::ChangeRecords, at)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, occurred_at, anonymized_at)
             VALUES
               (gen_random_uuid(), gen_random_uuid(), $1, 'user', gen_random_uuid(),
                'party.partner_payment_account.update', 'partner_payment_account',
                gen_random_uuid(), '{\"pix_key\": \"52998224725\", \"notes\": null}',
                '{\"pix_key\": \"maria@example.com\", \"notes\": \"nova\"}',
                ARRAY['/pix_key', '/notes'], ARRAY[$2]::uuid[], $3, NULL),
               (gen_random_uuid(), NULL, $1, 'system', NULL, 'audit.records.anonymize',
                'partner', gen_random_uuid(), NULL, '{\"change_records\": 0}',
                ARRAY[]::text[], ARRAY[]::uuid[], $3, $3),
               (gen_random_uuid(), NULL, NULL, 'anonymous', NULL, 'party.user.register',
                'user', gen_random_uuid(), NULL, '{\"name\": \"[anonymized]\"}',
                ARRAY['/name'], ARRAY[]::uuid[], $3, $3)",
        )
        .bind(company_id)
        .bind(partner_id)
        .bind(at)
        .execute(&mut *conn)
        .await
        .unwrap();
        drop(conn);
        let before: Vec<String> =
            sqlx::query_scalar("SELECT to_jsonb(c)::text FROM audit.change_records c ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();

        crate::migrate(&pool).await.unwrap();

        let after: Vec<String> = sqlx::query_scalar(
            "SELECT (to_jsonb(c) - 'read_permission' - 'assistant_connection_id')::text FROM audit.change_records c ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let with_permission: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.change_records WHERE read_permission IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(before.len(), 3);
        assert_eq!(after, before);
        assert_eq!(with_permission, 0);
        let listed = PgChangeRecordRepository::new(pool.clone())
            .list(
                company_id,
                &ChangeRecordFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.total, 2);
        assert!(
            listed
                .items
                .iter()
                .all(|record| record.read_permission().is_none())
        );
        let payment = listed
            .items
            .iter()
            .find(|record| record.entity() == "partner_payment_account")
            .unwrap();
        assert_eq!(payment.before().unwrap()["pix_key"], "52998224725");
        assert_eq!(payment.after().unwrap()["notes"], "nova");
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_inbox_entry_registers_once(pool: PgPool) {
        let repository = repository(&pool).await;
        let entry = inbox();
        let record = change_record(None, CallerKind::System, minutes_ago(1));

        repository
            .register(record.clone(), Utc::now(), &entry)
            .await
            .unwrap();
        let again = repository
            .register(record, Utc::now(), &entry)
            .await
            .unwrap();

        assert!(again.is_none());
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.change_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_about_a_partner_purged_before_it_arrived_is_stored_anonymized(pool: PgPool) {
        let repository = repository(&pool).await;
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let subject = PurgedSubject::partner(partner_id);
        PgPurgedSubjectRepository::new(pool.clone())
            .anonymize(&subject, Utc::now(), &|_, _| action(), &inbox())
            .await
            .unwrap();
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        fields.subject_ids = vec![partner_id];
        let record = ChangeRecord::new(fields).unwrap();

        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        let stored = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.before().unwrap()["name"], ANONYMIZED);
        assert_eq!(stored.after().unwrap()["name"], ANONYMIZED);
        assert_eq!(stored.subject_ids(), [subject.replacement_id().unwrap()]);
        assert!(stored.anonymized_at().is_some());
    }

    async fn late_nulls_stay_json_nulls(pool: PgPool, subject: PurgedSubject) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        PgPurgedSubjectRepository::new(pool.clone())
            .anonymize(&subject, Utc::now(), &|_, _| action(), &inbox())
            .await
            .unwrap();
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        fields.before = Some(json!({ "name": "João", "notes": null, "plates": [null] }));
        fields.after = Some(json!({ "name": "João", "notes": "Cliente", "plates": ["ABC1D23"] }));
        fields.personal_fields = vec![
            "/name".to_string(),
            "/notes".to_string(),
            "/plates/0".to_string(),
        ];
        fields.subject_ids = vec![subject.subject_id()];
        let record = ChangeRecord::new(fields).unwrap();

        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();

        let stored = repository
            .find_by_id(company_id, record.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.before(),
            Some(&json!({ "name": ANONYMIZED, "notes": null, "plates": [null] }))
        );
        assert_eq!(
            stored.after(),
            Some(&json!({ "name": ANONYMIZED, "notes": ANONYMIZED, "plates": [ANONYMIZED] }))
        );
        assert_eq!(stored.subject_ids(), [subject.replacement_id().unwrap()]);
        assert!(stored.anonymized_at().is_some());
        let json_null: bool = sqlx::query_scalar(
            "SELECT jsonb_typeof(before->'notes') = 'null' FROM audit.change_records WHERE id = $1",
        )
        .bind(record.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(json_null);
    }

    #[sqlx::test(migrations = false)]
    async fn a_late_change_about_a_purged_partner_keeps_the_nulls_at_its_marked_paths(
        pool: PgPool,
    ) {
        late_nulls_stay_json_nulls(pool, PurgedSubject::partner(Uuid::now_v7())).await;
    }

    #[sqlx::test(migrations = false)]
    async fn a_late_change_about_a_purged_user_keeps_the_nulls_at_its_marked_paths(pool: PgPool) {
        late_nulls_stay_json_nulls(pool, PurgedSubject::user(Uuid::now_v7())).await;
    }

    #[sqlx::test(migrations = false)]
    async fn records_at_the_same_instant_are_ordered_by_id_descending(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let at = minutes_ago(1);
        let mut expected = Vec::new();
        for _ in 0..4 {
            let record = change_record(Some(company_id), CallerKind::System, at);
            expected.push(record.id());
            repository
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap();
        }
        expected.sort();
        expected.reverse();

        let listed = repository
            .list(
                company_id,
                &ChangeRecordFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            listed
                .items
                .iter()
                .map(ChangeRecord::id)
                .collect::<Vec<_>>(),
            expected
        );
    }

    #[sqlx::test(migrations = false)]
    async fn text_filters_match_the_whole_value_and_never_a_pattern(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let record = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        repository
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();
        let page = PageRequest::new(None, None).unwrap();

        for (action, entity) in [
            ("party.partner", "partner"),
            ("party.partner.updat_", "partner"),
            ("%", "partner"),
            ("party.partner.update", "partne"),
            ("party.partner.update", "%"),
            ("party.partner.update", "Partner"),
        ] {
            let listed = repository
                .list(
                    company_id,
                    &ChangeRecordFilter {
                        action: Some(action.to_string()),
                        entity: Some(entity.to_string()),
                        ..ChangeRecordFilter::default()
                    },
                    &page,
                )
                .await
                .unwrap();
            assert_eq!(listed.total, 0, "{action} / {entity}");
        }
        let exact = repository
            .list(
                company_id,
                &ChangeRecordFilter {
                    action: Some("party.partner.update".to_string()),
                    entity: Some("partner".to_string()),
                    ..ChangeRecordFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        assert_eq!(exact.total, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_company_records_filtered_and_newest_first(pool: PgPool) {
        let repository = repository(&pool).await;
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let mut product =
            change_record_fields(Some(company_id), CallerKind::User(ana), minutes_ago(2));
        product.action = "inventory.product.register".to_string();
        product.entity = "product".to_string();
        let product = ChangeRecord::new(product).unwrap();
        let partner = change_record(Some(company_id), CallerKind::User(ana), minutes_ago(3));
        let by_system = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let elsewhere = change_record(Some(Uuid::now_v7()), CallerKind::User(ana), minutes_ago(1));
        for record in [&product, &partner, &by_system, &elsewhere] {
            repository
                .register(record.clone(), Utc::now(), &inbox())
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();
        let ids = |page: Page<ChangeRecord>| -> Vec<Uuid> {
            page.items.iter().map(ChangeRecord::id).collect()
        };

        let all = repository
            .list(company_id, &ChangeRecordFilter::default(), &page)
            .await
            .unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(ids(all), [by_system.id(), product.id(), partner.id()]);

        for filter in [
            ChangeRecordFilter {
                actor_id: Some(ana),
                entity: Some("product".to_string()),
                ..ChangeRecordFilter::default()
            },
            ChangeRecordFilter {
                action: Some("inventory.product.register".to_string()),
                ..ChangeRecordFilter::default()
            },
            ChangeRecordFilter {
                entity_id: Some(product.entity_id()),
                ..ChangeRecordFilter::default()
            },
            ChangeRecordFilter {
                request_id: product.request_id(),
                ..ChangeRecordFilter::default()
            },
            ChangeRecordFilter {
                period: Period::new(
                    Some(minutes_ago(2) - chrono::TimeDelta::seconds(5)),
                    Some(minutes_ago(1) - chrono::TimeDelta::seconds(5)),
                )
                .unwrap(),
                ..ChangeRecordFilter::default()
            },
        ] {
            assert_eq!(
                ids(repository.list(company_id, &filter, &page).await.unwrap()),
                [product.id()],
                "{filter:?}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_assistant_neither_lists_nor_counts_the_records_of_documents(pool: PgPool) {
        let repository = repository(&pool).await;
        let company_id = Uuid::now_v7();
        let mut kept = Vec::new();
        for (value, about_a_document) in [
            ("finance.document.create", true),
            ("finance.document.conflict_detected", true),
            ("finance.documents_export.create", false),
            ("finance.title.update", false),
            ("party.partner.update", false),
        ] {
            let mut fields = change_record_fields(
                Some(company_id),
                CallerKind::User(Uuid::now_v7()),
                minutes_ago(1),
            );
            fields.action = value.to_owned();
            let record = ChangeRecord::new(fields).unwrap();
            assert_eq!(record.is_about_a_document(), about_a_document, "{value}");
            if !about_a_document {
                kept.push(record.id());
            }
            repository
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();
        let filter = ChangeRecordFilter {
            without_documents: true,
            ..ChangeRecordFilter::default()
        };
        let mut found = repository.list(company_id, &filter, &page).await.unwrap();
        assert_eq!(found.total, i64::try_from(kept.len()).unwrap());
        found.items.sort_by_key(ChangeRecord::id);
        kept.sort();
        let ids: Vec<Uuid> = found.items.iter().map(ChangeRecord::id).collect();
        assert_eq!(ids, kept);
        let everything = repository
            .list(company_id, &ChangeRecordFilter::default(), &page)
            .await
            .unwrap();
        assert_eq!(everything.total, 5);
    }
}
