use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgQueryResult;
use uuid::Uuid;

const CREATE: i64 = 20261221120000;
const TABLES: [&str; 5] = [
    "templates",
    "template_versions",
    "logos",
    "form_counters",
    "issued_forms",
];

fn outcome(result: Result<PgQueryResult, sqlx::Error>) -> String {
    match result {
        Ok(_) => "accepted".to_string(),
        Err(sqlx::Error::Database(error)) => match error.constraint() {
            Some(constraint) => constraint.to_string(),
            None if error.code().as_deref() == Some("23001") => "restricted".to_string(),
            None => format!("database error {:?}", error.code()),
        },
        Err(other) => panic!("unexpected error {other:?}"),
    }
}

async fn tables(pool: &PgPool) -> Vec<Option<String>> {
    let mut found = Vec::new();
    for table in TABLES.iter().chain(&["inbox"]) {
        let name: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
            .bind(format!("printable_forms.{table}"))
            .fetch_one(pool)
            .await
            .unwrap();
        found.push(name);
    }
    found
}

struct Fixture {
    pool: PgPool,
    company: Uuid,
}

impl Fixture {
    async fn new(pool: PgPool) -> Self {
        crate::migrate(&pool).await.unwrap();
        Fixture {
            pool,
            company: Uuid::now_v7(),
        }
    }

    async fn template(&self, kind: &str, name: &str, archived: bool) -> Result<Uuid, String> {
        let id = Uuid::now_v7();
        let result = sqlx::query(
            "INSERT INTO printable_forms.templates
               (id, company_id, kind, name, name_key, archived_at, created_by, created_at)
             VALUES ($1, $2, $3, $4, lower(btrim($4)), CASE WHEN $5 THEN now() END, $6, now())",
        )
        .bind(id)
        .bind(self.company)
        .bind(kind)
        .bind(name)
        .bind(archived)
        .bind(Uuid::now_v7())
        .execute(&self.pool)
        .await;
        match outcome(result).as_str() {
            "accepted" => Ok(id),
            other => Err(other.to_string()),
        }
    }

    async fn version(
        &self,
        template: Uuid,
        number: i32,
        kind: &str,
        status: &str,
        definition: Value,
    ) -> String {
        let published = status == "published";
        outcome(
            sqlx::query(
                "INSERT INTO printable_forms.template_versions
                   (company_id, template_id, number, kind, status, definition, layout_revision,
                    published_at, published_by, row_version, updated_at, updated_by)
                 VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $7 THEN 1 END,
                         CASE WHEN $7 THEN now() END, CASE WHEN $7 THEN $8 END, 1, now(), $8)",
            )
            .bind(self.company)
            .bind(template)
            .bind(number)
            .bind(kind)
            .bind(status)
            .bind(definition)
            .bind(published)
            .bind(Uuid::now_v7())
            .execute(&self.pool)
            .await,
        )
    }

    async fn issue(
        &self,
        template: Uuid,
        version: i32,
        kind: &str,
        data_source: Option<&str>,
        record: bool,
        number: i64,
    ) -> String {
        self.issue_with_pages(template, version, kind, data_source, record, number, 1)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn issue_with_pages(
        &self,
        template: Uuid,
        version: i32,
        kind: &str,
        data_source: Option<&str>,
        record: bool,
        number: i64,
        page_count: i16,
    ) -> String {
        outcome(
            sqlx::query(
                "INSERT INTO printable_forms.issued_forms
                   (id, company_id, template_id, template_version, kind, data_source, record_id,
                    number, template_name, field_values, search_text, file_id, file_sha256,
                    file_size, page_count, request_id, issued_by, issued_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'Contrato', '{}', '', $9,
                         decode(repeat('ab', 32), 'hex'), 10, $12, $10, $11, now())",
            )
            .bind(Uuid::now_v7())
            .bind(self.company)
            .bind(template)
            .bind(version)
            .bind(kind)
            .bind(data_source)
            .bind(record.then(Uuid::now_v7))
            .bind(number)
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(page_count)
            .execute(&self.pool)
            .await,
        )
    }

    async fn run(&self, statement: &str, template: Uuid) -> String {
        outcome(
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(template)
                .execute(&self.pool)
                .await,
        )
    }
}

fn document(source: &str) -> Value {
    json!({ "format": 1, "kind": "document", "data_source": source })
}

