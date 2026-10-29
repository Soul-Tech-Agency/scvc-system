use scale_core::api::{ApiConfigError, HttpTicketApi, TicketApi, TransportError, parse_base_url};
use scale_secrets::Secret;
use serde_json::json;
use uuid::Uuid;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn base_url_rules() {
    assert_eq!(
        parse_base_url("https://api.exemplo.com.br")
            .unwrap()
            .as_str(),
        "https://api.exemplo.com.br/"
    );
    assert_eq!(
        parse_base_url(" https://x.com/api?a=1#f ")
            .unwrap()
            .as_str(),
        "https://x.com/api/"
    );
    assert_eq!(
        parse_base_url("http://localhost:8080").unwrap().as_str(),
        "http://localhost:8080/"
    );
    assert_eq!(
        parse_base_url("http://api.exemplo.com.br"),
        Err(ApiConfigError::InsecureUrl)
    );
    assert_eq!(
        parse_base_url("ftp://x.com"),
        Err(ApiConfigError::InvalidUrl)
    );
    assert_eq!(
        parse_base_url("https://u:p@x.com"),
        Err(ApiConfigError::Credentials)
    );
    assert_eq!(
        parse_base_url("https://u@x.com"),
        Err(ApiConfigError::Credentials)
    );
    assert_eq!(parse_base_url("nada"), Err(ApiConfigError::InvalidUrl));
}

#[tokio::test]
async fn posts_with_the_bearer_key_and_reads_the_answer() {
    let server = MockServer::start().await;
    let body = json!({"external_id": "1", "event_id": "bj:1:1:00"});
    Mock::given(method("POST"))
        .and(path("/api/tickets"))
        .and(header("authorization", "Bearer k1.s3cret"))
        .and(body_json(&body))
        .respond_with(
            ResponseTemplate::new(201)
                .insert_header("date", "Thu, 29 Oct 2026 12:00:00 GMT")
                .set_body_json(json!({"data": {"id": "c0ffee00-0000-4000-8000-000000000001"}})),
        )
        .mount(&server)
        .await;
    let base = format!("http://localhost:{}/api", server.address().port());
    let api = HttpTicketApi::new(&base, Secret::new("k1.s3cret")).unwrap();
    let answer = api.post_ticket(&body).await.unwrap();
    assert_eq!(answer.status, 201);
    assert_eq!(
        answer.ticket_id.as_deref(),
        Some("c0ffee00-0000-4000-8000-000000000001")
    );
    assert_eq!(
        answer.server_date.unwrap().to_rfc3339(),
        "2026-10-29T12:00:00+00:00"
    );
}

#[tokio::test]
async fn reads_error_bodies_and_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/tickets"))
        .respond_with(ResponseTemplate::new(422).set_body_json(json!({
            "error": {"code": "invalid", "field": "discounts.0.weight_kg", "message": "Peso inválido."}
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/tickets"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "30"))
        .mount(&server)
        .await;
    let api = HttpTicketApi::new(
        &format!("http://127.0.0.1:{}", server.address().port()),
        Secret::new("a.b"),
    )
    .unwrap();
    let a = api.post_ticket(&json!({})).await.unwrap();
    assert_eq!(
        (a.status, a.code.as_deref(), a.field.as_deref()),
        (422, Some("invalid"), Some("discounts.0.weight_kg"))
    );
    assert_eq!(a.message.as_deref(), Some("Peso inválido."));
    let b = api.post_ticket(&json!({})).await.unwrap();
    assert_eq!(b.status, 429);
    assert_eq!(b.retry_after, Some(std::time::Duration::from_secs(30)));
}

#[tokio::test]
async fn gets_the_scale_name_for_the_setup() {
    let server = MockServer::start().await;
    let id = Uuid::new_v4();
    Mock::given(method("GET"))
        .and(path(format!("/scales/{id}")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": {"id": id, "name": "Balança da matriz"}})),
        )
        .mount(&server)
        .await;
    let api = HttpTicketApi::new(
        &format!("http://localhost:{}", server.address().port()),
        Secret::new("a.b"),
    )
    .unwrap();
    let info = api.get_scale(id).await.unwrap();
    assert_eq!(info.name.as_deref(), Some("Balança da matriz"));
}

#[tokio::test]
async fn a_dead_link_is_a_transport_error_without_the_url() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let api = HttpTicketApi::new(&format!("http://127.0.0.1:{port}"), Secret::new("a.b")).unwrap();
    match api.post_ticket(&json!({})).await {
        Err(TransportError::Connect(msg) | TransportError::Other(msg)) => {
            assert!(!msg.contains("a.b"))
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn an_oversized_answer_body_is_not_read() {
    let server = MockServer::start().await;
    let huge = format!(
        "{{\"error\":{{\"code\":\"invalid\",\"message\":\"{}\"}}}}",
        "x".repeat(scale_core::api::MAX_ANSWER_BYTES)
    );
    Mock::given(method("POST"))
        .and(path("/tickets"))
        .respond_with(ResponseTemplate::new(422).set_body_string(huge))
        .mount(&server)
        .await;
    let api = HttpTicketApi::new(
        &format!("http://127.0.0.1:{}", server.address().port()),
        Secret::new("a.b"),
    )
    .unwrap();
    let a = api.post_ticket(&json!({})).await.unwrap();
    assert_eq!((a.status, a.code, a.message), (422, None, None));
}
