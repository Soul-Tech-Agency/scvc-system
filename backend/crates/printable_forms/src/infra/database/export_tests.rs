use chrono::Utc;
use serde_json::json;
use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;
use shared_kernel::export::ExportContent;
use sqlx::PgPool;
use uuid::Uuid;

use super::export::export_company_page;
use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use crate::application::repositories::issued_form_repository::{IssuedForm, IssuedFormRepository};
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

async fn seed(pool: &PgPool, company_id: Uuid, name: &str) -> Template {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.ok();
    crate::migrate(pool).await.unwrap();
    let templates = PgTemplateRepository::new(pool.clone());
    let template = Template::new(
        company_id,
        TemplateKind::Document,
        TemplateName::new(name).unwrap(),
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
                layout_revision: 1,
                published_by: Uuid::nil(),
                published_at: Utc::now(),
            },
            &action(company_id, template.id()),
        )
        .await
        .unwrap();
    let draft = TemplateVersion::draft(2, ac_72(), Uuid::nil(), Utc::now());
    templates
        .start_draft(
            company_id,
            template.id(),
            &draft,
            &action(company_id, template.id()),
        )
        .await
        .unwrap();
    template
}

async fn issue(pool: &PgPool, template: &Template, record: Option<Uuid>) -> IssuedForm {
    let repository = PgIssuedFormRepository::new(pool.clone());
    let mut session = repository
        .begin_issue(template.company_id(), template.id())
        .await
        .unwrap();
    let number = session.next_number().await.unwrap();
    let form = IssuedForm {
        id: Uuid::now_v7(),
        company_id: template.company_id(),
        template_id: template.id(),
        template_version: 1,
        kind: TemplateKind::Document,
        data_source: Some(if record.is_some() {
            DataSource::Partner
        } else {
            DataSource::None
        }),
        record_id: record,
        number,
        template_name: template.name().as_str().to_string(),
        field_values: json!({ "record": null, "free_fields": { "f_produtox": { "text": "=SOMA(A1)" } } }),
        search_text: "maria souza".to_string(),
        file_id: Uuid::now_v7(),
        file_sha256: vec![0xab; 32],
        file_size: 1234,
        page_count: 1,
        request_id: Uuid::now_v7(),
        issued_by: Uuid::nil(),
        issued_at: Utc::now(),
    };
    session
        .insert(&form, &action(template.company_id(), form.id))
        .await
        .unwrap();
    form
}

#[sqlx::test(migrations = false)]
async fn exports_the_issued_csv_the_versions_and_the_pdfs_by_page(pool: PgPool) {
    let template = seed(&pool, company(), "=Ficha de Compra").await;
    let partner = Uuid::now_v7();
    let first = issue(&pool, &template, Some(partner)).await;
    issue(&pool, &template, None).await;
    let foreign = seed(&pool, Uuid::from_u128(0xC1), "Alheio").await;
    issue(&pool, &foreign, None).await;

    let (tables, more) = export_company_page(&pool, company(), 1).await.unwrap();
    assert!(more);
    let tail = &template.id().simple().to_string()[20..];
    let folder = format!("ficha-de-compra-{tail}");
    let paths: Vec<&str> = tables.iter().map(|entry| entry.path()).collect();
    assert_eq!(
        paths,
        [
            "formularios/emitidos.csv".to_string(),
            format!("formularios/modelos/{folder}/v1.json"),
            format!("formularios/modelos/{folder}/rascunho.json"),
        ]
    );
    let csv = String::from_utf8(tables[0].bytes().to_vec()).unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines[0],
        "id;modelo_id;modelo;versao;numero;emitido_em;emitido_por_id;duplicado_de_id;duplicado_de_numero;arquivo;valores;tipo;dados;registro_id"
    );
    assert_eq!(lines.iter().filter(|line| !line.is_empty()).count(), 3);
    assert!(lines[1].starts_with(&first.id.to_string()));
    assert!(lines[1].contains(";'=Ficha de Compra;"));
    assert!(lines[1].contains(&format!(
        "formularios/emitidos/{folder}/ficha-de-compra-0001.pdf"
    )));
    assert!(lines[1].ends_with(&format!(";documento;parceiro;{partner}")));
    assert!(lines[2].ends_with(";documento;nenhum;"));
    assert!(!csv.contains("maria souza"));
    assert!(!csv.contains("Alheio"));

    let (pdfs, more) = export_company_page(&pool, company(), 2).await.unwrap();
    assert!(!more);
    assert_eq!(pdfs.len(), 2);
    let check = pdfs[0].stored_check().unwrap();
    assert_eq!(
        (check.size_bytes, check.sha256.as_str()),
        (1234, "ab".repeat(32).as_str())
    );
    assert!(matches!(
        pdfs[0].content(),
        ExportContent::Stored { key } if *key == format!("printable_forms/{}/{}", company(), first.file_id)
    ));
    let (empty, more) = export_company_page(&pool, company(), 3).await.unwrap();
    assert!(empty.is_empty() && !more);
    assert!(export_company_page(&pool, company(), 0).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn a_company_without_issued_documents_has_one_page(pool: PgPool) {
    seed(&pool, company(), "Ficha").await;
    let (tables, more) = export_company_page(&pool, company(), 1).await.unwrap();
    assert!(!more);
    assert_eq!(tables.len(), 3);
}