#[sqlx::test(migrations = false)]
async fn migrate_keeps_its_history_in_the_printable_forms_schema(pool: PgPool) {
    crate::migrate(&pool).await.unwrap();

    let table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('printable_forms._sqlx_migrations')::text")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(table.as_deref(), Some("printable_forms._sqlx_migrations"));
}

#[sqlx::test(migrations = false)]
async fn the_create_migration_goes_down_and_up(pool: PgPool) {
    let migrator = sqlx::migrate!();
    migrator.run(&pool).await.unwrap();
    assert!(tables(&pool).await.iter().all(Option::is_some));

    migrator.undo(&pool, CREATE - 1).await.unwrap();
    assert!(tables(&pool).await.iter().all(Option::is_none));
    let function: Option<String> =
        sqlx::query_scalar("SELECT to_regproc('printable_forms.forbid_change')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(function, None);

    migrator.run(&pool).await.unwrap();
    assert!(tables(&pool).await.iter().all(Option::is_some));
}

#[sqlx::test(migrations = false)]
async fn templates_refuse_unknown_kinds_blank_names_and_a_repeated_active_name(pool: PgPool) {
    let fixture = Fixture::new(pool).await;

    assert_eq!(
        fixture.template("ficha", "A", false).await,
        Err("templates_kind_check".to_string())
    );
    assert_eq!(
        fixture.template("document", "   ", false).await,
        Err("templates_name_check".to_string())
    );
    assert!(
        fixture
            .template("document", "Contrato", false)
            .await
            .is_ok()
    );
    assert_eq!(
        fixture.template("form", "Contrato", false).await,
        Err("templates_name_key".to_string())
    );
    assert!(fixture.template("form", "Contrato", true).await.is_ok());
}

#[sqlx::test(migrations = false)]
async fn a_template_never_changes_its_kind_id_or_company(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();

    for statement in [
        "UPDATE printable_forms.templates SET kind = 'form' WHERE id = $1",
        "UPDATE printable_forms.templates SET id = gen_random_uuid() WHERE id = $1",
        "UPDATE printable_forms.templates SET company_id = gen_random_uuid() WHERE id = $1",
    ] {
        assert_eq!(
            fixture.run(statement, template).await,
            "restricted",
            "{statement}"
        );
    }
    assert_eq!(
        fixture
            .run(
                "UPDATE printable_forms.templates SET name = 'Outro', name_key = 'outro',
                   archived_at = now() WHERE id = $1",
                template
            )
            .await,
        "accepted"
    );
}

#[sqlx::test(migrations = false)]
async fn copied_from_only_ever_turns_null_when_its_source_is_deleted(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let source = fixture.template("document", "Origem", false).await.unwrap();
    let other = fixture.template("document", "Outro", false).await.unwrap();
    let copy = fixture.template("document", "Cópia", false).await.unwrap();
    assert_eq!(
        outcome(
            sqlx::query("UPDATE printable_forms.templates SET copied_from_id = $1 WHERE id = $2")
                .bind(source)
                .bind(copy)
                .execute(&fixture.pool)
                .await
        ),
        "restricted"
    );

    let copy_of_source = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO printable_forms.templates
           (id, company_id, kind, name, name_key, copied_from_id, created_by, created_at)
         VALUES ($1, $2, 'document', 'Cópia 2', 'copia 2', $3, $4, now())",
    )
    .bind(copy_of_source)
    .bind(fixture.company)
    .bind(source)
    .bind(Uuid::now_v7())
    .execute(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(
        outcome(
            sqlx::query("UPDATE printable_forms.templates SET copied_from_id = $1 WHERE id = $2")
                .bind(other)
                .bind(copy_of_source)
                .execute(&fixture.pool)
                .await
        ),
        "restricted"
    );

    assert_eq!(
        fixture
            .run(
                "DELETE FROM printable_forms.templates WHERE id = $1",
                source
            )
            .await,
        "accepted"
    );
    let copied_from: Option<Uuid> =
        sqlx::query_scalar("SELECT copied_from_id FROM printable_forms.templates WHERE id = $1")
            .bind(copy_of_source)
            .fetch_one(&fixture.pool)
            .await
            .unwrap();
    assert_eq!(copied_from, None);
}

#[sqlx::test(migrations = false)]
async fn a_version_carries_its_template_kind_inside_and_outside_the_definition(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();

    let cases = [
        (
            fixture
                .version(
                    template,
                    1,
                    "form",
                    "draft",
                    json!({ "format": 1, "kind": "form" }),
                )
                .await,
            "template_versions_kind_fkey",
        ),
        (
            fixture
                .version(
                    template,
                    1,
                    "ficha",
                    "draft",
                    json!({ "format": 1, "kind": "ficha" }),
                )
                .await,
            "template_versions_kind_check",
        ),
        (
            fixture
                .version(
                    template,
                    1,
                    "document",
                    "draft",
                    json!({ "format": 1, "kind": "form" }),
                )
                .await,
            "template_versions_definition_check",
        ),
        (
            fixture
                .version(template, 1, "document", "draft", json!({ "format": 1 }))
                .await,
            "template_versions_definition_check",
        ),
        (
            fixture
                .version(
                    template,
                    1,
                    "document",
                    "draft",
                    json!({ "kind": "document" }),
                )
                .await,
            "template_versions_definition_check",
        ),
        (
            fixture
                .version(template, 1, "document", "draft", json!(["format", "kind"]))
                .await,
            "template_versions_definition_check",
        ),
        (
            fixture
                .version(template, 0, "document", "draft", document("none"))
                .await,
            "template_versions_number_check",
        ),
        (
            fixture
                .version(template, 1, "document", "review", document("none"))
                .await,
            "template_versions_status_check",
        ),
        (
            fixture
                .version(
                    template,
                    1,
                    "document",
                    "draft",
                    document("purchase_contract"),
                )
                .await,
            "accepted",
        ),
        (
            fixture
                .version(template, 2, "document", "draft", document("none"))
                .await,
            "template_versions_draft_key",
        ),
    ];
    for (result, expected) in cases {
        assert_eq!(result, expected);
    }

    let data_source: Option<String> = sqlx::query_scalar(
        "SELECT data_source FROM printable_forms.template_versions WHERE template_id = $1",
    )
    .bind(template)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(data_source.as_deref(), Some("purchase_contract"));
}

#[sqlx::test(migrations = false)]
async fn a_form_version_has_no_data_source(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture.template("form", "Ficha", false).await.unwrap();
    assert_eq!(
        fixture
            .version(
                template,
                1,
                "form",
                "draft",
                json!({ "format": 1, "kind": "form", "blocks": [] })
            )
            .await,
        "accepted"
    );
    let data_source: Option<String> = sqlx::query_scalar(
        "SELECT data_source FROM printable_forms.template_versions WHERE template_id = $1",
    )
    .bind(template)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(data_source, None);
}

#[sqlx::test(migrations = false)]
async fn publication_fields_are_set_exactly_when_published(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    let half_published = sqlx::query(
        "INSERT INTO printable_forms.template_versions
           (company_id, template_id, number, kind, status, definition, layout_revision,
            row_version, updated_at, updated_by)
         VALUES ($1, $2, 1, 'document', 'published', $3, 1, 1, now(), $4)",
    )
    .bind(fixture.company)
    .bind(template)
    .bind(document("none"))
    .bind(Uuid::now_v7())
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(half_published), "template_versions_published_check");
    let draft_with_revision = sqlx::query(
        "INSERT INTO printable_forms.template_versions
           (company_id, template_id, number, kind, status, definition, layout_revision,
            row_version, updated_at, updated_by)
         VALUES ($1, $2, 1, 'document', 'draft', $3, 1, 1, now(), $4)",
    )
    .bind(fixture.company)
    .bind(template)
    .bind(document("none"))
    .bind(Uuid::now_v7())
    .execute(&fixture.pool)
    .await;
    assert_eq!(
        outcome(draft_with_revision),
        "template_versions_published_check"
    );
}

