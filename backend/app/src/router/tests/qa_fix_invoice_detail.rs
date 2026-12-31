//! QA [Backend] of the 2026-11-11 hotfix (received-note detail and imports answered 502 on the
//! FinanceDirectory placeholders). Independent of the developer's tests: the real router, the
//! real adapters and real PostgreSQL; finance rows the unmounted S5 route would write are
//! inserted directly.
#![allow(clippy::unwrap_used)]

use shared_kernel::nfe::{AccessKey, check_digit};

use super::*;

const SUPPLIER_CNPJ: &str = "45723174000110";
pub(super) const BOUNDARY: &str = "qa-fix-invoice-detail-boundary";
const INTERNAL: &str =
    r#"{"error":{"code":"internal","message":"Erro interno. Tente novamente."}}"#;

fn access_key(number: u32) -> AccessKey {
    let body = format!("412610{SUPPLIER_CNPJ}55001{number:09}1{number:08}");
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

/// A note the supplier issued to the company, with two duplicatas when `cobr`.
fn note_xml(key: &AccessKey, cobr: bool) -> Vec<u8> {
    let cobr = if cobr {
        "<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>1000.00</vDup></dup><dup><nDup>002</nDup><dVenc>2026-12-15</dVenc><vDup>500.00</vDup></dup></cobr>"
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    <infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>{number}</nNF><dhEmi>2026-10-01T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
      <emit><CNPJ>{SUPPLIER_CNPJ}</CNPJ><xNome>AGROPECUARIA SAO JOAO LTDA</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
      <dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista</xNome></dest>
      <total><ICMSTot><vNF>1500.00</vNF></ICMSTot></total>{cobr}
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

pub(super) fn multipart(parts: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, filename, content) in parts {
        let disposition = match filename {
            Some(filename) => format!("form-data; name=\"{name}\"; filename=\"{filename}\""),
            None => format!("form-data; name=\"{name}\""),
        };
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: {disposition}\r\n").as_bytes(),
        );
        if filename.is_some() {
            body.extend_from_slice(b"Content-Type: text/xml\r\n");
        }
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

struct Qa {
    api: Running,
    router: Router,
    token: String,
    company: String,
}

impl Qa {
    async fn start(pool: PgPool) -> Self {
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

    async fn raw(&self, request: Request<Body>) -> (StatusCode, String) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let (status, text) = self.raw(request).await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    fn session(&self, company: &str, method: &str, path: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(path)
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", company)
    }

    async fn call_as(
        &self,
        company: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(
            self.session(company, method, path)
                .header("content-type", "application/json")
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap(),
        )
        .await
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call_as(&self.company, method, path, body).await
    }

    async fn raw_as(&self, company: &str, path: &str) -> (StatusCode, String) {
        self.raw(
            self.session(company, "GET", path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn with_key(&self, key: &str, path: &str) -> (StatusCode, Value) {
        self.send(
            Request::builder()
                .uri(path)
                .header("origin", "https://app.example.com")
                .header("authorization", key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn key(&self, permissions: &[&str]) -> String {
        let (status, created) = self
            .call(
                "POST",
                "/integration-keys",
                Some(json!({ "name": format!("QA {}", permissions.join(" ")), "permissions": permissions })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        format!("Bearer {}", created["key"].as_str().unwrap())
    }

    async fn other_company(&self) -> String {
        let (status, other) = self
            .call(
                "POST",
                "/companies",
                Some(json!({ "name": "Outra Cerealista", "document": "11.444.777/0001-61", "kind": "grain_merchant" })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{other}");
        other["data"]["id"].as_str().unwrap().to_string()
    }

    async fn supplier(&self) -> String {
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
        body["data"]["id"].as_str().unwrap().to_string()
    }

    async fn batch(&self) -> String {
        let (status, batch) = self.call("POST", "/invoice-imports", None).await;
        assert_eq!(status, StatusCode::CREATED, "{batch}");
        batch["data"]["id"].as_str().unwrap().to_string()
    }

    async fn upload(&self, batch: &str, xml: &[u8]) -> (StatusCode, Value) {
        let body = multipart(&[("file", Some("nota.xml"), xml)]);
        self.send(
            self.session(
                &self.company,
                "POST",
                &format!("/invoice-imports/{batch}/files"),
            )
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

    async fn confirm(&self, batch: &str) -> Value {
        let (status, read) = self
            .call("GET", &format!("/invoice-imports/{batch}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{read}");
        let file_id = read["data"]["files"][0]["id"].as_str().unwrap().to_string();
        let analysis = read["data"]["analysis_sha256"]
            .as_str()
            .unwrap()
            .to_string();
        let (status, done) = self
            .call(
                "POST",
                &format!("/invoice-imports/{batch}/confirm"),
                Some(json!({ "analysis_sha256": analysis, "items": [{ "file_id": file_id, "action": "import", "keep_unverified_signature": true }] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{done}");
        done
    }

    async fn import(&self, key: &AccessKey, xml: &[u8]) -> String {
        let batch = self.batch().await;
        let (status, uploaded) = self.upload(&batch, xml).await;
        assert_eq!(status, StatusCode::CREATED, "{uploaded}");
        let done = self.confirm(&batch).await;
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

    /// A finance title of `company`, optionally made from a note and optionally payroll.
    async fn title(
        &self,
        company: &str,
        kind: &str,
        description: &str,
        payroll: bool,
        invoice_id: Option<&str>,
    ) -> Uuid {
        let company: Uuid = company.parse().unwrap();
        let category_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(category_id)
        .bind(company)
        .bind(format!("Categoria {category_id}"))
        .bind(if kind == "payable" {
            "expense"
        } else {
            "income"
        })
        .bind(payroll)
        .execute(&self.api.pool)
        .await
        .unwrap();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                fiscal_invoice_id)
             VALUES ($1, $2, $3, $4, $5, $6, 'manual', now(), $7)",
        )
        .bind(id)
        .bind(company)
        .bind(kind)
        .bind(Uuid::now_v7())
        .bind(description)
        .bind(category_id)
        .bind(invoice_id.map(|id| id.parse::<Uuid>().unwrap()))
        .execute(&self.api.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 1, DATE '2026-11-15', 150000, 0)",
        )
        .bind(id)
        .bind(company)
        .execute(&self.api.pool)
        .await
        .unwrap();
        id
    }

    /// Links a note to a title as S5 would (the link route still refuses titles).
    async fn link_to_title(&self, invoice_id: &str, title_id: Uuid) {
        sqlx::query(
            "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
             VALUES ($1, 'title', $2)",
        )
        .bind(invoice_id.parse::<Uuid>().unwrap())
        .bind(title_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn invoice_count(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

fn listed_ids(body: &Value) -> Vec<String> {
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| note["id"].as_str().unwrap().to_string())
        .collect()
}

#[sqlx::test]
async fn qa_the_detail_of_a_received_note_with_a_title_shows_its_duplicatas_and_title(
    pool: PgPool,
) {
    let qa = Qa::start(pool).await;
    qa.supplier().await;
    let note = access_key(201);
    let id = qa.import(&note, &note_xml(&note, true)).await;
    let title = qa
        .title(
            &qa.company,
            "payable",
            "NF-e 201 Agropecuária",
            false,
            Some(&id),
        )
        .await;

    let (status, body) = qa.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["duplicatas"],
        json!({ "state": "read", "count": 2, "total": 150000 }),
        "{body}"
    );
    assert_eq!(
        body["data"]["title"],
        json!({ "id": title, "kind": "payable", "description": "NF-e 201 Agropecuária" })
    );
    assert!(body["data"]["link_suggestion"].is_null(), "{body}");
}

#[sqlx::test]
async fn qa_a_receivable_made_from_the_note_is_told_as_receivable_and_a_removed_one_is_gone(
    pool: PgPool,
) {
    let qa = Qa::start(pool).await;
    let first = access_key(202);
    let receivable_note = qa.import(&first, &note_xml(&first, true)).await;
    let receivable = qa
        .title(
            &qa.company,
            "receivable",
            "Venda 202",
            false,
            Some(&receivable_note),
        )
        .await;
    let second = access_key(203);
    let removed_note = qa.import(&second, &note_xml(&second, true)).await;
    let removed = qa
        .title(
            &qa.company,
            "payable",
            "Removida",
            false,
            Some(&removed_note),
        )
        .await;
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
        .bind(removed)
        .execute(&qa.api.pool)
        .await
        .unwrap();

    let (status, shown) = qa
        .call("GET", &format!("/invoices/{receivable_note}"), None)
        .await;
    let (removed_status, gone) = qa
        .call("GET", &format!("/invoices/{removed_note}"), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(
        shown["data"]["title"],
        json!({ "id": receivable, "kind": "receivable", "description": "Venda 202" })
    );
    assert_eq!(removed_status, StatusCode::OK, "{gone}");
    assert!(gone["data"]["title"].is_null(), "{gone}");
}

#[sqlx::test]
async fn qa_a_payroll_title_made_from_the_note_is_hidden_without_payroll_read_and_shown_to_the_owner(
    pool: PgPool,
) {
    let qa = Qa::start(pool).await;
    let note = access_key(204);
    let id = qa.import(&note, &note_xml(&note, true)).await;
    let title = qa
        .title(&qa.company, "payable", "Folha outubro", true, Some(&id))
        .await;
    let title_reader = qa.key(&["invoice:read", "title:read"]).await;

    let (status, hidden) = qa.with_key(&title_reader, &format!("/invoices/{id}")).await;
    let (payroll_status, shown) = qa.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["data"]["title"], json!({ "hidden": true }));
    assert!(!hidden.to_string().contains(&title.to_string()), "{hidden}");
    assert_eq!(payroll_status, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["title"]["id"], title.to_string());
}

#[sqlx::test]
async fn qa_with_no_link_and_a_live_partner_the_detail_answers_200_for_owner_and_updater(
    pool: PgPool,
) {
    let qa = Qa::start(pool).await;
    qa.supplier().await;
    let with_duplicatas = access_key(205);
    let first = qa
        .import(&with_duplicatas, &note_xml(&with_duplicatas, true))
        .await;
    let without = access_key(206);
    let second = qa.import(&without, &note_xml(&without, false)).await;
    let updater = qa.key(&["invoice:read", "invoice:update"]).await;

    for id in [&first, &second] {
        let (status, owner) = qa.call("GET", &format!("/invoices/{id}"), None).await;
        let (key_status, keyed) = qa.with_key(&updater, &format!("/invoices/{id}")).await;

        assert_eq!(status, StatusCode::OK, "{owner}");
        assert_eq!(owner["data"]["direction"], "received", "{owner}");
        assert!(owner["data"]["operation"].is_null(), "{owner}");
        assert!(owner["data"]["link_suggestion"].is_null(), "{owner}");
        assert_eq!(key_status, StatusCode::OK, "{keyed}");
        assert!(keyed["data"]["link_suggestion"].is_null(), "{keyed}");
    }
    let (status, list) = qa.call("GET", "/invoices?direction=received", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["data"].as_array().unwrap().len(), 2, "{list}");
}

#[sqlx::test]
async fn qa_another_companys_note_is_not_found_and_its_title_is_never_returned(pool: PgPool) {
    let qa = Qa::start(pool).await;
    qa.supplier().await;
    let note = access_key(207);
    let id = qa.import(&note, &note_xml(&note, true)).await;
    let own = qa
        .title(&qa.company, "payable", "Conta da empresa", false, Some(&id))
        .await;
    let other = qa.other_company().await;
    let foreign = qa
        .title(
            &other,
            "payable",
            "Conta de outra empresa",
            false,
            Some(&id),
        )
        .await;

    let (status, text) = qa.raw_as(&other, &format!("/invoices/{id}")).await;
    let (list_status, list) = qa.call_as(&other, "GET", "/invoices", None).await;
    let (own_status, mine) = qa.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
    assert!(!text.contains(&own.to_string()), "{text}");
    assert!(!text.contains(&foreign.to_string()), "{text}");
    assert_eq!(list_status, StatusCode::OK, "{list}");
    assert!(!listed_ids(&list).contains(&id), "{list}");
    assert_eq!(own_status, StatusCode::OK, "{mine}");
    assert_eq!(mine["data"]["title"]["id"], own.to_string(), "{mine}");
    assert!(!mine.to_string().contains(&foreign.to_string()), "{mine}");
}

#[sqlx::test]
async fn qa_another_companys_title_made_from_the_note_id_is_never_shown(pool: PgPool) {
    let qa = Qa::start(pool).await;
    let note = access_key(208);
    let id = qa.import(&note, &note_xml(&note, true)).await;
    let other = qa.other_company().await;
    let foreign = qa
        .title(
            &other,
            "payable",
            "Conta de outra empresa",
            false,
            Some(&id),
        )
        .await;

    let (status, body) = qa.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["title"].is_null(), "{body}");
    assert!(!body.to_string().contains(&foreign.to_string()), "{body}");
}

#[sqlx::test]
async fn qa_the_import_of_a_known_partners_note_uploads_views_and_confirms(pool: PgPool) {
    let qa = Qa::start(pool).await;
    let partner = qa.supplier().await;
    let note = access_key(209);
    let batch = qa.batch().await;

    let (upload_status, uploaded) = qa.upload(&batch, &note_xml(&note, true)).await;
    let (view_status, view) = qa
        .call("GET", &format!("/invoice-imports/{batch}"), None)
        .await;
    let (csv_status, csv) = qa
        .raw_as(
            &qa.company,
            &format!("/invoice-imports/{batch}/summary.csv"),
        )
        .await;
    let done = qa.confirm(&batch).await;
    let (after_status, after) = qa
        .call("GET", &format!("/invoice-imports/{batch}"), None)
        .await;

    assert_eq!(upload_status, StatusCode::CREATED, "{uploaded}");
    assert_eq!(view_status, StatusCode::OK, "{view}");
    let row = &view["data"]["files"][0];
    assert_eq!(row["partner"]["id"], partner.as_str(), "{view}");
    assert!(row["link_suggestion"].is_null(), "{view}");
    assert_eq!(row["duplicatas"]["state"], "read", "{view}");
    assert_eq!(csv_status, StatusCode::OK, "{csv}");
    assert!(csv.contains(note.as_str()), "{csv}");
    assert_eq!(done["data"]["summary"][0]["status"], "imported", "{done}");
    assert_eq!(after_status, StatusCode::OK, "{after}");
    assert!(
        after["data"]["files"][0]["invoice_id"].is_string(),
        "{after}"
    );
}

#[sqlx::test]
async fn qa_attaching_a_note_to_a_title_answers_500_internal_and_stores_nothing(pool: PgPool) {
    let qa = Qa::start(pool).await;
    let note = access_key(210);
    let xml = note_xml(&note, false);
    let operation_id = Uuid::now_v7().to_string();
    let before = qa.invoice_count().await;
    let body = multipart(&[
        ("xml", Some("nota.xml"), &xml),
        ("operation", None, b"title"),
        ("operation_id", None, operation_id.as_bytes()),
    ]);

    let (status, text) = qa
        .raw(
            qa.session(&qa.company, "POST", "/invoices")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("content-length", body.len())
                .body(Body::from(body))
                .unwrap(),
        )
        .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(text, INTERNAL);
    assert_eq!(qa.invoice_count().await, before);
}

#[sqlx::test]
async fn qa_relinking_a_note_to_a_title_answers_500_internal_and_keeps_its_link(pool: PgPool) {
    let qa = Qa::start(pool).await;
    let note = access_key(211);
    let id = qa.import(&note, &note_xml(&note, true)).await;

    let (status, text) = qa
        .raw(
            qa.session(&qa.company, "PATCH", &format!("/invoices/{id}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "operation": "title", "operation_id": Uuid::now_v7() }).to_string(),
                ))
                .unwrap(),
        )
        .await;
    let (after_status, after) = qa.call("GET", &format!("/invoices/{id}"), None).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(text, INTERNAL);
    assert!(!text.contains("not integrated"), "{text}");
    assert_eq!(after_status, StatusCode::OK, "{after}");
    assert!(after["data"]["operation"].is_null(), "{after}");
}

#[sqlx::test]
async fn qa_payroll_titles_of_another_company_do_not_hide_this_companys_notes(pool: PgPool) {
    let qa = Qa::start(pool).await;
    let other = qa.other_company().await;
    let plain_key = access_key(212);
    let plain = qa.import(&plain_key, &note_xml(&plain_key, false)).await;
    let payroll_key = access_key(213);
    let payroll = qa
        .import(&payroll_key, &note_xml(&payroll_key, false))
        .await;
    let foreign_key = access_key(214);
    let foreign = qa
        .import(&foreign_key, &note_xml(&foreign_key, false))
        .await;
    let plain_title = qa
        .title(&qa.company, "payable", "Insumos", false, None)
        .await;
    let payroll_title = qa.title(&qa.company, "payable", "Folha", true, None).await;
    let foreign_payroll = qa
        .title(&other, "payable", "Folha alheia", true, None)
        .await;
    qa.link_to_title(&plain, plain_title).await;
    qa.link_to_title(&payroll, payroll_title).await;
    qa.link_to_title(&foreign, foreign_payroll).await;
    let reader = qa.key(&["invoice:read"]).await;

    let (status, listed) = qa.with_key(&reader, "/invoices").await;
    let (hidden_status, hidden) = qa.with_key(&reader, &format!("/invoices/{payroll}")).await;
    let (foreign_status, shown) = qa.with_key(&reader, &format!("/invoices/{foreign}")).await;
    let (owner_status, all) = qa.call("GET", "/invoices", None).await;

    assert_eq!(status, StatusCode::OK, "{listed}");
    let ids = listed_ids(&listed);
    assert!(ids.contains(&plain), "{listed}");
    assert!(ids.contains(&foreign), "{listed}");
    assert!(!ids.contains(&payroll), "{listed}");
    assert_eq!(hidden_status, StatusCode::NOT_FOUND, "{hidden}");
    assert_eq!(foreign_status, StatusCode::OK, "{shown}");
    assert_eq!(owner_status, StatusCode::OK, "{all}");
    assert_eq!(listed_ids(&all).len(), 3, "{all}");
}
