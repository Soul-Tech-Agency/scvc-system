//! Independent QA (Gabarito) of ADR 0018 S5 part 1 (Note 3): the import right of an integration
//! key, end to end through the real router, the real adapters and the expiry job.
#![allow(clippy::unwrap_used)]

use shared_kernel::nfe::{AccessKey, check_digit};

use super::*;

const COMPANY_CNPJ: &str = "11222333000181";
const SUPPLIER_CNPJ: &str = "45723174000110";
const BOUNDARY: &str = "qa-s5-boundary";

fn access_key(number: u32) -> AccessKey {
    let body = format!("412610{SUPPLIER_CNPJ}55001{number:09}1{number:08}");
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

fn small_note_xml(key: &AccessKey) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    <infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>{number}</nNF><dhEmi>2026-10-01T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
      <emit><CNPJ>{SUPPLIER_CNPJ}</CNPJ><xNome>AGROPECUARIA SAO JOAO LTDA</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
      <dest><CNPJ>{COMPANY_CNPJ}</CNPJ><xNome>Cerealista</xNome></dest>
      <total><ICMSTot><vNF>1500.00</vNF></ICMSTot></total>
    </infNFe>
  </NFe>
</nfeProc>"#,
        key = key.as_str(),
        number = key.parts().number,
    )
    .into_bytes()
}

/// The same note padded past the 4096 bytes `first_bytes` sniffs, so the upload does not hit
/// the small-file defect (see `qa_a_small_xml_...`).
fn note_xml(key: &AccessKey) -> Vec<u8> {
    let mut xml = String::from_utf8(small_note_xml(key)).unwrap();
    let padding = format!("<!-- {} -->\n", "x".repeat(5000));
    xml = xml.replace("</nfeProc>", &format!("{padding}</nfeProc>"));
    xml.into_bytes()
}

struct World {
    api: Running,
    router: Router,
    gateways: fiscal::FiscalGateways,
    token: String,
    company: String,
}

