//! #150 AC-15: the assistant marks and undoes "Não lançar" only through a preview that names the
//! exit and both weights, never picks the exit, and posts a possible duplicate only after the
//! person answers. The API is faked.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::response::Json;
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, EMPLOYEE, FULL, server_with};

const TICKET: &str = "0190a8a8-7b1c-7c3e-8f00-000000000150";
const HELD: &str = "0190a8a8-7b1c-7c3e-8f00-000000000151";
const MARKED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000152";
const POSTED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000153";
const LONELY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000154";
const WEIGHED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000155";
const OWN: &str = "0190a8a8-7b1c-7c3e-8f00-000000000156";
const OWN_MARKED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000157";
const EXIT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000161";
const MANUAL: &str = "0190a8a8-7b1c-7c3e-8f00-000000000162";
const HIDDEN: &str = "0190a8a8-7b1c-7c3e-8f00-000000000163";
const DELETED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000171";
const ANA: &str = "0190a8a8-7b1c-7c3e-8f00-000000000181";

type Sent = Arc<Mutex<Vec<(String, Value)>>>;

fn ticket(id: &str) -> Value {
    let status = match id {
        HELD | OWN => "rejected",
        MARKED | OWN_MARKED => "skipped",
        POSTED => "posted",
        _ => "awaiting_links",
    };
    json!({ "data": {
        "id": id, "scale_code": "1234", "second_weighing_at": "2026-10-14T02:30:00Z",
        "final_weight_kg": "30000", "stock_status": status, "direction": "outbound",
        "product": { "name": "SOJA", "product_name": "Soja", "product_category": "grain" },
        "participants": [{ "partner_type": "producer", "own_stock": matches!(id, OWN | OWN_MARKED) }],
        "possible_duplicates": match id {
            HELD => json!([{ "ticket_id": MARKED, "scale_code": "1200", "do_not_post": true, "removed_at_scale": true }]),
            WEIGHED => json!([{ "ticket_id": MANUAL, "scale_code": "M-12", "do_not_post": false, "removed_at_scale": false }]),
            _ => json!([]),
        },
        "do_not_post": if matches!(id, MARKED | OWN_MARKED) {
            json!({ "covered_by": "movement", "covered_by_id": EXIT, "exit": {
                "occurred_at": "2026-10-13T12:00:00Z", "code": null, "partner_id": ANA,
                "partner_name": "Ana Souza", "quantity_kg": "29500",
            } })
        } else {
            Value::Null
        },
    } })
}

fn exits(id: &str) -> Value {
    if id == LONELY {
        return json!({ "data": [], "has_more": false });
    }
    json!({ "data": [
        { "covered_by": "movement", "covered_by_id": EXIT, "code": null,
          "occurred_at": "2026-10-13T12:00:00Z", "partner_id": ANA, "partner_name": "Ana Souza",
          "quantity_kg": "29500", "free_kg": "29500", "difference_kg": "500", "covers": [],
          "moved_from_ticket_id": null },
        { "covered_by": "manual_ticket", "covered_by_id": MANUAL, "code": "M-12",
          "occurred_at": "2026-10-12T12:00:00Z", "partner_id": EMPLOYEE, "partner_name": "Funcionário",
          "quantity_kg": "60000", "free_kg": "30000", "difference_kg": "0",
          "covers": [{ "ticket_id": DELETED, "scale_code": "1199", "weight_kg": "30000", "removed_at_scale": true }],
          "moved_from_ticket_id": DELETED },
        { "covered_by": "movement", "covered_by_id": HIDDEN, "code": null,
          "occurred_at": "2026-10-11T12:00:00Z", "partner_id": null, "partner_name": null,
          "quantity_kg": null, "free_kg": null, "difference_kg": null, "covers": [],
          "moved_from_ticket_id": null },
    ], "has_more": false })
}

