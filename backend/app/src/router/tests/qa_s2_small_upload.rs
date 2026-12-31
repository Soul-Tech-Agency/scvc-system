//! Regression (Gabarito, QA of ADR 0018 S5, H-1): a file shorter than the 4096 bytes the upload
//! sniffs is read to its end, and the real multipart stream must not be polled again after it.
//! Taken from `qa_s5.rs` on build/qa-be-invoice-import-s5 cd61afaa (the S2 part only).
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

struct World {
    router: Router,
    token: String,
    company: String,
}

impl World {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        // the same database and the same file storage, with the fiscal routes mounted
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
            router,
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
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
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
}

#[sqlx::test]
async fn qa_a_small_xml_under_4096_bytes_is_accepted_by_the_real_router(pool: PgPool) {
    let world = World::start(pool).await;
    let (key, _) = world.key(&["invoice_import:create"]).await;
    let (_, batch) = world.call("POST", "/invoice-imports", &key, None).await;
    let id = batch["data"]["id"].as_str().unwrap().to_string();
    let small = small_note_xml(&access_key(43));
    assert!(small.len() < 4096, "fixture is {} bytes", small.len());
    let (status, uploaded) = world.upload(&key, &id, "pequena.xml", &small).await;
    // Before the fix the call itself panicked (`Unfold must not be polled after it returned
    // Poll::Ready(None)`). With S5's real DocumentDirectory the new note is analysed: 201.
    assert_eq!(status, StatusCode::CREATED, "{uploaded}");
}

#[sqlx::test]
async fn a_small_pdf_and_a_one_byte_file_never_crash_the_upload(pool: PgPool) {
    let world = World::start(pool).await;
    let token = world.token.clone();
    let (_, batch) = world.call("POST", "/invoice-imports", &token, None).await;
    let id = batch["data"]["id"].as_str().unwrap().to_string();
    let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

    let (pdf_status, pdf_body) = world.upload(&token, &id, "curta.pdf", pdf).await;
    let (byte_status, byte_body) = world.upload(&token, &id, "um.xml", b"<").await;

    assert_eq!(pdf_status, StatusCode::CREATED, "{pdf_body}");
    assert_eq!(byte_status, StatusCode::UNPROCESSABLE_ENTITY, "{byte_body}");
}
