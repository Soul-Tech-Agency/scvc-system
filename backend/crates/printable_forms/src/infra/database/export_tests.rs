use chrono::Utc;
use serde_json::json;
use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;
use shared_kernel::export::ExportContent;
use shared_kernel::print_image::ImagePurpose;
use sqlx::PgPool;
use uuid::Uuid;

use super::export::export_company_page;
use super::image_repository::PgImageRepository;
use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use super::template_repository_tests::stored_hash;
use crate::application::ports::fakes::member_names::FakeMemberNames;
use crate::application::repositories::image_repository::ImageRepository;
use crate::application::repositories::issued_form_repository::{IssuedForm, IssuedFormRepository};
use crate::application::repositories::template_repository::{Publication, TemplateRepository};
use crate::application::usecases::image::testing::sample;
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};
use crate::enterprise::entities::template_image::{ImageName, TemplateImage};
use crate::enterprise::services::fixtures::ac_72;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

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
    let templates = PgTemplateRepository::new(pool.clone(), true);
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
                expected_hash: stored_hash(&templates, company_id, template.id()).await,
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
        logo_sha256: None,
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
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "=Ficha de Compra").await;
    let partner = Uuid::now_v7();
    let first = issue(&pool, &template, Some(partner)).await;
    issue(&pool, &template, None).await;
    let foreign = seed(&pool, Uuid::from_u128(0xC1), "Alheio").await;
    issue(&pool, &foreign, None).await;

    let members = FakeMemberNames::default().with(company, Uuid::nil(), "=Ana Lima");
    let (tables, more) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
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
            "formularios/imagens.csv".to_string(),
        ]
    );
    let csv = String::from_utf8(tables[0].bytes().to_vec()).unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines[0],
        "id;modelo_id;modelo;versao;numero;emitido_em;emitido_por_id;emitido_por;duplicado_de_id;duplicado_de_numero;arquivo;valores;tipo;dados;registro_id"
    );
    assert_eq!(lines.iter().filter(|line| !line.is_empty()).count(), 3);
    assert!(lines[1].starts_with(&first.id.to_string()));
    assert!(lines[1].contains(";'=Ficha de Compra;"));
    assert!(lines[1].contains(&format!(";{};'=Ana Lima;", Uuid::nil())));
    assert!(lines[1].contains(&format!(
        "formularios/emitidos/{folder}/ficha-de-compra-0001.pdf"
    )));
    assert!(lines[1].ends_with(&format!(";documento;parceiro;{partner}")));
    assert!(lines[2].ends_with(";documento;nenhum;"));
    assert!(!csv.contains("maria souza"));
    assert!(!csv.contains("Alheio"));

    let (pdfs, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert!(!more);
    assert_eq!(pdfs.len(), 2);
    let check = pdfs[0].stored_check().unwrap();
    assert_eq!(
        (check.size_bytes, check.sha256.as_str()),
        (1234, "ab".repeat(32).as_str())
    );
    assert!(matches!(
        pdfs[0].content(),
        ExportContent::Stored { key } if *key == format!("printable_forms/{}/{}", company, first.file_id)
    ));
    let (empty, more) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();
    assert!(empty.is_empty() && !more);
    assert!(
        export_company_page(&pool, &members, company, 0)
            .await
            .is_err()
    );
}

#[sqlx::test(migrations = false)]
async fn a_company_without_issued_documents_has_one_page(pool: PgPool) {
    let company = Uuid::now_v7();
    seed(&pool, company, "Ficha").await;
    let (tables, more) = export_company_page(&pool, &FakeMemberNames::default(), company, 1)
        .await
        .unwrap();
    assert!(!more);
    assert_eq!(tables.len(), 4);
}