async fn server() -> (super::Server, Sent) {
    let sent = Sent::default();
    let record = |name: &'static str| {
        let sent = sent.clone();
        post(move |Json(body): Json<Value>| {
            let sent = sent.clone();
            async move {
                sent.lock().unwrap().push((name.to_owned(), body));
                Json(json!({ "data": { "id": TICKET } }))
            }
        })
    };
    let (mark, undo, repost) = (record("mark"), record("undo"), record("repost"));
    let removed = sent.clone();
    let remove = move |Json(body): Json<Value>| {
        let sent = removed.clone();
        async move {
            sent.lock().unwrap().push(("remove".to_owned(), body));
            Json(json!({ "data": { "id": TICKET } }))
        }
    };
    let server = server_with(move |resource| {
        write_api(resource, Shared::default())
            .route(
                "/tickets/{id}",
                get(|Path(id): Path<String>| async move { Json(ticket(&id)) }).delete(remove),
            )
            .route(
                "/tickets/{id}/covering-exits",
                get(|Path(id): Path<String>| async move { Json(exits(&id)) }),
            )
            .route("/tickets/{id}/do-not-post", mark)
            .route("/tickets/{id}/do-not-post/undo", undo)
            .route("/tickets/{id}/repost", repost)
    })
    .await;
    (server, sent)
}

