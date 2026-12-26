use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::typeset::Typesetter;
use sqlx::PgPool;
use uuid::Uuid;

use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use super::template_repository_tests::stored_hash;
use crate::application::ports::company_logo_source::FoundLogo;
use crate::application::ports::fakes::member_names::FakeMemberNames;
use crate::application::ports::fakes::pdf_store::FakePdfStore;
use crate::application::repositories::template_repository::{Publication, TemplateRepository};
use crate::application::usecases::image::testing::{Library, company_logo, printed};
use crate::application::usecases::issue::IssueSources;
use crate::application::usecases::issue::create::{IssueDocumentRequest, IssueDocumentUseCase};
use crate::application::usecases::issue::testing::{World, issuing};
use crate::application::usecases::template::testing::company;
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};
use crate::enterprise::services::fixtures::{ac_71, ac_72, paragraph, t, with_company_logo};
use crate::enterprise::value_objects::document_definition::{
    BodyBlock, DataSource, DocumentDefinition,
};
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::infra::clock::SystemClock;
use crate::infra::fonts::TypesetFontCoverage;
use crate::infra::render::document::DocumentRenderer;

struct Harness {
    pool: PgPool,
    templates: Arc<PgTemplateRepository>,
    pdfs: Arc<FakePdfStore>,
    issue: IssueDocumentUseCase,
    library: Library,
}

fn typesetter() -> Typesetter {
    Typesetter::new(1)
        .unwrap()
        .with_compile_cap(Duration::from_secs(120))
}

async fn harness(pool: PgPool) -> Harness {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    let world = World::new();
    let templates = Arc::new(PgTemplateRepository::new(pool.clone(), true));
    let pdfs = Arc::new(FakePdfStore::default());
    Harness {
        issue: IssueDocumentUseCase::new(
            IssueSources {
                templates: templates.clone(),
                companies: world.prints.clone(),
                partners: world.prints.clone(),
                contracts: world.prints.clone(),
                fonts: Arc::new(TypesetFontCoverage),
                images: world.library.document_images(),
            },
            Arc::new(PgIssuedFormRepository::new(pool.clone())),
            Arc::new(DocumentRenderer::new(typesetter())),
            pdfs.clone(),
            Arc::new(SystemClock),
            Arc::new(FakeMemberNames::default()),
        ),
        pool,
        templates,
        pdfs,
        library: world.library,
    }
}

impl Harness {
    async fn publish(&self, name: &str, definition: DocumentDefinition) -> Uuid {
        let template = Template::new(
            company(),
            TemplateKind::Document,
            TemplateName::new(name).unwrap(),
            None,
            Uuid::nil(),
            Utc::now(),
        );
        let audit = ActionPerformed::new(
            &Actor::system(None, company()),
            "test",
            "template",
            template.id(),
        );
        let draft = TemplateVersion::draft(1, definition, Uuid::nil(), Utc::now());
        self.templates
            .create(&template, &draft, &audit)
            .await
            .unwrap();
        let publication = Publication {
            number: 1,
            expected_row_version: 1,
            expected_hash: stored_hash(&self.templates, company(), template.id()).await,
            layout_revision: LayoutRevision::of(&draft.definition).number(),
            published_by: Uuid::nil(),
            published_at: Utc::now(),
        };
        self.templates
            .publish(company(), template.id(), &publication, &audit)
            .await
            .unwrap();
        template.id()
    }

    async fn issue(&self, template_id: Uuid, record_id: u128, free_values: Value) -> Uuid {
        self.issue
            .handle(
                &issuing(&["partner:read", "contract:read"]),
                IssueDocumentRequest {
                    request_id: Uuid::now_v7(),
                    template_id,
                    template_version: 1,
                    record_id: Some(Uuid::from_u128(record_id)),
                    free_values,
                },
            )
            .await
            .unwrap()
            .data
            .id
    }

    async fn check_until(&self, until: DateTime<Utc>, files: bool) -> (bool, Vec<String>) {
        let mut lines = Vec::new();
        let ports = files.then(|| crate::CheckPorts {
            pdfs: self.pdfs.clone(),
            company_logos: self.library.logos.clone(),
            file_storage: self.library.storage.clone(),
        });
        let ok = crate::check_published_templates(
            self.pool.clone(),
            typesetter(),
            ports,
            until,
            &mut |line| lines.push(line),
        )
        .await
        .unwrap();
        assert_eq!(
            ok,
            lines.last().unwrap().starts_with("end ok "),
            "{lines:?}"
        );
        (ok, lines)
    }

    async fn check(&self) -> (bool, Vec<String>) {
        self.check_until(Utc::now(), true).await
    }

    async fn copy_issued(&self, id: Uuid, changes: &str) {
        let copied = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO printable_forms.issued_forms
             SELECT (jsonb_populate_record(f, jsonb_build_object(
               'id', gen_random_uuid(), 'request_id', gen_random_uuid(), 'number', f.number + 1
             ) || {changes})).*
             FROM printable_forms.issued_forms f WHERE f.id = $1"
        )))
        .bind(id)
        .execute(&self.pool)
        .await
        .unwrap();
        assert_eq!(copied.rows_affected(), 1);
    }
}