#[sqlx::test(migrations = false)]
async fn a_published_version_never_changes_and_leaves_only_with_the_purge(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    assert_eq!(
        fixture
            .version(template, 1, "document", "published", document("none"))
            .await,
        "accepted"
    );
    assert_eq!(
        fixture
            .version(template, 2, "document", "draft", document("none"))
            .await,
        "accepted"
    );

    let cases = [
        (
            "UPDATE printable_forms.template_versions SET definition = '{\"format\": 1, \"kind\": \"document\"}'
               WHERE template_id = $1 AND number = 1",
            "restricted",
        ),
        (
            "DELETE FROM printable_forms.template_versions WHERE template_id = $1 AND number = 1",
            "restricted",
        ),
        (
            "UPDATE printable_forms.template_versions SET number = 3
               WHERE template_id = $1 AND number = 2",
            "restricted",
        ),
        (
            "UPDATE printable_forms.template_versions SET definition = '{\"format\": 1, \"kind\": \"document\", \"data_source\": \"partner\"}',
               row_version = row_version + 1 WHERE template_id = $1 AND number = 2",
            "accepted",
        ),
        (
            "UPDATE printable_forms.template_versions SET status = 'published', layout_revision = 1,
               published_at = now(), published_by = updated_by WHERE template_id = $1 AND number = 2",
            "accepted",
        ),
        (
            "DELETE FROM printable_forms.template_versions WHERE template_id = $1 AND number = 2",
            "restricted",
        ),
    ];
    for (statement, expected) in cases {
        assert_eq!(
            fixture.run(statement, template).await,
            expected,
            "{statement}"
        );
    }

    assert_eq!(
        fixture
            .version(template, 3, "document", "draft", document("none"))
            .await,
        "accepted"
    );
    assert_eq!(
        fixture
            .run(
                "DELETE FROM printable_forms.template_versions WHERE template_id = $1 AND number = 3",
                template
            )
            .await,
        "accepted"
    );

    let mut transaction = fixture.pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current()::text, true)")
        .bind(Uuid::now_v7().to_string())
        .execute(&mut *transaction)
        .await
        .unwrap();
    let other_company =
        sqlx::query("DELETE FROM printable_forms.template_versions WHERE template_id = $1")
            .bind(template)
            .execute(&mut *transaction)
            .await;
    assert_eq!(outcome(other_company), "restricted");
    transaction.rollback().await.unwrap();

    let mut transaction = fixture.pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current()::text, true)")
        .bind(fixture.company.to_string())
        .execute(&mut *transaction)
        .await
        .unwrap();
    let purged =
        sqlx::query("DELETE FROM printable_forms.template_versions WHERE template_id = $1")
            .bind(template)
            .execute(&mut *transaction)
            .await
            .unwrap();
    assert_eq!(purged.rows_affected(), 2);
    transaction.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_purge_setting_of_another_transaction_opens_nothing(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "published", document("none"))
        .await;
    let mut connection = fixture.pool.acquire().await.unwrap();
    sqlx::query("SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current()::text, false)")
        .bind(fixture.company.to_string())
        .execute(&mut *connection)
        .await
        .unwrap();
    let deleted =
        sqlx::query("DELETE FROM printable_forms.template_versions WHERE template_id = $1")
            .bind(template)
            .execute(&mut *connection)
            .await;
    assert_eq!(outcome(deleted), "restricted");
}

