//! The browser's cookie of the login (#90; ADR 0014, Amendment 1, A4) over the whole app.

use super::qa_78_s1a::person;
use super::*;
use crate::middleware::tests::logs;

#[sqlx::test]
async fn a_login_sets_both_cookies_and_the_browsers_one_reaches_no_log_audit_event_or_answer(
    pool: PgPool,
) {
    let captured = logs::Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let api = Running::start(pool).await;
    let phone = "(14) 97777-0001";
    person(&api, "Ana", "ana@example.com", phone, "529.982.247-25").await;
    let contact = Some(json!({ "contact": phone }));
    let (status, _, _) = api.call("POST", "/auth/codes", None, None, contact).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = code_in(api.sent_with("login_code").await.last().unwrap());
    let device = "A".repeat(43);
    let request = Request::post("/auth/sessions")
        .header("origin", "https://app.example.com")
        .header("content-type", "application/json")
        .header("cookie", format!("device={device}"))
        .body(Body::from(
            json!({ "contact": phone, "code": code }).to_string(),
        ))
        .unwrap();

    tracing::callsite::rebuild_interest_cache();
    let response = api.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let cookies: Vec<&str> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|cookie| cookie.to_str().unwrap())
        .collect();
    assert_eq!(cookies.len(), 2, "{cookies:?}");
    assert!(cookies[0].starts_with("session="), "{cookies:?}");
    assert!(cookies[1].starts_with(&format!("device={device};")));
    let token = session_cookie(response.headers());
    let opened = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let (status, _, sessions) = api
        .call("GET", "/auth/sessions", Some(&token), None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sessions["meta"]["total"], 2);

    api.dispatcher.deliver_pending().await;
    let mut texts: Vec<String> = sqlx::query_scalar(
        "SELECT to_jsonb(event)::text FROM outbox.events event
         UNION ALL SELECT to_jsonb(record)::text FROM audit.change_records record
         UNION ALL SELECT to_jsonb(record)::text FROM audit.request_records record",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    let log = captured.text();
    assert!(
        texts
            .iter()
            .any(|text| text.contains("auth.session.register"))
    );
    assert!(log.contains("route=/auth/sessions"));
    texts.extend([
        String::from_utf8_lossy(&opened).into_owned(),
        sessions.to_string(),
        log,
    ]);
    let hash: String = sqlx::query_scalar(
        "SELECT device_hash FROM auth.sessions
         WHERE device_hash = encode(sha256(convert_to($1, 'UTF8')), 'hex')",
    )
    .bind(&device)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    for text in texts {
        assert!(!text.contains(&device));
        assert!(!text.contains(&hash));
    }
}
