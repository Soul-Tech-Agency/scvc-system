use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, patch, post};
use serde_json::{Value, json};

use super::writes::{Shared, write, write_api};
use super::{COMPANY, FULL, TOKEN, WRITER, server_with};
use crate::privacy::UNAVAILABLE;
use crate::templates;

const CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000101";
const RECEIPT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000102";
const NOTICE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000103";
const PHOTO: &str = "0190a8a8-7b1c-7c3e-8f00-000000000111";
const PORTRAIT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000112";

#[derive(Clone)]
struct World {
    texts: HashMap<&'static str, Vec<&'static str>>,
    /// How many templates one answer of the texts holds.
    room: usize,
    failing: bool,
    designed: bool,
    drafted: bool,
    /// Templates and images beyond the named ones.
    more: usize,
    link: Value,
    definition: Value,
    preview: Value,
    asked: Vec<String>,
}

type Shown = Arc<Mutex<World>>;

fn paragraph(content: Value) -> Value {
    json!({ "type": "paragraph", "align": "left", "content": content })
}

fn said(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

impl Default for World {
    fn default() -> Self {
        Self {
            texts: [
                (CONTRACT, vec!["Contrato", "Entrega no armazém"]),
                (RECEIPT, vec!["Recibo"]),
                (NOTICE, vec!["Aviso"]),
            ]
            .into(),
            room: 100,
            failing: false,
            designed: true,
            drafted: true,
            more: 0,
            link: json!("https://app.example.com/formularios/modelos/x/imagens/enviar?empresa=y"),
            definition: json!({
                "format": 2, "partner_role": "seller",
                "free_fields": [{ "id": "f_abcdefgh", "label": "Prazo", "type": "date", "required": false }],
                "body": [paragraph(json!([said("Entrega no armazém")]))],
            }),
            preview: json!({
                "draft": { "number": 2, "row_version": 7, "definition_sha256": "ab" },
                "updated_at": "2026-12-26T01:30:00Z", "updated_by_another": true,
                "updated_by_name": "Rui Costa",
                "changes": [{
                    "before": paragraph(json!([said("Entrega no armazém")])),
                    "after": paragraph(json!([
                        said("Entrega a "), { "type": "variable", "key": "partner.name", "marks": ["bold"] },
                        { "type": "line_break" }, said("Prazo: "), { "type": "free_field", "id": "f_abcdefgh" },
                    ])),
                }],
            }),
            asked: Vec::new(),
        }
    }
}

fn summary(id: &str, name: &str) -> Value {
    json!({ "id": id, "name": name, "status": "published" })
}

fn extra(kind: usize, index: usize) -> String {
    format!("0190a8a8-7b1c-7c3e-8f0{kind}-{index:012}")
}

fn page_of(rows: Vec<Value>, query: &HashMap<String, String>) -> Json<Value> {
    assert_eq!(query["per_page"], "100");
    let page: usize = query["page"].parse().unwrap();
    let total = rows.len();
    let rows: Vec<Value> = rows.into_iter().skip((page - 1) * 100).take(100).collect();
    Json(json!({ "data": rows, "meta": { "page": page, "per_page": 100, "total": total } }))
}

fn refused(status: StatusCode, code: &str, message: &str) -> Response {
    let error = json!({ "error": { "code": code, "message": message } });
    (status, Json(error)).into_response()
}

fn templates_api(resource: String, ledger: Shared, world: Shown) -> Router {
    let (texts, one, version) = (world.clone(), world.clone(), world.clone());
    let (limits, link, edit) = (world.clone(), world.clone(), world.clone());
    let (images, list) = (world.clone(), world);
    let (creates, edits) = (ledger.clone(), ledger.clone());
    write_api(resource, ledger)
        .route(
            "/printable-forms/limits",
            get(move || async move {
                let designed = limits.lock().unwrap().designed;
                Json(json!({ "data": { "designed_format": designed } }))
            }),
        )
        .route(
            "/printable-forms/document-catalog",
            get(|| async {
                Json(json!({ "data": {
                    "groups": [{ "key": "partner", "label": null,
                                 "variables": [{ "key": "partner.name", "label": "Nome" }] }],
                    "partner_roles": [{ "key": "seller", "label": "Vendedor" }],
                    "free_field_types": [],
                } }))
            }),
        )
        .route(
            "/printable-forms/images",
            get(
                move |Query(query): Query<HashMap<String, String>>| async move {
                    let mut rows = vec![
                        json!({ "id": PHOTO, "name": "Fachada" }),
                        json!({ "id": PORTRAIT, "name": "Foto do Funcionário" }),
                    ];
                    rows.extend((0..images.lock().unwrap().more).map(
                        |index| json!({ "id": extra(2, index), "name": format!("Imagem {index}") }),
                    ));
                    page_of(rows, &query)
                },
            ),
        )
        .route(
            "/printable-forms/assistant/template-texts",
            get(
                move |Query(query): Query<HashMap<String, String>>| async move {
                    let mut world = texts.lock().unwrap();
                    world.asked.push(query["ids"].clone());
                    if world.failing {
                        return refused(StatusCode::INTERNAL_SERVER_ERROR, "internal", "Erro.");
                    }
                    let data: Vec<Value> = query["ids"]
                        .split(',')
                        .filter_map(|id| {
                            let more = (0..world.more).any(|index| extra(1, index) == id);
                            let texts = world.texts.get(id).cloned();
                            Some((id, texts.or(more.then(|| vec!["Modelo"]))?))
                        })
                        .enumerate()
                        .map(|(index, (id, texts))| {
                            let texts = (index < world.room).then_some(texts);
                            json!({ "id": id, "texts": texts })
                        })
                        .collect();
                    Json(json!({ "data": data })).into_response()
                },
            ),
        )
        .route(
            "/printable-forms/templates",
            get(
                move |Query(query): Query<HashMap<String, String>>| async move {
                    let mut rows = vec![
                        summary(NOTICE, "Aviso"),
                        summary(CONTRACT, "Contrato"),
                        summary(RECEIPT, "Recibo"),
                    ];
                    rows.extend(
                        (0..list.lock().unwrap().more)
                            .map(|index| summary(&extra(1, index), &format!("Modelo {index}"))),
                    );
                    page_of(rows, &query)
                },
            )
            .post(move |headers: HeaderMap, Json(body): Json<Value>| {
                write(
                    creates.clone(),
                    headers,
                    "POST",
                    "/printable-forms/templates".to_owned(),
                    body,
                )
            }),
        )
        .route(
            "/printable-forms/templates/{id}",
            get(move |Path(id): Path<String>| async move {
                let world = one.lock().unwrap();
                let draft =
                    json!({ "number": 2, "row_version": 7, "definition": world.definition });
                Json(json!({ "data": {
                    "id": id, "name": "Contrato", "published_version": 1,
                    "draft": world.drafted.then_some(draft),
                } }))
            }),
        )
        .route(
            "/printable-forms/templates/{id}/versions/{number}",
            get(move || async move {
                let definition = version.lock().unwrap().definition.clone();
                Json(json!({ "data": { "number": 1, "definition": definition } }))
            }),
        )
        .route(
            "/printable-forms/templates/{id}/image-link",
            get(move || async move {
                let url = link.lock().unwrap().link.clone();
                Json(json!({ "data": { "url": url } }))
            }),
        )
        .route(
            "/printable-forms/templates/{id}/draft/edit-preview",
            post(move |Json(body): Json<Value>| async move {
                if body["changes"][0]["position"] == 9 {
                    let error = json!({ "error": {
                        "code": "invalid", "message": "Confira os itens.",
                        "details": [{ "path": "changes.0", "message": "Este trecho não existe." }],
                    } });
                    return (StatusCode::UNPROCESSABLE_ENTITY, Json(error)).into_response();
                }
                let preview = edit.lock().unwrap().preview.clone();
                Json(json!({ "data": preview })).into_response()
            }),
        )
        .route(
            "/printable-forms/templates/{id}/draft",
            patch(
                move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                    let path = format!("/printable-forms/templates/{id}/draft");
                    write(edits.clone(), headers, "PATCH", path, body)
                },
            ),
        )
}

