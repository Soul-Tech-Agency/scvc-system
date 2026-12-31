//! A customer's credit over HTTP (FIN-22): kept from the payment of a sale, used on another bill,
//! given back with its proof, and both undone.
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::unsaved_commit_tests::{Http, Target};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::document_tests::pdf;

async fn ok(http: &Http, method: Method, uri: &str, body: Value) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let (status, body) = http.send(request).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    body["data"].clone()
}

async fn read(http: &Http, title: &Title) -> Value {
    ok(
        http,
        Method::GET,
        &format!("/titles/{}", title.id()),
        Value::Null,
    )
    .await
}

/// What the credit still has and what the bill still owes.
fn left(bill: &Value) -> (i64, i64) {
    (
        bill["customer_credits"][0]["balance"].as_i64().unwrap(),
        bill["open_amount"].as_i64().unwrap(),
    )
}

#[sqlx::test(migrations = false)]
async fn a_credit_is_kept_used_given_back_and_undone(pool: PgPool) {
    let http = Http::new(&pool).await;
    let docs = &http.docs;
    let bill = async |origin| {
        docs.title_with(TitleKind::Receivable, &docs.expense, origin)
            .await
    };
    let sale = bill(TitleOrigin::Sale(Uuid::now_v7())).await;
    let next = bill(TitleOrigin::Manual).await;
    let paid = docs.settle(&sale, 40_000, 0, 0).await.id();
    let offered = read(&http, &sale).await;
    assert_eq!(offered["settlements"][0]["can_keep_as_credit"], true);

    ok(
        &http,
        Method::DELETE,
        &format!("/settlements/{paid}"),
        json!({ "reason": "Venda desfeita.", "to_correct": false, "keep_as_credit": true }),
    )
    .await;
    let kept = read(&http, &next).await;
    let credit = &kept["customer_credits"][0];
    assert_eq!(left(&kept), (40_000, 100_000));
    assert_eq!(credit["settlement_id"], json!(paid));
    assert_eq!(credit["can_use"], true);
    assert_eq!(credit["can_return"], true);
    let uri = format!("/partner-credits/{}", credit["id"].as_str().unwrap());

    let used = http
        .created(
            &format!("{uri}/use"),
            json!({ "title_id": next.id(), "version": kept["version"], "amount": 30_000 }),
        )
        .await;
    let proof = Target {
        uri: "/documents".to_string(),
        parts: vec![
            ("type", "comprovante".to_string()),
            ("refund", "true".to_string()),
            (
                "links",
                json!([{ "target": "settlement", "id": paid }]).to_string(),
            ),
        ],
    };
    let (status, proof) = http.send_file(&proof, &pdf("devolucao")).await;
    assert_eq!(status, StatusCode::CREATED, "{proof}");
    let returned = http
        .created(
            &format!("{uri}/return"),
            json!({
                "account_id": docs.account.id(), "amount": 10_000, "returned_on": "2026-10-20",
                "refund_document_id": proof["data"]["id"]
            }),
        )
        .await;
    assert_eq!(left(&read(&http, &next).await), (0, 70_000));

    for entry in [used, returned] {
        ok(
            &http,
            Method::DELETE,
            &format!("{uri}/moves/{entry}"),
            json!({ "reason": "Lançado na conta errada." }),
        )
        .await;
    }
    let whole = read(&http, &next).await;
    assert_eq!(left(&whole), (40_000, 100_000));
    let moves = whole["customer_credits"][0]["moves"].as_array().unwrap();
    assert_eq!(moves.len(), 2);
    assert!(moves.iter().all(|entry| !entry["undone"].is_null()));
    let readers: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'read_permission' FROM outbox.events
         WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'action' = 'finance.partner_credit.undo' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(readers, ["title:read", "transaction:read"]);
}
