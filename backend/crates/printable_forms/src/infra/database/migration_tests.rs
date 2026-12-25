use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgQueryResult;
use uuid::Uuid;

const CREATE: i64 = 20261221120000;
const TEMPLATE_IMAGES: i64 = 20261224180000;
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

fn other_company(fixture: &Fixture) -> Fixture {
    Fixture {
        pool: fixture.pool.clone(),
        company: Uuid::now_v7(),
    }
}

async fn published_document(fixture: &Fixture, name: &str, source: &str) -> Uuid {
    let template = fixture.template("document", name, false).await.unwrap();
    assert_eq!(
        fixture
            .version(template, 1, "document", "published", document(source))
            .await,
        "accepted"
    );
    template
}

#[sqlx::test(migrations = false)]
async fn the_same_template_name_is_free_in_another_company(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    assert!(
        fixture
            .template("document", "Contrato", false)
            .await
            .is_ok()
    );
    assert!(other.template("document", "Contrato", false).await.is_ok());
    assert_eq!(
        fixture.template("document", "contrato", false).await,
        Err("templates_name_key".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn no_row_reaches_another_companys_template_version_or_issued_form(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    let template = published_document(&fixture, "Contrato", "none").await;

    assert_eq!(
        other
            .version(template, 2, "document", "draft", document("none"))
            .await,
        "template_versions_template_fkey"
    );
    let issued = other
        .issue(template, 1, "document", Some("none"), false, 1)
        .await;
    assert!(
        [
            "issued_forms_template_fkey",
            "issued_forms_version_fkey",
            "issued_forms_kind_fkey"
        ]
        .contains(&issued.as_str()),
        "{issued}"
    );
    let copy = sqlx::query(
        "INSERT INTO printable_forms.templates
           (id, company_id, kind, name, name_key, copied_from_id, created_by, created_at)
         VALUES ($1, $2, 'document', 'Cópia', 'copia', $3, $4, now())",
    )
    .bind(Uuid::now_v7())
    .bind(other.company)
    .bind(template)
    .bind(Uuid::now_v7())
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(copy), "templates_copied_from_fkey");
    let counter = sqlx::query(
        "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
         VALUES ($1, $2, 1)",
    )
    .bind(other.company)
    .bind(template)
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(counter), "form_counters_template_fkey");
}

#[sqlx::test(migrations = false)]
async fn a_duplicated_from_reference_stays_inside_the_company(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    let template = published_document(&fixture, "Contrato", "none").await;
    let other_template = published_document(&other, "Contrato", "none").await;
    assert_eq!(
        fixture
            .issue(template, 1, "document", Some("none"), false, 1)
            .await,
        "accepted"
    );
    assert_eq!(
        other
            .issue(other_template, 1, "document", Some("none"), false, 1)
            .await,
        "accepted"
    );
    let from: Uuid =
        sqlx::query_scalar("SELECT id FROM printable_forms.issued_forms WHERE company_id = $1")
            .bind(fixture.company)
            .fetch_one(&fixture.pool)
            .await
            .unwrap();

    let insert = |company: Uuid, template: Uuid, number: i64, from: Uuid| {
        sqlx::query(
            "INSERT INTO printable_forms.issued_forms
               (id, company_id, template_id, template_version, kind, data_source, number,
                template_name, field_values, search_text, file_id, file_sha256, file_size,
                page_count, request_id, duplicated_from_id, issued_by, issued_at)
             VALUES ($1, $2, $3, 1, 'document', 'none', $4, 'Contrato', '{}', '', $1,
                     decode(repeat('ab', 32), 'hex'), 10, 1, $1, $5, $1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(template)
        .bind(number)
        .bind(from)
    };
    assert_eq!(
        outcome(
            insert(other.company, other_template, 2, from)
                .execute(&fixture.pool)
                .await
        ),
        "issued_forms_duplicated_from_fkey"
    );
    assert_eq!(
        outcome(
            insert(fixture.company, template, 2, Uuid::now_v7())
                .execute(&fixture.pool)
                .await
        ),
        "issued_forms_duplicated_from_fkey"
    );
    assert_eq!(
        outcome(
            insert(fixture.company, template, 2, from)
                .execute(&fixture.pool)
                .await
        ),
        "accepted"
    );
}

#[sqlx::test(migrations = false)]
async fn the_data_source_column_is_generated_from_the_definition_and_never_written(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "draft", document("partner"))
        .await;
    let read = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT data_source FROM printable_forms.template_versions WHERE template_id = $1",
        )
        .bind(template)
        .fetch_one(&fixture.pool)
        .await
        .unwrap()
    };
    assert_eq!(read().await.as_deref(), Some("partner"));

    assert_eq!(
        fixture
            .run(
                "UPDATE printable_forms.template_versions
                   SET definition = '{\"format\": 1, \"kind\": \"document\", \"data_source\": \"sale_contract\"}'
                 WHERE template_id = $1",
                template
            )
            .await,
        "accepted"
    );
    assert_eq!(read().await.as_deref(), Some("sale_contract"));
    assert_eq!(
        fixture
            .run(
                "UPDATE printable_forms.template_versions
                   SET definition = '{\"format\": 1, \"kind\": \"document\"}'
                 WHERE template_id = $1",
                template
            )
            .await,
        "accepted"
    );
    assert_eq!(read().await, None);

    for statement in [
        "UPDATE printable_forms.template_versions SET data_source = 'none' WHERE template_id = $1",
        "INSERT INTO printable_forms.template_versions
           (company_id, template_id, number, kind, status, definition, data_source, row_version,
            updated_at, updated_by)
         SELECT company_id, template_id, 9, kind, 'draft', definition, 'none', 1, now(), updated_by
           FROM printable_forms.template_versions WHERE template_id = $1",
    ] {
        let result = fixture.run(statement, template).await;
        assert!(
            result.starts_with("database error"),
            "{statement}: {result}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_draft_changes_its_content_but_never_its_key_or_its_template_kind(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "draft", document("none"))
        .await;
    let cases = [
        (
            "UPDATE printable_forms.template_versions SET company_id = gen_random_uuid()
               WHERE template_id = $1",
            "restricted",
        ),
        (
            "UPDATE printable_forms.template_versions SET template_id = gen_random_uuid()
               WHERE template_id = $1",
            "restricted",
        ),
        (
            "UPDATE printable_forms.template_versions SET kind = 'form' WHERE template_id = $1",
            "template_versions_definition_check",
        ),
        (
            "UPDATE printable_forms.template_versions
               SET kind = 'form', definition = '{\"format\": 1, \"kind\": \"form\"}'
             WHERE template_id = $1",
            "template_versions_kind_fkey",
        ),
        (
            "UPDATE printable_forms.template_versions SET definition = '{\"format\": 1}'
               WHERE template_id = $1",
            "template_versions_definition_check",
        ),
        (
            "UPDATE printable_forms.template_versions
               SET row_version = row_version + 1, updated_at = now() WHERE template_id = $1",
            "accepted",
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
async fn a_published_version_refuses_every_update_and_a_flip_back_to_draft(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = published_document(&fixture, "Contrato", "none").await;
    for statement in [
        "UPDATE printable_forms.template_versions SET row_version = row_version + 1
           WHERE template_id = $1",
        "UPDATE printable_forms.template_versions
           SET status = 'draft', layout_revision = NULL, published_at = NULL, published_by = NULL
         WHERE template_id = $1",
        "UPDATE printable_forms.template_versions SET updated_at = now() WHERE template_id = $1",
    ] {
        assert_eq!(
            fixture.run(statement, template).await,
            "restricted",
            "{statement}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_counter_keeps_its_key_and_never_goes_back_or_stays(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = published_document(&fixture, "Contrato", "none").await;
    let other_template = published_document(&fixture, "Outro", "none").await;
    sqlx::query(
        "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
         VALUES ($1, $2, 5)",
    )
    .bind(fixture.company)
    .bind(template)
    .execute(&fixture.pool)
    .await
    .unwrap();
    for statement in [
        "UPDATE printable_forms.form_counters SET last_number = last_number - 1 WHERE template_id = $1",
        "UPDATE printable_forms.form_counters SET last_number = last_number WHERE template_id = $1",
        "UPDATE printable_forms.form_counters SET last_number = 1 WHERE template_id = $1",
        "UPDATE printable_forms.form_counters SET company_id = gen_random_uuid(),
           last_number = last_number + 1 WHERE template_id = $1",
    ] {
        assert_eq!(
            fixture.run(statement, template).await,
            "restricted",
            "{statement}"
        );
    }
    let moved = sqlx::query(
        "UPDATE printable_forms.form_counters SET template_id = $2, last_number = last_number + 1
         WHERE template_id = $1",
    )
    .bind(template)
    .bind(other_template)
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(moved), "restricted");
    assert_eq!(
        fixture
            .run(
                "UPDATE printable_forms.form_counters SET last_number = last_number + 1
                   WHERE template_id = $1",
                template
            )
            .await,
        "accepted"
    );
}

const ISSUE_WITH: &str = "INSERT INTO printable_forms.issued_forms
       (id, company_id, template_id, template_version, template_version_status, kind, data_source,
        number, template_name, field_values, search_text, file_id, file_sha256, file_size,
        page_count, logo_sha256, request_id, issued_by, issued_at)
     VALUES ($1, $2, $3, 1, {status}, 'document', 'none', 1, {name}, {values}, '', $1,
             {sha}, {size}, 1, {logo}, gen_random_uuid(), $1, now())";

#[sqlx::test(migrations = false)]
async fn an_issued_form_refuses_a_blank_name_a_bad_hash_a_bad_size_and_non_object_values(
    pool: PgPool,
) {
    let fixture = Fixture::new(pool).await;
    let template = published_document(&fixture, "Contrato", "none").await;
    let good = [
        ("status", "'published'"),
        ("name", "'Contrato'"),
        ("values", "'{}'"),
        ("sha", "decode(repeat('ab', 32), 'hex')"),
        ("size", "10"),
        ("logo", "NULL"),
    ];
    let cases = [
        ("name", "'   '", "issued_forms_template_name_check"),
        ("values", "'[]'", "issued_forms_field_values_check"),
        ("values", "'\"text\"'", "issued_forms_field_values_check"),
        (
            "sha",
            "decode(repeat('ab', 31), 'hex')",
            "issued_forms_file_sha256_check",
        ),
        (
            "sha",
            "decode(repeat('ab', 33), 'hex')",
            "issued_forms_file_sha256_check",
        ),
        ("size", "0", "issued_forms_file_size_check"),
        (
            "logo",
            "decode(repeat('ab', 31), 'hex')",
            "issued_forms_logo_sha256_check",
        ),
        (
            "status",
            "'draft'",
            "issued_forms_template_version_status_check",
        ),
        ("logo", "decode(repeat('cd', 32), 'hex')", "accepted"),
    ];
    for (piece, value, expected) in cases {
        let mut statement = ISSUE_WITH.to_string();
        for (name, default) in good {
            let chosen = if name == piece { value } else { default };
            statement = statement.replace(&format!("{{{name}}}"), chosen);
        }
        let result = outcome(
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(Uuid::now_v7())
                .bind(fixture.company)
                .bind(template)
                .execute(&fixture.pool)
                .await,
        );
        assert_eq!(result, expected, "{piece} = {value}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_issued_form_refuses_a_repeated_request_id_within_the_company_only(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    let template = published_document(&fixture, "Contrato", "none").await;
    let other_template = published_document(&other, "Contrato", "none").await;
    let request = Uuid::now_v7();
    let insert = |company: Uuid, template: Uuid, number: i64| {
        sqlx::query(
            "INSERT INTO printable_forms.issued_forms
               (id, company_id, template_id, template_version, kind, data_source, number,
                template_name, field_values, search_text, file_id, file_sha256, file_size,
                page_count, request_id, issued_by, issued_at)
             VALUES ($1, $2, $3, 1, 'document', 'none', $4, 'Contrato', '{}', '', $1,
                     decode(repeat('ab', 32), 'hex'), 10, 1, $5, $1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(template)
        .bind(number)
        .bind(request)
    };
    assert_eq!(
        outcome(
            insert(fixture.company, template, 1)
                .execute(&fixture.pool)
                .await
        ),
        "accepted"
    );
    assert_eq!(
        outcome(
            insert(fixture.company, template, 2)
                .execute(&fixture.pool)
                .await
        ),
        "issued_forms_request_key"
    );
    assert_eq!(
        outcome(
            insert(other.company, other_template, 1)
                .execute(&fixture.pool)
                .await
        ),
        "accepted"
    );
}

#[sqlx::test(migrations = false)]
async fn a_logo_refuses_an_empty_file_and_a_short_hash(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let insert = |size: i32, bytes: i32| {
        sqlx::query(
            "INSERT INTO printable_forms.logos
               (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $1, 'image/jpeg', 10, 10, $3, decode(repeat('ab', $4), 'hex'), $1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(fixture.company)
        .bind(size)
        .bind(bytes)
    };
    assert_eq!(
        outcome(insert(0, 32).execute(&fixture.pool).await),
        "logos_size_bytes_check"
    );
    assert_eq!(
        outcome(insert(10, 16).execute(&fixture.pool).await),
        "logos_sha256_check"
    );
    assert_eq!(
        outcome(insert(10, 32).execute(&fixture.pool).await),
        "accepted"
    );
}

async fn purge_transaction(
    fixture: &Fixture,
    company: Uuid,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut transaction = fixture.pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current()::text, true)",
    )
    .bind(company.to_string())
    .execute(&mut *transaction)
    .await
    .unwrap();
    transaction
}

async fn seed_every_table(fixture: &Fixture) -> Uuid {
    let template = published_document(fixture, "Contrato", "none").await;
    assert_eq!(
        fixture
            .issue(template, 1, "document", Some("none"), false, 1)
            .await,
        "accepted"
    );
    sqlx::query(
        "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
         VALUES ($1, $2, 1)",
    )
    .bind(fixture.company)
    .bind(template)
    .execute(&fixture.pool)
    .await
    .unwrap();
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
    template
}

async fn counts(pool: &PgPool, company: Uuid) -> Vec<i64> {
    let mut found = Vec::new();
    for table in TABLES {
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM printable_forms.{table} WHERE company_id = $1"
        )))
        .bind(company)
        .fetch_one(pool)
        .await
        .unwrap();
        found.push(count);
    }
    found
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_every_table_in_order_and_touches_nothing_else(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    seed_every_table(&fixture).await;
    seed_every_table(&other).await;
    assert_eq!(
        counts(&fixture.pool, fixture.company).await,
        [1, 1, 1, 1, 1]
    );

    let mut transaction = purge_transaction(&fixture, fixture.company).await;
    for table in [
        "issued_forms",
        "form_counters",
        "template_versions",
        "templates",
        "logos",
    ] {
        let deleted = sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM printable_forms.{table} WHERE company_id = $1"
        )))
        .bind(fixture.company)
        .execute(&mut *transaction)
        .await
        .unwrap();
        assert_eq!(deleted.rows_affected(), 1, "{table}");
    }
    transaction.commit().await.unwrap();

    assert_eq!(
        counts(&fixture.pool, fixture.company).await,
        [0, 0, 0, 0, 0]
    );
    assert_eq!(counts(&fixture.pool, other.company).await, [1, 1, 1, 1, 1]);
}

#[sqlx::test(migrations = false)]
async fn the_purge_of_one_company_cannot_delete_the_rows_of_another(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    seed_every_table(&fixture).await;

    for table in [
        "issued_forms",
        "form_counters",
        "template_versions",
        "logos",
    ] {
        let mut transaction = purge_transaction(&fixture, other.company).await;
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM printable_forms.{table} WHERE company_id = $1"
        )))
        .bind(fixture.company)
        .execute(&mut *transaction)
        .await;
        assert_eq!(outcome(result), "restricted", "{table}");
    }
    assert_eq!(
        counts(&fixture.pool, fixture.company).await,
        [1, 1, 1, 1, 1]
    );
}

#[sqlx::test(migrations = false)]
async fn the_purge_never_opens_an_update_of_issued_forms_logos_or_published_versions(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = seed_every_table(&fixture).await;
    for statement in [
        "UPDATE printable_forms.issued_forms SET search_text = 'x' WHERE template_id = $1",
        "UPDATE printable_forms.logos SET width_px = 20 WHERE company_id = (SELECT company_id FROM printable_forms.templates WHERE id = $1)",
        "UPDATE printable_forms.template_versions SET row_version = row_version + 1 WHERE template_id = $1",
        "UPDATE printable_forms.form_counters SET last_number = last_number + 2 WHERE template_id = $1",
        "UPDATE printable_forms.templates SET kind = 'form' WHERE id = $1",
    ] {
        let mut transaction = purge_transaction(&fixture, fixture.company).await;
        let result = outcome(
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(template)
                .execute(&mut *transaction)
                .await,
        );
        assert_eq!(result, "restricted", "{statement}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_issued_form_blocks_deleting_its_template_and_its_published_version(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = seed_every_table(&fixture).await;
    let version = fixture
        .run(
            "DELETE FROM printable_forms.template_versions WHERE template_id = $1",
            template,
        )
        .await;
    assert_eq!(version, "restricted");
    let template_delete = fixture
        .run(
            "DELETE FROM printable_forms.templates WHERE id = $1",
            template,
        )
        .await;
    assert!(
        template_delete == "template_versions_template_fkey"
            || template_delete.starts_with("form_counters")
            || template_delete.starts_with("issued_forms")
            || template_delete.starts_with("template_versions"),
        "{template_delete}"
    );
}

#[sqlx::test(migrations = false)]
async fn only_the_indexes_of_the_adr_exist_and_the_partial_ones_are_partial(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes
          WHERE schemaname = 'printable_forms'
            AND indexname NOT IN (SELECT conname FROM pg_constraint
                                   WHERE connamespace = 'printable_forms'::regnamespace)
          ORDER BY indexname",
    )
    .fetch_all(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(
        names,
        [
            "issued_forms_duplicated_from_idx",
            "issued_forms_list_idx",
            "issued_forms_number_idx",
            "issued_forms_template_list_idx",
            "logos_list_idx",
            "template_versions_draft_key",
            "templates_copied_from_idx",
            "templates_list_idx",
            "templates_name_key",
        ]
    );
    for (index, predicate) in [
        ("templates_name_key", "archived_at IS NULL"),
        ("templates_copied_from_idx", "copied_from_id IS NOT NULL"),
        ("template_versions_draft_key", "status = 'draft'"),
        (
            "issued_forms_duplicated_from_idx",
            "duplicated_from_id IS NOT NULL",
        ),
    ] {
        let definition: String =
            sqlx::query_scalar("SELECT indexdef FROM pg_indexes WHERE indexname = $1")
                .bind(index)
                .fetch_one(&fixture.pool)
                .await
                .unwrap();
        assert!(definition.contains(predicate), "{index}: {definition}");
    }
}

#[sqlx::test(migrations = false)]
async fn every_table_carries_the_company_in_a_not_null_column(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    for table in TABLES {
        let nullable: String = sqlx::query_scalar(
            "SELECT is_nullable FROM information_schema.columns
              WHERE table_schema = 'printable_forms' AND table_name = $1 AND column_name = 'company_id'",
        )
        .bind(table)
        .fetch_one(&fixture.pool)
        .await
        .unwrap();
        assert_eq!(nullable, "NO", "{table}");
    }
}

#[test]
fn the_migration_sets_a_lock_timeout_and_ships_a_down_file() {
    let up = include_str!("../../../migrations/20261221120000_create_printable_forms.up.sql");
    let down = include_str!("../../../migrations/20261221120000_create_printable_forms.down.sql");
    assert!(up.starts_with("SET LOCAL lock_timeout = '5s';"));
    for table in TABLES {
        assert!(
            down.contains(&format!("printable_forms.{table}")),
            "{table}"
        );
    }
    assert!(down.contains("printable_forms.forbid_change()"));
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

#[sqlx::test(migrations = false)]
async fn the_inbox_key_is_event_and_subscriber_and_it_has_no_company(pool: PgPool) {
    crate::migrate(&pool).await.unwrap();
    let key: Vec<String> = sqlx::query_scalar(
        "SELECT a.attname FROM pg_index i
           JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY (i.indkey)
          WHERE i.indrelid = 'printable_forms.inbox'::regclass AND i.indisprimary
          ORDER BY array_position(i.indkey::int2[], a.attnum)",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(key, ["event_id", "subscriber"]);
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name FROM information_schema.columns
          WHERE table_schema = 'printable_forms' AND table_name = 'inbox'
          ORDER BY ordinal_position",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(columns, ["event_id", "subscriber", "processed_at"]);
}

#[sqlx::test(migrations = false)]
async fn the_inbox_refuses_missing_values_and_the_same_event_for_other_subscribers_is_free(
    pool: PgPool,
) {
    crate::migrate(&pool).await.unwrap();
    let event = Uuid::now_v7();
    for statement in [
        "INSERT INTO printable_forms.inbox (event_id, subscriber) VALUES (NULL, 'a')",
        "INSERT INTO printable_forms.inbox (event_id, subscriber) VALUES (gen_random_uuid(), NULL)",
    ] {
        let result = sqlx::query(statement).execute(&pool).await;
        assert_eq!(
            outcome(result),
            "database error Some(\"23502\")",
            "{statement}"
        );
    }
    for subscriber in ["a", "b"] {
        let result =
            sqlx::query("INSERT INTO printable_forms.inbox (event_id, subscriber) VALUES ($1, $2)")
                .bind(event)
                .bind(subscriber)
                .execute(&pool)
                .await;
        assert_eq!(outcome(result), "accepted");
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_leaves_the_inbox_untouched(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    seed_every_table(&fixture).await;
    sqlx::query(
        "INSERT INTO printable_forms.inbox (event_id, subscriber) VALUES ($1, 'company_purged')",
    )
    .bind(Uuid::now_v7())
    .execute(&fixture.pool)
    .await
    .unwrap();

    let mut transaction = purge_transaction(&fixture, fixture.company).await;
    for table in [
        "issued_forms",
        "form_counters",
        "template_versions",
        "templates",
        "logos",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM printable_forms.{table} WHERE company_id = $1"
        )))
        .bind(fixture.company)
        .execute(&mut *transaction)
        .await
        .unwrap();
    }
    transaction.commit().await.unwrap();

    assert_eq!(
        counts(&fixture.pool, fixture.company).await,
        [0, 0, 0, 0, 0]
    );
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.inbox")
        .fetch_one(&fixture.pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
}

#[sqlx::test(migrations = false)]
async fn the_page_count_boundaries_are_one_to_the_smallint_cap_and_never_null(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = published_document(&fixture, "Contrato", "none").await;
    for (number, pages, expected) in [
        (1, -1, "issued_forms_page_count_check"),
        (1, 0, "issued_forms_page_count_check"),
        (1, 1, "accepted"),
        (2, 2, "accepted"),
        (3, i16::MAX, "accepted"),
    ] {
        assert_eq!(
            fixture
                .issue_with_pages(template, 1, "document", Some("none"), false, number, pages)
                .await,
            expected,
            "{pages}"
        );
    }
    let null = sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size,
            page_count, request_id, issued_by, issued_at)
         VALUES ($1, $2, $3, 1, 'document', 'none', 9, 'Contrato', '{}', '', $1,
                 decode(repeat('ab', 32), 'hex'), 10, NULL, $1, $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(fixture.company)
    .bind(template)
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(null), "database error Some(\"23502\")");
    let over = sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size,
            page_count, request_id, issued_by, issued_at)
         VALUES ($1, $2, $3, 1, 'document', 'none', 10, 'Contrato', '{}', '', $1,
                 decode(repeat('ab', 32), 'hex'), 10, 32768, $1, $1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(fixture.company)
    .bind(template)
    .execute(&fixture.pool)
    .await;
    assert_eq!(outcome(over), "database error Some(\"22003\")");
}

async fn image(fixture: &Fixture) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at)
         VALUES ($1, $2, $1, 'image/png', 10, 10, 100, decode(repeat('ab', 32), 'hex'), $1, now())",
    )
    .bind(id)
    .bind(fixture.company)
    .execute(&fixture.pool)
    .await
    .unwrap();
    id
}

async fn image_exists(pool: &PgPool, image: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM printable_forms.logos WHERE id = $1)")
        .bind(image)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn delete_image(
    pool: &PgPool,
    isolation: &str,
    setting: &str,
    company: Uuid,
    image: Uuid,
) -> String {
    let mut transaction = pool.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SET TRANSACTION ISOLATION LEVEL {isolation}"
    )))
    .execute(&mut *transaction)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT set_config('printable_forms.deleting_logo', {setting}, true)"
    )))
    .bind(company.to_string())
    .bind(image.to_string())
    .execute(&mut *transaction)
    .await
    .unwrap();
    let result = outcome(
        sqlx::query("DELETE FROM printable_forms.logos WHERE id = $1")
            .bind(image)
            .execute(&mut *transaction)
            .await,
    );
    if result == "accepted" {
        transaction.commit().await.unwrap();
    }
    result
}

