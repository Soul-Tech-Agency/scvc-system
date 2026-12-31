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

#[tokio::test]
async fn puts_the_open_list_with_the_key() {
    let server = MockServer::start().await;
    let id = Uuid::new_v4();
    let body = json!({"tickets": []});
    Mock::given(method("PUT"))
        .and(path(format!("/api/scales/{id}/open-tickets")))
        .and(header("authorization", "Bearer k1.s3cret"))
        .and(body_json(&body))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    let base = format!("http://localhost:{}/api", server.address().port());
    let api = HttpTicketApi::new(&base, Secret::new("k1.s3cret")).unwrap();
    assert_eq!(api.put_open_tickets(id, &body).await.unwrap().status, 204);
}

mod presence {
    use scale_core::answer::{ApiAnswer, PresenceOutcome, classify_presence};
    use scale_core::api::{
        HttpTicketApi, TicketApi, encode_segment, parse_base_url, presence_path, presence_url,
    };
    use scale_secrets::Secret;
    use serde_json::json;
    use uuid::Uuid;
    use wiremock::matchers::{body_json, header, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SCALE: &str = "7b0d3c8e-2f4a-4d1e-9a6b-1c2d3e4f5a6b";

    fn scale() -> Uuid {
        Uuid::parse_str(SCALE).unwrap()
    }

    #[test]
    fn every_segment_is_percent_encoded() {
        assert_eq!(encode_segment("9001"), "9001");
        assert_eq!(encode_segment("a/b"), "a%2Fb");
        assert_eq!(encode_segment(".."), "%2E%2E");
        assert_eq!(encode_segment("%2e%2e"), "%252e%252e");
        assert_eq!(encode_segment("%2F"), "%252F");
        assert_eq!(encode_segment("%252F"), "%25252F");
        assert_eq!(encode_segment("a b"), "a%20b");
        assert_eq!(encode_segment("\0\u{1f}"), "%00%1F");
        assert_eq!(encode_segment("ticket.1"), "ticket%2E1");
        assert_eq!(encode_segment("PESAGEM-ç"), "PESAGEM-%C3%A7");
        assert_eq!(encode_segment(&"x".repeat(201)).len(), 201);
        assert_eq!(
            presence_path(scale(), "a/b"),
            format!("scales/{SCALE}/tickets/a%2Fb/presence")
        );
    }

    #[test]
    fn the_url_keeps_the_encoded_segments_and_refuses_dot_segments() {
        let base = parse_base_url("https://api.exemplo.com.br/api").unwrap();
        for (id, segment) in [
            ("a/b", "a%2Fb"),
            ("%2e%2e", "%252e%252e"),
            ("%252F", "%25252F"),
            ("a b", "a%20b"),
            ("ç", "%C3%A7"),
            ("...", "%2E%2E%2E"),
            ("\u{7f}", "%7F"),
        ] {
            let url = presence_url(&base, scale(), id).unwrap();
            assert_eq!(
                url.path(),
                format!("/api/scales/{SCALE}/tickets/{segment}/presence"),
                "{id:?}"
            );
        }
        for id in ["", ".", ".."] {
            assert_eq!(presence_url(&base, scale(), id), None, "{id:?}");
        }
    }

    #[tokio::test]
    async fn puts_the_report_with_the_key_on_the_encoded_path() {
        let server = MockServer::start().await;
        let body = json!({"present": false, "observed_at": "2026-10-29T14:20:05.000-03:00"});
        Mock::given(method("PUT"))
            .and(header("authorization", "Bearer k1.s3cret"))
            .and(body_json(&body))
            .respond_with(
                ResponseTemplate::new(204).insert_header("date", "Thu, 29 Oct 2026 17:20:00 GMT"),
            )
            .mount(&server)
            .await;
        let base = format!("http://localhost:{}/api", server.address().port());
        let api = HttpTicketApi::new(&base, Secret::new("k1.s3cret")).unwrap();
        let answer = api.put_presence(scale(), "a/b c", &body).await.unwrap();
        assert_eq!(answer.status, 204);
        assert!(answer.server_date.is_some());
        let requests = server.received_requests().await.unwrap();
        assert_eq!(
            requests[0].url.path(),
            format!("/api/scales/{SCALE}/tickets/a%2Fb%20c/presence")
        );

        let refused = api.put_presence(scale(), "..", &body).await.unwrap();
        assert_eq!(
            (refused.status, refused.field.as_deref()),
            (422, Some("external_id"))
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[test]
    fn presence_answers_table() {
        let a = |status: u16, code: Option<&str>| ApiAnswer {
            code: code.map(String::from),
            ..ApiAnswer::status(status)
        };
        use scale_core::answer::PauseCause::*;
        use std::time::Duration;
        let hour = Duration::from_secs(3600);
        for (answer, outcome) in [
            (a(204, None), PresenceOutcome::Done),
            (
                a(404, Some("scale_ticket_not_found")),
                PresenceOutcome::Closed,
            ),
            (a(409, Some("ticket_conflict")), PresenceOutcome::Closed),
            (a(401, None), PresenceOutcome::PauseQueue(KeyRejected)),
            (
                a(403, Some("forbidden")),
                PresenceOutcome::PauseQueue(KeyForbidden),
            ),
            (a(404, Some("not_found")), PresenceOutcome::NoRoute),
            (a(422, Some("invalid")), PresenceOutcome::Failed),
            (a(400, None), PresenceOutcome::Failed),
            (a(422, Some("clock_skew")), PresenceOutcome::ClockSkew),
            (
                a(429, Some("scale_removal_limit")),
                PresenceOutcome::Retry(hour),
            ),
            (
                a(429, Some("too_many_requests")),
                PresenceOutcome::RouteLimited(Duration::from_secs(60)),
            ),
            (a(404, Some("route_not_found")), PresenceOutcome::NoRoute),
            (a(404, None), PresenceOutcome::NoRoute),
            (a(405, None), PresenceOutcome::NoRoute),
            (a(405, Some("method_not_allowed")), PresenceOutcome::NoRoute),
            (a(404, Some("other")), PresenceOutcome::ServerError),
            (a(409, Some("conflict")), PresenceOutcome::RetryBackoff),
            (a(503, None), PresenceOutcome::Offline),
            (a(408, None), PresenceOutcome::Offline),
        ] {
            assert_eq!(classify_presence(&answer), outcome, "{answer:?}");
        }
        let mut limited = a(429, Some("too_many_requests"));
        limited.retry_after = Some(Duration::from_secs(7200));
        assert_eq!(
            classify_presence(&limited),
            PresenceOutcome::RouteLimited(hour)
        );
    }
}
