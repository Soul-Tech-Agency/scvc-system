//! ADR 0035 slice 1, build 1-I: `printable_forms` through the real router, with the real
//! adapters over `party`, `fiscal`, `finance` and `inventory`, Postgres and the file storage.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use super::*;

const AC_71: &str =
    include_str!("../../../../crates/printable_forms/tests/golden/documents/ac_71_definition.json");

const OTHER_COMPANY_DOCUMENT: &str = "11.444.777/0001-61";

fn ac_71() -> Value {
    serde_json::from_str(AC_71).unwrap()
}

struct Desk<'a> {
    api: &'a Running,
    token: String,
    company: String,
}

impl Desk<'_> {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, body) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, body)
    }

    async fn created(&self, path: &str, body: Value) -> String {
        let (status, created) = self.call("POST", path, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{path} {created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    async fn fiscal_profile(&self) {
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                number, complement, district, city, city_code, state, zip, environment, series,
                next_number, updated_at)
             VALUES ($1, 'Cerealista Rio Verde Ltda.', 'Rio Verde Grãos', '109876543', 'normal',
                     'Avenida Presidente Vargas', '1500', NULL, 'Centro', 'Rio Verde', '5218805',
                     'GO', '75901000', 'homologation', 1, 1, now())",
        )
        .bind(self.company_id())
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn purchase_contract(&self, number: &str, partner: &str) -> String {
        let soy = self
            .created(
                "/products",
                json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }),
            )
            .await;
        let harvest = self
            .created(
                "/harvests",
                json!({ "name": "2026/27", "crop": "soybean", "starts_on": "2026-09-01", "ends_on": "2027-08-31" }),
            )
            .await;
        self.created(
            "/contracts",
            json!({
                "kind": "purchase", "number": number, "partner_id": partner, "product_id": soy,
                "harvest_id": harvest, "quantity": 60_000_000,
                "delivery_from": "2027-02-01", "delivery_until": "2027-03-31",
                "pricing": "fixed", "price_per_sack": 12_000,
                "payment_modality": "term", "payment_term_days": 30,
            }),
        )
        .await
    }

    async fn joao(&self) -> String {
        self.created(
            "/partners",
            json!({
                "name": "João da Silva",
                "phone": "(64) 99999-1234",
                "document": "529.982.247-25",
                "state_registration": "987654321",
                "types": ["producer"]
            }),
        )
        .await
    }

    async fn published_template(&self) -> String {
        let template = self
            .created(
                "/printable-forms/templates",
                json!({ "name": "Contrato de compra de grãos", "kind": "document" }),
            )
            .await;
        let (status, saved) = self
            .call(
                "PUT",
                &format!("/printable-forms/templates/{template}/draft"),
                Some(json!({ "definition": ac_71(), "row_version": 1 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let (status, published) = self
            .call(
                "POST",
                &format!("/printable-forms/templates/{template}/publish"),
                Some(json!({ "row_version": saved["data"]["draft"]["row_version"] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{published}");
        template
    }

    async fn issue(&self, template: &str, contract: &str) -> (StatusCode, Value) {
        self.call(
            "POST",
            "/printable-forms/issued",
            Some(json!({
                "request_id": Uuid::now_v7(),
                "template_id": template,
                "template_version": 1,
                "record_id": contract,
                "free_values": {}
            })),
        )
        .await
    }
}

async fn desk(api: &Running) -> Desk<'_> {
    let token = api.sign_up_and_log_in().await;
    let company = api.company_of(&token).await;
    Desk {
        api,
        token,
        company,
    }
}

async fn other_company(desk: &Desk<'_>) -> String {
    let (status, _, body) = desk
        .api
        .call(
            "POST",
            "/companies",
            Some(&desk.token),
            None,
            Some(json!({
                "name": "Fazenda Vizinha",
                "document": OTHER_COMPANY_DOCUMENT,
                "kind": "grain_merchant"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["id"].as_str().unwrap().to_string()
}

async fn stored_pdf(api: &Running, key: &str) -> Vec<u8> {
    use futures_util::TryStreamExt;
    let stored = api.file_storage.get(key).await.unwrap().unwrap();
    let chunks: Vec<bytes::Bytes> = stored.body.try_collect().await.unwrap();
    chunks.concat()
}

#[sqlx::test]
async fn ac_71_is_issued_end_to_end_with_the_real_adapters_postgres_and_the_file_storage(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.fiscal_profile().await;
    let joao = desk.joao().await;
    let contract = desk.purchase_contract("004/2026", &joao).await;
    let template = desk.published_template().await;

    let (status, picked) = desk
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts?search=silva"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{picked}");
    assert_eq!(picked["meta"]["total"], 1, "{picked}");
    assert_eq!(picked["data"][0]["id"], contract.as_str());
    assert_eq!(picked["data"][0]["partner_name"], "João da Silva");
    assert_eq!(picked["data"][0]["product_name"], "Soja");
    assert_eq!(picked["data"][0]["harvest_name"], "2026/27");
    assert_eq!(picked["data"][0]["quantity_text"], "1.000,00 sc");

    let (status, issued) = desk.issue(&template, &contract).await;

    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let data = &issued["data"];
    assert_eq!(data["number_text"], "Nº 0001");
    assert_eq!(data["record_label"], "Contrato 004/2026 · João da Silva");
    assert_eq!(data["issued_by_name"], "Dora");
    let variables = &data["document_values"]["variables"];
    for (key, text) in [
        ("contract.number", "004/2026"),
        ("partner.name", "João da Silva"),
        ("partner.document", "529.982.247-25"),
        ("partner.state_registration", "987654321"),
        ("company.legal_name", "Cerealista Rio Verde Ltda."),
        ("company.document", "11.222.333/0001-81"),
        ("company.state_registration", "109876543"),
        ("contract.quantity_sacks", "1.000,00 sc"),
        ("contract.quantity_kg", "60.000 kg"),
        ("contract.product", "Soja"),
        ("contract.harvest", "2026/27"),
        ("contract.price_per_sack", "R$ 120,00"),
        ("contract.price_per_sack_words", "cento e vinte reais"),
        ("contract.total", "R$ 120.000,00"),
        ("contract.total_words", "cento e vinte mil reais"),
        ("contract.delivery_period", "de 01/02/2027 a 31/03/2027"),
        (
            "contract.payment_condition",
            "A prazo, 30 dias após cada entrega",
        ),
        ("company.city", "Rio Verde"),
    ] {
        assert_eq!(variables[key]["text"], text, "{key} {variables}");
    }
    let id = data["id"].as_str().unwrap();
    let request = Request::builder()
        .uri(format!("/printable-forms/issued/{id}/pdf"))
        .header("cookie", format!("session={}", desk.token))
        .header("x-company-id", &desk.company)
        .body(Body::empty())
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "application/pdf");
    let downloaded = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(downloaded.starts_with(b"%PDF-"));
    let (file_id, sha256, size): (Uuid, Vec<u8>, i32) = sqlx::query_as(
        "SELECT file_id, file_sha256, file_size FROM printable_forms.issued_forms WHERE id = $1",
    )
    .bind(id.parse::<Uuid>().unwrap())
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let stored = stored_pdf(&api, &format!("printable_forms/{}/{file_id}", desk.company)).await;
    assert_eq!(stored, downloaded.to_vec());
    assert_eq!(
        sha256,
        <sha2::Sha256 as sha2::Digest>::digest(&stored).to_vec()
    );
    assert_eq!(size as usize, stored.len());
    assert_eq!(data["file_size"], i64::from(size));
    let (status, listed) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-01-01&to=2099-12-31",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{listed}");
    assert_eq!(listed["error"]["field"], "to");
    let (status, listed) = desk
        .call("GET", "/printable-forms/issued?from=2026-01-01", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["data"][0]["issued_by_name"], "Dora");
}

#[sqlx::test]
async fn another_companys_contract_is_404_and_its_contracts_are_never_picked(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let template = desk.published_template().await;
    let neighbor = Desk {
        api: &api,
        token: desk.token.clone(),
        company: other_company(&desk).await,
    };
    let joao = neighbor.joao().await;
    let theirs = neighbor.purchase_contract("009/2026", &joao).await;

    let (status, preview) = desk
        .call(
            "POST",
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": theirs, "free_values": {} })),
        )
        .await;
    let (issue_status, _) = desk.issue(&template, &theirs).await;
    let (_, picked) = desk
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{preview}");
    assert_eq!(issue_status, StatusCode::NOT_FOUND);
    assert_eq!(picked["meta"]["total"], 0, "{picked}");
}

#[sqlx::test]
async fn the_export_carries_formularios_and_the_purge_forgets_the_documents_and_their_pdfs(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.fiscal_profile().await;
    let joao = desk.joao().await;
    let contract = desk.purchase_contract("004/2026", &joao).await;
    let template = desk.published_template().await;
    let (status, issued) = desk.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let file_id: Uuid = sqlx::query_scalar("SELECT file_id FROM printable_forms.issued_forms")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let key = format!("printable_forms/{}/{file_id}", desk.company);
    assert_eq!(send_image(&api, &desk).await.status(), StatusCode::CREATED);
    let image_file: Uuid = sqlx::query_scalar("SELECT file_id FROM printable_forms.logos")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let image_key = format!("printable_forms/{}/{image_file}", desk.company);

    let (status, requested) = desk
        .call(
            "POST",
            "/company/purge",
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{requested}");
    let code = code_in(api.sent_with("company_purge_code").await.last().unwrap());
    let (status, _, confirmed) = api
        .call(
            "POST",
            "/auth/company-purge-confirmations",
            Some(&desk.token),
            None,
            Some(json!({ "purge_request_id": requested["data"]["id"], "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    api.dispatcher.deliver_pending().await;
    sqlx::query(
        "UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute'
         WHERE status = 'scheduled'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    assert_eq!(
        party::start_scheduled_company_purges(api.pool.clone(), None)
            .await
            .unwrap(),
        1
    );
    api.dispatcher.deliver_pending().await;
    let built = data_export::build_company_exports(
        api.pool.clone(),
        None,
        Arc::new(crate::adapters::PartyCompanyDocument::new(api.pool.clone())),
        crate::adapters::company_data_sources(&api.pool),
        api.file_storage.clone(),
    )
    .await
    .unwrap();
    assert_eq!(built, 1);
    api.dispatcher.deliver_pending().await;

    let (_, _, exports) = api
        .call("GET", "/company-exports", Some(&desk.token), None, None)
        .await;
    assert_eq!(exports["data"][0]["status"], "ready", "{exports}");
    let export_id = exports["data"][0]["id"].as_str().unwrap();
    let request = Request::builder()
        .uri(format!("/company-exports/{export_id}/download"))
        .header("cookie", format!("session={}", desk.token))
        .body(Body::empty())
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let entries = zip_entries(&bytes);
    assert!(
        entries.contains(&"formularios/emitidos.csv".to_string()),
        "{entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.starts_with("formularios/modelos/") && entry.ends_with("/v1.json")),
        "{entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.starts_with("formularios/emitidos/") && entry.ends_with("-0001.pdf")),
        "{entries:?}"
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.issued_forms")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    assert!(
        entries.contains(&"formularios/imagens.csv".to_string())
            && entries
                .iter()
                .any(|entry| entry.starts_with("formularios/imagens/fachada-")
                    && entry.ends_with(".jpg")),
        "{entries:?}"
    );
    let images: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.logos")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(images, 0);
    for key in [&key, &image_key, &format!("{image_key}.preview")] {
        assert!(api.file_storage.get(key).await.unwrap().is_none(), "{key}");
    }
}

async fn preview(desk: &Desk<'_>) -> (StatusCode, Value) {
    desk.call(
        "POST",
        "/printable-forms/templates/document-preview",
        Some(json!({ "definition": ac_71() })),
    )
    .await
}

#[sqlx::test]
async fn one_render_at_a_time_per_company_through_the_single_typesetter(pool: PgPool) {
    let gateways = gateways();
    let typesetter = gateways.typesetter.clone();
    let api = Running::start_with_gateways(pool, config(Environment::Production), gateways).await;
    let desk = desk(&api).await;
    let neighbor = Desk {
        api: &api,
        token: desk.token.clone(),
        company: other_company(&desk).await,
    };
    let held = typesetter
        .permit(desk.company_id(), Duration::from_secs(1))
        .await
        .unwrap();

    let started = Instant::now();
    let (busy, refused) = preview(&desk).await;
    let waited = started.elapsed();
    let (other, rendered) = preview(&neighbor).await;
    drop(held);
    let (after, _) = preview(&desk).await;

    assert_eq!(busy, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(refused["error"]["code"], "render_busy");
    assert!(waited >= Duration::from_secs(2), "{waited:?}");
    assert_eq!(other, StatusCode::OK, "{rendered}");
    assert_eq!(after, StatusCode::OK);
}

#[sqlx::test]
async fn the_definition_and_issue_bodies_over_their_limits_are_413_through_the_app(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let padding = |bytes: usize| json!({ "definition": "x".repeat(bytes) });

    let (definition, refused) = desk
        .call(
            "POST",
            "/printable-forms/templates/document-preview",
            Some(padding(512 * 1024)),
        )
        .await;
    let (issue, _) = desk
        .call("POST", "/printable-forms/issued", Some(padding(256 * 1024)))
        .await;

    assert_eq!(definition, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused["error"]["code"], "payload_too_large");
    assert_eq!(refused["error"]["message"], "O pedido é grande demais.");
    assert_eq!(issue, StatusCode::PAYLOAD_TOO_LARGE);
}

#[sqlx::test]
async fn the_121st_render_request_of_a_user_in_ten_minutes_is_429(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let id = Uuid::now_v7();

    for round in 0..40 {
        for path in [
            "/printable-forms/templates/document-preview".to_string(),
            format!("/printable-forms/templates/{id}/issue-preview"),
            format!("/printable-forms/templates/{id}/publish"),
        ] {
            let (status, _) = desk.call("POST", &path, Some(json!({}))).await;
            assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{round} {path}");
        }
    }
    let (status, refused) = desk
        .call(
            "POST",
            "/printable-forms/templates/document-preview",
            Some(json!({})),
        )
        .await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused["error"]["code"], "too_many_requests");
}

#[sqlx::test]
async fn the_issue_budget_counts_only_renders_and_the_61st_document_is_429(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    desk.fiscal_profile().await;
    let partner = desk.joao().await;
    let contract = desk.purchase_contract("004/2026", &partner).await;
    let template = desk.published_template().await;
    let (status, created) = desk
        .call(
            "POST",
            "/integration-keys",
            Some(json!({ "name": "Leitor", "permissions": ["partner:read", "contract:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = format!("Bearer {}", created["key"].as_str().unwrap());
    let request = |free_values: Value| {
        json!({
            "request_id": Uuid::now_v7(), "template_id": template, "template_version": 1,
            "record_id": contract, "free_values": free_values
        })
    };

    for _ in 0..60 {
        let (forbidden, _, _) = api
            .call(
                "POST",
                "/printable-forms/issued",
                Some(&key),
                Some(&desk.company),
                Some(request(json!({}))),
            )
            .await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
        let invalid = request(json!({ "f_unknownx": "x" }));
        let (invalid, _) = desk
            .call("POST", "/printable-forms/issued", Some(invalid))
            .await;
        assert_eq!(invalid, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let first = request(json!({}));
    for expected in [StatusCode::CREATED, StatusCode::OK] {
        let (status, issued) = desk
            .call("POST", "/printable-forms/issued", Some(first.clone()))
            .await;
        assert_eq!(status, expected, "{issued}");
    }
    for round in 1..60 {
        let (status, issued) = desk.issue(&template, &contract).await;
        assert_eq!(status, StatusCode::CREATED, "{round} {issued}");
    }
    let (status, refused) = desk.issue(&template, &contract).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused["error"]["code"], "too_many_requests");
}

#[sqlx::test]
async fn a_body_over_its_limit_never_spends_the_render_budget(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let oversized = json!({ "definition": "x".repeat(512 * 1024) });

    for round in 0..121 {
        let (status, _) = desk
            .call(
                "POST",
                "/printable-forms/templates/document-preview",
                Some(oversized.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{round}");
    }
    let (status, rendered) = preview(&desk).await;

    assert_eq!(status, StatusCode::OK, "{rendered}");
}

async fn bare_preview(
    pool: &PgPool,
    typesetter: shared_kernel::typeset::Typesetter,
    owner: Uuid,
    company_id: Uuid,
) -> Response {
    let router = crate::middleware::printable_forms::guarded(printable_forms::router(
        pool.clone(),
        crate::adapters::printable_forms_ports(
            pool,
            Arc::new(crate::gateways::ScratchStorage::new("render-marks")),
        ),
        typesetter,
        true,
        None,
    ));
    let request = Request::post("/printable-forms/templates/document-preview")
        .header("content-type", "application/json")
        .extension(Caller::new(None, shared_kernel::CallerKind::User(owner)))
        .extension(Actor::user(
            None,
            owner,
            company_id,
            true,
            std::collections::BTreeSet::new(),
        ))
        .body(Body::from(json!({ "definition": ac_71() }).to_string()))
        .unwrap();
    router.oneshot(request).await.unwrap()
}

async fn owner_and_company(pool: &PgPool) -> (Uuid, Uuid) {
    party::migrate(pool).await.unwrap();
    printable_forms::migrate(pool).await.unwrap();
    let owner =
        crate::adapters::testing::sign_up(pool, "ana@example.com", "+5514999999999", "52998224725")
            .await;
    let company_id = crate::adapters::testing::company_of(pool, owner, "11.222.333/0001-81").await;
    (owner, company_id)
}

#[sqlx::test]
async fn a_render_abandoned_at_the_cap_is_a_503_without_the_no_render_mark(pool: PgPool) {
    let (owner, company_id) = owner_and_company(&pool).await;
    let typesetter = shared_kernel::typeset::Typesetter::new(2)
        .unwrap()
        .with_compile_cap(Duration::from_millis(1));

    let response = bare_preview(&pool, typesetter, owner, company_id).await;

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        response
            .extensions()
            .get::<crate::middleware::NoRender>()
            .is_none()
    );
}

#[sqlx::test]
async fn a_render_refused_before_it_took_a_slot_is_marked_as_no_render(pool: PgPool) {
    let (owner, company_id) = owner_and_company(&pool).await;
    let typesetter = shared_kernel::typeset::Typesetter::new(2).unwrap();
    let held = typesetter
        .permit(company_id, Duration::from_secs(1))
        .await
        .unwrap();

    let response = bare_preview(&pool, typesetter.clone(), owner, company_id).await;
    drop(held);

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        response
            .extensions()
            .get::<crate::middleware::NoRender>()
            .is_some()
    );
}

#[sqlx::test]
async fn an_integration_key_is_never_granted_a_printable_forms_permission(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;

    for permission in printable_forms::PERMISSIONS {
        let (status, refused) = desk
            .call(
                "POST",
                "/integration-keys",
                Some(json!({ "name": "Impressora", "permissions": [permission] })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{permission}");
        assert_eq!(
            refused["error"]["message"],
            "Chaves de integração não acessam modelos nem documentos para impressão.",
            "{permission}"
        );
    }
}

#[sqlx::test]
async fn an_integration_key_gets_403_on_the_printable_forms_reads(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let (status, created) = desk
        .call(
            "POST",
            "/integration-keys",
            Some(json!({ "name": "Leitor", "permissions": ["partner:read", "contract:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = format!("Bearer {}", created["key"].as_str().unwrap());
    let id = Uuid::now_v7();

    for path in [
        "/printable-forms/limits".to_string(),
        "/printable-forms/document-catalog".to_string(),
        "/printable-forms/templates".to_string(),
        format!("/printable-forms/templates/{id}"),
        format!("/printable-forms/templates/{id}/versions/1"),
        format!("/printable-forms/templates/{id}/contracts"),
        "/printable-forms/issued".to_string(),
        format!("/printable-forms/issued/{id}"),
        format!("/printable-forms/issued/{id}/pdf"),
    ] {
        let (status, _, answer) = api
            .call("GET", &path, Some(&key), Some(&desk.company), None)
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{path} {answer}");
    }
}

#[test]
fn every_printable_forms_route_is_in_the_openapi_spec_with_its_class_for_the_assistant() {
    let spec = serde_json::to_value(openapi::spec()).unwrap();
    use crate::assistant_operations::Class;
    let operations = crate::assistant_operations::parse(crate::assistant_operations::FILE).unwrap();

    let mut count = 0;
    for (path, item) in spec["paths"].as_object().unwrap() {
        if !path.starts_with("/printable-forms/") {
            continue;
        }
        for operation in item.as_object().unwrap().values() {
            let id = operation["operationId"].as_str().unwrap();
            count += 1;
            let class = match id {
                "printable_forms_assistant_template_texts"
                | "printable_forms_template_image_link" => Class::Internal,
                "printable_forms_document_catalog"
                | "printable_forms_image_list"
                | "printable_forms_limits"
                | "printable_forms_template_draft_edit_preview"
                | "printable_forms_template_get"
                | "printable_forms_template_list"
                | "printable_forms_template_version_get" => Class::FullRead,
                "printable_forms_template_create" | "printable_forms_template_draft_start" => {
                    Class::Write
                }
                "printable_forms_template_draft_edit" => Class::WriteS,
                _ => Class::Closed,
            };
            assert_eq!(
                operations.get(id).map(|line| line.class),
                Some(class),
                "{id}"
            );
        }
    }
    assert_eq!(count, 31);
}

#[sqlx::test]
async fn the_designed_format_is_off_in_production_and_on_in_development(pool: PgPool) {
    let api = Running::start(pool.clone()).await;
    let desk = desk(&api).await;
    let (status, production) = desk.call("GET", "/printable-forms/limits", None).await;
    assert_eq!(status, StatusCode::OK, "{production}");
    assert_eq!(production["data"]["designed_format"], false);

    let development = build(
        pool,
        &config(Environment::Development),
        &gateways(),
        openapi::spec(),
    )
    .unwrap();
    let request = Request::builder()
        .uri("/printable-forms/limits")
        .header("cookie", format!("session={}", desk.token))
        .header("x-company-id", &desk.company)
        .body(Body::empty())
        .unwrap();
    let response = development.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_of(response).await["data"]["designed_format"], true);
}

async fn send_image(api: &Running, desk: &Desk<'_>) -> axum::response::Response {
    let photo = include_bytes!("../../../../crates/shared_kernel/src/progressive.jpg");
    let part = |name: &str, content: &[u8]| {
        let header = format!("--limit\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n");
        [header.as_bytes(), content, b"\r\n"].concat()
    };
    let form = [
        part("name", b"Fachada"),
        part("purpose", b"image"),
        part("file", photo),
        b"--limit--\r\n".to_vec(),
    ]
    .concat();
    let request = Request::post("/printable-forms/images")
        .header("origin", "https://app.example.com")
        .header("content-type", "multipart/form-data; boundary=limit")
        .header("cookie", format!("session={}", desk.token))
        .header("x-company-id", &desk.company)
        .body(Body::from(form))
        .unwrap();
    api.router.clone().oneshot(request).await.unwrap()
}

#[sqlx::test]
async fn an_image_is_sent_through_the_app_twenty_times_an_hour_and_kept_once(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let mut statuses = Vec::new();
    for _ in 0..21 {
        let response = send_image(&api, &desk).await;
        statuses.push(response.status());
    }

    assert_eq!(statuses[0], StatusCode::CREATED);
    assert!(
        statuses[1..20]
            .iter()
            .all(|status| *status == StatusCode::OK),
        "{statuses:?}"
    );
    assert_eq!(statuses[20], StatusCode::TOO_MANY_REQUESTS);
    let kept: Vec<Uuid> = sqlx::query_scalar("SELECT file_id FROM printable_forms.logos")
        .fetch_all(&api.pool)
        .await
        .unwrap();
    assert_eq!(kept.len(), 1);
    let key = format!("printable_forms/{}/{}", desk.company, kept[0]);
    for key in [key.clone(), format!("{key}.preview")] {
        assert!(api.file_storage.get(&key).await.unwrap().is_some(), "{key}");
    }
}

#[sqlx::test]
async fn the_companys_logo_goes_through_the_app_to_its_folder_of_the_storage(pool: PgPool) {
    let api = Running::start(pool).await;
    let desk = desk(&api).await;
    let form = [
        b"--limit\r\nContent-Disposition: form-data; name=\"file\"\r\n\r\n".as_slice(),
        include_bytes!("../../../../crates/shared_kernel/src/progressive.jpg"),
        b"\r\n--limit--\r\n",
    ]
    .concat();
    let call = async |method: axum::http::Method, body: Vec<u8>| {
        let request = Request::builder()
            .method(method)
            .uri("/company/logo")
            .header("origin", "https://app.example.com")
            .header("content-type", "multipart/form-data; boundary=limit")
            .header("cookie", format!("session={}", desk.token))
            .header("x-company-id", &desk.company)
            .body(Body::from(body))
            .unwrap();
        api.router.clone().oneshot(request).await.unwrap()
    };

    let sent = call(axum::http::Method::PUT, form).await;
    let read = call(axum::http::Method::GET, Vec::new()).await;

    assert_eq!(sent.status(), StatusCode::OK);
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(read.headers()["content-type"], "image/jpeg");
    let company: Uuid = desk.company.parse().unwrap();
    let logo = party::find_company_logo(&api.pool, company)
        .await
        .unwrap()
        .unwrap();
    assert!(
        logo.file_key
            .starts_with(&format!("party/{}/", desk.company))
    );
    for key in [logo.file_key.clone(), format!("{}.preview", logo.file_key)] {
        assert!(api.file_storage.get(&key).await.unwrap().is_some(), "{key}");
    }
    let removed = call(axum::http::Method::DELETE, Vec::new()).await;
    assert_eq!(removed.status(), StatusCode::NO_CONTENT);
    assert!(
        api.file_storage
            .get(&logo.file_key)
            .await
            .unwrap()
            .is_none()
    );
}
