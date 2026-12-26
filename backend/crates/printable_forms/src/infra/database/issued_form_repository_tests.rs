use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use super::template_repository_tests::stored_hash;
use crate::application::repositories::issued_form_repository::{
    IssuedFilter, IssuedForm, IssuedFormRepository, REQUEST_REPEATED,
};
use crate::application::repositories::template_repository::{Publication, TemplateRepository};
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};
use crate::enterprise::services::fixtures::ac_72;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

fn company() -> Uuid {
    Uuid::from_u128(0xC0)
}

fn action(company_id: Uuid, id: Uuid) -> ActionPerformed {
    ActionPerformed::new(
        &Actor::system(None, company_id),
        "printable_forms.test",
        "template",
        id,
    )
}

async fn setup(pool: &PgPool, company_id: Uuid) -> (PgIssuedFormRepository, Uuid) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.ok();
    crate::migrate(pool).await.unwrap();
    let templates = PgTemplateRepository::new(pool.clone(), true);
    let template = Template::new(
        company_id,
        TemplateKind::Document,
        TemplateName::new("Ficha de Compra").unwrap(),
        None,
        Uuid::nil(),
        Utc::now(),
    );
    let draft = TemplateVersion::draft(1, ac_72(), Uuid::nil(), Utc::now());
    templates
        .create(&template, &draft, &action(company_id, template.id()))
        .await
        .unwrap();
    templates
        .publish(
            company_id,
            template.id(),
            &Publication {
                number: 1,
                expected_row_version: 1,
                expected_hash: stored_hash(&templates, company_id, template.id()).await,
                layout_revision: 1,
                published_by: Uuid::nil(),
                published_at: Utc::now(),
            },
            &action(company_id, template.id()),
        )
        .await
        .unwrap();
    (PgIssuedFormRepository::new(pool.clone()), template.id())
}

fn form(
    company_id: Uuid,
    template_id: Uuid,
    number: i64,
    request_id: Uuid,
    search: &str,
) -> IssuedForm {
    IssuedForm {
        id: Uuid::now_v7(),
        company_id,
        template_id,
        template_version: 1,
        kind: TemplateKind::Document,
        data_source: Some(DataSource::Partner),
        record_id: Some(Uuid::now_v7()),
        number,
        template_name: "Ficha de Compra".to_string(),
        field_values: json!({ "record": { "label": "Maria Souza" } }),
        search_text: search.to_string(),
        file_id: Uuid::now_v7(),
        file_sha256: vec![7; 32],
        file_size: 10,
        page_count: 1,
        logo_sha256: None,
        request_id,
        issued_by: Uuid::nil(),
        issued_at: Utc::now(),
    }
}