async fn many_issued(pool: &PgPool, template: &Template, count: i64) {
    sqlx::query(
        "INSERT INTO printable_forms.form_counters (company_id, template_id, last_number)
         VALUES ($1, $2, $3)",
    )
    .bind(template.company_id())
    .bind(template.id())
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size,
            page_count, request_id, issued_by, issued_at)
         SELECT gen_random_uuid(), $1, $2, 1, 'document', 'none', n, $3, '{}', '',
                gen_random_uuid(), decode(repeat('ab', 32), 'hex'), 10, 1, gen_random_uuid(),
                $4, now() - make_interval(secs => ($5 - n)::double precision)
         FROM generate_series(1, $5) AS n",
    )
    .bind(template.company_id())
    .bind(template.id())
    .bind(template.name().as_str())
    .bind(Uuid::nil())
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn more_than_five_hundred_pdfs_cross_the_page_boundary_in_order(pool: PgPool) {
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "Ficha").await;
    many_issued(&pool, &template, 501).await;
    let members = FakeMemberNames::default();
    let (_, more) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    assert!(more);
    let (first, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!((first.len(), more), (500, true));
    assert!(first[0].path().ends_with("/ficha-0001.pdf"));
    assert!(first[499].path().ends_with("/ficha-0500.pdf"));
    let (last, more) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();
    assert_eq!((last.len(), more), (1, false));
    assert!(last[0].path().ends_with("/ficha-0501.pdf"));
}

#[sqlx::test(migrations = false)]
async fn a_form_issued_between_pages_waits_for_the_next_export(pool: PgPool) {
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "Ficha").await;
    issue(&pool, &template, None).await;
    let members = FakeMemberNames::default();
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let csv = String::from_utf8(tables[0].bytes().to_vec()).unwrap();
    issue(&pool, &template, None).await;
    let (pdfs, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!((pdfs.len(), more), (1, false));
    assert_eq!(csv.matches(".pdf").count(), 1);
    let (_, more) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    assert!(more);
    let (pdfs, _) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!(pdfs.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_template_renamed_between_pages_keeps_the_folder_of_page_one(pool: PgPool) {
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "Ficha").await;
    issue(&pool, &template, None).await;
    let members = FakeMemberNames::default();
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let csv = String::from_utf8(tables[0].bytes().to_vec()).unwrap();
    sqlx::query("UPDATE printable_forms.templates SET name = 'Outro nome', name_key = 'outro nome' WHERE id = $1")
        .bind(template.id())
        .execute(&pool)
        .await
        .unwrap();
    let (pdfs, _) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert!(pdfs[0].path().contains("/ficha-"));
    assert!(csv.contains(pdfs[0].path()));
    let folder = pdfs[0].path().split('/').nth(2).unwrap();
    assert!(
        tables[1]
            .path()
            .starts_with(&format!("formularios/modelos/{folder}/"))
    );
}

async fn bulk_issue(pool: &PgPool, template: &Template, count: i32) {
    sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, record_id, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size, page_count,
            request_id, issued_by, issued_at)
         SELECT gen_random_uuid(), $1, $2, 1, 'document', 'none', NULL, n, $3,
                '{\"free_fields\": {}}'::jsonb, 'busca secreta', gen_random_uuid(),
                decode(repeat('ab', 32), 'hex'), 100 + n, 1, gen_random_uuid(), gen_random_uuid(),
                timestamptz '2026-01-01 12:00:00+00' + n * interval '1 second'
           FROM generate_series(1, $4) AS n",
    )
    .bind(template.company_id())
    .bind(template.id())
    .bind(template.name().as_str())
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
}

