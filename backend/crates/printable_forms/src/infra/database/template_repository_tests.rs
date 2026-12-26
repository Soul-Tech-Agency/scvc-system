use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::template_repository::PgTemplateRepository;
use crate::application::definition::json::{document_definition_json, parse_document_definition};
use crate::application::repositories::template_repository::{
    DRAFT_CHANGED, NAME_TAKEN, Publication, Reactivation, StatusFilter, TemplateFilter,
    TemplateRepository, Written,
};
use crate::enterprise::entities::template::{
    DraftIdentity, Template, TemplateName, TemplateVersion,
};
use crate::enterprise::services::fixtures::{ac_71, ac_72};
use crate::enterprise::value_objects::document_definition::{DataSource, DocumentDefinition};
use crate::enterprise::value_objects::template_kind::TemplateKind;

async fn repository(pool: PgPool) -> PgTemplateRepository {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    PgTemplateRepository::new(pool, true)
}

fn company() -> Uuid {
    Uuid::from_u128(0xC0)
}

fn user() -> Uuid {
    Uuid::from_u128(0xA0)
}

fn actor(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        user(),
        company_id,
        true,
        Default::default(),
    )
}

fn action(template: &Template) -> ActionPerformed {
    ActionPerformed::new(
        &actor(template.company_id()),
        "printable_forms.template.test",
        "template",
        template.id(),
    )
}

fn template(company_id: Uuid, name: &str) -> Template {
    Template::new(
        company_id,
        TemplateKind::Document,
        TemplateName::new(name).unwrap(),
        None,
        user(),
        Utc::now(),
    )
}

async fn created(
    repository: &PgTemplateRepository,
    company_id: Uuid,
    name: &str,
    definition: DocumentDefinition,
) -> Template {
    let template = template(company_id, name);
    let draft = TemplateVersion::draft(1, definition, user(), Utc::now());
    repository
        .create(&template, &draft, &action(&template))
        .await
        .unwrap();
    template
}

pub(super) async fn stored_hash(
    repository: &PgTemplateRepository,
    company_id: Uuid,
    template_id: Uuid,
) -> Option<String> {
    let state = repository.find(company_id, template_id).await.unwrap()?;
    state.draft?.definition_hash
}

async fn publish(
    repository: &PgTemplateRepository,
    template: &Template,
    number: i32,
    row_version: i64,
) -> Result<(), RepositoryError> {
    repository
        .publish(
            template.company_id(),
            template.id(),
            &Publication {
                number,
                expected_row_version: row_version,
                expected_hash: stored_hash(repository, template.company_id(), template.id()).await,
                layout_revision: 1,
                published_by: user(),
                published_at: Utc::now(),
            },
            &action(template),
        )
        .await
}

#[sqlx::test(migrations = false)]
async fn creates_and_finds_a_template_with_its_draft_and_outbox_record(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let template = created(&repository, company(), "Ficha de compra", ac_72()).await;
    let state = repository
        .find(company(), template.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            state.template.id(),
            state.template.name(),
            state.template.kind()
        ),
        (template.id(), template.name(), template.kind())
    );
    let draft = state.draft.unwrap();
    assert_eq!(
        (draft.number, draft.row_version, draft.definition),
        (1, 1, ac_72())
    );
    assert!(state.published.is_none());
    assert_eq!(state.issued_count, 0);
    assert!(
        repository
            .find(Uuid::from_u128(0xC1), template.id())
            .await
            .unwrap()
            .is_none()
    );
    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test(migrations = false)]
async fn stores_only_the_canonical_definition(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let template = created(&repository, company(), "Ficha", DocumentDefinition::empty()).await;
    let sent: Value = json!({
        "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
        "free_fields": [],
        "body": [{ "type": "paragraph", "align": "left",
                   "content": [{ "type": "text", "text": "Olá", "marks": [] }] }],
        "signatures": null
    });
    let parsed = parse_document_definition(&sent).unwrap();
    let draft = TemplateVersion::draft(1, parsed.clone(), user(), Utc::now());
    repository
        .save_draft(company(), template.id(), &draft, 1)
        .await
        .unwrap();
    let stored: Value = sqlx::query_scalar(
        "SELECT definition FROM printable_forms.template_versions WHERE template_id = $1",
    )
    .bind(template.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, document_definition_json(&parsed));
    assert!(!stored.to_string().contains("marks"));
}