fn ficha() -> Value {
    json!({
        "f_produtox": "Soja", "f_qtdsacas": "350.5", "f_precosca": 11850,
        "f_dataentr": "2026-12-22", "f_formapag": "À vista",
        "f_observac": "Primeira linha\nSegunda linha"
    })
}

fn line<'a>(lines: &'a [String], start: &str) -> &'a str {
    lines.iter().find(|line| line.starts_with(start)).unwrap()
}

#[sqlx::test(migrations = false)]
async fn prints_every_version_twice_and_finds_every_issued_document_equal(pool: PgPool) {
    let harness = harness(pool).await;
    let contract = harness
        .publish("Contrato", ac_71(DataSource::PurchaseContract))
        .await;
    let form = harness.publish("Ficha", ac_72()).await;
    harness.issue(contract, 4, json!({})).await;
    harness.issue(form, 0x3A, ficha()).await;
    harness
        .issue(
            form,
            0x3A,
            json!({ "f_produtox": "Milho", "f_qtdsacas": "1" }),
        )
        .await;

    let (ok, lines) = harness.check().await;

    assert!(ok);
    assert_eq!(lines.len(), 9);
    for (index, (template, case)) in [
        (contract, "filled"),
        (contract, "blank"),
        (form, "filled"),
        (form, "blank"),
    ]
    .into_iter()
    .enumerate()
    {
        let words: Vec<&str> = lines[index].split(' ').collect();
        assert_eq!(
            words[..6],
            ["version", &template.to_string(), "1", case, "1", "1"]
        );
        assert_eq!((words[6].len(), words[7].len()), (64, 64));
    }
    assert!(lines[4].starts_with("versions 2 "));
    assert!(lines[5].starts_with("issued 3 "));
    assert_eq!(
        lines[6..],
        ["rerender 3 3 0 0", "files 3 0 0", "end ok 2 3"]
    );
    assert_eq!(harness.check().await.1, lines);

    let (ok, skipped) = harness.check_until(Utc::now(), false).await;
    assert!(ok);
    assert_eq!(skipped[7], "files skipped");
    assert_eq!(skipped[..7], lines[..7]);
}

#[sqlx::test(migrations = false)]
async fn a_designed_version_is_checked_with_its_own_layout(pool: PgPool) {
    let harness = harness(pool).await;
    let form = harness.publish("Ficha", ac_72().into_designed()).await;
    harness.issue(form, 0x3A, ficha()).await;

    let (ok, lines) = harness.check().await;

    assert!(ok, "{lines:?}");
    for (index, case) in ["filled", "blank"].into_iter().enumerate() {
        assert!(lines[index].starts_with(&format!("version {form} 1 {case} 2 1 ")));
    }
    assert_eq!(
        lines[4..],
        ["rerender 1 1 0 0", "files 1 0 0", "end ok 1 1"]
    );
}