async fn call(server: &super::Server, tool: &str, arguments: Value) -> Value {
    let (is_error, text) = server.call_as(FULL, tool, arguments).await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

async fn preview(server: &super::Server, operation: &str, id: &str, body: Value) -> Value {
    call(
        server,
        "preview_write",
        json!({ "company_id": COMPANY, "items": [
            { "operation_id": operation, "path_params": { "id": id }, "body": body },
        ] }),
    )
    .await
}

async fn mark(server: &super::Server, id: &str, body: Value) -> Value {
    preview(server, crate::do_not_post::MARK, id, body).await
}

fn lines(shown: &Value) -> Vec<&str> {
    shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn assert_waits(shown: &Value, code: &str) {
    assert_eq!(shown["items"][0]["ready"], false, "{shown}");
    assert_eq!(shown["items"][0]["check"]["code"], code, "{shown}");
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn a_mark_without_an_exit_lists_the_candidates_and_asks() {
    let (server, sent) = server().await;

    let shown = mark(&server, TICKET, json!({ "reason": "Venda digitada antes" })).await;
    let unknown = mark(
        &server,
        TICKET,
        json!({ "covered_by": "movement", "covered_by_id": MANUAL, "reason": "Venda digitada antes" }),
    )
    .await;
    let none = mark(&server, LONELY, json!({ "reason": "Venda digitada antes" })).await;

    for shown in [&shown, &unknown] {
        assert_waits(shown, "covering_exit_required");
        let lines = lines(shown);
        assert!(
            lines.contains(&"Pode ser: saída digitada de 13/10/2026, Ana Souza, 29.500 kg"),
            "{lines:?}"
        );
        assert!(
            shown["items"][0]["check"]["hint"]
                .as_str()
                .unwrap()
                .contains("Nunca escolha por ele"),
            "{shown}"
        );
        assert_eq!(
            shown["items"][0]["detail"]["covering_exits"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }
    assert!(!shown.to_string().contains("Funcionário"), "{shown}");
    assert_waits(&none, "covering_exit_required");
    assert!(sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_mark_shows_the_exit_and_both_weights_and_confirms_only_what_it_showed() {
    let (server, sent) = server().await;

    let shown = mark(
        &server,
        TICKET,
        json!({ "covered_by": "movement", "covered_by_id": EXIT, "reason": "Venda digitada antes" }),
    )
    .await;
    assert_eq!(
        lines(&shown),
        [
            "Empresa: Fazenda Boa",
            "Ticket 1234, de 13/10/2026: Soja, 30.000 kg",
            "Já lançado à mão: saída digitada de 13/10/2026, Ana Souza, 29.500 kg",
            "O ticket tem 500 kg a mais que a saída digitada. O estoque fica com o que foi digitado.",
            "Há outras saídas que podem cobrir este ticket. Confira se é esta.",
            "Ao confirmar, o ticket não vai para o estoque e não gera venda.",
        ]
    );
    call(&server, "apply_confirmed", shown["apply"].clone()).await;

    let moved = mark(
        &server,
        TICKET,
        json!({ "covered_by": "manual_ticket", "covered_by_id": MANUAL,
                "reason": "Venda digitada antes", "confirmed_difference_kg": "7" }),
    )
    .await;
    let shown = lines(&moved);
    assert!(
        shown.contains(&"Já lançado à mão: ticket manual M-12 de 12/10/2026, comprador não informado, 60.000 kg (restam 30.000 kg)"),
        "{shown:?}"
    );
    assert!(
        shown.contains(&"A saída passa do ticket 1199, excluído na balança, para este ticket."),
        "{shown:?}"
    );
    assert!(shown.contains(&"O ticket e a saída digitada têm o mesmo peso."));
    call(&server, "apply_confirmed", moved["apply"].clone()).await;

    let sent = sent.lock().unwrap();
    assert_eq!(
        *sent,
        [
            (
                "mark".to_owned(),
                json!({ "covered_by": "movement", "covered_by_id": EXIT,
                        "reason": "Venda digitada antes", "confirmed_difference_kg": "500",
                        "moved_from_ticket_id": null })
            ),
            (
                "mark".to_owned(),
                json!({ "covered_by": "manual_ticket", "covered_by_id": MANUAL,
                        "reason": "Venda digitada antes",
                        "moved_from_ticket_id": DELETED })
            ),
        ]
    );
}

#[tokio::test]
async fn a_mark_that_cannot_show_the_weights_or_of_a_posted_ticket_is_not_ready() {
    let (server, _) = server().await;
    let body = |exit: &str| json!({ "covered_by": "movement", "covered_by_id": exit, "reason": "Venda digitada antes" });

    let hidden = mark(&server, TICKET, body(HIDDEN)).await;
    let posted = mark(&server, POSTED, body(EXIT)).await;

    assert_waits(&hidden, "forbidden");
    assert_waits(&posted, "ticket_in_stock");
}

#[tokio::test]
async fn undoing_warns_that_the_grain_leaves_twice() {
    let (server, sent) = server().await;
    let body = json!({ "reason": "Era outra carga" });

    let shown = preview(&server, crate::do_not_post::UNDO, MARKED, body.clone()).await;
    let not_marked = preview(&server, crate::do_not_post::UNDO, TICKET, body.clone()).await;

    assert_eq!(
        lines(&shown),
        [
            "Empresa: Fazenda Boa",
            "Ticket 1234, de 13/10/2026: Soja, 30.000 kg",
            "Já lançado à mão: saída digitada de 13/10/2026, Ana Souza, 29.500 kg",
            "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes.",
        ]
    );
    assert_waits(&not_marked, "ticket_not_marked");
    call(&server, "apply_confirmed", shown["apply"].clone()).await;
    assert_eq!(*sent.lock().unwrap(), [("undo".to_owned(), body)]);
}

#[tokio::test]
async fn a_possible_duplicate_is_posted_only_after_the_person_says_it_is_another_load() {
    let (server, sent) = server().await;
    let repost = crate::do_not_post::REPOST;
    let warning = "Possível duplicado do ticket 1200, marcado «Não lançar» e excluído na balança.";

    let read = call(
        &server,
        "read",
        json!({ "operation_id": "weighing_ticket_get", "path": { "id": HELD } }),
    )
    .await;
    let asked = preview(&server, repost, HELD, json!({})).await;
    let answered = preview(&server, repost, HELD, json!({ "post_anyway": true })).await;
    call(&server, "apply_confirmed", answered["apply"].clone()).await;
    let no_warning = preview(&server, repost, TICKET, json!({ "post_anyway": true })).await;
    call(&server, "apply_confirmed", no_warning["apply"].clone()).await;

    assert_eq!(
        read["data"]["possible_duplicates"][0]["scale_code"], "1200",
        "{read}"
    );
    assert_waits(&asked, "possible_duplicate");
    assert_eq!(asked["items"][0]["check"]["message"], warning);
    assert_eq!(
        lines(&answered),
        [
            "Empresa: Fazenda Boa",
            warning,
            "Só confirme se for outra carga: o ticket vai para o estoque mesmo assim.",
        ]
    );
    assert_eq!(
        *sent.lock().unwrap(),
        [
            ("repost".to_owned(), json!({ "post_anyway": true })),
            ("repost".to_owned(), json!({})),
        ]
    );
}

#[tokio::test]
async fn a_weighed_ticket_beside_a_typed_one_asks_before_it_is_posted() {
    let (server, sent) = server().await;
    let repost = crate::do_not_post::REPOST;
    let warning = "Possível duplicado do ticket M-12, do mesmo caminhão e dia, já no estoque.";

    let asked = preview(&server, repost, WEIGHED, json!({})).await;
    let answered = preview(&server, repost, WEIGHED, json!({ "post_anyway": true })).await;
    call(&server, "apply_confirmed", answered["apply"].clone()).await;

    assert_waits(&asked, "possible_duplicate");
    assert_eq!(asked["items"][0]["check"]["message"], warning);
    assert!(lines(&answered).contains(&warning), "{answered}");
    assert_eq!(
        *sent.lock().unwrap(),
        [("repost".to_owned(), json!({ "post_anyway": true }))]
    );
}

const BELOW_ZERO: &str = "Se o estoque da companhia não tiver essa quantidade, ele fica negativo.";

#[tokio::test]
async fn an_exit_of_the_company_s_own_grain_says_that_the_stock_may_go_below_zero() {
    let (server, sent) = server().await;
    let load = "Ticket 1234, de 13/10/2026: Soja, 30.000 kg";

    let posted = preview(&server, crate::do_not_post::REPOST, OWN, json!({})).await;
    call(&server, "apply_confirmed", posted["apply"].clone()).await;
    let undone = preview(
        &server,
        crate::do_not_post::UNDO,
        OWN_MARKED,
        json!({ "reason": "Era outra carga" }),
    )
    .await;

    assert_eq!(lines(&posted), ["Empresa: Fazenda Boa", load, BELOW_ZERO]);
    assert_eq!(*sent.lock().unwrap(), [("repost".to_owned(), json!({}))]);
    assert_eq!(lines(&undone)[1], load);
    assert_eq!(lines(&undone).last(), Some(&BELOW_ZERO));
}

#[test]
fn only_an_exit_of_the_company_s_own_grain_says_it() {
    let says = |ticket: &Value, body: Value| {
        crate::do_not_post::reposted(Some(&ticket["data"]), &body)
            .lines
            .contains(&BELOW_ZERO.to_owned())
    };
    let changed = |change: fn(&mut Value)| {
        let mut ticket = ticket(OWN);
        change(&mut ticket["data"]);
        ticket
    };
    let beside_another = changed(|ticket| {
        ticket["possible_duplicates"] = json!([{ "scale_code": "1200", "do_not_post": true }]);
    });

    assert!(says(&ticket(OWN), json!({})));
    assert!(says(&beside_another, json!({ "post_anyway": true })));
    assert!(!says(&beside_another, json!({})));
    assert!(!says(&ticket(TICKET), json!({})));
    assert!(!says(
        &changed(|ticket| ticket["direction"] = json!("inbound")),
        json!({})
    ));
    assert!(!says(
        &changed(|ticket| ticket["product"]["product_category"] = json!("fuel")),
        json!({})
    ));
}

#[tokio::test]
async fn a_ticket_is_removed_only_with_a_reason() {
    let (server, sent) = server().await;
    let remove = "weighing_ticket_remove";

    let (refused, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [
                { "operation_id": remove, "path_params": { "id": TICKET } },
            ] }),
        )
        .await;
    let shown = preview(
        &server,
        remove,
        TICKET,
        json!({ "reason": "Pesagem repetida" }),
    )
    .await;
    call(&server, "apply_confirmed", shown["apply"].clone()).await;

    assert!(refused, "{text}");
    assert_eq!(
        *sent.lock().unwrap(),
        [("remove".to_owned(), json!({ "reason": "Pesagem repetida" }))]
    );
}

#[tokio::test]
async fn reposts_that_say_it_is_another_load_go_one_at_a_time() {
    let (server, sent) = server().await;
    let item = |id: &str, body: Value| json!({ "operation_id": crate::do_not_post::REPOST, "path_params": { "id": id }, "body": body });
    let anyway = json!({ "post_anyway": true });
    let batch = |items: Value| json!({ "company_id": COMPANY, "items": items });

    let (refused, text) = server
        .call_as(
            FULL,
            "preview_write",
            batch(json!([item(HELD, anyway), item(TICKET, json!({}))])),
        )
        .await;
    let plain = call(
        &server,
        "preview_write",
        batch(json!([item(TICKET, json!({})), item(MARKED, json!({}))])),
    )
    .await;

    assert!(refused);
    assert!(text.contains("vão sozinhas"), "{text}");
    assert_eq!(plain["items"].as_array().unwrap().len(), 2);
    assert!(sent.lock().unwrap().is_empty());
}