struct Desk {
    server: super::Server,
    ledger: Shared,
    world: Shown,
}

async fn desk(change: impl FnOnce(&mut World)) -> Desk {
    let mut world = World::default();
    change(&mut world);
    let world = Arc::new(Mutex::new(world));
    let ledger = Shared::default();
    let (writes, shown) = (ledger.clone(), world.clone());
    let server = server_with(move |resource| templates_api(resource, writes, shown)).await;
    Desk {
        server,
        ledger,
        world,
    }
}

impl Desk {
    async fn read(&self, operation: &str, path: Value, query: Value) -> (bool, Value) {
        let operation = format!("printable_forms_{operation}");
        let arguments = json!({ "operation_id": operation, "path": path, "query": query });
        let (is_error, text) = self.server.call_as(FULL, "read", arguments).await;
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (is_error, value)
    }

    async fn preview(&self, operation: &str, id: Option<&str>, body: Value) -> (bool, Value) {
        let mut item =
            json!({ "operation_id": format!("printable_forms_{operation}"), "body": body });
        if let Some(id) = id {
            item["path_params"] = json!({ "id": id });
        }
        if item["body"].is_null() {
            item.as_object_mut().unwrap().remove("body");
        }
        let arguments = json!({ "items": [item] });
        let (is_error, text) = self.server.call_as(FULL, "preview_write", arguments).await;
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (is_error, value)
    }