#[sqlx::test(migrations = false)]
async fn a_repeated_active_name_is_a_name_conflict(pool: PgPool) {
    let repository = repository(pool).await;
    created(
        &repository,
        company(),
        "Contrato",
        DocumentDefinition::empty(),
    )
    .await;
    let twin = template(company(), "CONTRATO");
    let draft = TemplateVersion::draft(1, DocumentDefinition::empty(), user(), Utc::now());
    let error = repository
        .create(&twin, &draft, &action(&twin))
        .await
        .unwrap_err();
    assert!(matches!(error, RepositoryError::Conflict(what) if what == NAME_TAKEN));
    assert!(
        repository
            .create(
                &template(Uuid::from_u128(0xC1), "Contrato"),
                &draft,
                &action(&twin)
            )
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn a_stale_draft_save_is_a_draft_conflict(pool: PgPool) {
    let repository = repository(pool).await;
    let template = created(&repository, company(), "Ficha", DocumentDefinition::empty()).await;
    let draft = TemplateVersion::draft(1, ac_72(), user(), Utc::now());
    repository
        .save_draft(company(), template.id(), &draft, 1)
        .await
        .unwrap();
    let error = repository
        .save_draft(company(), template.id(), &draft, 1)
        .await
        .unwrap_err();
    assert!(matches!(error, RepositoryError::Conflict(what) if what == DRAFT_CHANGED));
    let state = repository
        .find(company(), template.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.draft.unwrap().row_version, 2);
}

async fn draft_of(repository: &PgTemplateRepository, template: &Template) -> TemplateVersion {
    let found = repository.find(template.company_id(), template.id()).await;
    found.unwrap().unwrap().draft.unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_edit_saves_the_definition_the_mark_the_author_and_the_audit_together(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let template = created(&repository, company(), "Ficha", ac_72()).await;
    let read = draft_of(&repository, &template).await;
    assert!(!read.edited_by_assistant);
    let events = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox.events")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = events().await;
    let author = Uuid::from_u128(0xA1);
    let edited = TemplateVersion {
        definition: DocumentDefinition::empty(),
        updated_by: author,
        ..read.clone()
    };
    let written = repository
        .edit_draft(
            company(),
            template.id(),
            &edited,
            &read.identity().unwrap(),
            &action(&template),
        )
        .await
        .unwrap();
    assert_eq!(written, Written::Saved);
    let stored = draft_of(&repository, &template).await;
    assert_eq!(stored.definition, DocumentDefinition::empty());
    assert_eq!((stored.row_version, stored.updated_by), (2, author));
    assert!(stored.edited_by_assistant);
    assert_eq!(events().await, before + 1);

    repository
        .save_draft(company(), template.id(), &stored, 2)
        .await
        .unwrap();
    assert!(draft_of(&repository, &template).await.edited_by_assistant);
}

#[sqlx::test(migrations = false)]
async fn an_edit_over_another_content_changes_nothing(pool: PgPool) {
    let repository = repository(pool).await;
    let template = created(&repository, company(), "Ficha", ac_72()).await;
    let stored = draft_of(&repository, &template).await;
    let read = stored.identity().unwrap();
    let stale = [
        (
            company(),
            DraftIdentity {
                number: 2,
                ..read.clone()
            },
        ),
        (
            company(),
            DraftIdentity {
                row_version: 2,
                ..read.clone()
            },
        ),
        (
            company(),
            DraftIdentity {
                definition_hash: "0".repeat(64),
                ..read.clone()
            },
        ),
        (Uuid::from_u128(0xC1), read),
    ];
    for (company_id, expected) in stale {
        let error = repository
            .edit_draft(
                company_id,
                template.id(),
                &stored,
                &expected,
                &action(&template),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, RepositoryError::Conflict(what) if what == DRAFT_CHANGED));
    }
    assert_eq!(draft_of(&repository, &template).await, stored);
}

#[sqlx::test(migrations = false)]
async fn a_draft_opened_again_with_the_same_numbers_is_not_the_one_that_was_read(pool: PgPool) {
    let repository = repository(pool).await;
    let template = created(&repository, company(), "Ficha", ac_72()).await;
    publish(&repository, &template, 1, 1).await.unwrap();
    let open = |definition: DocumentDefinition| {
        let draft = TemplateVersion::draft(2, definition, user(), Utc::now());
        let (repository, template) = (&repository, &template);
        async move {
            repository
                .start_draft(company(), template.id(), &draft, &action(template))
                .await
                .unwrap();
        }
    };
    open(ac_72()).await;
    let read = draft_of(&repository, &template).await;
    repository
        .discard_draft(company(), template.id(), 2, &action(&template))
        .await
        .unwrap();
    open(DocumentDefinition::empty()).await;
    let now = draft_of(&repository, &template).await;
    assert_eq!(
        (now.number, now.row_version),
        (read.number, read.row_version)
    );

    let edit = repository
        .edit_draft(
            company(),
            template.id(),
            &read,
            &read.identity().unwrap(),
            &action(&template),
        )
        .await;
    assert!(matches!(edit, Err(RepositoryError::Conflict(what)) if what == DRAFT_CHANGED));
    let publication = Publication {
        number: 2,
        expected_row_version: read.row_version,
        expected_hash: read.definition_hash,
        layout_revision: 1,
        published_by: user(),
        published_at: Utc::now(),
    };
    let published = repository
        .publish(company(), template.id(), &publication, &action(&template))
        .await;
    assert!(matches!(published, Err(RepositoryError::Conflict(what)) if what == DRAFT_CHANGED));
}

#[sqlx::test(migrations = false)]
async fn publishes_in_place_then_starts_and_discards_draft_two(pool: PgPool) {
    let repository = repository(pool).await;
    let template = created(&repository, company(), "Ficha", ac_72()).await;
    assert!(publish(&repository, &template, 1, 2).await.is_err());
    publish(&repository, &template, 1, 1).await.unwrap();
    let state = repository
        .find(company(), template.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.published.as_ref().unwrap().layout_revision, Some(1));
    assert!(state.draft.is_none());

    let draft = TemplateVersion::draft(2, ac_72(), user(), Utc::now());
    repository
        .start_draft(company(), template.id(), &draft, &action(&template))
        .await
        .unwrap();
    let error = repository
        .start_draft(company(), template.id(), &draft, &action(&template))
        .await
        .unwrap_err();
    assert!(matches!(error, RepositoryError::Conflict(what) if what == DRAFT_CHANGED));
    assert_eq!(
        repository
            .published_definitions(company(), template.id())
            .await
            .unwrap(),
        [ac_72()]
    );
    assert!(
        repository
            .find_published(company(), template.id(), 2)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find_published(company(), template.id(), 1)
            .await
            .unwrap()
            .is_some()
    );

    repository
        .discard_draft(company(), template.id(), 2, &action(&template))
        .await
        .unwrap();
    let state = repository
        .find(company(), template.id())
        .await
        .unwrap()
        .unwrap();
    assert!(state.draft.is_none());
    assert!(
        !repository
            .delete(company(), template.id(), &action(&template))
            .await
            .unwrap()
    );
}

fn audit(before: &Template, after: &Template) -> ActionPerformed {
    let _ = before;
    action(after)
}

#[sqlx::test(migrations = false)]
async fn renames_archives_and_reactivates_against_the_active_names(pool: PgPool) {
    let repository = repository(pool).await;
    let first = created(&repository, company(), "Ficha", DocumentDefinition::empty()).await;
    let holder = created(
        &repository,
        company(),
        "Contrato",
        DocumentDefinition::empty(),
    )
    .await;
    let contrato = TemplateName::new("contrato").unwrap();
    let error = repository
        .rename(company(), first.id(), &contrato, &audit)
        .await
        .unwrap_err();
    assert!(matches!(error, RepositoryError::Conflict(what) if what == NAME_TAKEN));
    let archived = repository
        .archive(company(), first.id(), Utc::now(), &audit)
        .await
        .unwrap()
        .unwrap();
    assert!(archived.is_archived());
    repository
        .rename(company(), first.id(), &contrato, &audit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        repository
            .reactivate(company(), first.id(), &audit)
            .await
            .unwrap(),
        Some(Reactivation::NameTaken(holder.id()))
    );
    assert!(
        repository
            .rename(Uuid::from_u128(0xC1), first.id(), &contrato, &audit)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn concurrent_rename_and_archive_both_stick(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    for round in 0..5 {
        let template = created(
            &repository,
            company(),
            &format!("Ficha {round}"),
            DocumentDefinition::empty(),
        )
        .await;
        let name = TemplateName::new(&format!("Renomeada {round}")).unwrap();
        let (renamed, archived) = tokio::join!(
            repository.rename(company(), template.id(), &name, &audit),
            repository.archive(company(), template.id(), Utc::now(), &audit),
        );
        renamed.unwrap().unwrap();
        archived.unwrap().unwrap();
        let state = repository
            .find(company(), template.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(state.template.name().as_str(), name.as_str());
        assert!(state.template.is_archived());
    }
}

#[sqlx::test(migrations = false)]
async fn archive_and_reactivate_write_only_on_a_change(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let template = created(&repository, company(), "Ficha", DocumentDefinition::empty()).await;
    assert!(matches!(
        repository
            .reactivate(company(), template.id(), &audit)
            .await
            .unwrap(),
        Some(Reactivation::AlreadyActive(_))
    ));
    repository
        .archive(company(), template.id(), Utc::now(), &audit)
        .await
        .unwrap();
    repository
        .archive(company(), template.id(), Utc::now(), &audit)
        .await
        .unwrap();
    assert!(matches!(
        repository
            .reactivate(company(), template.id(), &audit)
            .await
            .unwrap(),
        Some(Reactivation::Reactivated(_))
    ));
    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audited, 3);
}

#[sqlx::test(migrations = false)]
async fn deletes_a_never_published_template(pool: PgPool) {
    let repository = repository(pool).await;
    let template = created(&repository, company(), "Ficha", DocumentDefinition::empty()).await;
    assert!(
        repository
            .delete(company(), template.id(), &action(&template))
            .await
            .unwrap()
    );
    assert!(
        repository
            .find(company(), template.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn lists_by_name_with_filters_and_the_partner_flag(pool: PgPool) {
    let repository = repository(pool).await;
    let contract = created(
        &repository,
        company(),
        "Contrato",
        ac_71(DataSource::PurchaseContract),
    )
    .await;
    publish(&repository, &contract, 1, 1).await.unwrap();
    let named_only = created(&repository, company(), "Bilhete", {
        let mut definition = ac_71(DataSource::SaleContract);
        definition.body.truncate(1);
        definition.signatures = None;
        definition
    })
    .await;
    publish(&repository, &named_only, 1, 1).await.unwrap();
    created(&repository, company(), "Ábaco", DocumentDefinition::empty()).await;
    let archived = created(&repository, company(), "Velho", DocumentDefinition::empty()).await;
    repository
        .archive(company(), archived.id(), Utc::now(), &audit)
        .await
        .unwrap();
    created(
        &repository,
        Uuid::from_u128(0xC1),
        "Alheio",
        DocumentDefinition::empty(),
    )
    .await;

    let page = PageRequest::new(None, None).unwrap();
    let names = |filter: TemplateFilter| {
        let repository = &repository;
        let page = &page;
        async move {
            repository
                .list(company(), &filter, page)
                .await
                .unwrap()
                .items
                .into_iter()
                .map(|item| item.name)
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(
        names(TemplateFilter::default()).await,
        ["Ábaco", "Bilhete", "Contrato", "Velho"]
    );
    assert_eq!(
        names(TemplateFilter {
            status: Some(StatusFilter::Draft),
            ..Default::default()
        })
        .await,
        ["Ábaco"]
    );
    assert_eq!(
        names(TemplateFilter {
            status: Some(StatusFilter::Archived),
            ..Default::default()
        })
        .await,
        ["Velho"]
    );
    assert_eq!(
        names(TemplateFilter {
            usable_only: true,
            ..Default::default()
        })
        .await,
        ["Bilhete", "Contrato"]
    );
    assert_eq!(
        names(TemplateFilter {
            data_source: Some(DataSource::PurchaseContract),
            ..Default::default()
        })
        .await,
        ["Contrato"]
    );
    assert_eq!(
        names(TemplateFilter {
            search: Some("aba".to_string()),
            ..Default::default()
        })
        .await,
        ["Ábaco"]
    );
    let listed = repository
        .list(
            company(),
            &TemplateFilter {
                usable_only: true,
                ..Default::default()
            },
            &page,
        )
        .await
        .unwrap();
    assert_eq!(listed.total, 2);
    let flags: Vec<(String, bool, Option<DataSource>)> = listed
        .items
        .into_iter()
        .map(|item| {
            (
                item.name,
                item.prints_partner_beyond_name,
                item.published_data_source,
            )
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("Bilhete".to_string(), false, Some(DataSource::SaleContract)),
            (
                "Contrato".to_string(),
                true,
                Some(DataSource::PurchaseContract)
            ),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_search_with_like_wildcards_matches_them_literally(pool: PgPool) {
    let repository = repository(pool).await;
    for name in ["Lote 50%_a\\ fino", "Lote 50 a", "Lote 50xa"] {
        created(&repository, company(), name, DocumentDefinition::empty()).await;
    }
    let page = PageRequest::new(None, None).unwrap();
    let found = repository
        .list(
            company(),
            &TemplateFilter {
                search: Some("50%_a\\".to_string()),
                ..Default::default()
            },
            &page,
        )
        .await
        .unwrap();
    let names: Vec<String> = found.items.into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["Lote 50%_a\\ fino"]);
}

#[sqlx::test(migrations = false)]
async fn the_sql_partner_flag_matches_required_permissions(pool: PgPool) {
    use crate::enterprise::services::fixtures::{paragraph, v};
    use crate::enterprise::services::record_permissions::{required_for, required_permissions};
    use crate::enterprise::value_objects::document_definition::{
        PartnerRole, PlainInline, SignatureLine,
    };
    use crate::enterprise::value_objects::variable_key::VariableKey;

    let repository = repository(pool).await;
    let contract = |signature_key: Option<VariableKey>| DocumentDefinition {
        data_source: DataSource::PurchaseContract,
        partner_role: Some(PartnerRole::Seller),
        body: vec![paragraph(vec![v(VariableKey::PartnerName)])],
        signatures: signature_key.map(|key| {
            vec![SignatureLine {
                label: vec![PlainInline::Text("VENDEDOR".to_string())],
                caption: vec![PlainInline::Variable(key)],
            }]
        }),
        ..DocumentDefinition::empty()
    };
    let signature_only = contract(Some(VariableKey::PartnerDocument));
    let name_only = contract(Some(VariableKey::PartnerName));
    let published_cases = [
        ("A assinatura", signature_only.clone()),
        ("B nome", name_only.clone()),
    ];
    for (name, definition) in &published_cases {
        let template = created(&repository, company(), name, definition.clone()).await;
        publish(&repository, &template, 1, 1).await.unwrap();
    }
    created(&repository, company(), "C rascunho", signature_only.clone()).await;

    let page = PageRequest::new(None, None).unwrap();
    let items = repository
        .list(company(), &TemplateFilter::default(), &page)
        .await
        .unwrap()
        .items;
    let required: Vec<Vec<&str>> = items
        .iter()
        .map(|item| {
            item.published_data_source
                .map(|source| required_for(source, item.prints_partner_beyond_name))
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        required,
        [
            required_permissions(&signature_only),
            required_permissions(&name_only),
            Vec::new(),
        ]
    );
    assert_eq!(required[0], ["contract:read", "partner:read"]);
    assert_eq!(required[1], ["contract:read"]);
}

#[sqlx::test(migrations = false)]
async fn a_draft_this_release_cannot_read_blocks_neither_the_issue_nor_the_template(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let template = created(&repository, company(), "Ficha", ac_72()).await;
    let id = template.id();
    sqlx::query(
        "UPDATE printable_forms.template_versions
         SET status = 'published', layout_revision = 1, published_at = now(), published_by = $2
         WHERE template_id = $1",
    )
    .bind(id)
    .bind(user())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO printable_forms.template_versions
           (company_id, template_id, number, kind, status, definition, row_version, updated_at,
            updated_by)
         VALUES ($1, $2, 2, 'document', 'draft', '{\"format\": 99, \"kind\": \"document\"}', 1,
                 now(), $3)",
    )
    .bind(company())
    .bind(id)
    .bind(user())
    .execute(&pool)
    .await
    .unwrap();

    let to_issue = repository
        .find_to_issue(company(), id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(to_issue.published.unwrap().definition, ac_72());
    let shown = repository
        .find_to_show(company(), id)
        .await
        .unwrap()
        .unwrap();
    assert!(shown.draft_unreadable);
    assert!(shown.draft_newer);
    assert!(shown.state.draft.is_none());
    assert_eq!(shown.state.published.unwrap().number, 1);
    assert!(repository.find(company(), id).await.is_err());
    assert!(
        repository
            .find_to_issue(Uuid::from_u128(0xC1), id)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn only_the_companys_document_templates_are_known(pool: PgPool) {
    let repository = repository(pool.clone()).await;
    let empty = DocumentDefinition::empty;
    let first = created(&repository, company(), "Contrato", empty()).await;
    let second = created(&repository, company(), "Recibo", empty()).await;
    let foreign = created(&repository, Uuid::now_v7(), "Alheio", empty()).await;
    let form: Uuid = sqlx::query_scalar(
        "INSERT INTO printable_forms.templates
           (id, company_id, kind, name, name_key, created_by, created_at)
         SELECT gen_random_uuid(), company_id, 'form', 'Ficha', 'ficha', created_by, created_at
         FROM printable_forms.templates WHERE id = $1 RETURNING id",
    )
    .bind(first.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let ids = [second.id(), form, foreign.id(), Uuid::now_v7(), first.id()];
    let mut expected = vec![first.id(), second.id()];
    expected.sort();
    let known = repository.documents_among(company(), &ids).await.unwrap();
    assert_eq!(known, expected);
}
