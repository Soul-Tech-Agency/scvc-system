//! The received-note detail and the import views through the real router and the real
//! finance adapter: no link suggestion, the title made from the note when finance holds one,
//! and a port that is not integrated answering 500 `internal`.
#![allow(clippy::unwrap_used)]

use shared_kernel::nfe::{AccessKey, check_digit};

use super::*;

const SUPPLIER_CNPJ: &str = "45723174000110";
const BOUNDARY: &str = "fix-invoice-detail-boundary";

pub(super) fn access_key(number: u32) -> AccessKey {
    let body = format!("412610{SUPPLIER_CNPJ}55001{number:09}1{number:08}");
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

/// A note the supplier issued to the company; `cobr` adds a duplicata (duplicatas `read`).
/// Padded past the 4096 bytes `first_bytes` sniffs.
fn note_xml(key: &AccessKey, cobr: bool) -> Vec<u8> {
    let cobr = if cobr {
        "<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>1500.00</vDup></dup></cobr>"
    } else {
        ""
    };
    note_xml_of(key, "1500.00", cobr)
}

/// The same note with its total and its `<cobr>` group as given.
pub(super) fn note_xml_of(key: &AccessKey, total: &str, cobr: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    <infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>{number}</nNF><dhEmi>2026-10-01T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
      <emit><CNPJ>{SUPPLIER_CNPJ}</CNPJ><xNome>AGROPECUARIA SAO JOAO LTDA</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
      <dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista</xNome></dest>
      <total><ICMSTot><vNF>{total}</vNF></ICMSTot></total>{cobr}
    </infNFe>
  </NFe>
</nfeProc>
<!-- {padding} -->"#,
        key = key.as_str(),
        number = key.parts().number,
        padding = "x".repeat(5000),
    )
    .into_bytes()
}

pub(super) struct World {
    pub(super) api: Running,
    router: Router,
    pub(super) token: String,
    pub(super) company: String,
}