#[sqlx::test(migrations = false)]
async fn an_issued_form_pairs_its_kind_data_source_and_record(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let document_template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    let form_template = fixture.template("form", "Ficha", false).await.unwrap();
    fixture
        .version(
            document_template,
            1,
            "document",
            "published",
            document("partner"),
        )
        .await;
    fixture
        .version(
            document_template,
            2,
            "document",
            "draft",
            document("partner"),
        )
        .await;
    fixture
        .version(
            form_template,
            1,
            "form",
            "published",
            json!({ "format": 1, "kind": "form" }),
        )
        .await;

    let cases = [
        (
            fixture
                .issue(document_template, 1, "document", None, false, 1)
                .await,
            "issued_forms_data_source_kind_check",
        ),
        (
            fixture
                .issue(form_template, 1, "form", Some("none"), false, 1)
                .await,
            "issued_forms_data_source_kind_check",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("pedido"), true, 1)
                .await,
            "issued_forms_data_source_check",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("partner"), false, 1)
                .await,
            "issued_forms_record_check",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("none"), true, 1)
                .await,
            "issued_forms_record_check",
        ),
        (
            fixture
                .issue(document_template, 1, "form", None, false, 1)
                .await,
            "issued_forms_kind_fkey",
        ),
        (
            fixture
                .issue(document_template, 2, "document", Some("partner"), true, 1)
                .await,
            "issued_forms_version_fkey",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("none"), false, 0)
                .await,
            "issued_forms_number_check",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("none"), false, 1)
                .await,
            "accepted",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("partner"), true, 1)
                .await,
            "issued_forms_number_key",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("partner"), true, 2)
                .await,
            "accepted",
        ),
        (
            fixture
                .issue(
                    document_template,
                    1,
                    "document",
                    Some("purchase_contract"),
                    true,
                    3,
                )
                .await,
            "accepted",
        ),
        (
            fixture
                .issue(document_template, 1, "document", Some("purchase"), true, 4)
                .await,
            "accepted",
        ),
        (
            fixture
                .issue(form_template, 1, "form", None, false, 1)
                .await,
            "accepted",
        ),
    ];
    for (result, expected) in cases {
        assert_eq!(result, expected);
    }
}