fn csv_lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8(bytes.to_vec())
        .unwrap()
        .trim_start_matches('\u{feff}')
        .split("\r\n")
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn the_pdfs_go_in_pages_of_five_hundred_oldest_first_with_their_size_and_sha(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 1_203).await;
    let mut seen = std::collections::BTreeSet::new();
    let mut numbers = Vec::new();
    for (page, expected, more) in [(2, 500, true), (3, 500, true), (4, 203, false)] {
        let (entries, has_more) = export_company_page(&pool, &members, company, page)
            .await
            .unwrap();
        assert_eq!(entries.len(), expected, "page {page}");
        assert_eq!(has_more, more, "page {page}");
        for entry in &entries {
            assert!(
                seen.insert(entry.path().to_string()),
                "{} repeated",
                entry.path()
            );
            let check = entry.stored_check().unwrap();
            assert_eq!(check.sha256, "ab".repeat(32));
            let number: i64 = entry
                .path()
                .rsplit('-')
                .next()
                .unwrap()
                .trim_end_matches(".pdf")
                .parse()
                .unwrap();
            assert_eq!(check.size_bytes, 100 + number as u64);
            numbers.push(number);
        }
    }
    assert_eq!(
        numbers,
        (1..=1_203).collect::<Vec<i64>>(),
        "oldest first, no gap, no repeat"
    );
    let (beyond, more) = export_company_page(&pool, &members, company, 5)
        .await
        .unwrap();
    assert!(beyond.is_empty() && !more);
    let (far, more) = export_company_page(&pool, &members, company, u32::MAX)
        .await
        .unwrap();
    assert!(far.is_empty() && !more);
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn exactly_five_hundred_pdfs_are_one_page_and_five_hundred_and_one_are_two(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 500).await;
    let (first, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!((first.len(), more), (500, false));
    bulk_issue_one_more(&pool, &template).await;
    let (first, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!((first.len(), more), (500, true));
    let (second, more) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();
    assert_eq!((second.len(), more), (1, false));
}

async fn bulk_issue_one_more(pool: &PgPool, template: &Template) {
    sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size, page_count,
            request_id, issued_by, issued_at)
         VALUES (gen_random_uuid(), $1, $2, 1, 'document', 'none', 501, 'Contrato', '{}', '',
                 gen_random_uuid(), decode(repeat('ab', 32), 'hex'), 10, 1, gen_random_uuid(),
                 gen_random_uuid(), now())",
    )
    .bind(template.company_id())
    .bind(template.id())
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn the_csv_has_one_row_per_document_across_its_internal_batches(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 2_050).await;
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let lines = csv_lines(tables[0].bytes());
    assert_eq!(lines.len(), 2_051);
    let ids: std::collections::BTreeSet<&str> = lines[1..].iter().map(|line| &line[..36]).collect();
    assert_eq!(ids.len(), 2_050);
    let numbers: Vec<i64> = lines[1..]
        .iter()
        .map(|line| line.split(';').nth(4).unwrap().parse().unwrap())
        .collect();
    assert_eq!(numbers, (1..=2_050).collect::<Vec<i64>>(), "oldest first");
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn every_text_of_the_csv_passes_the_formula_guard(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    for (index, name) in ["=SOMA(A1)", "+1", "-1", "@cmd"].iter().enumerate() {
        let template = seed(&pool, Uuid::now_v7(), name).await;
        bulk_issue(&pool, &template, 1).await;
        let (tables, _) = export_company_page(&pool, &members, template.company_id(), 1)
            .await
            .unwrap();
        let lines = csv_lines(tables[0].bytes());
        let modelo = lines[1].split(';').nth(2).unwrap();
        assert!(
            modelo.starts_with('\'') || modelo.starts_with("\"'"),
            "{name:?} -> {modelo}"
        );
        let arquivo = lines[1].split(';').nth(10).unwrap();
        assert!(
            !arquivo.starts_with(['=', '+', '-', '@', '\t', '\r']),
            "{arquivo}"
        );
    }
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn the_templates_are_exported_as_json_with_every_version_and_the_draft(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato de Compra").await;
    let archived = seed(&pool, company, "Arquivado").await;
    sqlx::query("UPDATE printable_forms.templates SET archived_at = now() WHERE id = $1")
        .bind(archived.id())
        .execute(&pool)
        .await
        .unwrap();
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let json_files: Vec<&str> = tables
        .iter()
        .map(|entry| entry.path())
        .filter(|path| path.ends_with(".json"))
        .collect();
    assert_eq!(json_files.len(), 4, "{json_files:?}");
    for entry in tables
        .iter()
        .filter(|entry| entry.path().ends_with(".json"))
    {
        let parsed: serde_json::Value = serde_json::from_slice(entry.bytes()).unwrap();
        assert_eq!(parsed["kind"], "document");
        assert_eq!(parsed["format"], 1);
        assert!(!parsed.to_string().contains("search_text"));
    }
    let tail = &template.id().simple().to_string()[20..];
    assert!(
        json_files
            .contains(&format!("formularios/modelos/contrato-de-compra-{tail}/v1.json").as_str())
    );
    assert!(json_files.contains(
        &format!("formularios/modelos/contrato-de-compra-{tail}/rascunho.json").as_str()
    ));
    let stored: serde_json::Value = sqlx::query_scalar(
        "SELECT definition FROM printable_forms.template_versions WHERE template_id = $1 AND number = 1",
    )
    .bind(template.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    let exported = tables
        .iter()
        .find(|entry| entry.path().ends_with(&format!("{tail}/v1.json")))
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(exported.bytes()).unwrap(),
        stored,
        "the exported definition is the stored one"
    );
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn nothing_of_another_company_is_in_any_page(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let mine = seed(&pool, company, "Meu modelo").await;
    let theirs = seed(&pool, other, "Modelo alheio").await;
    bulk_issue(&pool, &mine, 3).await;
    bulk_issue(&pool, &theirs, 7).await;
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let (pdfs, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert!(!more);
    assert_eq!(pdfs.len(), 3);
    let their_tail = &theirs.id().simple().to_string()[20..];
    for entry in tables.iter().chain(pdfs.iter()) {
        assert!(!entry.path().contains(their_tail), "{}", entry.path());
        assert!(!entry.path().contains("alheio"), "{}", entry.path());
    }
    let csv = csv_lines(tables[0].bytes());
    assert_eq!(csv.len(), 4);
    assert!(
        csv.iter()
            .all(|line| !line.contains(&theirs.id().to_string()))
    );
    let theirs_page = export_company_page(&pool, &members, other, 2)
        .await
        .unwrap()
        .0;
    assert_eq!(theirs_page.len(), 7);
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn a_company_that_never_used_forms_exports_an_empty_table_page_and_no_files(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    seed(&pool, company, "Outra empresa").await;
    let nobody = Uuid::from_u128(0xFFFF);
    let (tables, more) = export_company_page(&pool, &members, nobody, 1)
        .await
        .unwrap();
    assert!(!more);
    let paths: Vec<&str> = tables.iter().map(|entry| entry.path()).collect();
    assert_eq!(
        paths,
        ["formularios/emitidos.csv", "formularios/imagens.csv"]
    );
    for table in &tables {
        assert_eq!(csv_lines(table.bytes()).len(), 1, "the header only");
    }
    let (files, more) = export_company_page(&pool, &members, nobody, 2)
        .await
        .unwrap();
    assert!(files.is_empty() && !more);
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn an_invalid_page_is_refused_with_its_message_and_no_search_text_is_ever_exported(
    pool: PgPool,
) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 3).await;
    let error = export_company_page(&pool, &members, company, 0)
        .await
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("A página da exportação é inválida."),
        "{error:?}"
    );
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let (pdfs, _) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    for entry in tables.iter() {
        let text = String::from_utf8_lossy(entry.bytes()).to_lowercase();
        assert!(!text.contains("busca secreta"), "{}", entry.path());
        assert!(!text.contains("search_text"), "{}", entry.path());
    }
    for entry in pdfs.iter() {
        assert!(!entry.path().contains("busca"));
    }
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn the_issue_time_is_written_in_brasilia_with_seconds(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size, page_count,
            request_id, issued_by, issued_at)
         VALUES (gen_random_uuid(), $1, $2, 1, 'document', 'none', 1, 'Contrato', '{}', '',
                 gen_random_uuid(), decode(repeat('ab', 32), 'hex'), 10, 1, gen_random_uuid(),
                 gen_random_uuid(), timestamptz '2026-12-22 02:30:05+00')",
    )
    .bind(company)
    .bind(template.id())
    .execute(&pool)
    .await
    .unwrap();
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let row = &csv_lines(tables[0].bytes())[1];
    let emitido_em = row.split(';').nth(5).unwrap();
    assert!(
        emitido_em.contains("21/12/2026") && emitido_em.contains("23:30:05"),
        "{emitido_em}"
    );
}

#[sqlx::test(migrations = false)]
#[allow(unused_variables)]
async fn a_renamed_template_keeps_the_name_at_issue_in_the_file_and_the_current_one_in_the_folder(
    pool: PgPool,
) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Nome antigo").await;
    bulk_issue(&pool, &template, 1).await;
    sqlx::query("UPDATE printable_forms.templates SET name = 'Nome novo', name_key = 'nome novo' WHERE id = $1")
        .bind(template.id())
        .execute(&pool)
        .await
        .unwrap();
    let (pdfs, _) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    let tail = &template.id().simple().to_string()[20..];
    assert_eq!(
        pdfs[0].path(),
        format!("formularios/emitidos/nome-novo-{tail}/nome-antigo-0001.pdf")
    );
}

