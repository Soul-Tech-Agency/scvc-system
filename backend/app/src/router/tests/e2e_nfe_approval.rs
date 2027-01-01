//! QA [Integration & E2E]: the NF-e issue through the assistant with the member's
//! approval on the screen (AC-36, AC-36a/b; ADR 0004 Amendment 2, errata 2-3), driven at
//! the HTTP level through the whole app router: a real priced sale made from scale tickets,
//! a real fiscal profile with an uploaded (self-signed, test-only) certificate, the real
//! `/invoices/issue/preview`, the confirmation registration the MCP makes, the session's
//! approval routes the web page calls, and the assistant's confirmed apply. Only SEFAZ is
//! faked (`fiscal::FakeNfeGateway`); nothing here reaches a real tax authority.

use super::*;

const PFX: &[u8] = include_bytes!("fixtures/e2e-self-signed.pfx");
const PFX_PASSWORD: &str = "e2e-only";
const APPROVAL_URL: &str = "https://app.example.com/assistente/aprovar?c=";

pub(super) struct Journey {
    pub(super) api: Running,
    pub(super) gateway: Arc<fiscal::FakeNfeGateway>,
    pub(super) access: String,
    pub(super) session: String,
    pub(super) company: String,
    pub(super) sale: Uuid,
    sale_value: i64,
    pub(super) customer: String,
}

pub(super) async fn session_call(
    journey: &Journey,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, _, answer) = journey
        .api
        .call(
            method,
            path,
            Some(&journey.session),
            Some(&journey.company),
            body,
        )
        .await;
    (status, answer)
}