#[sqlx::test(migrations = false)]
async fn numbers_are_gap_free_when_an_issue_rolls_back(pool: PgPool) {
    let (repository, template_id) = setup(&pool, company()).await;
    let mut first = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    let locked = first.lock_template().await.unwrap().unwrap();
    assert_eq!(
        (
            locked.name.as_str(),
            locked.archived,
            locked.newest_published
        ),
        ("Ficha de Compra", false, Some(1))
    );
    assert_eq!(first.next_number().await.unwrap(), 1);
    drop(first);

    let mut second = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    assert_eq!(second.next_number().await.unwrap(), 1);
    let issued = form(company(), template_id, 1, Uuid::now_v7(), "maria souza");
    second
        .insert(&issued, &action(company(), issued.id))
        .await
        .unwrap();

    let mut third = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    assert_eq!(third.next_number().await.unwrap(), 2);
    drop(third);

    let stored = repository
        .find(company(), issued.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((stored.number, stored.request_id), (1, issued.request_id));
    assert!(
        repository
            .find(Uuid::from_u128(0xC1), issued.id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        repository
            .find_by_request(company(), issued.request_id)
            .await
            .unwrap()
            .map(|found| found.id),
        Some(issued.id)
    );
}

#[sqlx::test(migrations = false)]
async fn a_repeated_request_id_is_reported_and_takes_no_number(pool: PgPool) {
    let (repository, template_id) = setup(&pool, company()).await;
    let request_id = Uuid::now_v7();
    let mut first = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    first.next_number().await.unwrap();
    let issued = form(company(), template_id, 1, request_id, "a");
    first
        .insert(&issued, &action(company(), issued.id))
        .await
        .unwrap();

    let mut second = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    let number = second.next_number().await.unwrap();
    let twin = form(company(), template_id, number, request_id, "a");
    let error = second
        .insert(&twin, &action(company(), twin.id))
        .await
        .unwrap_err();
    assert!(matches!(error, RepositoryError::Conflict(what) if what == REQUEST_REPEATED));
    let mut third = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    assert_eq!(third.next_number().await.unwrap(), 2);
}

#[sqlx::test(migrations = false)]
async fn lists_newest_first_and_searches_the_search_text(pool: PgPool) {
    let (repository, template_id) = setup(&pool, company()).await;
    for (number, search) in [(1, "maria souza 52998224725"), (2, "joao da silva 0042026")] {
        let mut session = repository
            .begin_issue(company(), template_id)
            .await
            .unwrap();
        session.next_number().await.unwrap();
        let issued = form(company(), template_id, number, Uuid::now_v7(), search);
        session
            .insert(&issued, &action(company(), issued.id))
            .await
            .unwrap();
    }
    let page = PageRequest::new(None, None).unwrap();
    let all = repository
        .list(company(), &IssuedFilter::default(), &page)
        .await
        .unwrap();
    assert_eq!(
        all.items.iter().map(|form| form.number).collect::<Vec<_>>(),
        [2, 1]
    );
    let found = repository
        .list(
            company(),
            &IssuedFilter {
                search: Some("Maria".to_string()),
                ..Default::default()
            },
            &page,
        )
        .await
        .unwrap();
    assert_eq!((found.total, found.items[0].number), (1, 1));
    let none = repository
        .list(Uuid::from_u128(0xC1), &IssuedFilter::default(), &page)
        .await
        .unwrap();
    assert_eq!(none.total, 0);
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_removes_everything_once(pool: PgPool) {
    let (repository, template_id) = setup(&pool, company()).await;
    let (_, other_template) = setup(&pool, Uuid::from_u128(0xC1)).await;
    let mut session = repository
        .begin_issue(company(), template_id)
        .await
        .unwrap();
    session.next_number().await.unwrap();
    let issued = form(company(), template_id, 1, Uuid::now_v7(), "a");
    session
        .insert(&issued, &action(company(), issued.id))
        .await
        .unwrap();

    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "printable_forms.CompanyPurged",
    };
    let counts = repository
        .purge_company(company(), &entry, &action(company(), company()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((counts.templates, counts.issued_forms), (1, 1));
    assert!(
        repository
            .purge_company(company(), &entry, &action(company(), company()))
            .await
            .unwrap()
            .is_none()
    );
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM printable_forms.templates)
              + (SELECT count(*) FROM printable_forms.template_versions)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 2);
    let kept: Option<Uuid> = sqlx::query_scalar("SELECT id FROM printable_forms.templates")
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert_eq!(kept, Some(other_template));
}

#[sqlx::test(migrations = false)]
async fn filters_by_the_issue_date_in_brasilia_inclusive(pool: PgPool) {
    let (repository, template_id) = setup(&pool, company()).await;
    for (number, at) in [
        (1, "2026-12-21T02:30:00Z"),
        (2, "2026-12-21T03:30:00Z"),
        (3, "2026-12-23T02:59:00Z"),
        (4, "2026-12-23T03:00:00Z"),
    ] {
        let mut session = repository
            .begin_issue(company(), template_id)
            .await
            .unwrap();
        session.next_number().await.unwrap();
        let mut issued = form(company(), template_id, number, Uuid::now_v7(), "");
        issued.issued_at = at.parse().unwrap();
        session
            .insert(&issued, &action(company(), issued.id))
            .await
            .unwrap();
    }
    let page = PageRequest::new(None, None).unwrap();

    let found = repository
        .list(
            company(),
            &IssuedFilter {
                issued_from: Some("2026-12-21".parse().unwrap()),
                issued_to: Some("2026-12-22".parse().unwrap()),
                ..Default::default()
            },
            &page,
        )
        .await
        .unwrap();
    let from_only = repository
        .list(
            company(),
            &IssuedFilter {
                issued_from: Some("2026-12-23".parse().unwrap()),
                ..Default::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(
        found
            .items
            .iter()
            .map(|form| form.number)
            .collect::<Vec<_>>(),
        [3, 2]
    );
    assert_eq!(found.total, 2);
    assert_eq!(
        from_only
            .items
            .iter()
            .map(|form| form.number)
            .collect::<Vec<_>>(),
        [4]
    );
}