async fn issue_by(pool: &PgPool, template: &Template, user: Uuid) {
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
        data_source: Some(DataSource::None),
        record_id: None,
        number,
        template_name: template.name().as_str().to_string(),
        field_values: json!({}),
        search_text: String::new(),
        file_id: Uuid::now_v7(),
        file_sha256: vec![0xab; 32],
        file_size: 10,
        page_count: 1,
        logo_sha256: None,
        request_id: Uuid::now_v7(),
        issued_by: user,
        issued_at: Utc::now(),
    };
    session
        .insert(&form, &action(template.company_id(), form.id))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_issuer_name_comes_from_this_companys_members_and_is_empty_when_unknown(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let template = seed(&pool, company, "Contrato").await;
    let (ana, bruno, ghost) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    issue_by(&pool, &template, ana).await;
    issue_by(&pool, &template, bruno).await;
    issue_by(&pool, &template, ghost).await;
    issue_by(&pool, &template, ana).await;
    let members = FakeMemberNames::default()
        .with(company, ana, "Ana Lima")
        .with(company, bruno, "+Bruno; Dias")
        .with(other, ghost, "Intruso");
    let (tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let lines = csv_lines(tables[0].bytes());
    assert_eq!(lines.len(), 5);
    let issuer = |row: usize| -> (String, String) {
        let cells: Vec<&str> = lines[row].split(';').collect();
        (cells[6].to_string(), cells[7].to_string())
    };
    assert_eq!(issuer(1), (ana.to_string(), "Ana Lima".to_string()));
    assert_eq!(issuer(3).1, "", "an unknown issuer is an empty name");
    assert_eq!(issuer(4), (ana.to_string(), "Ana Lima".to_string()));
    assert!(lines[2].contains(&bruno.to_string()));
    assert!(
        lines[2].contains("\"'+Bruno; Dias\""),
        "the guard and the quoting of a name with the separator: {}",
        lines[2]
    );
    assert!(!lines.iter().any(|line| line.contains("Intruso")));
}

#[sqlx::test(migrations = false)]
async fn a_member_directory_failure_fails_the_page_instead_of_writing_blank_names(pool: PgPool) {
    use async_trait::async_trait;
    use shared_kernel::UseCaseError;
    use std::collections::HashMap;

    struct Down;
    #[async_trait]
    impl crate::application::ports::member_names::MemberNames for Down {
        async fn names(
            &self,
            _company_id: Uuid,
            _user_ids: &[Uuid],
        ) -> Result<HashMap<Uuid, String>, UseCaseError> {
            Err(UseCaseError::Gateway {
                service: "party",
                source: "down".into(),
            })
        }
    }
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "Contrato").await;
    issue_by(&pool, &template, Uuid::now_v7()).await;
    assert!(export_company_page(&pool, &Down, company, 1).await.is_err());
}