#[sqlx::test(migrations = false)]
async fn issued_forms_and_logos_are_append_only(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "published", document("none"))
        .await;
    assert_eq!(
        fixture
            .issue(template, 1, "document", Some("none"), false, 1)
            .await,
        "accepted"
    );
    let logo = sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at)
         VALUES ($1, $2, $3, $4, 10, 10, 100, decode(repeat('ab', 32), 'hex'), $3, now())",
    );
    assert_eq!(
        outcome(
            logo.bind(Uuid::now_v7())
                .bind(fixture.company)
                .bind(Uuid::now_v7())
                .bind("image/webp")
                .execute(&fixture.pool)
                .await
        ),
        "logos_media_type_check"
    );
    sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at)
         VALUES ($1, $2, $1, 'image/png', 10, 10, 100, decode(repeat('ab', 32), 'hex'), $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(fixture.company)
    .execute(&fixture.pool)
    .await
    .unwrap();

    for statement in [
        "UPDATE printable_forms.issued_forms SET search_text = 'x' WHERE template_id = $1",
        "DELETE FROM printable_forms.issued_forms WHERE template_id = $1",
        "UPDATE printable_forms.logos SET width_px = 20 WHERE id IS NOT NULL OR $1 IS NULL",
        "DELETE FROM printable_forms.logos WHERE id IS NOT NULL OR $1 IS NULL",
    ] {
        assert_eq!(
            fixture.run(statement, template).await,
            "restricted",
            "{statement}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_counter_only_moves_to_the_next_number(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    let insert = |last: i64| {
        sqlx::query(
            "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
             VALUES ($1, $2, $3)",
        )
        .bind(fixture.company)
        .bind(template)
        .bind(last)
    };
    assert_eq!(
        outcome(insert(0).execute(&fixture.pool).await),
        "form_counters_last_number_check"
    );
    assert_eq!(outcome(insert(1).execute(&fixture.pool).await), "accepted");

    let cases = [
        (
            "UPDATE printable_forms.form_counters SET last_number = last_number + 2 WHERE template_id = $1",
            "restricted",
        ),
        (
            "UPDATE printable_forms.form_counters SET last_number = last_number + 1 WHERE template_id = $1",
            "accepted",
        ),
        (
            "DELETE FROM printable_forms.form_counters WHERE template_id = $1",
            "restricted",
        ),
    ];
    for (statement, expected) in cases {
        assert_eq!(
            fixture.run(statement, template).await,
            expected,
            "{statement}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn every_table_refuses_truncate(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    for table in TABLES {
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            "TRUNCATE printable_forms.{table} CASCADE"
        )))
        .execute(&fixture.pool)
        .await;
        assert_eq!(outcome(result), "restricted", "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_inbox_records_each_event_once_per_subscriber(pool: PgPool) {
    crate::migrate(&pool).await.unwrap();
    let event = Uuid::now_v7();
    let record = |subscriber: &'static str| {
        sqlx::query("INSERT INTO printable_forms.inbox (event_id, subscriber) VALUES ($1, $2)")
            .bind(event)
            .bind(subscriber)
    };

    assert_eq!(
        outcome(record("company_purged").execute(&pool).await),
        "accepted"
    );
    assert_eq!(outcome(record("other").execute(&pool).await), "accepted");
    assert_eq!(
        outcome(record("company_purged").execute(&pool).await),
        "inbox_pkey"
    );
    let stamped: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM printable_forms.inbox WHERE processed_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stamped, 2);
}

#[sqlx::test(migrations = false)]
async fn an_issued_form_has_at_least_one_page(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "published", document("none"))
        .await;

    assert_eq!(
        fixture
            .issue_with_pages(template, 1, "document", Some("none"), false, 1, 0)
            .await,
        "issued_forms_page_count_check"
    );
    assert_eq!(
        fixture
            .issue_with_pages(template, 1, "document", Some("none"), false, 1, 10)
            .await,
        "accepted"
    );
    let missing = sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size,
            request_id, issued_by, issued_at)
         VALUES ($1, $2, $3, 1, 'document', 'none', 2, 'Contrato', '{}', '', $1,
                 decode(repeat('ab', 32), 'hex'), 10, $1, $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(fixture.company)
    .bind(template)
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(missing), "database error Some(\"23502\")");
}
