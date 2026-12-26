use std::collections::BTreeSet;

use utoipa::OpenApi;

use super::*;
use crate::application::usecases::template::{WrittenDraft, testing};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::infra::http::ApiDoc;
use crate::infra::http::dto::WrittenTemplateBody;

const OPEN: [&str; 12] = [
    "printable_forms_assistant_template_texts",
    "printable_forms_document_catalog",
    "printable_forms_image_list",
    "printable_forms_limits",
    "printable_forms_template_create",
    "printable_forms_template_draft_edit",
    "printable_forms_template_draft_edit_preview",
    "printable_forms_template_draft_start",
    "printable_forms_template_get",
    "printable_forms_template_image_link",
    "printable_forms_template_list",
    "printable_forms_template_version_get",
];

fn body_of(operation: &str) -> Option<Value> {
    let issue = json!({ "template_version": 1, "free_values": {} });
    match operation.trim_start_matches("printable_forms_") {
        "template_create" => Some(json!({ "name": "Outro", "kind": "document" })),
        "template_rename" => Some(json!({ "name": "Renomeado" })),
        "template_draft_save" => Some(json!({ "definition": empty_document(), "row_version": 1 })),
        "template_draft_edit" => {
            Some(json!({ "draft": unread_draft(), "changes": [text_insertion("Novo")] }))
        }
        "template_draft_edit_preview" => Some(json!({ "changes": [text_insertion("Novo")] })),
        "template_publish" => Some(json!({ "row_version": 1 })),
        "template_copy" => Some(json!({})),
        "template_document_preview" | "template_convert_definition" => {
            Some(json!({ "definition": empty_document() }))
        }
        "template_issue_preview" => Some(issue),
        "issued_form_issue" => {
            let mut issue = issue;
            issue["request_id"] = json!(Uuid::now_v7());
            issue["template_id"] = json!(Uuid::now_v7());
            Some(issue)
        }
        _ => None,
    }
}

#[sqlx::test(migrations = false)]
async fn an_assistant_reaches_only_the_operations_of_the_draft(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut reached = BTreeSet::new();
    let mut operations = 0;
    for (path, methods) in document["paths"].as_object().unwrap() {
        for (method, operation) in methods.as_object().unwrap() {
            let Some(operation) = operation["operationId"].as_str() else {
                continue;
            };
            operations += 1;
            let query = match operation {
                "printable_forms_assistant_template_texts" => format!("?ids={id}"),
                _ => String::new(),
            };
            let uri = path
                .replace("{id}", &id.to_string())
                .replace("{number}", "1")
                + &query;
            let method = Method::from_bytes(method.to_uppercase().as_bytes()).unwrap();
            let reply = api
                .call(As::Assistant, method, &uri, body_of(operation))
                .await;
            if reply.status == StatusCode::FORBIDDEN {
                assert_eq!(reply.code(), "forbidden", "{operation}");
            } else {
                reached.insert(operation.to_string());
            }
        }
    }
    assert!(operations > OPEN.len());
    assert_eq!(reached, OPEN.map(str::to_string).into());
}

#[test]
fn an_assistants_answer_is_the_written_draft_even_when_the_template_has_none_any_more() {
    let details = TemplateDetails {
        draft_unreadable: false,
        state: TemplateState {
            template: Template::new(
                testing::company(),
                TemplateKind::Document,
                TemplateName::new("Contrato").unwrap(),
                None,
                testing::user(),
                DateTime::UNIX_EPOCH,
            ),
            published: Some(testing::published(1, ac_72())),
            draft: None,
            issued_count: 3,
        },
        show_draft: true,
        show_issued_count: true,
    };
    let id = details.state.template.id();
    let written = WrittenDraft {
        id,
        number: 2,
        row_version: 1,
    };
    let answer = |actor: &Actor| {
        serde_json::to_value(WrittenTemplateBody::new(actor, &details, written)).unwrap()
    };
    assert_eq!(
        answer(&testing::assistant()),
        json!({ "data": { "id": id, "draft": { "number": 2, "row_version": 1 } } })
    );
    assert_eq!(answer(&testing::manager())["data"]["name"], "Contrato");
}

