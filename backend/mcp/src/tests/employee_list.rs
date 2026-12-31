//! The turns of `GET /assistant/employees`, through the calls that read it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};
use uuid::Uuid;

use super::attach::assistant_over;
use crate::api::{
    CompanyScope, EMPLOYEES_AT_ONCE, EMPLOYEES_TIMEOUT, EMPLOYEES_WAIT, Identity, NO_ANSWER,
};

fn no_employees() -> Json<Value> {
    Json(json!({ "data": [], "payroll_record_ids": [], "payroll_category_ids": [] }))
}

fn identity(company_id: Uuid) -> Identity {
    Identity {
        token: "token".to_owned(),
        user_id: Uuid::now_v7(),
        company_id,
        connection_id: Uuid::now_v7(),
        scope: "full".to_owned(),
        companies: Arc::new(vec![CompanyScope {
            company_id,
            scope: "full".to_owned(),
        }]),
    }
}

#[tokio::test]
async fn calls_of_many_companies_read_two_lists_at_a_time() {
    let reading = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let (now, top) = (Arc::clone(&reading), Arc::clone(&most));
    let assistant = assistant_over(Router::new().route(
        "/assistant/employees",
        get(move || {
            let (now, top) = (Arc::clone(&now), Arc::clone(&top));
            async move {
                top.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(50)).await;
                now.fetch_sub(1, Ordering::SeqCst);
                no_employees()
            }
        }),
    ))
    .await;
    let calls: Vec<_> = (0..8)
        .map(|_| {
            let assistant = assistant.clone();
            tokio::spawn(
                async move { assistant.employees(&identity(Uuid::now_v7())).await.is_ok() },
            )
        })
        .collect();
    for call in calls {
        assert!(call.await.unwrap());
    }
    assert_eq!(most.load(Ordering::SeqCst), EMPLOYEES_AT_ONCE);
}

#[tokio::test]
async fn lists_that_never_answer_give_their_turns_to_a_waiting_call() {
    let slow = [Uuid::now_v7(), Uuid::now_v7()];
    let assistant = assistant_over(Router::new().route(
        "/assistant/employees",
        get(move |headers: HeaderMap| async move {
            let company = headers["x-company-id"].to_str().unwrap().to_owned();
            if slow.iter().any(|id| id.to_string() == company) {
                std::future::pending::<()>().await;
            }
            no_employees().into_response()
        }),
    ))
    .await;
    let hung = slow.map(|company| {
        let assistant = assistant.clone();
        tokio::spawn(async move { assistant.employees(&identity(company)).await.err() })
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let start = Instant::now();
    assert!(assistant.employees(&identity(Uuid::now_v7())).await.is_ok());
    assert!(start.elapsed() < EMPLOYEES_WAIT);
    for call in hung {
        assert_eq!(call.await.unwrap().unwrap().message, NO_ANSWER);
    }
    assert!(EMPLOYEES_TIMEOUT < EMPLOYEES_WAIT);
}