impl World {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let gateways = fiscal::FiscalGateways::new([7; 32], Default::default()).unwrap();
        // the same database and the same file storage, with the fiscal routes mounted
        let mounted = Gateways {
            time_clock_limits: Arc::new(crate::adapters::time_clock_limits::TimeClockLimits::new()),
            file_storage: api.file_storage.clone(),
            fiscal: Some(gateways.clone()),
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
            gateways,
            token,
            company,
        }
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        credential: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header("origin", "https://app.example.com")
            .header("content-type", "application/json");
        builder = if credential.starts_with("Bearer ") {
            builder.header("authorization", credential)
        } else {
            builder
                .header("cookie", format!("session={credential}"))
                .header("x-company-id", &self.company)
        };
        self.send(
            builder
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap(),
        )
        .await
    }

    async fn upload(
        &self,
        key: &str,
        batch: &str,
        name: &str,
        bytes: &[u8],
    ) -> (StatusCode, Value) {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/xml\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let mut request = Request::builder()
            .method("POST")
            .uri(format!("/invoice-imports/{batch}/files"))
            .header("origin", "https://app.example.com");
        request = if key.starts_with("Bearer ") {
            request.header("authorization", key)
        } else {
            request
                .header("cookie", format!("session={key}"))
                .header("x-company-id", &self.company)
        };
        self.send(
            request
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("content-length", body.len())
                .body(Body::from(body))
                .unwrap(),
        )
        .await
    }

    /// A key with exactly these permissions, as the owner would issue it.
    async fn key(&self, permissions: &[&str]) -> (String, String) {
        let (status, created) = self
            .call(
                "POST",
                "/integration-keys",
                &self.token,
                Some(json!({ "name": format!("QA {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        (
            format!("Bearer {}", created["key"].as_str().unwrap()),
            created["data"]["id"].as_str().unwrap().to_string(),
        )
    }

    async fn expiry_job(&self) {
        fiscal::expire_invoice_imports(
            self.api.pool.clone(),
            crate::adapters::fiscal_ports(&self.api.pool),
            self.gateways.clone(),
            self.api.file_storage.clone(),
        )
        .await
        .unwrap();
    }

    async fn status_of(&self, batch: &str) -> String {
        sqlx::query_scalar("SELECT status FROM fiscal.invoice_imports WHERE id = $1::uuid")
            .bind(batch)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn open_batches(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM fiscal.invoice_imports WHERE status = 'open'")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn qa_a_key_with_only_invoice_create_imports_end_to_end_and_the_job_keeps_its_batch(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let (key, _) = world.key(&["invoice:create"]).await;

    let (status, batch) = world.call("POST", "/invoice-imports", &key, None).await;
    assert_eq!(status, StatusCode::CREATED, "{batch}");
    let id = batch["data"]["id"].as_str().unwrap().to_string();

    let note = access_key(41);
    let (status, uploaded) = world.upload(&key, &id, "nota.xml", &note_xml(&note)).await;
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");

    // the hourly job runs with the batch already filled: a key that only holds invoice:create is live
    world.expiry_job().await;
    assert_eq!(
        world.status_of(&id).await,
        "open",
        "Note 3: the batch is not thrown away"
    );

    let (status, read) = world
        .call("GET", &format!("/invoice-imports/{id}"), &key, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let files = read["data"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{read}");
    let file_id = files[0]["id"].as_str().unwrap();
    let analysis = read["data"]["analysis_sha256"].as_str().unwrap();

    let (status, done) = world
        .call(
            "POST",
            &format!("/invoice-imports/{id}/confirm"),
            &key,
            Some(json!({ "analysis_sha256": analysis, "items": [{ "file_id": file_id, "action": "import", "keep_unverified_signature": true }] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");

    // A key can never keep an unsigned XML (`keep_unverified_signature` is not honoured for a key),
    // so the row is refused for the signature, not for the batch or the right.
    let rows = done["data"]["summary"].as_array().unwrap();
    assert_eq!(rows[0]["status"], "refused", "{done}");
    assert_eq!(rows[0]["result_code"], "signature_not_verified", "{done}");
    let invoices: i64 =
        sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices WHERE access_key = $1")
            .bind(note.as_str())
            .fetch_one(&world.api.pool)
            .await
            .unwrap();
    assert_eq!(invoices, 0, "nothing was written for the refused row");
}

#[sqlx::test]
async fn qa_a_new_xml_confirmed_by_the_owner_writes_the_fiscal_document_and_publishes_the_note(
    pool: PgPool,
) {
    let world = World::start(pool).await;
    let token = world.token.clone();
    let (status, batch) = world.call("POST", "/invoice-imports", &token, None).await;
    assert_eq!(status, StatusCode::CREATED, "{batch}");
    let id = batch["data"]["id"].as_str().unwrap().to_string();
    let note = access_key(44);
    let (status, uploaded) = world
        .upload(&token, &id, "nota.xml", &note_xml(&note))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");
    let (_, read) = world
        .call("GET", &format!("/invoice-imports/{id}"), &token, None)
        .await;
    let file_id = read["data"]["files"][0]["id"].as_str().unwrap().to_string();
    let analysis = read["data"]["analysis_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, done) = world
        .call(
            "POST",
            &format!("/invoice-imports/{id}/confirm"),
            &token,
            Some(json!({ "analysis_sha256": analysis, "items": [{ "file_id": file_id, "action": "import", "keep_unverified_signature": true }] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["data"]["summary"][0]["status"], "imported", "{done}");

    let invoices: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM fiscal.invoices WHERE access_key = $1 AND direction = 'received'",
    )
    .bind(note.as_str())
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    assert_eq!(invoices, 1, "{done}");
    // the fiscal side published the change for finance (the finance subscriber is wired in part 2)
    let published: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type ILIKE '%fiscal%note%' OR event_type ILIKE '%note%changed%'",
    )
    .fetch_one(&world.api.pool)
    .await
    .unwrap();
    assert!(published >= 1, "no note event in the outbox");
    // importing the same XML again in a new batch is the same note, not a second invoice
    let (_, again) = world.call("POST", "/invoice-imports", &token, None).await;
    let again_id = again["data"]["id"].as_str().unwrap().to_string();
    let (status, _) = world
        .upload(&token, &again_id, "nota.xml", &note_xml(&note))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, read) = world
        .call("GET", &format!("/invoice-imports/{again_id}"), &token, None)
        .await;
    let file_id = read["data"]["files"][0]["id"].as_str().unwrap().to_string();
    let analysis = read["data"]["analysis_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, done) = world
        .call(
            "POST",
            &format!("/invoice-imports/{again_id}/confirm"),
            &token,
            Some(json!({ "analysis_sha256": analysis, "items": [{ "file_id": file_id, "action": "import", "keep_unverified_signature": true }] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    let invoices: i64 =
        sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices WHERE access_key = $1")
            .bind(note.as_str())
            .fetch_one(&world.api.pool)
            .await
            .unwrap();
    assert_eq!(
        invoices, 1,
        "a second import of the same note adds no invoice: {done}"
    );
}

#[sqlx::test]
async fn qa_a_revoked_key_has_its_batch_discarded_by_the_job_and_its_limit_freed(pool: PgPool) {
    let world = World::start(pool).await;
    let (revoked, revoked_id) = world.key(&["invoice_import:create"]).await;
    let (live, _) = world.key(&["invoice:create"]).await;

    // MAX_OPEN_PER_KEY is 1: the key's second open batch is refused
    let (status, batch) = world.call("POST", "/invoice-imports", &revoked, None).await;
    assert_eq!(status, StatusCode::CREATED, "{batch}");
    let batches = vec![batch["data"]["id"].as_str().unwrap().to_string()];
    let (status, limit) = world.call("POST", "/invoice-imports", &revoked, None).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "the key's 2nd open batch: {limit}"
    );
    assert_eq!(limit["error"]["code"], "invoice_import_limit");
    let (_, live_batch) = world.call("POST", "/invoice-imports", &live, None).await;
    let live_id = live_batch["data"]["id"].as_str().unwrap().to_string();
    let (status, _) = world
        .upload(&revoked, &batches[0], "n.xml", &note_xml(&access_key(42)))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(world.open_batches().await, 2);

    let (status, body) = world
        .call(
            "DELETE",
            &format!("/integration-keys/{revoked_id}"),
            &world.token,
            None,
        )
        .await;
    assert!(status.is_success(), "{status} {body}");
    let (status, _) = world.call("GET", "/invoice-imports", &revoked, None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a revoked key is refused at once"
    );

    world.expiry_job().await;
    for batch in &batches {
        assert_eq!(
            world.status_of(batch).await,
            "discarded",
            "the revoked key's batch {batch}"
        );
    }
    assert_eq!(
        world.status_of(&live_id).await,
        "open",
        "the live key's batch stays"
    );
    assert_eq!(world.open_batches().await, 1, "the slots are free again");

    // the slot of the revoked key no longer counts against the company; a new key starts a batch
    let (fresh, _) = world.key(&["invoice_import:create"]).await;
    let (status, again) = world.call("POST", "/invoice-imports", &fresh, None).await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_eq!(world.open_batches().await, 2);
}

#[sqlx::test]
async fn qa_a_key_without_an_import_right_cannot_start_a_batch(pool: PgPool) {
    let world = World::start(pool).await;
    let (reader, _) = world.key(&["invoice:read"]).await;
    let (status, body) = world.call("POST", "/invoice-imports", &reader, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(world.open_batches().await, 0);
}

#[sqlx::test]
async fn qa_a_small_xml_under_4096_bytes_is_accepted_by_the_real_router(pool: PgPool) {
    // Expected by the contract (an XML is analysed at once). Today the use case's `first_bytes`
    // drains a short body to its end and then chains the already finished stream, which the real
    // multipart stream (futures `unfold`) refuses to poll again: the handler panics.
    let world = World::start(pool).await;
    let (key, _) = world.key(&["invoice_import:create"]).await;
    let (_, batch) = world.call("POST", "/invoice-imports", &key, None).await;
    let id = batch["data"]["id"].as_str().unwrap().to_string();
    let small = small_note_xml(&access_key(43));
    assert!(small.len() < 4096, "fixture is {} bytes", small.len());
    let (status, uploaded) = world.upload(&key, &id, "pequena.xml", &small).await;
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");
}