#[sqlx::test(migrations = false)]
async fn the_assistant_drafts_and_a_person_publishes(pool: PgPool) {
    let api = api(pool).await;
    let created = api
        .call(
            As::Assistant,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "Contrato", "kind": "document" })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
    let id = created.data()["id"].as_str().unwrap().to_string();
    let receipt = |row_version: i64| json!({ "data": { "id": id, "draft": { "number": 1, "row_version": row_version } } });
    assert_eq!(created.body, receipt(1));

    let template = format!("/printable-forms/templates/{id}");
    let changes = json!([text_insertion("Cláusula primeira")]);
    let preview = api
        .call(
            As::Assistant,
            Method::POST,
            &format!("{template}/draft/edit-preview"),
            Some(json!({ "changes": changes })),
        )
        .await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.body);
    assert_eq!(
        keys(preview.data()),
        [
            "changes",
            "draft",
            "updated_at",
            "updated_by_another",
            "updated_by_name"
        ]
    );
    assert_eq!(
        preview.data()["changes"],
        json!([{ "before": null, "after": paragraph("Cláusula primeira") }])
    );

    let edit = json!({ "draft": preview.data()["draft"], "changes": changes });
    let draft = format!("{template}/draft");
    let edited = api
        .call(As::Assistant, Method::PATCH, &draft, Some(edit.clone()))
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{:?}", edited.body);
    assert_eq!(edited.body, receipt(2));
    let again = api
        .call(As::Assistant, Method::PATCH, &draft, Some(edit))
        .await;
    assert_eq!(
        (again.status, again.code()),
        (StatusCode::CONFLICT, "conflict")
    );

    let read = api.call(As::Assistant, Method::GET, &template, None).await;
    assert_eq!(read.data()["issued_count"], Value::Null);
    assert_eq!(read.data()["draft"]["edited_by_assistant"], true);
    assert_eq!(read.data()["draft"]["definition"]["format"], 2);
    let publish_uri = format!("{template}/publish");
    let publish = |who| {
        api.call(
            who,
            Method::POST,
            &publish_uri,
            Some(json!({ "row_version": 2 })),
        )
    };
    assert_eq!(publish(As::Assistant).await.status, StatusCode::FORBIDDEN);
    assert_eq!(publish(As::Manager).await.status, StatusCode::OK);

    let started = api.call(As::Assistant, Method::POST, &draft, None).await;
    assert_eq!(started.status, StatusCode::CREATED, "{:?}", started.body);
    assert_eq!(keys(started.data()), ["draft", "id"]);
    assert_eq!(
        started.data()["draft"],
        json!({ "number": 2, "row_version": 1 })
    );
}

#[sqlx::test(migrations = false)]
async fn a_change_that_does_not_fit_is_answered_on_its_index_and_saves_nothing(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}/draft/edit-preview");
    let preview = |changes: Value| {
        api.call(
            As::Assistant,
            Method::POST,
            &uri,
            Some(json!({ "changes": changes })),
        )
    };
    let first = preview(json!([text_insertion("Um")])).await;
    let removal = json!({ "op": "remove_block", "position": 7 });
    let edit = json!({
        "draft": first.data()["draft"], "changes": [text_insertion("Um"), removal]
    });
    let refused = api
        .call(
            As::Assistant,
            Method::PATCH,
            &format!("/printable-forms/templates/{id}/draft"),
            Some(edit),
        )
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "invalid");
    assert_eq!(refused.body["error"]["details"][0]["path"], "changes.1");
    let unknown = preview(json!([{ "op": "publish" }])).await;
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    let now = preview(json!([text_insertion("Um")])).await;
    assert_eq!(now.data()["draft"], first.data()["draft"]);
}

#[sqlx::test(migrations = false)]
async fn the_link_and_the_images_give_the_assistant_no_more_than_it_needs(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    images::sent_image(&api, As::Owner, "Fachada", "image").await;
    let listed = api
        .call(As::Assistant, Method::GET, "/printable-forms/images", None)
        .await;
    assert_eq!(listed.body["meta"]["total"], 1);
    assert_eq!(
        keys(&listed.data()[0]),
        [
            "height_px",
            "id",
            "name",
            "purpose",
            "uploaded_at",
            "width_px"
        ]
    );
    let uri = format!("/printable-forms/templates/{id}/image-link");
    let link = api.call(As::Assistant, Method::GET, &uri, None).await;
    assert_eq!(
        link.body,
        json!({ "data": { "url": format!(
            "{APP_URL}/formularios/modelos/{id}/imagens/enviar?empresa={}", api.company
        ) } })
    );
    let foreign = api.call(As::OtherOwner, Method::GET, &uri, None).await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
}