async fn try_upload_certificate(
    api: &Running,
    session: &str,
    company: &str,
) -> (StatusCode, String) {
    const BOUNDARY: &str = "e2e-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"e2e.pfx\"\r\nContent-Type: application/x-pkcs12\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(PFX);
    body.extend_from_slice(
        format!(
            "\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{PFX_PASSWORD}\r\n--{BOUNDARY}--\r\n"
        )
        .as_bytes(),
    );
    let request = Request::post("/fiscal-profile/certificate")
        .header("origin", "https://app.example.com")
        .header("cookie", format!("session={session}"))
        .header("x-company-id", company)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

static CERTIFICATE_UPLOADS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn upload_certificate(api: &Running, session: &str, company: &str) {
    let _one_at_a_time = CERTIFICATE_UPLOADS.lock().await;
    for _ in 0..5 {
        let (status, answer) = try_upload_certificate(api, session, company).await;
        if status == StatusCode::OK {
            return;
        }
        assert!(answer.contains("ocupado agora"), "{status} {answer}");
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    panic!("the certificate reader stayed busy");
}

/// A connected assistant ("full"), a company whose fiscal profile is complete and in
/// `environment`, and one priced sale of soy to a CPF customer, ready to issue.
pub(super) async fn journey(pool: PgPool, environment: &str) -> Journey {
    journey_with(pool, environment, fiscal::FakeNfeGateway::authorizing()).await
}

async fn journey_with(pool: PgPool, environment: &str, gateway: fiscal::FakeNfeGateway) -> Journey {
    journey_in(pool, environment, "full", gateway).await
}

/// [`journey`] with the assistant connected in `scope`.
pub(super) async fn journey_in(
    pool: PgPool,
    environment: &str,
    scope: &str,
    gateway: fiscal::FakeNfeGateway,
) -> Journey {
    let gateway = Arc::new(gateway);
    let gateways = Gateways {
        fiscal: Some(fiscal::FiscalGateways::with_engines(gateway.clone(), [7; 32]).unwrap()),
        ..gateways()
    };
    let Connected {
        api,
        access,
        session,
        company,
    } = connect_assistant_on(pool, scope, gateways).await;
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let post = |path: &'static str, body: Value| {
        let (api, session, company) = (&api, session.clone(), company.clone());
        async move {
            let (status, _, answer) = api
                .call("POST", path, Some(&session), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::CREATED, "{path} {answer}");
            answer["data"]["id"].as_str().unwrap().to_string()
        }
    };
    let patch = |path: String, body: Value| {
        let (api, session, company) = (&api, session.clone(), company.clone());
        async move {
            let (status, _, answer) = api
                .call("PATCH", &path, Some(&session), Some(&company), Some(body))
                .await;
            assert_eq!(status, StatusCode::OK, "{path} {answer}");
            answer
        }
    };

    let (_, _, me) = api.call("GET", "/me", Some(&session), None, None).await;
    let producer = post("/partners", json!({ "name": "Produtor", "phone": "(14) 98888-7777", "document": "529.982.247-25", "types": ["producer"] })).await;
    let customer = post("/partners", json!({ "name": "Maria Compradora", "phone": "(14) 98888-7778", "document": "111.444.777-35", "types": ["customer"], "address": { "street": "Rua das Flores", "number": "10", "district": "Centro", "city": "Toledo", "city_code": "4127700", "state": "PR", "zip": "85900000" } })).await;
    let soy = post("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" })).await;
    let harvest = post("/harvests", json!({ "name": "Soja atual", "crop": "soybean", "starts_on": (today - chrono::TimeDelta::days(30)).to_string(), "ends_on": (today + chrono::TimeDelta::days(200)).to_string() })).await;
    let scale = post(
        "/scales",
        json!({ "name": "Balança", "responsible_user_id": me["data"]["id"] }),
    )
    .await;
    post(
        "/board-prices",
        json!({ "product_id": soy, "price_per_sack": 13000 }),
    )
    .await;
    let (status, _, key) = api
        .call(
            "POST",
            "/integration-keys",
            Some(&session),
            Some(&company),
            Some(json!({ "name": "Automação", "permissions": ["ticket:create"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let bearer = format!("Bearer {}", key["key"].as_str().unwrap());

    let (status, _, inbound) = api
        .call(
            "POST",
            "/tickets",
            Some(&bearer),
            None,
            Some(scale_ticket(
                &scale,
                "9001",
                "inbound",
                55000,
                ("15", "Produtor"),
                None,
            )),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{inbound}");
    for (path, body) in [
        (
            format!(
                "/product-aliases/{}",
                inbound["data"]["product"]["alias_id"].as_str().unwrap()
            ),
            json!({ "product_id": soy }),
        ),
        (
            format!(
                "/participant-aliases/{}",
                inbound["data"]["participants"][0]["alias_id"]
                    .as_str()
                    .unwrap()
            ),
            json!({ "partner_id": producer }),
        ),
    ] {
        patch(path, body).await;
    }
    weighing::request_ticket_stock(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
    .await
    .unwrap();
    api.dispatcher.deliver_pending().await;
    let purchase = post("/purchases", json!({ "producer_id": producer, "product_id": soy, "quantity": 30_000_000, "purchased_on": today.to_string(), "harvest_id": harvest })).await;
    api.dispatcher.deliver_pending().await;
    patch(
        format!("/purchases/{purchase}"),
        json!({ "spot_price": {} }),
    )
    .await;

    let (status, _, outbound) = api
        .call(
            "POST",
            "/tickets",
            Some(&bearer),
            None,
            Some(scale_ticket(
                &scale,
                "9002",
                "outbound",
                25000,
                ("0", "Estoque da companhia"),
                Some(("20", "Maria Compradora")),
            )),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{outbound}");
    let outbound_id = outbound["data"]["id"].as_str().unwrap().to_string();
    for (path, body) in [
        (
            format!(
                "/participant-aliases/{}",
                outbound["data"]["participants"][0]["alias_id"]
                    .as_str()
                    .unwrap()
            ),
            json!({ "own_stock": true }),
        ),
        (
            format!(
                "/participant-aliases/{}",
                outbound["data"]["participants"][1]["alias_id"]
                    .as_str()
                    .unwrap()
            ),
            json!({ "partner_id": customer }),
        ),
    ] {
        patch(path, body).await;
    }
    weighing::request_ticket_stock(
        api.pool.clone(),
        closed_months(&api.pool),
        note_supplies(&api.pool),
        None,
    )
    .await
    .unwrap();
    api.dispatcher.deliver_pending().await;
    let (_, _, sales) = api
        .call(
            "GET",
            &format!("/sales?ticket_id={outbound_id}"),
            Some(&session),
            Some(&company),
            None,
        )
        .await;
    let sale: Uuid = sales["data"][0]["id"].as_str().unwrap().parse().unwrap();
    let priced = patch(format!("/sales/{sale}"), json!({ "price_per_sack": 14000 })).await;
    assert_eq!(priced["data"]["status"], "priced", "{priced}");
    let sale_value = priced["data"]["title_amount"].as_i64().unwrap();

    let profile = post(
        "/tax-profiles",
        json!({ "name": "Consumidor pessoa física" }),
    )
    .await;
    patch(
        format!("/partner-tax-profiles/{customer}"),
        json!({ "profile_id": profile }),
    )
    .await;
    patch(
        format!("/product-taxes/{soy}"),
        json!({ "ncm": "12019000" }),
    )
    .await;
    post(
        "/tax-rules",
        json!({
            "name": "Venda de soja a pessoa física no estado",
            "operation": "sale",
            "profile_id": profile,
            "destination": "in_state",
            "nature": "Venda de produção do estabelecimento",
            "cfop": "5102",
            "taxes": { "icms": { "cst": "41", "origin": "0" }, "pis": { "cst": "07" }, "cofins": { "cst": "07" } },
        }),
    )
    .await;
    fiscal_profile(&api, &session, &company, environment).await;
    upload_certificate(&api, &session, &company).await;
    sqlx::query("UPDATE fiscal.profiles SET environment = $1")
        .bind(environment)
        .execute(&api.pool)
        .await
        .unwrap();

    Journey {
        api,
        gateway,
        access,
        session,
        company,
        sale,
        sale_value,
        customer,
    }
}

impl Journey {
    /// The MCP's first step: the real `/invoices/issue/preview`, read-only.
    async fn preview(&self) -> Value {
        let (status, answer) = mcp_send(
            &self.api.router,
            "POST",
            "/invoices/issue/preview",
            &self.access,
            None,
            &json!({ "sale_id": self.sale }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].clone()
    }

    /// The MCP's registration of the previewed issue, with a summary shaped like the
    /// MCP's own (head lines, "Item n:" lines, the pinned total, the SEFAZ line last).
    async fn register(&self, preview: &Value) -> Registered {
        let item = json!({
            "method": "POST",
            "path": "/invoices/issue",
            "body": { "sale_id": self.sale, "document_sha256": preview["document_sha256"] },
            "summary": summary_of(preview),
        });
        register_one(&self.api, &self.access, item).await
    }

    async fn apply(&self, registered: &Registered, preview: &Value) -> (StatusCode, Value) {
        let header = format!("{}; item=0; batch={}", registered.token, registered.batch);
        mcp_send(
            &self.api.router,
            "POST",
            "/invoices/issue",
            &self.access,
            Some(&header),
            &json!({ "sale_id": self.sale, "document_sha256": preview["document_sha256"] }),
        )
        .await
    }

    async fn page(&self, id: &str) -> (StatusCode, Value) {
        // The web page drops X-Company-Id; the session alone must be enough.
        let (status, _, answer) = self
            .api
            .call(
                "GET",
                &format!("/assistant/confirmations/{id}"),
                Some(&self.session),
                None,
                None,
            )
            .await;
        (status, answer)
    }

    async fn decide(&self, id: &str, decision: &str) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call(
                "POST",
                &format!("/assistant/confirmations/{id}/{decision}"),
                Some(&self.session),
                None,
                None,
            )
            .await;
        (status, answer)
    }

    pub(super) fn transmissions(&self) -> usize {
        self.gateway
            .calls()
            .iter()
            .filter(|call| format!("{call:?}") == "Transmit")
            .count()
    }

    pub(super) async fn invoices(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    pub(super) async fn next_number(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT (CASE environment WHEN 'production' THEN next_production_number ELSE next_number END)::bigint
             FROM fiscal.profiles",
        )
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

fn money(cents: i64) -> String {
    format!("R$ {},{:02}", cents / 100, cents % 100)
}

fn summary_of(preview: &Value) -> Vec<String> {
    let document = &preview["document"];
    let mut lines = vec![
        format!(
            "Emitir nota fiscal da venda, para {}",
            preview["buyer_name"].as_str().unwrap()
        ),
        format!("Ambiente: {}", preview["environment"].as_str().unwrap()),
        "Em produção, a nota só é emitida com a sua confirmação.".to_string(),
        format!(
            "Série {}, número previsto {}",
            preview["series"], preview["expected_number"]
        ),
    ];
    for (n, item) in document["items"].as_array().unwrap().iter().enumerate() {
        lines.push(format!(
            "Item {}: {}: {} g a {}",
            n + 1,
            item["description"].as_str().unwrap(),
            item["quantity_grams"],
            money(item["value"].as_i64().unwrap())
        ));
    }
    lines.push(format!(
        "Total: {}",
        money(document["total"].as_i64().unwrap())
    ));
    lines.push("Ao confirmar, a nota é enviada à SEFAZ.".to_string());
    lines
}

fn approval_id(registered: &Registered) -> String {
    let id = registered
        .id
        .clone()
        .expect("a production note needs the approval");
    assert_eq!(registered.answer["data"]["approval"]["required"], true);
    assert_eq!(
        registered.answer["data"]["approval"]["url"],
        format!("{APPROVAL_URL}{id}")
    );
    id
}

/// The shape the MCP enricher reads from the preview (its mock in `mcp/src/tests/invoices.rs`
/// is `preview_data`): the real preview must carry every one of these fields.
fn assert_preview_contract(preview: &Value, environment: &str) {
    for field in [
        "operation",
        "sale_id",
        "invoice_id",
        "environment",
        "series",
        "expected_number",
        "buyer_name",
        "tax_rule",
        "document",
        "notes",
        "document_sha256",
    ] {
        assert!(preview.get(field).is_some(), "preview.{field}: {preview:#}");
    }
    assert_eq!(preview["operation"], "issue");
    assert_eq!(preview["environment"], environment);
    assert!(preview["tax_rule"]["name"].is_string(), "{preview:#}");
    assert_eq!(preview["document_sha256"].as_str().unwrap().len(), 64);
    let document = &preview["document"];
    for field in ["recipient", "items", "installments", "total", "transport"] {
        assert!(
            document.get(field).is_some(),
            "document.{field}: {document:#}"
        );
    }
    let item = &document["items"][0];
    for field in [
        "description",
        "ncm",
        "cfop",
        "quantity_grams",
        "unit_price",
        "value",
    ] {
        assert!(item.get(field).is_some(), "item.{field}: {item:#}");
    }
    assert!(document["recipient"]["name"].is_string());
    assert!(document["transport"]["mode"].is_string());
}

#[sqlx::test]
async fn e2e_a_production_note_is_issued_once_only_after_the_member_approves_it_on_the_page(
    pool: PgPool,
) {
    let journey = journey(pool, "production").await;
    let numbered = journey.next_number().await;

    // 1. Preview: read-only, carries what the MCP reads.
    let preview = journey.preview().await;
    assert_preview_contract(&preview, "production");
    assert_eq!(preview["buyer_name"], "Maria Compradora");
    assert_eq!(preview["document"]["total"], journey.sale_value);
    assert_eq!(journey.invoices().await, 0);
    assert_eq!(journey.next_number().await, numbered);
    assert_eq!(journey.transmissions(), 0);

    // 2. Registration: production needs the member's approval, link on the app's host.
    let registered = journey.register(&preview).await;
    let id = approval_id(&registered);

    // 3. Apply before approval: waits, with the link in its own field; nothing sent.
    let (status, waiting) = journey.apply(&registered, &preview).await;
    assert_eq!(status, StatusCode::CONFLICT, "{waiting}");
    assert_eq!(waiting["error"]["code"], "confirmation_awaiting_approval");
    assert_eq!(waiting["error"]["url"], format!("{APPROVAL_URL}{id}"));
    assert_eq!(journey.transmissions(), 0);
    assert_eq!(journey.invoices().await, 0);

    // 4. The page: session only, no X-Company-Id, shows exactly the registered summary,
    //    the total included, as plain lines.
    let (status, shown) = journey.page(&id).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let data = &shown["data"];
    assert_eq!(data["state"], "awaiting");
    assert_eq!(data["company_name"], "Cerealista Boa Safra");
    assert_eq!(data["client_name"], "Claude");
    assert_eq!(data["summary"], json!([summary_of(&preview)]));
    let total = format!("Total: {}", money(journey.sale_value));
    assert!(
        data["summary"][0]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == &json!(total)),
        "{data:#}"
    );
    assert!(data["expires_at"].is_string() && data["created_at"].is_string());

    // 5. The member approves; approving again is refused and changes nothing.
    let (status, approved) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["data"], json!({ "id": id, "state": "approved" }));
    for decision in ["approve", "refuse"] {
        let (status, again) = journey.decide(&id, decision).await;
        assert_eq!(status, StatusCode::CONFLICT, "{decision} {again}");
        assert_eq!(again["error"]["code"], "confirmation_not_awaiting");
    }
    assert_eq!(journey.transmissions(), 0, "approving runs nothing");

    // 6. apply_confirmed: issues through the fake SEFAZ exactly once.
    let (status, issued) = journey.apply(&registered, &preview).await;
    assert!(status.is_success(), "{status} {issued}");
    assert_eq!(
        issued["data"]["issue"]["status"], "authorized",
        "{issued:#}"
    );
    assert_eq!(issued["data"]["issue"]["environment"], "production");
    assert_eq!(journey.transmissions(), 1);
    assert_eq!(journey.invoices().await, 1);

    // 7. Repeated confirm: the same note's id, never a second note or number.
    let (status, repeated) = journey.apply(&registered, &preview).await;
    assert!(status.is_success(), "{status} {repeated}");
    assert_eq!(repeated, json!({ "data": { "id": issued["data"]["id"] } }));
    assert_eq!(journey.transmissions(), 1);
    assert_eq!(journey.invoices().await, 1);
    assert_eq!(journey.next_number().await, numbered + 1);

    // 8. The page now reads "used" and offers no decision.
    let (_, shown) = journey.page(&id).await;
    assert_eq!(shown["data"]["state"], "used");
    let (status, _) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test]
async fn e2e_a_production_note_the_member_refuses_is_never_sent(pool: PgPool) {
    let journey = journey(pool, "production").await;
    let preview = journey.preview().await;
    let registered = journey.register(&preview).await;
    let id = approval_id(&registered);

    let (status, refused) = journey.decide(&id, "refuse").await;
    assert_eq!(status, StatusCode::OK, "{refused}");
    assert_eq!(refused["data"]["state"], "refused");
    let (status, _) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::CONFLICT, "a refusal is final");

    for _ in 0..2 {
        let (status, answer) = journey.apply(&registered, &preview).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "confirmation_refused");
    }
    assert_eq!(journey.transmissions(), 0);
    assert_eq!(journey.invoices().await, 0);
    let (_, shown) = journey.page(&id).await;
    assert_eq!(shown["data"]["state"], "refused");

    // A fresh preview starts a new, independent approval.
    let again = journey.register(&journey.preview().await).await;
    assert_ne!(approval_id(&again), id);
}

#[sqlx::test]
async fn e2e_an_expired_approval_issues_nothing_before_or_after_the_member_decides(pool: PgPool) {
    let journey = journey(pool, "production").await;
    let preview = journey.preview().await;

    // Expired while awaiting: the page says so and cannot approve.
    let waiting = journey.register(&preview).await;
    let waiting_id = approval_id(&waiting);
    sqlx::query(
        "UPDATE auth.assistant_confirmations SET expires_at = now() - interval '1 second' WHERE id = $1::uuid",
    )
    .bind(&waiting_id)
    .execute(&journey.api.pool)
    .await
    .unwrap();
    let (_, shown) = journey.page(&waiting_id).await;
    assert_eq!(shown["data"]["state"], "expired");
    let (status, answer) = journey.decide(&waiting_id, "approve").await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "confirmation_not_awaiting");
    let (status, answer) = journey.apply(&waiting, &preview).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "confirmation_expired");

    // Approved, then expired before the assistant applies: still nothing is sent.
    let approved = journey.register(&preview).await;
    let approved_id = approval_id(&approved);
    let (status, _) = journey.decide(&approved_id, "approve").await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query(
        "UPDATE auth.assistant_confirmations SET expires_at = now() - interval '1 second' WHERE id = $1::uuid",
    )
    .bind(&approved_id)
    .execute(&journey.api.pool)
    .await
    .unwrap();
    let (status, answer) = journey.apply(&approved, &preview).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "confirmation_expired");
    assert_eq!(journey.transmissions(), 0);
    assert_eq!(journey.invoices().await, 0);
}

#[sqlx::test]
async fn e2e_a_sale_changed_after_the_approval_gives_invoice_preview_changed_and_a_new_preview_issues(
    pool: PgPool,
) {
    let journey = journey(pool, "production").await;
    let numbered = journey.next_number().await;
    let preview = journey.preview().await;
    let registered = journey.register(&preview).await;
    let id = approval_id(&registered);
    let (status, _) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::OK);

    // The buyer's address changes after the member approved what the page showed.
    let (status, changed_buyer) = session_call(
        &journey,
        "PATCH",
        &format!("/partners/{}", journey.customer),
        Some(json!({ "address": { "street": "Avenida Maripá", "number": "2000", "district": "Centro", "city": "Toledo", "city_code": "4127700", "state": "PR", "zip": "85900000" } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed_buyer}");

    let (status, changed) = journey.apply(&registered, &preview).await;
    assert_eq!(status, StatusCode::CONFLICT, "{changed}");
    assert_eq!(changed["error"]["code"], "invoice_preview_changed");
    assert_eq!(
        changed["error"]["message"],
        "A nota mudou depois da prévia. Gere uma nova prévia."
    );
    assert_eq!(journey.transmissions(), 0);
    assert_eq!(journey.invoices().await, 0);
    assert_eq!(journey.next_number().await, numbered);

    // A fresh preview shows the new document, needs a new approval, then issues once.
    let fresh = journey.preview().await;
    assert_ne!(fresh["document_sha256"], preview["document_sha256"]);
    assert_ne!(
        fresh["document"]["recipient"],
        preview["document"]["recipient"]
    );
    let again = journey.register(&fresh).await;
    let again_id = approval_id(&again);
    let (status, _) = journey.apply(&again, &fresh).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a new preview needs a new approval"
    );
    let (_, shown) = journey.page(&again_id).await;
    let total = format!(
        "Total: {}",
        money(fresh["document"]["total"].as_i64().unwrap())
    );
    assert!(
        shown["data"]["summary"][0]
            .as_array()
            .unwrap()
            .contains(&json!(total)),
        "{shown:#}"
    );
    let (status, _) = journey.decide(&again_id, "approve").await;
    assert_eq!(status, StatusCode::OK);
    let (status, issued) = journey.apply(&again, &fresh).await;
    assert!(status.is_success(), "{status} {issued}");
    assert_eq!(journey.transmissions(), 1);
    assert_eq!(journey.invoices().await, 1);
}

#[sqlx::test]
async fn e2e_a_homologation_note_issues_without_the_page(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let preview = journey.preview().await;
    assert_preview_contract(&preview, "homologation");
    let registered = journey.register(&preview).await;
    assert_eq!(registered.answer["data"]["approval"], Value::Null);
    assert!(registered.id.is_none());

    let (status, issued) = journey.apply(&registered, &preview).await;
    assert!(status.is_success(), "{status} {issued}");
    assert_eq!(issued["data"]["issue"]["environment"], "homologation");
    assert_eq!(journey.transmissions(), 1);
    let (status, answer) = journey.apply(&registered, &preview).await;
    assert!(status.is_success(), "{status} {answer}");
    assert_eq!(answer, json!({ "data": { "id": issued["data"]["id"] } }));
    assert_eq!(journey.transmissions(), 1);
}

#[sqlx::test]
async fn e2e_another_session_or_the_assistant_never_reaches_the_approval_page(pool: PgPool) {
    let journey = journey(pool, "production").await;
    let preview = journey.preview().await;
    let registered = journey.register(&preview).await;
    let id = approval_id(&registered);

    // The assistant's own token cannot read nor approve its own request.
    for (method, path) in [
        ("GET", format!("/assistant/confirmations/{id}")),
        ("POST", format!("/assistant/confirmations/{id}/approve")),
    ] {
        let (status, answer) = mcp_send(
            &journey.api.router,
            method,
            &path,
            &journey.access,
            None,
            &Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {answer}");
    }
    // Without a session: 401.
    let (status, _, _) = journey
        .api
        .call(
            "GET",
            &format!("/assistant/confirmations/{id}"),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, shown) = journey.page(&id).await;
    assert_eq!(shown["data"]["state"], "awaiting");
    assert_eq!(journey.transmissions(), 0);
}

impl Journey {
    /// The member issues the note on the fiscal screen (no hash, no assistant).
    pub(super) async fn issue_on_the_screen(&self) -> Value {
        let (status, answer) = session_call(
            self,
            "POST",
            "/invoices/issue",
            Some(json!({ "sale_id": self.sale })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer["data"].clone()
    }

    /// The sale's ticket, after somebody asked to undo it and the stock answered.
    async fn undo_the_ticket(&self) -> Value {
        let (_, sale) = session_call(self, "GET", &format!("/sales/{}", self.sale), None).await;
        let ticket = format!("/tickets/{}", sale["data"]["ticket_id"].as_str().unwrap());
        let (status, asked) = session_call(
            self,
            "POST",
            &format!("{ticket}/revert"),
            Some(json!({ "reason": "Carga lançada por engano" })),
        )
        .await;
        assert!(status.is_success(), "{status} {asked}");
        self.api.dispatcher.deliver_pending().await;
        let (_, read) = session_call(self, "GET", &ticket, None).await;
        read["data"].clone()
    }

    async fn register_item(&self, path: &str, body: Value, summary: Vec<String>) -> Registered {
        let item = json!({ "method": "POST", "path": path, "body": body, "summary": summary });
        register_one(&self.api, &self.access, item).await
    }

    async fn apply_item(
        &self,
        registered: &Registered,
        path: &str,
        body: &Value,
    ) -> (StatusCode, Value) {
        let header = format!("{}; item=0; batch={}", registered.token, registered.batch);
        mcp_send(
            &self.api.router,
            "POST",
            path,
            &self.access,
            Some(&header),
            body,
        )
        .await
    }

    fn cancellations(&self) -> usize {
        self.gateway
            .calls()
            .iter()
            .filter(|call| format!("{call:?}").starts_with("Cancel"))
            .count()
    }

    /// The exported fake only authorizes, so SEFAZ's rejection of the screen's issue is
    /// recorded as the issue use case records one: status, no access key, no SEFAZ files.
    pub(super) async fn as_rejected_by_sefaz(&self, note: &str) {
        let mut tx = self.api.pool.begin().await.unwrap();
        sqlx::query(
            "UPDATE fiscal.issued_invoices SET status = 'rejected' WHERE invoice_id = $1::uuid",
        )
        .bind(note)
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query("UPDATE fiscal.invoices SET access_key = NULL WHERE id = $1::uuid")
            .bind(note)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("DELETE FROM fiscal.invoice_files WHERE invoice_id = $1::uuid AND kind IN ('authorized_xml', 'danfe')")
            .bind(note)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    async fn environment(&self) -> String {
        sqlx::query_scalar("SELECT environment::text FROM fiscal.profiles")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn e2e_a_rejected_production_note_is_sent_again_only_after_the_member_approves_it(
    pool: PgPool,
) {
    let journey = journey(pool, "production").await;
    let issued = journey.issue_on_the_screen().await;
    let note = issued["id"].as_str().unwrap().to_string();
    assert_eq!(journey.transmissions(), 1);
    journey.as_rejected_by_sefaz(&note).await;

    let (status, preview) = mcp_send(
        &journey.api.router,
        "POST",
        &format!("/invoices/{note}/retry/preview"),
        &journey.access,
        None,
        &json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let preview = preview["data"].clone();
    assert_eq!(preview["operation"], "retry");
    assert_eq!(preview["environment"], "production");
    assert_eq!(journey.transmissions(), 1, "the preview sends nothing");

    let path = format!("/invoices/{note}/retry");
    let body = json!({ "document_sha256": preview["document_sha256"] });
    let registered = journey
        .register_item(&path, body.clone(), summary_of(&preview))
        .await;
    let id = approval_id(&registered);

    let (status, waiting) = journey.apply_item(&registered, &path, &body).await;
    assert_eq!(status, StatusCode::CONFLICT, "{waiting}");
    assert_eq!(waiting["error"]["code"], "confirmation_awaiting_approval");
    assert_eq!(journey.transmissions(), 1);

    let (_, shown) = journey.page(&id).await;
    assert_eq!(shown["data"]["state"], "awaiting");
    assert_eq!(shown["data"]["summary"], json!([summary_of(&preview)]));
    let (status, _) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::OK);

    let (status, sent) = journey.apply_item(&registered, &path, &body).await;
    assert!(status.is_success(), "{status} {sent}");
    assert_eq!(sent["data"]["issue"]["status"], "authorized", "{sent:#}");
    assert_eq!(journey.transmissions(), 2);
    let (status, again) = journey.apply_item(&registered, &path, &body).await;
    assert!(status.is_success(), "{status} {again}");
    assert_eq!(again, json!({ "data": { "id": sent["data"]["id"] } }));
    assert_eq!(journey.transmissions(), 2);
    assert_eq!(journey.invoices().await, 1);
}

#[sqlx::test]
async fn e2e_the_split_sees_the_note_of_the_sale_and_the_issue_moved_its_version(pool: PgPool) {
    let journey = journey(pool, "production").await;
    let sale = format!("/sales/{}", journey.sale);
    let (_, before) = session_call(&journey, "GET", &sale, None).await;
    let before = before["data"]["version"].as_i64().unwrap();
    let issued = journey.issue_on_the_screen().await;
    assert_eq!(issued["issue"]["status"], "authorized", "{issued:#}");
    let (_, after) = session_call(&journey, "GET", &sale, None).await;
    let after = after["data"]["version"].as_i64().unwrap();
    assert_eq!(after, before + 1);

    for (version, status, code) in [
        (before, StatusCode::CONFLICT, "conflict"),
        (
            after,
            StatusCode::UNPROCESSABLE_ENTITY,
            "sale_allocation_locked",
        ),
    ] {
        let (answered, body) = session_call(
            &journey,
            "PUT",
            &format!("{sale}/allocations"),
            Some(json!({
                "version": version,
                "allocations": [],
                "remainder_price_per_sack": 15000,
                "confirm_end_allocations": true,
            })),
        )
        .await;
        assert_eq!(answered, status, "{body}");
        assert_eq!(body["error"]["code"], code, "{body}");
    }
}

#[sqlx::test]
async fn e2e_a_ticket_whose_sale_has_a_note_is_undone_only_after_the_note_is_canceled(
    pool: PgPool,
) {
    let journey = journey(pool, "production").await;
    let issued = journey.issue_on_the_screen().await;
    assert_eq!(issued["issue"]["status"], "authorized", "{issued:#}");

    let refused = journey.undo_the_ticket().await;

    assert_eq!(refused["stock_status"], "posted", "{refused}");
    assert_eq!(refused["stock_rejection"], "sale_invoiced");
    let (status, canceled) = session_call(
        &journey,
        "POST",
        &format!("/invoices/{}/cancel", issued["id"].as_str().unwrap()),
        Some(json!({ "reason": "Venda desfeita a pedido do comprador" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    let undone = journey.undo_the_ticket().await;
    assert_eq!(undone["stock_status"], "reverted", "{undone}");
    let sale = format!("/sales/{}", journey.sale);
    let (_, sale) = session_call(&journey, "GET", &sale, None).await;
    assert_eq!(sale["data"]["status"], "canceled");
}

/// A test note is worth nothing at the tax office.
#[sqlx::test]
async fn e2e_a_test_note_holds_neither_the_split_nor_the_undo_of_the_ticket(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let issued = journey.issue_on_the_screen().await;
    assert_eq!(issued["issue"]["status"], "authorized", "{issued:#}");
    let sale = format!("/sales/{}", journey.sale);
    let (_, read) = session_call(&journey, "GET", &sale, None).await;

    let (status, split) = session_call(
        &journey,
        "PUT",
        &format!("{sale}/allocations"),
        Some(json!({
            "version": read["data"]["version"],
            "allocations": [],
            "remainder_price_per_sack": 15000,
            "confirm_end_allocations": true,
        })),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{split}");
    let undone = journey.undo_the_ticket().await;
    assert_eq!(undone["stock_status"], "reverted", "{undone}");
}

#[sqlx::test]
async fn e2e_a_production_note_is_canceled_only_after_the_member_approves_it(pool: PgPool) {
    let journey = journey(pool, "production").await;
    let issued = journey.issue_on_the_screen().await;
    assert_eq!(issued["issue"]["status"], "authorized", "{issued:#}");
    let note = issued["id"].as_str().unwrap().to_string();
    let path = format!("/invoices/{note}/cancel");
    let body = json!({ "reason": "Venda desfeita a pedido do comprador" });
    let summary = vec![
        format!(
            "Cancelar a nota fiscal {}",
            issued["number"].as_str().unwrap()
        ),
        "Ambiente: production".to_string(),
        "Em produção, a nota só é cancelada com a sua confirmação.".to_string(),
        "Motivo: Venda desfeita a pedido do comprador".to_string(),
        "Ao confirmar, o cancelamento é enviado à SEFAZ.".to_string(),
    ];

    let refused = journey
        .register_item(&path, body.clone(), summary.clone())
        .await;
    let refused_id = approval_id(&refused);
    let (status, _) = journey.decide(&refused_id, "refuse").await;
    assert_eq!(status, StatusCode::OK);
    let (status, answer) = journey.apply_item(&refused, &path, &body).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "confirmation_refused");
    assert_eq!(journey.cancellations(), 0);

    let registered = journey
        .register_item(&path, body.clone(), summary.clone())
        .await;
    let id = approval_id(&registered);
    let (status, waiting) = journey.apply_item(&registered, &path, &body).await;
    assert_eq!(status, StatusCode::CONFLICT, "{waiting}");
    assert_eq!(waiting["error"]["code"], "confirmation_awaiting_approval");
    assert_eq!(journey.cancellations(), 0);

    let (_, shown) = journey.page(&id).await;
    assert_eq!(shown["data"]["summary"], json!([summary]));
    let (status, _) = journey.decide(&id, "approve").await;
    assert_eq!(status, StatusCode::OK);
    let (status, canceled) = journey.apply_item(&registered, &path, &body).await;
    assert!(status.is_success(), "{status} {canceled}");
    assert_eq!(
        canceled["data"]["issue"]["status"], "canceled",
        "{canceled:#}"
    );
    assert_eq!(journey.cancellations(), 1);
    let (status, again) = journey.apply_item(&registered, &path, &body).await;
    assert!(status.is_success(), "{status} {again}");
    assert_eq!(again, json!({ "data": { "id": canceled["data"]["id"] } }));
    assert_eq!(journey.cancellations(), 1);
}

#[sqlx::test]
async fn e2e_the_assistant_never_switches_a_homologation_profile_to_production(pool: PgPool) {
    let journey = journey(pool, "homologation").await;
    let message =
        "O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário.";
    let body = json!({ "environment": "production" });

    let (status, answer) = register_items(
        &journey.api,
        &journey.access,
        json!([{ "method": "POST", "path": "/fiscal-profile/environment", "body": body, "summary": ["Ativar produção"] }]),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["error"]["message"], message);

    let (status, answer) = send_with_another_item_s_confirmation(
        &journey.api,
        &journey.access,
        "POST",
        "/fiscal-profile/environment",
        body.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["error"]["message"], message);
    let (status, answer) = mcp_send(
        &journey.api.router,
        "POST",
        "/fiscal-profile/environment",
        &journey.access,
        None,
        &body,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(journey.environment().await, "homologation");

    let preview = journey.preview().await;
    assert_eq!(preview["environment"], "homologation");
}