    async fn edit(&self) -> (bool, Value) {
        self.preview("template_draft_edit", Some(CONTRACT), replacing(0))
            .await
    }

    async fn link(&self, ids: Value) -> (bool, String) {
        let arguments = json!({ "company_id": COMPANY, "target": "template_image", "ids": ids });
        self.server
            .call_as(FULL, "attachment_upload_link", arguments)
            .await
    }
}

fn replacing(position: u64) -> Value {
    json!({ "changes": [
        { "op": "replace_block", "position": position, "block": paragraph(json!([said("Entrega a ")])) },
    ] })
}

fn names(list: &Value) -> Vec<&str> {
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect()
}

fn refusal(answer: (bool, Value)) -> String {
    let (is_error, text) = answer;
    assert!(is_error, "{text}");
    text.as_str().unwrap().to_owned()
}

#[tokio::test]
async fn the_list_holds_only_templates_whose_texts_were_read_and_tells_no_total() {
    let desk = desk(|world| {
        world.texts.insert(
            CONTRACT,
            vec!["Contrato", "Fale com o FUNCIONARIO, no pátio"],
        );
        world.texts.remove(NOTICE);
    })
    .await;
    let (is_error, list) = desk.read("template_list", json!({}), json!({})).await;
    assert!(!is_error, "{list}");
    assert_eq!(names(&list), ["Recibo"]);
    assert_eq!(
        list["meta"],
        json!({ "page": 1, "per_page": 20, "has_more": false })
    );
}

#[tokio::test]
async fn the_pages_of_the_list_are_of_what_may_be_seen() {
    let desk = desk(|world| {
        world.texts.insert(NOTICE, vec!["CPF 111.444.777-35"]);
    })
    .await;
    let page = |number: u32| json!({ "page": number, "per_page": 1 });
    let (_, first) = desk.read("template_list", json!({}), page(1)).await;
    let (_, second) = desk.read("template_list", json!({}), page(2)).await;
    let (_, third) = desk.read("template_list", json!({}), page(3)).await;
    assert_eq!(names(&first), ["Contrato"]);
    assert_eq!(first["meta"]["has_more"], true);
    assert_eq!(names(&second), ["Recibo"]);
    assert_eq!(second["meta"]["has_more"], false);
    assert!(names(&third).is_empty());
    for bad in [json!({ "page": 0 }), json!({ "per_page": 101 })] {
        refusal(desk.read("template_list", json!({}), bad).await);
    }
}