const TEXTS: &str = "/printable-forms/assistant/template-texts";

#[sqlx::test(migrations = false)]
async fn the_texts_of_a_template_hold_everything_it_says(pool: PgPool) {
    let api = api(pool).await;
    let photo = images::sent_image(&api, As::Owner, "Foto da portaria", "image").await;
    let logo = images::sent_image(&api, As::Owner, "Marca da safra", "logo").await;
    let text = |text: &str| json!({ "type": "text", "text": text });
    let bold = |text: &str| json!({ "type": "text", "text": text, "marks": ["bold"] });
    let id = api.create("Contrato de safra").await;
    let uri = format!("/printable-forms/templates/{id}");
    let published = text_document(vec![paragraph("Só na versão publicada")]);
    let saved = api.save(id, published, 1).await;
    let body = json!({ "row_version": saved.data()["draft"]["row_version"] });
    let done = api
        .call(
            As::Owner,
            Method::POST,
            &format!("{uri}/publish"),
            Some(body),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{:?}", done.body);
    let started = api
        .call(As::Owner, Method::POST, &format!("{uri}/draft"), None)
        .await;
    let row_version = started.data()["draft"]["row_version"].as_i64().unwrap();
    let designed = document_definition_json(&DocumentDefinition::empty().into_designed());
    let draft = json!({
        "format": 2, "kind": "document", "data_source": "none", "partner_role": null,
        "free_fields": [
            { "id": "f_abcdefgh", "label": "Prazo combinado", "type": "short_text",
              "max_chars": 60, "required": true }
        ],
        "header": { "logo": { "source": "template", "logo_id": logo },
                    "title": "Título do alto", "subtitle": "Linha de baixo" },
        "footer": { "company": [], "text": "Texto do pé" },
        "style": designed["style"],
        "body": [
            { "type": "paragraph", "align": "left",
              "content": [text("Entregue a Mari"), bold("ana"), text(" Prado")] },
            { "type": "list", "style": "bulleted", "align": "left",
              "items": [{ "content": [text("Item "), bold("um")] }] },
            { "type": "image", "image_id": photo, "width_mm": 40, "align": "center" },
        ],
        "signatures": null
    });
    let saved = api.save(id, draft, row_version).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    let answer = api
        .call(
            As::Assistant,
            Method::GET,
            &format!("{TEXTS}?ids={id}"),
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.body);
    assert_eq!(
        answer.body,
        json!({ "data": [{ "id": id, "texts": [
            "Contrato de safra", "Entregue a Mariana Prado", "Foto da portaria", "Item um",
            "Linha de baixo", "Marca da safra", "Prazo combinado", "Só na versão publicada",
            "Texto do pé", "Título do alto",
        ] }] })
    );
}

#[sqlx::test(migrations = false)]
async fn a_template_that_cannot_be_read_whole_has_no_texts(pool: PgPool) {
    let api = api(pool).await;
    let readable = api.create("Legível").await;
    let newer = api.create("De outra versão").await;
    sqlx::query(
        "UPDATE printable_forms.template_versions
         SET definition = jsonb_set(definition, '{format}', '99') WHERE template_id = $1",
    )
    .bind(newer)
    .execute(&api.pool)
    .await
    .unwrap();
    let foreign = api
        .call(
            As::OtherOwner,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "Alheio", "kind": "document" })),
        )
        .await;
    let foreign = foreign.data()["id"].as_str().unwrap().to_string();
    let uri = format!("{TEXTS}?ids={newer},{foreign},{readable}");
    let answer = api.call(As::Assistant, Method::GET, &uri, None).await;
    assert_eq!(
        answer.body,
        json!({ "data": [{ "id": readable, "texts": ["Legível"] }] })
    );
}

#[sqlx::test(migrations = false)]
async fn the_texts_exist_only_for_an_assistant_and_a_list_of_ids(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let uri = format!("{TEXTS}?ids={id}");
    for who in [As::Owner, As::Manager, As::Nobody, As::Key] {
        let refused = api.call(who, Method::GET, &uri, None).await;
        assert_eq!(refused.status, StatusCode::NOT_FOUND);
    }
    for bad in ["?ids=", "?ids=abc", &format!("?ids={id},abc")] {
        let uri = format!("{TEXTS}{bad}");
        let refused = api.call(As::Assistant, Method::GET, &uri, None).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused.code(), "invalid");
    }
}