#[sqlx::test(migrations = false)]
async fn leaves_out_what_came_after_the_moment(pool: PgPool) {
    let harness = harness(pool).await;
    let form = harness.publish("Ficha", ac_72()).await;
    harness.issue(form, 0x3A, ficha()).await;

    let (ok, lines) = harness
        .check_until(Utc::now() - TimeDelta::minutes(5), true)
        .await;

    assert!(ok);
    assert!(lines[0].starts_with("versions 0 "));
    assert!(lines[1].starts_with("issued 0 "));
    assert_eq!(
        lines[2..],
        ["rerender 0 0 0 0", "files 0 0 0", "end ok 0 0"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_version_that_cannot_be_read_is_an_error_and_the_check_goes_on(pool: PgPool) {
    let harness = harness(pool.clone()).await;
    let broken = harness.publish("Antiga", ac_72()).await;
    let fine = harness.publish("Ficha", ac_72()).await;
    for (number, revision, definition) in [
        (2, 1, json!({ "format": 99, "kind": "document" })),
        (3, 2, json!({ "format": 1, "kind": "document" })),
    ] {
        sqlx::query(
            "INSERT INTO printable_forms.template_versions
               (company_id, template_id, number, kind, status, definition, layout_revision,
                published_at, published_by, row_version, updated_at, updated_by)
             VALUES ($1, $2, $3, 'document', 'published', $4, $5, now(), $1, 1, now(), $1)",
        )
        .bind(company())
        .bind(broken)
        .bind(number)
        .bind(definition)
        .bind(revision)
        .execute(&pool)
        .await
        .unwrap();
    }

    let (ok, lines) = harness.check().await;

    assert!(!ok);
    assert_eq!(lines[2], format!("version {broken} 2 ERROR"));
    assert_eq!(lines[3], format!("version {broken} 3 ERROR"));
    assert!(lines[4].starts_with(&format!("version {fine} 1 filled 1 1 ")));
}

#[sqlx::test(migrations = false)]
async fn a_missing_or_a_changed_file_fails(pool: PgPool) {
    let harness = harness(pool).await;
    let form = harness.publish("Ficha", ac_72()).await;
    harness.issue(form, 0x3A, ficha()).await;
    harness.issue(form, 0x3A, ficha()).await;
    let keys = harness.pdfs.keys();
    harness
        .pdfs
        .objects
        .lock()
        .unwrap()
        .insert(keys[0].clone(), b"%PDF-1.7".to_vec());
    let (ok, lines) = harness.check().await;
    assert!(!ok);
    assert_eq!(line(&lines, "files"), "files 2 0 1");

    harness.pdfs.objects.lock().unwrap().remove(&keys[0]);
    let (ok, lines) = harness.check().await;
    assert!(!ok);
    assert_eq!(line(&lines, "files"), "files 2 1 0");
    assert_eq!(line(&lines, "rerender"), "rerender 2 2 0 0");
}

#[sqlx::test(migrations = false)]
async fn a_document_with_other_bytes_fails(pool: PgPool) {
    let harness = harness(pool).await;
    let form = harness.publish("Ficha", ac_72()).await;
    let id = harness.issue(form, 0x3A, ficha()).await;
    harness.copy_issued(id, "'{}'").await;

    let (ok, lines) = harness.check_until(Utc::now(), false).await;

    assert!(!ok);
    assert_eq!(line(&lines, "rerender"), "rerender 2 1 1 0");
}

#[sqlx::test(migrations = false)]
async fn a_snapshot_without_a_text_the_version_prints_is_not_checked(pool: PgPool) {
    let harness = harness(pool).await;
    let form = harness.publish("Ficha", ac_72()).await;
    let id = harness.issue(form, 0x3A, ficha()).await;
    harness
        .copy_issued(
            id,
            "jsonb_build_object('field_values', f.field_values #- '{variables,partner.name}')",
        )
        .await;

    let (ok, lines) = harness.check_until(Utc::now(), false).await;

    assert!(ok);
    assert_eq!(line(&lines, "rerender"), "rerender 2 1 0 1");
}

#[sqlx::test(migrations = false)]
async fn a_check_that_compared_no_document_fails(pool: PgPool) {
    let harness = harness(pool.clone()).await;
    let form = harness.publish("Ficha", ac_72()).await;
    let id = harness.issue(form, 0x3A, ficha()).await;
    harness
        .copy_issued(id, "jsonb_build_object('field_values', '{}'::jsonb)")
        .await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('printable_forms.purging_company', $1 || ':' || txid_current(), true)",
    )
    .bind(company().to_string())
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("DELETE FROM printable_forms.issued_forms WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let (ok, lines) = harness.check_until(Utc::now(), false).await;

    assert!(!ok);
    assert_eq!(line(&lines, "rerender"), "rerender 1 0 0 1");
}

#[sqlx::test(migrations = false)]
async fn a_version_too_long_with_these_values_is_not_an_error(pool: PgPool) {
    let harness = harness(pool).await;
    let blocks = |count: usize, text: &str| DocumentDefinition {
        body: (0..count)
            .map(|_| paragraph(vec![t(text)]))
            .collect::<Vec<BodyBlock>>(),
        ..DocumentDefinition::empty()
    };
    let long = harness.publish("Longo", blocks(600, "Linha")).await;
    let cut = harness.publish("Cortado", blocks(800, "Linha")).await;

    let (ok, lines) = harness.check().await;

    assert!(ok);
    let pages = |id: Uuid| -> usize {
        line(&lines, &format!("version {id} 1 filled 1 "))
            .split(' ')
            .nth(5)
            .unwrap()
            .parse()
            .unwrap()
    };
    assert!(pages(long) > 10);
    assert_eq!(pages(cut), 0);
}

#[sqlx::test(migrations = false)]
async fn a_document_is_compared_only_with_the_company_logo_it_printed(pool: PgPool) {
    let harness = harness(pool).await;
    let logo = async |width| {
        let made = printed(width, 60, ImagePurpose::Logo).await;
        harness.library.logos.set(company(), company_logo(&made));
    };
    logo(90).await;
    let form = harness.publish("Ficha", with_company_logo()).await;
    harness.issue(form, 0x3A, ficha()).await;

    let (ok, lines) = harness.check().await;
    assert!(ok, "{lines:?}");
    assert!(lines.contains(&"rerender 1 1 0 0".to_string()), "{lines:?}");

    logo(120).await;
    let (_, lines) = harness.check().await;
    assert!(lines.contains(&"rerender 1 0 0 1".to_string()), "{lines:?}");

    harness.library.logos.set(company(), FoundLogo::WithoutFile);
    let (ok, lines) = harness.check().await;
    assert!(!ok);
    assert!(lines.iter().any(|line| line.contains("ERROR")), "{lines:?}");
}
