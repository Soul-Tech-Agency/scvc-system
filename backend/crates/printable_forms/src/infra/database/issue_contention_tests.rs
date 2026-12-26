use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use super::template_repository_tests::stored_hash;
use crate::application::ports::fakes::clock::FakeClock;
use crate::application::ports::fakes::document_issuer::FakeDocumentIssuer;
use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
use crate::application::ports::fakes::pdf_store::FakePdfStore;
use crate::application::repositories::template_repository::{Publication, TemplateRepository};
use crate::application::usecases::issue::IssueSources;
use crate::application::usecases::issue::create::{IssueDocumentRequest, IssueDocumentUseCase};
use crate::application::usecases::issue::testing::{World, issuing, noon};
use crate::application::usecases::template::testing::company;
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};
use crate::enterprise::services::fixtures::ac_72;
use crate::enterprise::value_objects::template_kind::TemplateKind;

#[sqlx::test(migrations = false)]
async fn a_counter_held_by_another_issue_answers_render_busy_and_takes_no_number(pool: PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    let templates = Arc::new(PgTemplateRepository::new(pool.clone(), true));
    let template = Template::new(
        company(),
        TemplateKind::Document,
        TemplateName::new("Ficha").unwrap(),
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
    templates
        .create(
            &template,
            &TemplateVersion::draft(1, ac_72(), Uuid::nil(), Utc::now()),
            &audit,
        )
        .await
        .unwrap();
    templates
        .publish(
            company(),
            template.id(),
            &Publication {
                number: 1,
                expected_row_version: 1,
                expected_hash: stored_hash(&templates, company(), template.id()).await,
                layout_revision: 1,
                published_by: Uuid::nil(),
                published_at: Utc::now(),
            },
            &audit,
        )
        .await
        .unwrap();
    let world = World::new();
    let usecase = IssueDocumentUseCase::new(
        IssueSources {
            templates,
            companies: world.prints.clone(),
            partners: world.prints.clone(),
            contracts: world.prints.clone(),
            fonts: Arc::new(FakeFontCoverage::default()),
            images: world.library.document_images(),
        },
        Arc::new(PgIssuedFormRepository::new(pool.clone()).with_lock_timeout(200)),
        Arc::new(FakeDocumentIssuer::with_pages(1)),
        Arc::new(FakePdfStore::default()),
        Arc::new(FakeClock::at(noon())),
        Arc::new(crate::application::ports::fakes::member_names::FakeMemberNames::default()),
    );
    let request = || IssueDocumentRequest {
        request_id: Uuid::now_v7(),
        template_id: template.id(),
        template_version: 1,
        record_id: Some(Uuid::from_u128(0x3A)),
        free_values: json!({ "f_produtox": "Soja", "f_qtdsacas": "1" }),
    };
    let actor = issuing(&["partner:read"]);
    let first = usecase.handle(&actor, request()).await.unwrap();
    assert_eq!(first.data.number, 1);

    let mut holder = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT last_number FROM printable_forms.form_counters WHERE template_id = $1 FOR UPDATE",
    )
    .bind(template.id())
    .execute(&mut *holder)
    .await
    .unwrap();
    let error = usecase.handle(&actor, request()).await.unwrap_err();
    assert!(
        matches!(&error, UseCaseError::Detailed(detailed) if detailed.code == "render_busy"),
        "{error:?}"
    );
    holder.rollback().await.unwrap();

    let last: i64 = sqlx::query_scalar(
        "SELECT last_number FROM printable_forms.form_counters WHERE template_id = $1",
    )
    .bind(template.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(last, 1);
    let issued: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.issued_forms")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(issued, 1);
}