const DELETING: &str = "$1 || ':' || $2 || ':' || txid_current()::text";

fn with_logo(image: Uuid) -> Value {
    json!({
        "format": 2, "kind": "document", "data_source": "none",
        "header": { "logo": { "source": "template", "logo_id": image } }
    })
}

fn with_image_block(image: Uuid) -> Value {
    json!({
        "format": 2, "kind": "document", "data_source": "none",
        "body": [{ "type": "image", "image_id": image }]
    })
}

#[sqlx::test(migrations = false)]
async fn the_template_images_migration_keeps_every_row_and_goes_down_and_up(pool: PgPool) {
    let migrator = sqlx::migrate!();
    migrator.run_to(CREATE, &pool).await.unwrap();
    let fixture = Fixture {
        pool: pool.clone(),
        company: Uuid::now_v7(),
    };
    let template = seed_every_table(&fixture).await;
    let rows = |pool: PgPool| async move {
        let mut found: Vec<String> = Vec::new();
        for table in TABLES {
            found.extend(
                sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(format!(
                    "SELECT (to_jsonb(t) - 'name' - 'purpose' - 'edited_by_assistant')::text
                     FROM printable_forms.{table} t WHERE '{table}' IN ('logos', 'template_versions')
                     UNION ALL
                     SELECT to_jsonb(t)::text
                     FROM printable_forms.{table} t
                     WHERE '{table}' NOT IN ('logos', 'template_versions')"
                )))
                .fetch_all(&pool)
                .await
                .unwrap(),
            );
        }
        found
    };
    let before = rows(pool.clone()).await;
    assert_eq!(before.len(), 5);

    for _ in 0..2 {
        migrator.run(&pool).await.unwrap();
        assert_eq!(rows(pool.clone()).await, before);
        let added: (Option<String>, Option<String>, bool) = sqlx::query_as(
            "SELECT l.name, l.purpose, v.edited_by_assistant
             FROM printable_forms.logos l, printable_forms.template_versions v",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(added, (None, None, false));
        assert_eq!(
            fixture
                .run(
                    "UPDATE printable_forms.template_versions SET edited_by_assistant = true
                     WHERE template_id = $1",
                    template,
                )
                .await,
            "restricted"
        );

        migrator.undo(&pool, TEMPLATE_IMAGES - 1).await.unwrap();
        assert_eq!(rows(pool.clone()).await, before);
        let function: Option<String> =
            sqlx::query_scalar("SELECT to_regproc('printable_forms.image_in_use')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(function, None);
        assert_eq!(
            fixture
                .run(
                    "DELETE FROM printable_forms.logos WHERE $1 IS NOT NULL",
                    template
                )
                .await,
            "restricted"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn an_image_refuses_a_blank_name_and_an_unknown_purpose(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    for (name, purpose, expected) in [
        (None, None, "accepted"),
        (Some("Fachada"), Some("image"), "accepted"),
        (Some("Marca"), Some("logo"), "accepted"),
        (Some("  "), Some("image"), "logos_name_check"),
        (Some(""), Some("image"), "logos_name_check"),
        (Some("Fachada"), Some("photo"), "logos_purpose_check"),
    ] {
        let id = Uuid::now_v7();
        assert_eq!(
            outcome(
                sqlx::query(
                    "INSERT INTO printable_forms.logos
                       (id, company_id, file_id, media_type, width_px, height_px, size_bytes,
                        sha256, uploaded_by, uploaded_at, name, purpose)
                     VALUES ($1, $2, $1, 'image/png', 10, 10, 100,
                             decode(repeat('ab', 32), 'hex'), $1, now(), $3, $4)",
                )
                .bind(id)
                .bind(fixture.company)
                .bind(name)
                .bind(purpose)
                .execute(&fixture.pool)
                .await
            ),
            expected,
            "{name:?} {purpose:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn an_unused_image_is_deleted_only_with_its_own_setting_in_read_committed(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let unused = image(&fixture).await;
    let other = image(&fixture).await;
    let company = fixture.company;

    for (isolation, setting) in [
        ("READ COMMITTED", "left($1 || $2, 0)"),
        ("READ COMMITTED", "$1 || ':' || $2"),
        (
            "READ COMMITTED",
            "$1 || ':' || txid_current()::text || left($2, 0)",
        ),
        (
            "READ COMMITTED",
            "$1 || ':' || $2 || ':' || (txid_current() - 1)::text",
        ),
        ("REPEATABLE READ", DELETING),
        ("SERIALIZABLE", DELETING),
    ] {
        assert_eq!(
            delete_image(&fixture.pool, isolation, setting, company, unused).await,
            "restricted",
            "{isolation} {setting}"
        );
    }
    assert_eq!(
        delete_image(
            &fixture.pool,
            "READ COMMITTED",
            DELETING,
            Uuid::now_v7(),
            unused
        )
        .await,
        "restricted"
    );

    let mut transaction = fixture.pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('printable_forms.deleting_logo',
                           $1 || ':' || $2 || ':' || txid_current()::text, true)",
    )
    .bind(company.to_string())
    .bind(unused.to_string())
    .execute(&mut *transaction)
    .await
    .unwrap();
    assert_eq!(
        outcome(
            sqlx::query("DELETE FROM printable_forms.logos WHERE company_id = $1")
                .bind(company)
                .execute(&mut *transaction)
                .await
        ),
        "restricted"
    );
    drop(transaction);
    assert!(image_exists(&fixture.pool, unused).await);

    assert_eq!(
        delete_image(&fixture.pool, "READ COMMITTED", DELETING, company, unused).await,
        "accepted"
    );
    assert!(!image_exists(&fixture.pool, unused).await);
    assert!(image_exists(&fixture.pool, other).await);
}

#[sqlx::test(migrations = false)]
async fn the_deletion_setting_opens_no_update_and_no_other_table(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let template = seed_every_table(&fixture).await;
    let image = image(&fixture).await;
    let issued: Uuid = sqlx::query_scalar("SELECT id FROM printable_forms.issued_forms")
        .fetch_one(&fixture.pool)
        .await
        .unwrap();
    for statement in [
        "UPDATE printable_forms.logos SET name = 'x'",
        "TRUNCATE printable_forms.logos",
        "DELETE FROM printable_forms.issued_forms",
        "DELETE FROM printable_forms.template_versions",
    ] {
        for subject in [image, template, issued] {
            let mut transaction = fixture.pool.begin().await.unwrap();
            sqlx::query(
                "SELECT set_config('printable_forms.deleting_logo',
                                   $1 || ':' || $2 || ':' || txid_current()::text, true)",
            )
            .bind(fixture.company.to_string())
            .bind(subject.to_string())
            .execute(&mut *transaction)
            .await
            .unwrap();
            assert_eq!(
                outcome(sqlx::query(statement).execute(&mut *transaction).await),
                "restricted",
                "{statement}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn an_image_in_any_version_of_the_company_is_never_deleted(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let mut index = 0;
    for definition in [with_logo, with_image_block] {
        for status in ["draft", "published"] {
            for archived in [false, true] {
                index += 1;
                let used = image(&fixture).await;
                let template = fixture
                    .template("document", &format!("Modelo {index}"), archived)
                    .await
                    .unwrap();
                assert_eq!(
                    fixture
                        .version(template, 1, "document", status, definition(used))
                        .await,
                    "accepted"
                );
                assert_eq!(
                    delete_image(
                        &fixture.pool,
                        "READ COMMITTED",
                        DELETING,
                        fixture.company,
                        used
                    )
                    .await,
                    "restricted",
                    "{status} archived={archived}"
                );
                assert!(image_exists(&fixture.pool, used).await);
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn another_companys_version_does_not_hold_an_image(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let other = other_company(&fixture);
    let id = image(&fixture).await;
    let template = other.template("document", "Contrato", false).await.unwrap();
    other
        .version(template, 1, "document", "draft", with_logo(id))
        .await;
    for (company, expected) in [(fixture.company, false), (other.company, true)] {
        let used: bool = sqlx::query_scalar("SELECT printable_forms.image_in_use($1, $2)")
            .bind(company)
            .bind(id)
            .fetch_one(&fixture.pool)
            .await
            .unwrap();
        assert_eq!(used, expected);
    }
    assert_eq!(
        delete_image(
            &fixture.pool,
            "READ COMMITTED",
            DELETING,
            fixture.company,
            id
        )
        .await,
        "accepted"
    );
}

#[sqlx::test(migrations = false)]
async fn a_reference_committed_while_the_deletion_waits_is_seen(pool: PgPool) {
    let fixture = Fixture::new(pool).await;
    let id = image(&fixture).await;
    let template = fixture
        .template("document", "Contrato", false)
        .await
        .unwrap();
    fixture
        .version(template, 1, "document", "draft", document("none"))
        .await;

    let mut saving = fixture.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock_shared(1)")
        .execute(&mut *saving)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE printable_forms.template_versions SET definition = $2 WHERE template_id = $1",
    )
    .bind(template)
    .bind(with_logo(id))
    .execute(&mut *saving)
    .await
    .unwrap();

    let deleting_pool = fixture.pool.clone();
    let company = fixture.company;
    let deleting = tokio::spawn(async move {
        let mut transaction = deleting_pool.begin().await.unwrap();
        sqlx::query(
            "SELECT set_config('printable_forms.deleting_logo',
                               $1 || ':' || $2 || ':' || txid_current()::text, true)",
        )
        .bind(company.to_string())
        .bind(id.to_string())
        .execute(&mut *transaction)
        .await
        .unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(1)")
            .execute(&mut *transaction)
            .await
            .unwrap();
        outcome(
            sqlx::query("DELETE FROM printable_forms.logos WHERE id = $1")
                .bind(id)
                .execute(&mut *transaction)
                .await,
        )
    });
    loop {
        let waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_locks
                            WHERE locktype = 'advisory' AND NOT granted
                              AND database = (SELECT oid FROM pg_database
                                              WHERE datname = current_database()))",
        )
        .fetch_one(&fixture.pool)
        .await
        .unwrap();
        if waiting {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    saving.commit().await.unwrap();
    assert_eq!(deleting.await.unwrap(), "restricted");
    assert!(image_exists(&fixture.pool, id).await);
}

#[test]
fn the_template_images_migration_only_adds() {
    let create = include_str!("../../../migrations/20261221120000_create_printable_forms.up.sql");
    let up = include_str!("../../../migrations/20261224180000_add_template_images.up.sql");
    let down = include_str!("../../../migrations/20261224180000_add_template_images.down.sql");
    assert!(up.starts_with("SET LOCAL lock_timeout = '5s';"));
    for word in ["DROP ", "RENAME ", "ALTER COLUMN", "DISABLE"] {
        assert!(!up.contains(word), "{word}");
    }
    let guard = |source: &'static str| {
        let start = source.find("printable_forms.forbid_change()").unwrap();
        let end = start + source[start..].find("END $$;").unwrap();
        &source[start..end]
    };
    assert_eq!(guard(down), guard(create));
    let start = guard(up)
        .find("    IF TG_TABLE_NAME = 'logos' THEN")
        .unwrap();
    let end = start + guard(up)[start..].find("\n    END IF;\n").unwrap() + 13;
    assert_eq!(
        format!("{}{}", &guard(up)[..start], &guard(up)[end..]),
        guard(create)
    );
}