impl World {
    pub(super) async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let mounted = Gateways {
            time_clock_limits: Arc::new(crate::adapters::time_clock_limits::TimeClockLimits::new()),
            file_storage: api.file_storage.clone(),
            fiscal: Some(fiscal::FiscalGateways::new([7; 32], Default::default()).unwrap()),
            client_metadata: Arc::new(ClaudeMetadata),
            scale_program: Arc::new(crate::gateways::UnconfiguredScaleProgramHost),
            media_server: None,
            typesetter: shared_kernel::typeset::Typesetter::new(
                shared_kernel::typeset::DEFAULT_CONCURRENCY,
            )
            .unwrap(),
        };
        let router = build(
            api.pool.clone(),
            &config(Environment::Production),
            &mounted,
            openapi::spec(),
        )
        .unwrap();
        Self {
            api,
            router,
            token,
            company,
        }
    }

    pub(super) async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub(super) async fn call_as(
        &self,
        company: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(
            Request::builder()
                .method(method)
                .uri(path)
                .header("origin", "https://app.example.com")
                .header("content-type", "application/json")
                .header("cookie", format!("session={}", self.token))
                .header("x-company-id", company)
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap(),
        )
        .await
    }

    pub(super) async fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_as(&self.company, method, path, body).await
    }

    async fn call_with_key(&self, key: &str, method: &str, path: &str) -> (StatusCode, Value) {
        self.send(
            Request::builder()
                .method(method)
                .uri(path)
                .header("origin", "https://app.example.com")
                .header("authorization", key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// A key with exactly these permissions, as the owner would issue it.
    pub(super) async fn key(&self, permissions: &[&str]) -> String {
        let (status, created) = self
            .call(
                "POST",
                "/integration-keys",
                Some(json!({ "name": format!("Hotfix {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        format!("Bearer {}", created["key"].as_str().unwrap())
    }

    pub(super) fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    /// A purchase of the company, straight in finance's table.
    pub(super) async fn purchase(&self) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
             VALUES ($1, $2, $3, $4, 1000, DATE '2026-10-01', 'pending', now())",
        )
        .bind(id)
        .bind(self.company_id())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&self.api.pool)
        .await
        .unwrap();
        id
    }

    /// A payable made from the note, as `finance_title_from_fiscal_note` would, straight in
    /// finance's tables.
    async fn title_from_note(&self, invoice_id: &str) -> Uuid {
        let category_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Insumos', 'expense', now())",
        )
        .bind(category_id)
        .bind(self.company_id())
        .execute(&self.api.pool)
        .await
        .unwrap();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                fiscal_invoice_id)
             VALUES ($1, $2, 'payable', $3, 'NF-e 74 Agropecuária', $4, 'manual', now(), $5)",
        )
        .bind(id)
        .bind(self.company_id())
        .bind(Uuid::now_v7())
        .bind(category_id)
        .bind(invoice_id.parse::<Uuid>().unwrap())
        .execute(&self.api.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 1, DATE '2026-11-15', 150000, 0)",
        )
        .bind(id)
        .bind(self.company_id())
        .execute(&self.api.pool)
        .await
        .unwrap();
        id
    }

    pub(super) async fn supplier(&self) {
        let (status, body) = self
            .call(
                "POST",
                "/partners",
                Some(json!({
                    "name": "Agropecuária São João",
                    "phone": "(41) 98888-7777",
                    "document": "45.723.174/0001-10",
                    "types": ["supplier"]
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    /// Imports one XML as the owner (unsigned kept) and answers the received note's id.
    pub(super) async fn import(&self, key: &AccessKey, xml: &[u8]) -> String {
        let (status, batch) = self.call("POST", "/invoice-imports", None).await;
        assert_eq!(status, StatusCode::CREATED, "{batch}");
        let id = batch["data"]["id"].as_str().unwrap().to_string();
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"nota.xml\"\r\nContent-Type: text/xml\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(xml);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let (status, uploaded) = self
            .send(
                Request::builder()
                    .method("POST")
                    .uri(format!("/invoice-imports/{id}/files"))
                    .header("origin", "https://app.example.com")
                    .header("cookie", format!("session={}", self.token))
                    .header("x-company-id", &self.company)
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={BOUNDARY}"),
                    )
                    .header("content-length", body.len())
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{uploaded}");
        let (status, read) = self
            .call("GET", &format!("/invoice-imports/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "the batch view: {read}");
        let file_id = read["data"]["files"][0]["id"].as_str().unwrap().to_string();
        let analysis = read["data"]["analysis_sha256"]
            .as_str()
            .unwrap()
            .to_string();
        let (status, done) = self
            .call(
                "POST",
                &format!("/invoice-imports/{id}/confirm"),
                Some(json!({ "analysis_sha256": analysis, "items": [{ "file_id": file_id, "action": "import", "keep_unverified_signature": true }] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{done}");
        assert_eq!(done["data"]["summary"][0]["status"], "imported", "{done}");
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM fiscal.invoices WHERE access_key = $1 AND direction = 'received'",
        )
        .bind(key.as_str())
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
        .to_string()
    }
}

#[sqlx::test]
async fn the_detail_of_a_received_note_of_a_registered_supplier_answers_without_a_suggestion(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    world.supplier().await;
    let note = access_key(71);
    let id = world.import(&note, &note_xml(&note, false)).await;

    let (status, body) = world.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["id"], id.as_str());
    assert!(body["data"]["link_suggestion"].is_null(), "{body}");
}

#[sqlx::test]
async fn the_detail_of_a_received_note_with_duplicatas_answers_without_its_title(pool: PgPool) {
    let world = World::start(pool).await;
    let note = access_key(72);
    let id = world.import(&note, &note_xml(&note, true)).await;

    let (status, body) = world.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["duplicatas"]["state"], "read", "{body}");
    assert!(body["data"]["title"].is_null(), "{body}");
}

#[sqlx::test]
async fn another_companys_note_is_still_not_found(pool: PgPool) {
    let world = World::start(pool).await;
    world.supplier().await;
    let note = access_key(73);
    let id = world.import(&note, &note_xml(&note, true)).await;
    let (status, other) = world
        .call(
            "POST",
            "/companies",
            Some(json!({ "name": "Outra Cerealista", "document": "11.444.777/0001-61", "kind": "grain_merchant" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    let other = other["data"]["id"].as_str().unwrap();

    let (status, body) = world
        .call_as(other, "GET", &format!("/invoices/{id}"), None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[sqlx::test]
async fn the_import_of_a_registered_suppliers_note_answers_its_batch_view_and_summary(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    world.supplier().await;
    let note = access_key(75);
    world.import(&note, &note_xml(&note, true)).await;
    let (_, batches) = world.call("GET", "/invoice-imports", None).await;
    let batch = batches["data"][0]["id"].as_str().unwrap().to_string();

    let (status, view) = world
        .call("GET", &format!("/invoice-imports/{batch}"), None)
        .await;
    let summary = world
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/invoice-imports/{batch}/summary.csv"))
                .header("origin", "https://app.example.com")
                .header("cookie", format!("session={}", world.token))
                .header("x-company-id", &world.company)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(summary.status(), StatusCode::OK);
}

#[sqlx::test]
async fn a_received_note_links_to_a_purchase_through_the_title_guard(pool: PgPool) {
    let world = World::start(pool).await;
    world.supplier().await;
    let note = access_key(76);
    let id = world.import(&note, &note_xml(&note, true)).await;
    let purchase = world.purchase().await;

    let (status, body) = world
        .call(
            "PATCH",
            &format!("/invoices/{id}"),
            Some(json!({ "operation": "purchase", "operation_id": purchase })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["operation"], "purchase", "{body}");
    assert_eq!(body["data"]["operation_id"], purchase.to_string());
}

#[sqlx::test]
async fn linking_a_note_to_a_title_is_not_integrated_and_answers_500_internal_not_502(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let note = access_key(77);
    let id = world.import(&note, &note_xml(&note, false)).await;

    let (status, body) = world
        .call(
            "PATCH",
            &format!("/invoices/{id}"),
            Some(json!({ "operation": "title", "operation_id": Uuid::now_v7() })),
        )
        .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(
        body,
        json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
    );
}

#[sqlx::test]
async fn the_title_made_from_the_note_shows_to_title_readers_and_is_hidden_from_the_others(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let note = access_key(74);
    let id = world.import(&note, &note_xml(&note, true)).await;
    let title = world.title_from_note(&id).await;
    let invoice_reader = world.key(&["invoice:read"]).await;

    let (status, owner) = world.call("GET", &format!("/invoices/{id}"), None).await;
    let (reader_status, reader) = world
        .call_with_key(&invoice_reader, "GET", &format!("/invoices/{id}"))
        .await;

    assert_eq!(status, StatusCode::OK, "{owner}");
    assert_eq!(
        owner["data"]["title"],
        json!({ "id": title, "kind": "payable", "description": "NF-e 74 Agropecuária" })
    );
    assert_eq!(reader_status, StatusCode::OK, "{reader}");
    assert_eq!(reader["data"]["title"], json!({ "hidden": true }));
}