#[tokio::test]
async fn what_did_not_fit_in_an_answer_is_asked_again_and_never_shown_unread() {
    let two_answers = desk(|world| world.room = 2).await;
    let (_, list) = two_answers
        .read("template_list", json!({}), json!({}))
        .await;
    assert_eq!(names(&list), ["Aviso", "Contrato", "Recibo"]);
    assert_eq!(
        two_answers.world.lock().unwrap().asked.last().unwrap(),
        RECEIPT
    );

    let nothing_fits = desk(|world| world.room = 0).await;
    let (_, list) = nothing_fits
        .read("template_list", json!({}), json!({}))
        .await;
    assert!(names(&list).is_empty());
    assert_eq!(nothing_fits.world.lock().unwrap().asked.len(), 1);
}

#[tokio::test]
async fn a_failed_reading_of_the_texts_refuses_the_whole_list() {
    let desk = desk(|world| world.failing = true).await;
    let text = refusal(desk.read("template_list", json!({}), json!({})).await);
    assert!(!text.contains("Contrato"), "{text}");
}

#[tokio::test]
async fn an_image_named_after_an_employee_is_left_out_of_the_images() {
    let desk = desk(|_| {}).await;
    let (_, list) = desk.read("image_list", json!({}), json!({})).await;
    assert_eq!(names(&list), ["Fachada"]);
    assert!(list["meta"].get("total").is_none());
}