#[sqlx::test(migrations = false)]
#[ignore = "defect: the snapshot is one per company, so a second export of the company that starts while the first runs moves the first one's later pages onto its own list"]
async fn two_overlapping_exports_of_a_company_each_keep_their_own_files(pool: PgPool) {
    let company = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 3).await;
    let (first_tables, _) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let first_rows = csv_lines(first_tables[0].bytes()).len() - 1;
    bulk_issue_one_more_numbered(&pool, &template, 4).await;
    export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let (first_files, _) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!(
        first_files.len(),
        first_rows,
        "the first export's CSV lists {first_rows} documents, its PDFs must be the same {first_rows}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_page_taken_without_page_one_reads_its_own_snapshot_and_the_last_page_drops_it(
    pool: PgPool,
) {
    let company = Uuid::now_v7();
    let members = FakeMemberNames::default();
    let template = seed(&pool, company, "Contrato").await;
    bulk_issue(&pool, &template, 501).await;
    let (second, more) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();
    assert_eq!(
        (second.len(), more),
        (1, false),
        "the last page resumes alone"
    );
    bulk_issue_one_more_numbered(&pool, &template, 502).await;
    let (again, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    assert_eq!(
        (again.len(), more),
        (500, true),
        "after the last page a new export reads a fresh list"
    );
    let (last, _) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();
    assert_eq!(last.len(), 2);
}

async fn bulk_issue_one_more_numbered(pool: &PgPool, template: &Template, number: i32) {
    sqlx::query(
        "INSERT INTO printable_forms.issued_forms
           (id, company_id, template_id, template_version, kind, data_source, number,
            template_name, field_values, search_text, file_id, file_sha256, file_size, page_count,
            request_id, issued_by, issued_at)
         VALUES (gen_random_uuid(), $1, $2, 1, 'document', 'none', $3, 'Contrato', '{}', '',
                 gen_random_uuid(), decode(repeat('ab', 32), 'hex'), 10, 1, gen_random_uuid(),
                 gen_random_uuid(), now())",
    )
    .bind(template.company_id())
    .bind(template.id())
    .bind(number)
    .execute(pool)
    .await
    .unwrap();
}

async fn sent(pool: &PgPool, image: &TemplateImage) {
    PgImageRepository::new(pool.clone())
        .add(image, &action(image.company_id, image.id))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_company_with_images_and_no_document_exports_them(pool: PgPool) {
    let company = Uuid::now_v7();
    seed(&pool, company, "Ficha").await;
    let logo = TemplateImage {
        purpose: ImagePurpose::Logo,
        name: ImageName::new("=Marca da Fazenda").unwrap(),
        ..sample(company, "x")
    };
    sent(&pool, &logo).await;
    sent(&pool, &sample(Uuid::from_u128(0xC1), "Alheia")).await;
    let members = FakeMemberNames::default().with(company, logo.uploaded_by, "Ana Lima");

    let (tables, more) = export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();
    let (files, last) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();

    assert!(more && !last);
    let tail = &logo.id.simple().to_string()[20..];
    let path = format!("formularios/imagens/marca-da-fazenda-{tail}.jpg");
    let csv = String::from_utf8(tables.last().unwrap().bytes().to_vec()).unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines[0],
        "id;arquivo;nome;finalidade;tipo;tamanho_bytes;enviado_em;enviado_por_id;enviado_por"
    );
    assert!(lines[1].starts_with(&format!(
        "{};{path};'=Marca da Fazenda;logotipo;image/jpeg;1234;",
        logo.id
    )));
    assert!(lines[1].ends_with(&format!(";{};Ana Lima", logo.uploaded_by)));
    assert!(!csv.contains("Alheia"));
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path(), path);
    let check = files[0].stored_check().unwrap();
    assert_eq!(
        (check.size_bytes, check.sha256.as_str()),
        (1_234, "07".repeat(32).as_str())
    );
    assert!(matches!(
        files[0].content(),
        ExportContent::Stored { key } if *key == format!("printable_forms/{company}/{}", logo.file_id)
    ));
}

#[sqlx::test(migrations = false)]
async fn images_follow_the_documents_across_the_page_boundary(pool: PgPool) {
    let company = Uuid::now_v7();
    let template = seed(&pool, company, "Ficha").await;
    many_issued(&pool, &template, 499).await;
    for name in ["Um", "Dois"] {
        sent(&pool, &sample(company, name)).await;
    }
    let members = FakeMemberNames::default();
    export_company_page(&pool, &members, company, 1)
        .await
        .unwrap();

    let (first, more) = export_company_page(&pool, &members, company, 2)
        .await
        .unwrap();
    let (second, last) = export_company_page(&pool, &members, company, 3)
        .await
        .unwrap();

    assert_eq!((first.len(), more), (500, true));
    assert!(first[499].path().starts_with("formularios/imagens/um-"));
    assert_eq!((second.len(), last), (1, false));
    assert!(second[0].path().starts_with("formularios/imagens/dois-"));
}