#[tokio::test]
async fn every_operation_by_id_refuses_the_whole_template() {
    let desk = desk(|world| {
        world
            .texts
            .insert(CONTRACT, vec!["Contrato", "Funcionário"]);
    })
    .await;
    let id = json!({ "id": CONTRACT });
    let version = json!({ "id": CONTRACT, "number": 1 });
    for answer in [
        desk.read("template_get", id, json!({})).await,
        desk.read("template_version_get", version, json!({})).await,
        desk.preview("template_draft_start", Some(CONTRACT), Value::Null)
            .await,
        desk.edit().await,
    ] {
        assert!(refusal(answer).ends_with(UNAVAILABLE));
    }
    assert_eq!(
        desk.link(json!([CONTRACT])).await,
        (true, UNAVAILABLE.to_owned())
    );
    assert!(desk.ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_name_split_by_the_formatting_of_an_older_version_refuses_it() {
    let desk = desk(|world| {
        world.definition["body"] = json!([paragraph(json!([
            said("Fale com Func"),
            { "type": "text", "text": "ionário", "marks": ["bold"] },
        ]))]);
    })
    .await;
    let version = json!({ "id": CONTRACT, "number": 1 });
    let answer = desk.read("template_version_get", version, json!({})).await;
    assert_eq!(refusal(answer), UNAVAILABLE);
}

#[tokio::test]
async fn the_preview_of_an_edit_shows_it_whole_and_binds_the_draft_it_read() {
    let desk = desk(|_| {}).await;
    let (is_error, shown) = desk.edit().await;
    assert!(!is_error, "{shown}");
    let lines = json!([
        "Modelo: \"Contrato\"",
        "Rascunho alterado por Rui Costa em 25/12/2026.",
        "1. Troca o trecho 1",
        "Sai · Parágrafo, à esquerda",
        "Sai · Texto: \"Entrega no armazém\"",
        "Entra · Parágrafo, à esquerda",
        "Entra · Texto: \"Entrega a \" [Vendedor › Nome] [quebra de linha] \"Prazo: \" [Campo › \"Prazo\"]",
        "Entra · Negrito: [Vendedor › Nome]",
    ]);
    let item = &shown["items"][0];
    assert_eq!(
        item["lines"].as_array().unwrap()[1..],
        lines.as_array().unwrap()[..]
    );
    assert!(item["after"].get("draft").is_none(), "{item}");
    let write = &desk.ledger.lock().unwrap().previews[0][0];
    assert_eq!(
        write["body"]["draft"],
        json!({ "number": 2, "row_version": 7, "definition_sha256": "ab" })
    );
    assert_eq!(write["body"]["changes"], replacing(0)["changes"]);
    assert_eq!(
        write["summary"].as_array().unwrap()[1..],
        lines.as_array().unwrap()[..]
    );
}

#[tokio::test]
async fn the_identity_of_the_draft_is_neither_described_nor_accepted() {
    let desk = desk(|_| {}).await;
    let id = "printable_forms_template_draft_edit";
    let (_, text) = desk
        .server
        .call_as(
            FULL,
            "describe_operation",
            json!({ "operation_id": id, "company_id": COMPANY }),
        )
        .await;
    let described: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(described["body"]["required"], json!(["changes"]));
    assert!(described["body"]["properties"].get("draft").is_none());
    let mut body = replacing(0);
    body["draft"] = json!({ "number": 2, "row_version": 7, "definition_sha256": "ab" });
    let text = refusal(
        desk.preview("template_draft_edit", Some(CONTRACT), body)
            .await,
    );
    assert_eq!(text, "Item 0: body: campo desconhecido draft.");
}

#[tokio::test]
async fn an_edit_that_names_an_employee_is_refused_wherever_the_name_is() {
    let by = |change: fn(&mut World)| async move { refusal(desk(change).await.edit().await) };
    for text in [
        by(|world| world.preview["changes"][0]["after"] = paragraph(json!([said("Funcionário")])))
            .await,
        by(|world| {
            world.preview["changes"][0]["after"] =
                json!({ "type": "image", "image_id": PORTRAIT, "width_mm": 40, "align": "left" });
        })
        .await,
    ] {
        assert!(text.ends_with(UNAVAILABLE), "{text}");
    }
    let desk = desk(|_| {}).await;
    let body = json!({ "changes": [
        { "op": "insert_block", "position": 0, "block": paragraph(json!([said("Func"), said("ionário")])) },
    ] });
    let text = refusal(
        desk.preview("template_draft_edit", Some(CONTRACT), body)
            .await,
    );
    assert!(text.ends_with(UNAVAILABLE), "{text}");
    let body = json!({ "name": "Ficha do funcionario", "kind": "document" });
    let text = refusal(desk.preview("template_create", None, body).await);
    assert!(text.ends_with(UNAVAILABLE), "{text}");
}

#[tokio::test]
async fn a_change_that_cannot_be_shown_whole_is_refused() {
    let long = "a".repeat(9_000);
    let one =
        desk(|world| world.preview["changes"][0]["after"] = paragraph(json!([said(&long)]))).await;
    assert!(refusal(one.edit().await).ends_with(templates::TEXT_TOO_LONG));

    let many = desk(|world| {
        let change = world.preview["changes"][0].clone();
        world.preview["changes"] = json!(vec![change; 10]);
    })
    .await;
    let change = replacing(0)["changes"][0].clone();
    let body = json!({ "changes": vec![change; 10] });
    let text = refusal(
        many.preview("template_draft_edit", Some(CONTRACT), body)
            .await,
    );
    assert!(text.ends_with(templates::TOO_MANY_CHANGES), "{text}");

    let heavy = desk(|world| world.preview["heavy"] = json!("a".repeat(1024 * 1024))).await;
    assert!(refusal(heavy.edit().await).ends_with(templates::TOO_MANY_CHANGES));
}

#[tokio::test]
async fn a_refused_change_says_which_one_and_why() {
    let desk = desk(|_| {}).await;
    let answer = desk
        .preview("template_draft_edit", Some(CONTRACT), replacing(9))
        .await;
    assert_eq!(
        refusal(answer),
        "Item 0: Confira os itens. changes.0: Este trecho não existe."
    );
}

#[tokio::test]
async fn an_employee_registered_after_the_preview_stops_the_writes() {
    let desk = desk(|_| {}).await;
    let (_, shown) = desk.edit().await;
    desk.world
        .lock()
        .unwrap()
        .texts
        .insert(CONTRACT, vec!["Funcionário"]);
    let apply = shown["apply"].clone();
    let answer = desk.server.call_as(FULL, "apply_confirmed", apply).await;
    assert_eq!(answer, (true, UNAVAILABLE.to_owned()));
    assert_eq!(desk.ledger.lock().unwrap().runs, 0);
}

#[tokio::test]
async fn a_draft_changed_after_the_preview_asks_for_another_one() {
    let desk = desk(|_| {}).await;
    let (_, shown) = desk.edit().await;
    let conflict = json!({ "error": { "code": "conflict", "message": "Outra pessoa." } });
    desk.ledger
        .lock()
        .unwrap()
        .answers
        .insert(0, (StatusCode::CONFLICT, conflict));
    let apply = shown["apply"].clone();
    let (_, text) = desk.server.call_as(FULL, "apply_confirmed", apply).await;
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["items"][0]["message"], templates::DRAFT_CHANGED);
}

#[tokio::test]
async fn a_new_template_and_a_new_draft_say_what_they_make() {
    let desk = desk(|_| {}).await;
    let body = json!({ "name": "Recibo \"novo\"", "kind": "document" });
    let (_, shown) = desk.preview("template_create", None, body).await;
    assert_eq!(
        shown["items"][0]["lines"][1],
        "Modelo novo: \"Recibo \\\"novo\\\"\""
    );
    desk.world.lock().unwrap().drafted = false;
    let (_, shown) = desk
        .preview("template_draft_start", Some(CONTRACT), Value::Null)
        .await;
    assert_eq!(
        shown["items"][0]["lines"][2],
        "O rascunho começa igual à versão 1"
    );
}

#[tokio::test]
async fn a_template_with_an_open_draft_starts_no_other() {
    let desk = desk(|_| {}).await;
    let started = desk
        .preview("template_draft_start", Some(CONTRACT), Value::Null)
        .await;
    assert!(refusal(started).ends_with(templates::DRAFT_OPEN));
    assert!(desk.ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn an_employee_who_changed_the_draft_is_another_person_and_the_edit_goes_on() {
    let sentence = "Rascunho alterado por outra pessoa em 25/12/2026.";
    for (another, expected) in [(true, Some(sentence)), (false, None)] {
        let desk = desk(|world| {
            world.preview["updated_by_name"] = json!("Funcionário");
            world.preview["updated_by_another"] = json!(another);
        })
        .await;
        let (is_error, shown) = desk.edit().await;
        assert!(!is_error, "{shown}");
        let changed = shown["items"][0]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .find(|line| line.starts_with("Rascunho alterado"));
        assert_eq!(changed, expected);
        let writes = json!(desk.ledger.lock().unwrap().previews);
        assert_eq!(writes[0][0]["body"]["draft"]["row_version"], 7);
        for said in [shown.to_string(), writes.to_string()] {
            assert!(!said.contains("Funcionário"), "{said}");
            assert!(!said.contains("updated_by"), "{said}");
        }
    }
}

#[tokio::test]
async fn a_draft_replaced_while_it_is_read_refuses_the_preview() {
    for part in ["number", "row_version"] {
        let desk = desk(|world| world.preview["draft"][part] = json!(3)).await;
        assert!(refusal(desk.edit().await).ends_with(templates::DRAFT_CHANGED));
        assert!(desk.ledger.lock().unwrap().previews.is_empty());
    }
}

#[tokio::test]
async fn long_lists_have_no_gap_and_no_repetition() {
    for more in [197, 230] {
        let desk = desk(|world| {
            world.more = more;
            world.room = 40;
            world.texts.insert(CONTRACT, vec!["Funcionário"]);
        })
        .await;
        for (operation, named, prefix) in [
            ("template_list", vec!["Aviso", "Recibo"], "Modelo"),
            ("image_list", vec!["Fachada"], "Imagem"),
        ] {
            let mut expected: Vec<String> = named.into_iter().map(str::to_owned).collect();
            expected.extend((0..more).map(|index| format!("{prefix} {index}")));
            let mut found = Vec::new();
            for page in 1.. {
                let query = json!({ "page": page, "per_page": 50 });
                let (is_error, list) = desk.read(operation, json!({}), query).await;
                assert!(!is_error, "{list}");
                found.extend(names(&list).into_iter().map(str::to_owned));
                if list["meta"]["has_more"] == false {
                    break;
                }
            }
            assert_eq!(found, expected);
        }
    }

    let desk = desk(|world| {
        world.more = 230;
        world.preview["changes"][0]["after"] = json!({
            "type": "image", "image_id": extra(2, 225), "width_mm": 40, "align": "left",
        });
    })
    .await;
    let (_, shown) = desk.edit().await;
    assert!(shown.to_string().contains("Imagem 225"), "{shown}");
}

#[tokio::test]
async fn before_the_new_look_is_on_nothing_is_created_or_changed() {
    let desk = desk(|world| world.designed = false).await;
    let body = json!({ "name": "Recibo", "kind": "document" });
    let create = desk.preview("template_create", None, body).await;
    for text in [refusal(create), refusal(desk.edit().await)] {
        assert!(text.ends_with(templates::NOT_YET), "{text}");
    }
}

#[tokio::test]
async fn publishing_and_issuing_are_sent_to_the_screen() {
    let desk = desk(|_| {}).await;
    for operation in ["template_publish", "issued_form_issue"] {
        let text = refusal(desk.preview(operation, None, Value::Null).await);
        assert!(text.ends_with(templates::NO_PUBLISHING), "{text}");
    }
}

#[tokio::test]
async fn the_link_of_an_image_comes_from_the_system_or_is_unavailable() {
    let ready = desk(|_| {}).await;
    let (is_error, text) = ready.link(json!([CONTRACT])).await;
    assert!(!is_error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert!(
        answer["message"]
            .as_str()
            .unwrap()
            .starts_with(templates::OPEN_IMAGE)
    );
    assert!(ready.link(json!([CONTRACT, RECEIPT])).await.0);

    let none = desk(|world| world.link = Value::Null).await;
    assert_eq!(
        none.link(json!([CONTRACT])).await,
        (true, templates::NO_LINK.to_owned())
    );
}

#[tokio::test]
async fn no_answer_of_a_tool_holds_what_only_this_server_read() {
    const ONLY_HERE: &str = "Texto que so o servidor le";
    let desk = desk(|world| {
        world.texts.insert(CONTRACT, vec!["Contrato", ONLY_HERE]);
    })
    .await;
    let id = json!({ "id": CONTRACT });
    let version = json!({ "id": CONTRACT, "number": 1 });
    let (_, edited) = desk.edit().await;
    let applied = desk
        .server
        .call_as(FULL, "apply_confirmed", edited["apply"].clone())
        .await;
    let answers = [
        desk.read("template_list", json!({}), json!({})).await.1,
        desk.read("template_get", id, json!({})).await.1,
        desk.read("template_version_get", version, json!({}))
            .await
            .1,
        json!(desk.link(json!([CONTRACT])).await.1),
        edited,
        json!(applied.1),
    ];
    assert!(desk.world.lock().unwrap().asked.len() >= answers.len());
    for answer in answers {
        assert!(!answer.to_string().contains(ONLY_HERE), "{answer}");
    }
}

#[tokio::test]
async fn no_tool_offers_or_reads_what_only_this_server_reads() {
    let desk = desk(|_| {}).await;
    let (_, listed) = desk
        .server
        .call_as(FULL, "list_operations", json!({ "company_id": COMPANY }))
        .await;
    for operation in [
        "assistant_template_texts",
        "template_image_link",
        "template_draft_edit_preview",
    ] {
        assert!(!listed.contains(operation), "{operation}");
        let path = json!({ "id": CONTRACT });
        let text = refusal(desk.read(operation, path, json!({})).await);
        assert_eq!(text, "Operação não disponível para o assistente.");
    }
    for token in [TOKEN, WRITER] {
        let arguments = json!({ "operation_id": "printable_forms_template_list" });
        let (is_error, text) = desk.server.call_as(token, "read", arguments).await;
        assert!(is_error, "{text}");
    }
}
