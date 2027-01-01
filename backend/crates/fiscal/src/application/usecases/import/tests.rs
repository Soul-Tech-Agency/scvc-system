mod lost_answers;
mod unrecorded;

use std::io::Write as _;
use std::sync::Arc;

use bytes::Bytes;
use chrono::{TimeDelta, Utc};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use shared_kernel::nfe::{AccessKey, ChainTrust, SignatureVerdict, check_digit};
use shared_kernel::storage::{FileStorage, InMemoryFileStorage};
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::ImportDeps;
use super::confirm::{ConfirmImportUseCase, ConfirmItem, ConfirmRequest};
use super::create::CreateImportUseCase;
use super::discard::DiscardImportUseCase;
use super::get::{GetImportRequest, GetImportUseCase};
use super::jobs::{expand_zips, expire_imports};
use super::patch::{PatchImportFileRequest, PatchImportFileUseCase, PdfFieldsInput};
use super::upload::{UploadAnswer, UploadImportFileUseCase, UploadRequest};
use crate::application::gateways::fakes::note_reader::FakeNoteReader;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::document_directory::FakeDocumentDirectory;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::fakes::integration_key_directory::FakeIntegrationKeyDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::finance_directory::{OperationRef, TitleKind, TitleRef};
use crate::application::ports::partner_directory::PartnerRef;
use crate::application::repositories::traits::import_repository::ClaimOutcome;
use crate::application::usecases::fixtures::{self, COMPANY_CNPJ, member};
use crate::application::usecases::invoice::attach::{
    AttachInvoiceRequest, AttachInvoiceResponse, AttachInvoiceUseCase, AttachOutcome, TypedFields,
};
use crate::application::usecases::invoice::hand_restore::AttachRefusal;
use crate::application::usecases::invoice::remove::{RemoveInvoiceRequest, RemoveInvoiceUseCase};
use crate::enterprise::entities::invoice_import::{Decision, ImportBatch};
use crate::enterprise::value_objects::import::{
    EXPAND_AGAIN_AFTER, ResultCode, ZIP_NOT_OPENED, signature_message,
};
use crate::enterprise::value_objects::invoice::{InvoiceOperation, OperationKind};
use crate::infra::database::import_repository::PgImportRepository;
use crate::infra::database::invoice_repository::PgInvoiceRepository;
use crate::infra::database::testing::{migrate, outbox_types};
use crate::infra::gateways::icp_brasil_signature::signature_anchors;
use crate::infra::gateways::kernel_note_reader::KernelNoteReader;

pub const SUPPLIER_CNPJ: &str = "45723174000110";
pub const OTHER_CNPJ: &str = "11444777000161";

pub fn nfe_key(issuer: &str, number: u32) -> AccessKey {
    let body = format!("412610{issuer}55001{number:09}1{:08}", number);
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

pub fn xml(
    key: &AccessKey,
    issuer: &str,
    recipient: &str,
    total: &str,
    environment: u8,
    extra: &str,
) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    <infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>{number}</nNF><dhEmi>2026-10-01T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>{environment}</tpAmb></ide>
      <emit><CNPJ>{issuer}</CNPJ><xNome>AGROPECUARIA SAO JOAO LTDA</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
      <dest><CNPJ>{recipient}</CNPJ><xNome>Cerealista</xNome></dest>
      <total><ICMSTot><vNF>{total}</vNF></ICMSTot></total>{extra}
    </infNFe>
  </NFe>
</nfeProc>"#,
        key = key.as_str(),
        number = key.parts().number,
    )
    .into_bytes()
}

pub fn received_xml(number: u32) -> (AccessKey, Vec<u8>) {
    let key = nfe_key(SUPPLIER_CNPJ, number);
    let bytes = xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1500.00", 1, "");
    (key, bytes)
}

pub struct World {
    pub pool: PgPool,
    pub company_id: Uuid,
    pub actor: Actor,
    pub storage: Arc<InMemoryFileStorage>,
    pub deps: Arc<ImportDeps>,
    pub keys: Arc<FakeIntegrationKeyDirectory>,
}

pub async fn world_with(
    pool: &PgPool,
    reader: FakeNoteReader,
    documents: FakeDocumentDirectory,
) -> World {
    migrate(pool).await;
    let company_id = Uuid::now_v7();
    let storage = Arc::new(InMemoryFileStorage::default());
    let keys = Arc::new(FakeIntegrationKeyDirectory::default());
    let deps = Arc::new(ImportDeps {
        imports: Arc::new(PgImportRepository::new(pool.clone())),
        invoices: Arc::new(PgInvoiceRepository::new(pool.clone())),
        storage: storage.clone(),
        reader: Arc::new(reader),
        companies: Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        partners: Arc::new(FakePartnerDirectory::default()),
        finance: Arc::new(FakeFinanceDirectory::default()),
        documents: Arc::new(documents),
        keys: keys.clone(),
    });
    World {
        keys,
        pool: pool.clone(),
        company_id,
        actor: member(company_id, &["invoice:create", "invoice:read"]),
        storage,
        deps,
    }
}

pub async fn world(pool: &PgPool) -> World {
    world_with(
        pool,
        FakeNoteReader::default(),
        FakeDocumentDirectory::default(),
    )
    .await
}

impl World {
    pub async fn batch(&self) -> Uuid {
        CreateImportUseCase::new(self.deps.clone())
            .handle(&self.actor)
            .await
            .unwrap()
            .data
            .id
    }

    pub async fn upload(
        &self,
        id: Uuid,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<(UploadAnswer, Value), UseCaseError> {
        self.upload_keyed(id, name, bytes, None).await
    }

    pub async fn upload_keyed(
        &self,
        id: Uuid,
        name: &str,
        bytes: Vec<u8>,
        idempotency_key: Option<Uuid>,
    ) -> Result<(UploadAnswer, Value), UseCaseError> {
        let length = bytes.len() as u64;
        let chunks = bytes
            .chunks(7000)
            .map(|chunk| Ok::<Bytes, UseCaseError>(Bytes::copy_from_slice(chunk)))
            .collect::<Vec<_>>();
        // An `unfold`, like the real multipart body: it panics when polled after its end, which a
        // file shorter than the sniffed prefix would do without the use case fusing it (QA H-1).
        let body = stream::unfold(chunks.into_iter(), |mut rest| async move {
            rest.next().map(|chunk| (chunk, rest))
        })
        .boxed();
        UploadImportFileUseCase::new(self.deps.clone())
            .handle(
                &self.actor,
                UploadRequest {
                    id,
                    file_name: Some(name.to_string()),
                    declared_length: Some(length),
                    idempotency_key,
                    body,
                },
            )
            .await
            .map(|response| (response.answer, response.data))
    }

    pub async fn get(&self, id: Uuid) -> Value {
        GetImportUseCase::new(self.deps.clone())
            .handle(&self.actor, GetImportRequest { id, page: 1 })
            .await
            .unwrap()
            .data
    }

    pub async fn confirm(
        &self,
        id: Uuid,
        items: Vec<ConfirmItem>,
    ) -> Result<Vec<Value>, UseCaseError> {
        let hash = self.get(id).await["analysis_sha256"]
            .as_str()
            .unwrap()
            .to_string();
        ConfirmImportUseCase::new(self.deps.clone())
            .handle(
                &self.actor,
                ConfirmRequest {
                    id,
                    analysis_sha256: hash,
                    items,
                },
            )
            .await
            .map(|response| response.summary)
    }

    pub async fn scalar(&self, query: &'static str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

pub fn import(file_id: &Value) -> ConfirmItem {
    ConfirmItem {
        file_id: file_id.as_str().unwrap().parse().unwrap(),
        action: "import".to_string(),
        keep_unverified_signature: true,
        restore: true,
        upgrade: true,
    }
}

fn valid() -> SignatureVerdict {
    SignatureVerdict::Valid {
        signer: Document::new(SUPPLIER_CNPJ).unwrap(),
        chain: ChainTrust::Checked,
    }
}

const DIGEST: &str = "sha1:AQEBAQEBAQEBAQEBAQEBAQEBAQE=";
const OTHER_DIGEST: &str = "sha1:AgICAgICAgICAgICAgICAgICAgI=";

#[sqlx::test(migrations = false)]
async fn an_xml_is_analysed_at_once_and_the_same_bytes_count_once(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (key, bytes) = received_xml(1);

    let (answer, row) = world.upload(id, "nota.xml", bytes.clone()).await.unwrap();
    let (again, same) = world.upload(id, "copia.xml", bytes).await.unwrap();

    assert_eq!(answer, UploadAnswer::Created);
    assert_eq!(row["result_code"], "signature_not_verified");
    assert_eq!(row["message"], "Este XML não tem assinatura digital.");
    assert_eq!(row["signature"], "absent");
    assert_eq!(row["access_key"], key.as_str());
    assert_eq!(row["note"]["company_role"], "recipient");
    assert_eq!(row["partner_draft"]["name"], "Agropecuária São João Ltda");
    assert_eq!(row["partner_draft"]["types"][0], "supplier");
    assert_eq!(row["original_name"], "nota.xml");
    assert_eq!(again, UploadAnswer::SameBytes);
    assert_eq!(same["id"], row["id"]);
    assert_eq!(world.get(id).await["counts"]["total"], 1);
    assert_eq!(world.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_file_that_is_not_an_nfe_of_this_company_is_a_refused_row(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let other = nfe_key(SUPPLIER_CNPJ, 2);
    let homologation = nfe_key(SUPPLIER_CNPJ, 3);

    let (_, foreign) = world
        .upload(
            id,
            "a.xml",
            xml(&other, SUPPLIER_CNPJ, OTHER_CNPJ, "10.00", 1, ""),
        )
        .await
        .unwrap();
    let (_, test) = world
        .upload(
            id,
            "b.xml",
            xml(&homologation, SUPPLIER_CNPJ, COMPANY_CNPJ, "10.00", 2, ""),
        )
        .await
        .unwrap();
    let (_, broken) = world
        .upload(id, "c.xml", b"<?xml version=\"1.0\"?><x/>".to_vec())
        .await
        .unwrap();

    assert_eq!(foreign["status"], "refused");
    assert_eq!(foreign["result_code"], "not_this_company");
    assert_eq!(foreign["message"], "Esta nota não é desta empresa.");
    assert_eq!(test["result_code"], "homologation");
    assert_eq!(broken["result_code"], "invalid_file");
}

#[sqlx::test(migrations = false)]
async fn a_file_refused_before_it_is_stored_creates_no_row(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;

    for bytes in [
        Vec::new(),
        b"just text".to_vec(),
        vec![0x89, b'P', b'N', b'G', 0, 0, 0, 0],
    ] {
        let refused = world.upload(id, "x", bytes).await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                ..
            }))
        ));
    }
    let (key, _) = received_xml(4);
    let mut big = xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1.00", 1, "");
    big.extend(std::iter::repeat_n(b' ', 1024 * 1024));
    assert!(matches!(
        world.upload(id, "big.xml", big).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            ..
        }))
    ));

    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_import_files")
            .await,
        0
    );
    assert!(world.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_confirmed_note_is_kept_once_with_its_staged_file_and_its_event(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (key, bytes) = received_xml(5);
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();

    let summary = world.confirm(id, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "imported");
    let invoice_id = summary[0]["invoice_id"].as_str().unwrap().to_string();
    let (signature, kept): (String, Option<Uuid>) =
        sqlx::query_as("SELECT signature, signature_kept_by FROM fiscal.received_invoice_details")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(signature, "absent");
    assert_eq!(kept, world.actor.user_id());
    let stored: String = sqlx::query_scalar(
        "SELECT storage_key FROM fiscal.invoice_files WHERE kind = 'received_xml'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        format!(
            "fiscal/{}/{}",
            world.company_id,
            row["id"].as_str().unwrap()
        )
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoices WHERE access_key IS NOT NULL")
            .await,
        1
    );
    let types = outbox_types(&pool).await;
    assert!(
        types
            .iter()
            .all(|kind| kind == "ActionPerformed" || kind == "FiscalNoteChanged")
    );
    assert_eq!(
        types
            .iter()
            .filter(|kind| *kind == "FiscalNoteChanged")
            .count(),
        1
    );

    let replay = world.confirm(id, vec![import(&row["id"])]).await.unwrap();
    assert_eq!(replay[0]["invoice_id"], invoice_id.as_str());
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        1
    );

    let next = world.batch().await;
    let (_, again) = world
        .upload(
            next,
            "n.xml",
            xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1500.00", 1, ""),
        )
        .await
        .unwrap();
    assert_eq!(again["result_code"], "already_imported");
    assert_eq!(again["existing"]["invoice_id"], invoice_id.as_str());
}

#[sqlx::test(migrations = false)]
async fn an_unverified_signature_is_kept_only_when_the_member_says_so(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", received_xml(6).1).await.unwrap();
    let mut item = import(&row["id"]);
    item.keep_unverified_signature = false;

    let summary = world.confirm(id, vec![item]).await.unwrap();

    assert_eq!(summary[0]["status"], "skipped");
    assert_eq!(summary[0]["result_code"], "signature_not_verified");
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_changed_batch_or_a_foreign_item_writes_nothing(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", received_xml(7).1).await.unwrap();
    let confirm = ConfirmImportUseCase::new(world.deps.clone());

    let stale = confirm
        .handle(
            &world.actor,
            ConfirmRequest {
                id,
                analysis_sha256: "0".repeat(64),
                items: vec![import(&row["id"])],
            },
        )
        .await;
    let hash = world.get(id).await["analysis_sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let foreign = confirm
        .handle(
            &world.actor,
            ConfirmRequest {
                id,
                analysis_sha256: hash,
                items: vec![import(&Value::String(Uuid::now_v7().to_string()))],
            },
        )
        .await;

    assert!(matches!(
        stale,
        Err(UseCaseError::Conflict {
            code: "invoice_import_changed",
            ..
        })
    ));
    assert!(matches!(
        foreign,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "items",
            ..
        }))
    ));
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_note_comes_back_once_restored_without_its_link(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (key, bytes) = received_xml(8);
    let (_, row) = world.upload(id, "n.xml", bytes.clone()).await.unwrap();
    let invoice_id: Uuid =
        world.confirm(id, vec![import(&row["id"])]).await.unwrap()[0]["invoice_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(invoice_id)
        .execute(&pool)
        .await
        .unwrap();

    let next = world.batch().await;
    let (_, removed) = world.upload(next, "n.xml", bytes).await.unwrap();
    assert_eq!(removed["result_code"], "removed");
    assert_eq!(removed["existing"]["removed"], true);
    let summary = world
        .confirm(next, vec![import(&removed["id"])])
        .await
        .unwrap();

    assert_eq!(summary[0]["status"], "restored");
    assert_eq!(summary[0]["invoice_id"], invoice_id.to_string());
    let live: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM fiscal.invoices WHERE access_key = $1 AND deleted_at IS NULL",
    )
    .bind(key.as_str())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(live, 1);
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_operations")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_verified_xml_upgrades_a_note_kept_from_a_pdf(pool: PgPool) {
    let (key, bytes) = received_xml(9);
    let world = world_with(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
        FakeDocumentDirectory::default(),
    )
    .await;
    let id = world.batch().await;
    let (_, pdf) = world
        .upload(id, "danfe.pdf", b"%PDF-1.7 danfe".to_vec())
        .await
        .unwrap();
    PatchImportFileUseCase::new(world.deps.clone())
        .handle(
            &world.actor,
            PatchImportFileRequest {
                id,
                file_id: pdf["id"].as_str().unwrap().parse().unwrap(),
                fields: PdfFieldsInput {
                    access_key: Some(key.as_str().to_string()),
                    number: Some("9".to_string()),
                    issuer_document: Some(SUPPLIER_CNPJ.to_string()),
                    issuer_name: Some("Agropecuária".to_string()),
                    issued_on: Some("2026-10-01".parse().unwrap()),
                    total: Some(150_000),
                    ..PdfFieldsInput::default()
                },
            },
        )
        .await
        .unwrap();
    let summary = world.confirm(id, vec![import(&pdf["id"])]).await.unwrap();
    assert_eq!(summary[0]["status"], "imported");
    assert_eq!(
        world
            .scalar(
                "SELECT count(*) FROM fiscal.received_invoice_details WHERE source = 'pdf_typed'"
            )
            .await,
        1
    );

    let next = world.batch().await;
    let (_, row) = world.upload(next, "n.xml", bytes).await.unwrap();
    assert_eq!(row["result_code"], "upgrade_available");
    let summary = world.confirm(next, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "upgraded");
    let (source, signature, digest): (String, String, Option<String>) = sqlx::query_as(
        "SELECT source, signature, signed_digest FROM fiscal.received_invoice_details",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (source.as_str(), signature.as_str(), digest.as_deref()),
        ("xml", "valid", Some(DIGEST))
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_files")
            .await,
        2
    );
    assert_eq!(world.scalar("SELECT version FROM fiscal.invoices").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_different_signed_content_for_a_kept_key_is_refused(pool: PgPool) {
    let (key, bytes) = received_xml(10);
    let world = world_with(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
        FakeDocumentDirectory::default(),
    )
    .await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    world.confirm(id, vec![import(&row["id"])]).await.unwrap();

    let tampered_world_reader =
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(OTHER_DIGEST));
    let other = world_with(
        &pool,
        tampered_world_reader,
        FakeDocumentDirectory::default(),
    )
    .await;
    let deps = Arc::new(ImportDeps {
        imports: other.deps.imports.clone(),
        invoices: other.deps.invoices.clone(),
        storage: world.storage.clone(),
        reader: other.deps.reader.clone(),
        companies: world.deps.companies.clone(),
        partners: world.deps.partners.clone(),
        finance: world.deps.finance.clone(),
        keys: world.deps.keys.clone(),
        documents: world.deps.documents.clone(),
    });
    let tampering = World { deps, ..world };
    let next = tampering.batch().await;
    let changed = xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1500.01", 1, "");
    let (_, refused) = tampering.upload(next, "n2.xml", changed).await.unwrap();

    assert_eq!(refused["status"], "refused");
    assert_eq!(refused["result_code"], "conflicting_content");
    assert_eq!(
        refused["message"],
        "Conteúdo diferente da nota já cadastrada."
    );
}

#[sqlx::test(migrations = false)]
async fn a_pdf_with_the_key_of_an_xml_in_the_batch_joins_its_note(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (key, bytes) = received_xml(11);
    let (_, xml_row) = world.upload(id, "n.xml", bytes).await.unwrap();
    let (_, pdf) = world
        .upload(id, "n.pdf", b"%PDF-1.7 danfe".to_vec())
        .await
        .unwrap();
    assert_eq!(pdf["result_code"], "pdf_pending");

    let paired = PatchImportFileUseCase::new(world.deps.clone())
        .handle(
            &world.actor,
            PatchImportFileRequest {
                id,
                file_id: pdf["id"].as_str().unwrap().parse().unwrap(),
                fields: PdfFieldsInput {
                    access_key: Some(key.as_str().to_string()),
                    ..PdfFieldsInput::default()
                },
            },
        )
        .await
        .unwrap();
    assert_eq!(paired["result_code"], "pdf_with_xml");
    assert_eq!(paired["paired_with"], xml_row["id"]);

    let summary = world
        .confirm(id, vec![import(&xml_row["id"]), import(&pdf["id"])])
        .await
        .unwrap();

    assert!(summary.iter().all(|row| row["status"] == "imported"));
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        1
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_files")
            .await,
        2
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_of_another_model_is_refused_on_the_pdf_key(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, pdf) = world
        .upload(id, "n.pdf", b"%PDF-1.7 x".to_vec())
        .await
        .unwrap();
    let body = format!("412610{SUPPLIER_CNPJ}57001000000001100000001");
    let cte = format!("{body}{}", check_digit(body.as_bytes()));

    let refused = PatchImportFileUseCase::new(world.deps.clone())
        .handle(
            &world.actor,
            PatchImportFileRequest {
                id,
                file_id: pdf["id"].as_str().unwrap().parse().unwrap(),
                fields: PdfFieldsInput {
                    access_key: Some(cte),
                    ..PdfFieldsInput::default()
                },
            },
        )
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Invalid { field: "fields.access_key", message }))
            if message == "Importe aqui só NF-e (modelo 55)."
    ));
}

#[sqlx::test(migrations = false)]
async fn discarding_the_first_of_three_repeats_promotes_the_second_with_its_own_analysis(
    pool: PgPool,
) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let key = nfe_key(SUPPLIER_CNPJ, 12);
    let (_, first) = world
        .upload(
            id,
            "1.xml",
            xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1.00", 1, ""),
        )
        .await
        .unwrap();
    let (_, second) = world
        .upload(
            id,
            "2.xml",
            xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1.00", 1, " "),
        )
        .await
        .unwrap();
    let (_, third) = world
        .upload(
            id,
            "3.xml",
            xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1.00", 1, "  "),
        )
        .await
        .unwrap();
    assert_eq!(second["result_code"], "duplicate_in_batch");
    assert_eq!(third["duplicate_of"], first["id"]);

    DiscardImportUseCase::new(world.deps.clone())
        .file(
            &world.actor,
            id,
            first["id"].as_str().unwrap().parse().unwrap(),
        )
        .await
        .unwrap();

    let batch = world.get(id).await;
    let files = batch["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let promoted = files.iter().find(|row| row["id"] == second["id"]).unwrap();
    let repeat = files.iter().find(|row| row["id"] == third["id"]).unwrap();
    assert_eq!(promoted["result_code"], "signature_not_verified");
    assert_eq!(promoted["duplicate_of"], Value::Null);
    assert_eq!(repeat["duplicate_of"], second["id"]);
    assert_eq!(world.storage.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_discarded_batch_releases_its_files_and_answers_the_same_again(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    world.upload(id, "n.xml", received_xml(13).1).await.unwrap();
    let discard = DiscardImportUseCase::new(world.deps.clone());

    discard.batch(&world.actor, id).await.unwrap();
    discard.batch(&world.actor, id).await.unwrap();

    assert!(world.storage.keys().is_empty());
    assert_eq!(world.get(id).await["status"], "discarded");
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.pending_object_deletions")
            .await,
        0
    );
    assert!(matches!(
        world.upload(id, "n.xml", received_xml(14).1).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "invoice_import_closed",
            ..
        }))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_batch_belongs_to_its_creator_only(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let other = member(world.company_id, &["invoice:create"]);
    let owner = crate::application::usecases::fixtures::owner(world.company_id);
    let reader = member(world.company_id, &["invoice:read"]);
    let get = GetImportUseCase::new(world.deps.clone());

    for actor in [&other, &owner] {
        assert!(matches!(
            get.handle(actor, GetImportRequest { id, page: 1 }).await,
            Err(UseCaseError::NotFound("invoice_import"))
        ));
    }
    assert!(matches!(
        get.handle(&reader, GetImportRequest { id, page: 1 }).await,
        Err(UseCaseError::Forbidden("invoice:create"))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_member_opens_at_most_three_batches(pool: PgPool) {
    let world = world(&pool).await;
    for _ in 0..3 {
        world.batch().await;
    }

    let refused = CreateImportUseCase::new(world.deps.clone())
        .handle(&world.actor)
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule { code: "invoice_import_limit", message }))
            if message == "Abra ou descarte um dos lotes em aberto."
    ));
}

fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    buffer.into_inner()
}

#[sqlx::test(migrations = false)]
async fn a_zip_becomes_one_row_per_entry_and_its_own_object_is_released(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let archive = zip_of(&[
        ("notas/a.xml", received_xml(15).1),
        ("notas/b.xml", received_xml(16).1),
        ("notas/a.pdf", b"%PDF-1.7 danfe".to_vec()),
        ("__MACOSX/a.xml", b"junk".to_vec()),
        ("dentro.zip", zip_of(&[("x.xml", received_xml(17).1)])),
    ]);

    let (answer, row) = world.upload(id, "notas.zip", archive).await.unwrap();
    assert_eq!(answer, UploadAnswer::Expanding);
    assert_eq!(row["status"], "expanding");
    assert_eq!(expand_zips(&world.deps).await.unwrap(), 1);

    let batch = world.get(id).await;
    let files = batch["files"].as_array().unwrap();
    let zip = files.iter().find(|file| file["media"] == "zip").unwrap();
    assert_eq!(zip["status"], "expanded");
    let entries: Vec<&Value> = files
        .iter()
        .filter(|file| file["parent_file_id"] == row["id"])
        .collect();
    assert_eq!(entries.len(), 4);
    assert!(
        entries
            .iter()
            .any(|entry| entry["result_code"] == "zip_nested")
    );
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry["media"] == "xml")
            .count(),
        2
    );
    assert_eq!(batch["counts"]["total"], 4);
    assert_eq!(world.storage.keys().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn expiry_releases_only_the_objects_no_note_owns(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, kept) = world.upload(id, "a.xml", received_xml(18).1).await.unwrap();
    let mut skip = import(
        &world
            .upload(id, "b.xml", received_xml(19).1)
            .await
            .unwrap()
            .1["id"],
    );
    skip.action = "skip".to_string();
    world
        .confirm(id, vec![import(&kept["id"]), skip])
        .await
        .unwrap();

    expire_imports(&world.deps, Utc::now()).await.unwrap();

    let keys = world.storage.keys();
    assert_eq!(
        keys,
        [format!(
            "fiscal/{}/{}",
            world.company_id,
            kept["id"].as_str().unwrap()
        )]
    );
    expire_imports(&world.deps, Utc::now() + TimeDelta::days(8))
        .await
        .unwrap();
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_imports")
            .await,
        0
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_files")
            .await,
        1
    );
    assert_eq!(world.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_open_batch_past_its_day_expires_and_releases_its_files(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    world.upload(id, "a.xml", received_xml(20).1).await.unwrap();

    expire_imports(&world.deps, Utc::now() + TimeDelta::hours(25))
        .await
        .unwrap();

    assert_eq!(world.get(id).await["status"], "expired");
    assert!(world.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn import_and_restore_publish_no_stock_event(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "a.xml", received_xml(21).1).await.unwrap();
    world.confirm(id, vec![import(&row["id"])]).await.unwrap();

    let types = outbox_types(&pool).await;

    assert!(!types.is_empty());
    assert!(
        types
            .iter()
            .all(|kind| kind == "ActionPerformed" || kind == "FiscalNoteChanged")
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_only_attached_to_an_account_is_imported_and_says_so(pool: PgPool) {
    let (key, bytes) = received_xml(22);
    let world = world_with(
        &pool,
        FakeNoteReader::default(),
        FakeDocumentDirectory::default(),
    )
    .await;
    let documents = FakeDocumentDirectory::default().with(
        world.company_id,
        crate::application::ports::document_directory::AttachedDocument {
            access_key: key.clone(),
            titles: vec![
                crate::application::ports::document_directory::AttachedTitle {
                    id: Uuid::now_v7(),
                    description: "Adubo safra".to_string(),
                    payroll: false,
                },
            ],
            xml_sha256: None,
            signed_digest: None,
        },
    );
    let deps = Arc::new(ImportDeps {
        documents: Arc::new(documents),
        imports: world.deps.imports.clone(),
        invoices: world.deps.invoices.clone(),
        storage: world.deps.storage.clone(),
        reader: world.deps.reader.clone(),
        companies: world.deps.companies.clone(),
        partners: world.deps.partners.clone(),
        finance: world.deps.finance.clone(),
        keys: world.deps.keys.clone(),
    });
    let reader = World {
        actor: member(world.company_id, &["invoice:create", "title:read"]),
        deps,
        ..world
    };
    let blind = Arc::new(ImportDeps {
        documents: reader.deps.documents.clone(),
        imports: reader.deps.imports.clone(),
        invoices: reader.deps.invoices.clone(),
        storage: reader.deps.storage.clone(),
        reader: reader.deps.reader.clone(),
        companies: reader.deps.companies.clone(),
        partners: reader.deps.partners.clone(),
        finance: reader.deps.finance.clone(),
        keys: reader.deps.keys.clone(),
    });
    let id = reader.batch().await;
    let (_, row) = reader.upload(id, "n.xml", bytes).await.unwrap();
    assert_eq!(row["message"], "Este XML não tem assinatura digital.");
    let batch = reader.get(id).await;
    assert_eq!(
        batch["files"][0]["attached_to"][0]["description"],
        "Adubo safra"
    );
    let summary = reader.confirm(id, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "imported");
    assert_eq!(
        summary[0]["message"],
        "Importada; já era anexo da conta Adubo safra."
    );
    let hidden = GetImportUseCase::new(blind)
        .handle(
            &member(reader.company_id, &["invoice:create"]),
            GetImportRequest { id, page: 1 },
        )
        .await;
    assert!(matches!(hidden, Err(UseCaseError::NotFound(_))));
}

#[sqlx::test(migrations = false)]
async fn a_staged_object_changed_in_the_bucket_is_never_imported(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "a.xml", received_xml(23).1).await.unwrap();
    let key = format!(
        "fiscal/{}/{}",
        world.company_id,
        row["id"].as_str().unwrap()
    );
    world
        .storage
        .insert(&key, b"<?xml version=\"1.0\"?><changed/>");

    let summary = world.confirm(id, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "refused");
    assert_eq!(summary[0]["result_code"], "invalid_file");
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
    let _ = world.storage.delete(&key).await;
}

fn key_actor(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::integration(
        None,
        Uuid::now_v7(),
        company_id,
        permissions
            .iter()
            .map(|permission| permission.to_string())
            .collect(),
    )
}

async fn key_world(pool: &PgPool, reader: FakeNoteReader) -> World {
    let world = world_with(pool, reader, FakeDocumentDirectory::default()).await;
    World {
        actor: key_actor(world.company_id, &["invoice:create", "invoice:read"]),
        ..world
    }
}

#[sqlx::test(migrations = false)]
async fn an_integration_key_creates_uploads_and_confirms_its_own_batch(pool: PgPool) {
    let (key, bytes) = received_xml(31);
    let world = key_world(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
    )
    .await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    let mut item = import(&row["id"]);
    item.keep_unverified_signature = false;
    item.restore = false;

    let summary = world.confirm(id, vec![item]).await.unwrap();

    assert_eq!(summary[0]["status"], "imported");
    let (created, confirmed): (String, String) = sqlx::query_as(
        "SELECT created_by_kind, confirmed_by_kind FROM fiscal.invoice_imports WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(created, "integration");
    assert_eq!(confirmed, "integration");
    let kept: Option<Uuid> =
        sqlx::query_scalar("SELECT signature_kept_by FROM fiscal.received_invoice_details")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, None);
}

#[sqlx::test(migrations = false)]
async fn a_keys_batch_is_hidden_from_other_keys_members_and_the_owner(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    let other_key = key_actor(world.company_id, &["invoice:create"]);
    let same_id_member = member(world.company_id, &["invoice:create"]);
    let owner = crate::application::usecases::fixtures::owner(world.company_id);
    let without_permission = key_actor(world.company_id, &["invoice:read"]);
    let get = GetImportUseCase::new(world.deps.clone());

    for actor in [&other_key, &same_id_member, &owner] {
        assert!(matches!(
            get.handle(actor, GetImportRequest { id, page: 1 }).await,
            Err(UseCaseError::NotFound("invoice_import"))
        ));
    }
    assert!(matches!(
        get.handle(&without_permission, GetImportRequest { id, page: 1 })
            .await,
        Err(UseCaseError::Forbidden("invoice:create"))
    ));
    assert!(matches!(
        CreateImportUseCase::new(world.deps.clone())
            .handle(&without_permission)
            .await,
        Err(UseCaseError::Forbidden("invoice:create"))
    ));
    assert!(
        get.handle(&world.actor, GetImportRequest { id, page: 1 })
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn a_member_with_the_keys_id_does_not_own_the_keys_batch(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    let key_id = match world.actor.caller().kind() {
        shared_kernel::CallerKind::Integration(id) => *id,
        _ => unreachable!(),
    };
    let twin = Actor::user(
        None,
        key_id,
        world.company_id,
        false,
        ["invoice:create".to_string()].into_iter().collect(),
    );

    assert!(matches!(
        GetImportUseCase::new(world.deps.clone())
            .handle(&twin, GetImportRequest { id, page: 1 })
            .await,
        Err(UseCaseError::NotFound("invoice_import"))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_key_cannot_keep_an_unverified_signature_or_restore_a_removed_note(pool: PgPool) {
    let member_world = world(&pool).await;
    let (_, removed_bytes) = received_xml(33);
    let first = member_world.batch().await;
    let (_, row) = member_world
        .upload(first, "r.xml", removed_bytes.clone())
        .await
        .unwrap();
    let invoice_id: Uuid = member_world
        .confirm(first, vec![import(&row["id"])])
        .await
        .unwrap()[0]["invoice_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(invoice_id)
        .execute(&pool)
        .await
        .unwrap();
    let world = World {
        actor: key_actor(member_world.company_id, &["invoice:create", "invoice:read"]),
        ..member_world
    };
    let id = world.batch().await;
    let (_, unverified) = world.upload(id, "u.xml", received_xml(32).1).await.unwrap();
    let (_, removed) = world.upload(id, "r.xml", removed_bytes).await.unwrap();
    let mut keep = import(&unverified["id"]);
    keep.restore = false;
    let mut restore = import(&removed["id"]);
    restore.keep_unverified_signature = false;

    let summary = world.confirm(id, vec![keep, restore]).await.unwrap();

    let row_of = |file: &Value| {
        summary
            .iter()
            .find(|row| row["id"] == *file)
            .cloned()
            .unwrap()
    };
    assert_eq!(row_of(&unverified["id"])["status"], "refused");
    assert_eq!(
        row_of(&unverified["id"])["result_code"],
        "signature_not_verified"
    );
    assert_eq!(row_of(&removed["id"])["status"], "refused");
    assert_eq!(
        row_of(&removed["id"])["result_code"],
        "removed_note_needs_member"
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoices WHERE deleted_at IS NULL")
            .await,
        0
    );
}

fn key_id_of(actor: &Actor) -> Uuid {
    match actor.caller().kind() {
        shared_kernel::CallerKind::Integration(id) => *id,
        _ => Uuid::nil(),
    }
}

async fn interrupted(world: &World, id: Uuid, file_id: &Value, flags: bool) -> ImportBatch {
    let file_id: Uuid = file_id.as_str().unwrap().parse().unwrap();
    match world
        .deps
        .imports
        .claim_confirm(
            world.company_id,
            id,
            &[(
                file_id,
                Decision {
                    import: true,
                    keep_unverified_signature: flags,
                    restore: flags,
                    upgrade: true,
                },
            )],
            false,
        )
        .await
        .unwrap()
    {
        ClaimOutcome::Claimed(batch) => batch,
        _ => panic!("the confirm was not claimed"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_key_holds_one_open_batch_and_a_member_three(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    world.batch().await;

    let second = CreateImportUseCase::new(world.deps.clone())
        .handle(&world.actor)
        .await;

    assert!(matches!(
        second,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "invoice_import_limit",
            ..
        }))
    ));
}

#[sqlx::test(migrations = false)]
async fn the_resume_strips_the_member_flags_from_a_keys_batch(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "u.xml", received_xml(41).1).await.unwrap();
    let batch = interrupted(&world, id, &row["id"], true).await;

    super::confirm::resume(&world.deps, &batch).await.unwrap();

    let (status, code): (String, String) = sqlx::query_as(
        "SELECT status, result_code FROM fiscal.invoice_import_files WHERE import_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), code.as_str()),
        ("refused", "signature_not_verified")
    );
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
    let confirmed: String =
        sqlx::query_scalar("SELECT confirmed_by_kind FROM fiscal.invoice_imports WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(confirmed, "integration");
}

#[sqlx::test(migrations = false)]
async fn a_revoked_keys_interrupted_confirm_stops_and_imports_nothing_more(pool: PgPool) {
    let (key, bytes) = received_xml(42);
    let world = key_world(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
    )
    .await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    interrupted(&world, id, &row["id"], false).await;
    world.keys.revoke(key_id_of(&world.actor));

    expire_imports(&world.deps, Utc::now() + TimeDelta::hours(2))
        .await
        .unwrap();

    let (batch_status, row_status, code): (String, String, String) = sqlx::query_as(
        "SELECT b.status, r.status, r.result_code
         FROM fiscal.invoice_imports b JOIN fiscal.invoice_import_files r ON r.import_id = b.id
         WHERE b.id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(batch_status, "discarded");
    assert_eq!(
        (row_status.as_str(), code.as_str()),
        ("refused", "key_revoked")
    );
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
    assert!(world.storage.keys().is_empty());
    let reopened = CreateImportUseCase::new(world.deps.clone())
        .handle(&world.actor)
        .await;
    assert!(reopened.is_ok());
}

#[sqlx::test(migrations = false)]
async fn a_revoked_keys_stalled_confirm_behind_fifty_key_batches_still_stops(pool: PgPool) {
    let (key, bytes) = received_xml(44);
    let world = key_world(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
    )
    .await;
    for _ in 0..55 {
        sqlx::query(
            "INSERT INTO fiscal.invoice_imports
               (id, company_id, created_by_kind, created_by, status, created_at, expires_at)
             VALUES ($1, $2, 'integration', $3, 'open', now() - interval '1 hour', now() + interval '1 day')",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    }
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    interrupted(&world, id, &row["id"], false).await;
    world.keys.revoke(key_id_of(&world.actor));

    expire_imports(&world.deps, Utc::now() + TimeDelta::hours(2))
        .await
        .unwrap();

    let status: String =
        sqlx::query_scalar("SELECT status FROM fiscal.invoice_imports WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "discarded");
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_failing_zip_leaves_no_object_and_never_blocks_another_companys_zip(pool: PgPool) {
    migrate(&pool).await;
    let (stuck_company, other_company) = (Uuid::now_v7(), Uuid::now_v7());
    let storage = Arc::new(InMemoryFileStorage::default());
    let keys = Arc::new(FakeIntegrationKeyDirectory::default());
    let deps = Arc::new(ImportDeps {
        imports: Arc::new(PgImportRepository::new(pool.clone())),
        invoices: Arc::new(PgInvoiceRepository::new(pool.clone())),
        storage: storage.clone(),
        reader: Arc::new(FakeNoteReader::default()),
        companies: Arc::new(
            FakeCompanyDirectory::default()
                .with(stuck_company, COMPANY_CNPJ)
                .with(other_company, COMPANY_CNPJ),
        ),
        partners: Arc::new(FakePartnerDirectory::default()),
        finance: Arc::new(FakeFinanceDirectory::default()),
        documents: Arc::new(FakeDocumentDirectory::default().failing_for(stuck_company)),
        keys: keys.clone(),
    });
    let at = |company_id: Uuid| World {
        keys: keys.clone(),
        pool: pool.clone(),
        company_id,
        actor: member(company_id, &["invoice:create", "invoice:read"]),
        storage: storage.clone(),
        deps: deps.clone(),
    };
    let (stuck, other) = (at(stuck_company), at(other_company));
    let stuck_id = stuck.batch().await;
    let (_, stuck_zip) = stuck
        .upload(stuck_id, "a.zip", zip_of(&[("a.xml", received_xml(71).1)]))
        .await
        .unwrap();
    let other_id = other.batch().await;
    other
        .upload(other_id, "b.zip", zip_of(&[("b.xml", received_xml(72).1)]))
        .await
        .unwrap();
    assert_eq!(storage.keys().len(), 2);

    assert_eq!(expand_zips(&deps).await.unwrap(), 1);

    let zip_of_batch = |batch: Value| {
        batch["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["media"] == "zip")
            .cloned()
            .unwrap()
    };
    assert_eq!(
        zip_of_batch(other.get(other_id).await)["status"],
        "expanded"
    );
    assert_eq!(
        zip_of_batch(stuck.get(stuck_id).await)["status"],
        "expanding"
    );
    assert_eq!(
        storage.keys().len(),
        2,
        "the stuck zip and the other zip's entry only: nothing of the failed run is left"
    );

    for minutes in EXPAND_AGAIN_AFTER {
        for (minutes, waiting) in [(minutes - 1, 0), (minutes, 1)] {
            sqlx::query(
                "UPDATE fiscal.invoice_import_files
                 SET created_at = now() - make_interval(mins => $1)
                 WHERE status = 'expanding'",
            )
            .bind(minutes)
            .execute(&pool)
            .await
            .unwrap();
            let due = deps.imports.expanding(10).await.unwrap().len();
            assert_eq!(due, waiting, "{minutes} minutes after the upload");
        }
        assert_eq!(expand_zips(&deps).await.unwrap(), 0);
    }
    let refused = zip_of_batch(stuck.get(stuck_id).await);
    assert_eq!(refused["id"], stuck_zip["id"]);
    assert_eq!(refused["result_code"], "zip_invalid");
    assert_eq!(refused["message"], ResultCode::ZipInvalid.message());
    assert_eq!(storage.keys().len(), 1);
    assert_eq!(
        stuck
            .scalar("SELECT count(*) FROM fiscal.invoice_import_files WHERE status = 'expanding'")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_zip_the_storage_never_gave_back_says_that_the_fault_is_ours(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    world
        .upload(id, "a.zip", zip_of(&[("a.xml", received_xml(73).1)]))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE fiscal.invoice_import_files
         SET expand_attempts = 4, created_at = created_at - interval '1 hour'",
    )
    .execute(&pool)
    .await
    .unwrap();
    world.storage.fail_gets(true);

    assert_eq!(expand_zips(&world.deps).await.unwrap(), 0);

    let batch = world.get(id).await;
    let refused = &batch["files"][0];
    assert_eq!(refused["result_code"], "zip_invalid");
    assert_eq!(refused["message"], ZIP_NOT_OPENED);
}

#[sqlx::test(migrations = false)]
async fn a_revoked_keys_open_batch_is_discarded_and_its_files_released(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    world.upload(id, "n.xml", received_xml(43).1).await.unwrap();
    world.keys.revoke(key_id_of(&world.actor));

    expire_imports(&world.deps, Utc::now()).await.unwrap();

    let status: String =
        sqlx::query_scalar("SELECT status FROM fiscal.invoice_imports WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "discarded");
    assert!(world.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_keys_stalled_confirm_is_not_resumed_while_the_key_cannot_be_checked(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", received_xml(44).1).await.unwrap();
    interrupted(&world, id, &row["id"], false).await;
    let blind = World {
        deps: Arc::new(ImportDeps {
            imports: world.deps.imports.clone(),
            invoices: world.deps.invoices.clone(),
            storage: world.deps.storage.clone(),
            reader: world.deps.reader.clone(),
            companies: world.deps.companies.clone(),
            partners: world.deps.partners.clone(),
            finance: world.deps.finance.clone(),
            documents: world.deps.documents.clone(),
            keys: Arc::new(FakeIntegrationKeyDirectory::failing()),
        }),
        ..world
    };

    expire_imports(&blind.deps, Utc::now() + TimeDelta::hours(2))
        .await
        .unwrap();

    let status: String =
        sqlx::query_scalar("SELECT status FROM fiscal.invoice_imports WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "confirming");
}

/// A purchase of inputs with the supplier and the total of `received_xml`'s notes, and the world
/// of who may read it.
async fn world_with_a_match(pool: &PgPool) -> (World, OperationRef) {
    let mut world = world(pool).await;
    world.actor = member(
        world.company_id,
        &["invoice:create", "invoice:read", "input_purchase:read"],
    );
    let purchase = OperationRef {
        kind: OperationKind::InputPurchase,
        id: Uuid::now_v7(),
        date: "2026-10-12".parse().unwrap(),
        label: "Compra de insumos".to_string(),
    };
    (matched_by(world, &purchase, None), purchase)
}

fn supplier() -> PartnerRef {
    PartnerRef {
        id: Uuid::now_v7(),
        name: "Fornecedor Exemplo".to_string(),
        document: Document::new(SUPPLIER_CNPJ).unwrap(),
        removed: false,
    }
}

/// The same world, where `purchase` matches the notes and `billed` is the note that made a bill.
fn matched_by(world: World, purchase: &OperationRef, billed: Option<Uuid>) -> World {
    let company_id = world.company_id;
    let supplier = supplier();
    let mut finance = FakeFinanceDirectory::default().with_candidate(
        company_id,
        supplier.id,
        150_000,
        purchase.clone(),
        false,
    );
    if let Some(note) = billed {
        let bill = TitleRef {
            id: Uuid::now_v7(),
            kind: TitleKind::Payable,
            description: "Conta da nota".to_string(),
            payroll: false,
        };
        finance = finance.with_title_from_note(company_id, note, bill);
    }
    with_finance(world, supplier, finance)
}

fn with_finance(world: World, supplier: PartnerRef, finance: FakeFinanceDirectory) -> World {
    let deps = Arc::new(ImportDeps {
        imports: world.deps.imports.clone(),
        invoices: world.deps.invoices.clone(),
        storage: world.deps.storage.clone(),
        reader: world.deps.reader.clone(),
        companies: world.deps.companies.clone(),
        partners: Arc::new(FakePartnerDirectory::default().with_ref(world.company_id, supplier)),
        finance: Arc::new(finance),
        documents: world.deps.documents.clone(),
        keys: world.deps.keys.clone(),
    });
    World { deps, ..world }
}

async fn suggestion_in(world: &World, batch: Uuid) -> Value {
    world.get(batch).await["files"][0]["link_suggestion"].clone()
}

async fn link(world: &World, note: Uuid, operation: InvoiceOperation) {
    sqlx::query(
        "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
         VALUES ($1, $2, $3)",
    )
    .bind(note)
    .bind(operation.kind().as_str())
    .bind(operation.id())
    .execute(&world.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn what_a_note_matches_shows_in_its_row_before_and_after_the_import(pool: PgPool) {
    let (world, purchase) = world_with_a_match(&pool).await;
    let id = world.batch().await;
    let expected = json!({
        "kind": "input_purchase",
        "id": purchase.id,
        "label": "Compra de insumos",
        "date": "2026-10-12",
    });

    let (_, row) = world.upload(id, "n.xml", received_xml(81).1).await.unwrap();
    let before = suggestion_in(&world, id).await;
    let summary = world.confirm(id, vec![import(&row["id"])]).await.unwrap();
    let after = suggestion_in(&world, id).await;

    assert_eq!(row["link_suggestion"], expected);
    assert_eq!(before, expected);
    assert_eq!(summary[0]["status"], "imported");
    assert_eq!(summary[0]["link_suggestion"], expected);
    assert_eq!(after, expected);
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_operations")
            .await,
        0,
        "nothing is linked without a person"
    );
}

#[sqlx::test(migrations = false)]
async fn an_imported_row_suggests_nothing_while_its_note_can_not_be_linked(pool: PgPool) {
    let (world, purchase) = world_with_a_match(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", received_xml(82).1).await.unwrap();
    let summary = world.confirm(id, vec![import(&row["id"])]).await.unwrap();
    let note: Uuid = summary[0]["invoice_id"].as_str().unwrap().parse().unwrap();

    let world = matched_by(world, &purchase, Some(note));
    let with_a_bill = suggestion_in(&world, id).await;
    let (company_id, supplier) = (world.company_id, supplier());
    let finance = FakeFinanceDirectory::default()
        .with_candidate(company_id, supplier.id, 150_000, purchase.clone(), false)
        .with_purchase(
            company_id,
            Some(note),
            fixtures::purchase(Uuid::now_v7(), "pending", true),
        );
    let world = with_finance(world, supplier.clone(), finance);
    let with_a_purchase = suggestion_in(&world, id).await;
    let finance = FakeFinanceDirectory::default()
        .with_candidate(company_id, supplier.id, 150_000, purchase.clone(), false)
        .with_input_purchase(
            company_id,
            Some(note),
            fixtures::purchase(Uuid::now_v7(), "registered", true),
        );
    let world = with_finance(world, supplier, finance);
    let with_supplies = suggestion_in(&world, id).await;
    let world = matched_by(world, &purchase, None);
    let free = suggestion_in(&world, id).await;
    link(&world, note, InvoiceOperation::Freight(Uuid::now_v7())).await;
    let linked = suggestion_in(&world, id).await;
    sqlx::query("DELETE FROM fiscal.invoice_operations")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(note)
        .execute(&pool)
        .await
        .unwrap();
    let removed = suggestion_in(&world, id).await;

    assert_eq!(with_a_bill, Value::Null);
    assert_eq!(with_a_purchase, Value::Null);
    assert_eq!(with_supplies, Value::Null);
    assert_eq!(free["id"], purchase.id.to_string());
    assert_eq!(linked, Value::Null);
    assert_eq!(removed, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_row_that_was_not_imported_suggests_nothing(pool: PgPool) {
    let (world, purchase) = world_with_a_match(&pool).await;
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", received_xml(83).1).await.unwrap();
    let mut left_out = import(&row["id"]);
    left_out.action = "skip".to_string();

    let summary = world.confirm(id, vec![left_out]).await.unwrap();

    assert_eq!(row["link_suggestion"]["id"], purchase.id.to_string());
    assert_eq!(summary[0]["status"], "skipped");
    assert_eq!(summary[0]["link_suggestion"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_xml_of_a_typed_note_suggests_nothing_once_that_note_is_linked(pool: PgPool) {
    let (world, purchase) = world_with_a_match(&pool).await;
    let (key, bytes) = received_xml(84);
    let attached = attach_usecase(&world)
        .attach(&world.actor, pdf_with_key(&key))
        .await
        .unwrap();
    let AttachOutcome::Saved(typed) = attached else {
        panic!("the typed note was not saved");
    };
    let id = world.batch().await;

    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    link(
        &world,
        typed.data.id(),
        InvoiceOperation::Freight(Uuid::now_v7()),
    )
    .await;
    let linked = suggestion_in(&world, id).await;

    assert_eq!(row["result_code"], "upgrade_available");
    assert_eq!(row["link_suggestion"]["id"], purchase.id.to_string());
    assert_eq!(linked, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn two_rows_that_match_the_same_operation_suggest_it_only_when_one_is_left(pool: PgPool) {
    let (world, purchase) = world_with_a_match(&pool).await;
    let id = world.batch().await;
    let (_, one) = world.upload(id, "a.xml", received_xml(85).1).await.unwrap();
    let (_, other) = world.upload(id, "b.xml", received_xml(86).1).await.unwrap();
    let mut left_out = import(&other["id"]);
    left_out.action = "skip".to_string();

    let both = world.get(id).await;
    let summary = world
        .confirm(id, vec![import(&one["id"]), left_out])
        .await
        .unwrap();

    let rows = both["files"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter().all(|row| row["link_suggestion"].is_null()),
        "{both}"
    );
    let left = summary.iter().find(|row| row["id"] == one["id"]).unwrap();
    assert_eq!(left["link_suggestion"]["id"], purchase.id.to_string());
}

#[sqlx::test(migrations = false)]
async fn a_row_alone_in_its_page_is_compared_with_the_whole_batch(pool: PgPool) {
    let (world, _) = world_with_a_match(&pool).await;
    let id = world.batch().await;
    let names: Vec<String> = (1..=100).map(|number| format!("{number}.xml")).collect();
    let notes: Vec<(&str, Vec<u8>)> = names
        .iter()
        .zip(1..)
        .map(|(name, number)| (name.as_str(), received_xml(number).1))
        .collect();
    world.upload(id, "notas.zip", zip_of(&notes)).await.unwrap();
    expand_zips(&world.deps).await.unwrap();

    let last = GetImportUseCase::new(world.deps.clone())
        .handle(&world.actor, GetImportRequest { id, page: 2 })
        .await
        .unwrap()
        .data;

    let files = last["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "the zip takes a place in the first page");
    assert_eq!(files[0]["partner"]["name"], "Fornecedor Exemplo");
    assert_eq!(files[0]["link_suggestion"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_failed_search_of_suggestions_stops_neither_the_batch_nor_the_import(pool: PgPool) {
    let world = with_finance(
        world(&pool).await,
        supplier(),
        FakeFinanceDirectory::failing_to_match(),
    );
    let id = world.batch().await;

    let (_, row) = world.upload(id, "n.xml", received_xml(87).1).await.unwrap();
    let shown = suggestion_in(&world, id).await;
    let summary = world.confirm(id, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(row["partner"]["name"], "Fornecedor Exemplo");
    assert_eq!(shown, Value::Null);
    assert_eq!(summary[0]["status"], "imported");
    assert_eq!(summary[0]["link_suggestion"], Value::Null);
}

fn attach_usecase(world: &World) -> AttachInvoiceUseCase {
    AttachInvoiceUseCase::new(
        world.deps.invoices.clone(),
        world.deps.finance.clone(),
        world.deps.reader.clone(),
        world.deps.companies.clone(),
        world.storage.clone(),
    )
}

/// The note of the XML, imported now or restored.
async fn imported(world: &World, bytes: Vec<u8>) -> Uuid {
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    world.confirm(id, vec![import(&row["id"])]).await.unwrap()[0]["invoice_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

async fn removed_import(world: &World, bytes: Vec<u8>) -> Uuid {
    let invoice_id = imported(world, bytes).await;
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(invoice_id)
        .execute(&world.pool)
        .await
        .unwrap();
    invoice_id
}

fn pdf_with_key(key: &AccessKey) -> AttachInvoiceRequest {
    AttachInvoiceRequest {
        pdf: Some(b"%PDF-1.7 danfe".to_vec()),
        fields: TypedFields {
            kind: Some("nfe".to_string()),
            access_key: Some(key.as_str().to_string()),
            number: Some(key.parts().number.to_string()),
            issuer_name: Some("AGROPECUARIA SAO JOAO LTDA".to_string()),
            issuer_document: Some(SUPPLIER_CNPJ.to_string()),
            recipient_document: Some(COMPANY_CNPJ.to_string()),
            issued_on: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()),
            total: Some(150_000),
            ..TypedFields::default()
        },
        ..AttachInvoiceRequest::default()
    }
}

async fn live(world: &World, invoice_id: Uuid) -> bool {
    sqlx::query_scalar("SELECT deleted_at IS NULL FROM fiscal.invoices WHERE id = $1")
        .bind(invoice_id)
        .fetch_one(&world.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_members_hand_attach_restores_a_removed_note_and_says_what_it_ignored(pool: PgPool) {
    let world = world(&pool).await;
    let (key, bytes) = received_xml(51);
    let invoice_id = removed_import(&world, bytes.clone()).await;

    let answer = attach_usecase(&world)
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(bytes),
                ..pdf_with_key(&key)
            },
        )
        .await
        .unwrap();

    let AttachOutcome::Saved(saved) = answer else {
        panic!("the note was not restored");
    };
    assert!(saved.restored);
    assert_eq!(saved.data.id(), invoice_id);
    assert_eq!(saved.ignored, ["fields", "xml"]);
    assert!(live(&world, invoice_id).await);
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_files WHERE kind = 'received_pdf'")
            .await,
        1
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_operations")
            .await,
        0
    );
}

async fn remove(world: &World, note: Uuid) {
    RemoveInvoiceUseCase::new(world.deps.invoices.clone(), world.deps.finance.clone())
        .handle(
            &member(world.company_id, &["invoice:delete"]),
            RemoveInvoiceRequest { id: note },
        )
        .await
        .unwrap();
}

/// Imports the note of the XML, links it to `operation`, and removes it.
async fn removed_with(world: &World, bytes: Vec<u8>, operation: InvoiceOperation) -> Uuid {
    let note = imported(world, bytes).await;
    link(world, note, operation).await;
    remove(world, note).await;
    note
}

async fn link_of(world: &World, note: Uuid) -> Option<InvoiceOperation> {
    world
        .deps
        .invoices
        .find_by_id(world.company_id, note)
        .await
        .unwrap()
        .unwrap()
        .operation()
}

/// The links of two notes removed with `operation` and sent again, one in an import and the other
/// by hand.
async fn links_once_sent_again(
    world: &World,
    numbers: [u32; 2],
    operation: InvoiceOperation,
) -> [Option<InvoiceOperation>; 2] {
    let [in_a_batch, by_hand] = numbers.map(|number| received_xml(number).1);
    let first = removed_with(world, in_a_batch.clone(), operation).await;
    let second = removed_with(world, by_hand.clone(), operation).await;
    let request = AttachInvoiceRequest {
        xml: Some(by_hand),
        ..AttachInvoiceRequest::default()
    };

    assert_eq!(imported(world, in_a_batch).await, first);
    let attached = attach_usecase(world).attach(&world.actor, request).await;

    assert!(saved(attached.unwrap()).restored);
    [link_of(world, first).await, link_of(world, second).await]
}

#[sqlx::test(migrations = false)]
async fn a_note_sent_again_is_linked_to_its_purchase_unless_it_was_canceled(pool: PgPool) {
    let mut world = world(&pool).await;
    for (numbers, status) in [
        ([101, 102], "pending"),
        ([103, 104], "reverted"),
        ([105, 106], "canceled"),
    ] {
        let purchase = fixtures::purchase(Uuid::now_v7(), status, false);
        let link = InvoiceOperation::Purchase(purchase.id);
        let finance =
            FakeFinanceDirectory::default().with_purchase(world.company_id, None, purchase);
        world = with_finance(world, supplier(), finance);

        let links = links_once_sent_again(&world, numbers, link).await;

        let kept = (status != "canceled").then_some(link);
        assert_eq!(links, [kept; 2], "{status}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_note_sent_again_comes_without_any_other_link(pool: PgPool) {
    let world = world(&pool).await;
    let id = Uuid::now_v7();
    for (numbers, operation) in [
        ([111, 112], InvoiceOperation::Title(id)),
        ([113, 114], InvoiceOperation::Sale(id)),
        ([115, 116], InvoiceOperation::Freight(id)),
        ([117, 118], InvoiceOperation::InputPurchase(id)),
    ] {
        let links = links_once_sent_again(&world, numbers, operation).await;

        assert_eq!(links, [None; 2], "{operation:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_note_removed_before_its_purchase_arrived_comes_back_linked_to_it(pool: PgPool) {
    let world = world(&pool).await;
    let bytes = received_xml(121).1;
    let note = removed_import(&world, bytes.clone()).await;
    let purchase = fixtures::purchase(Uuid::now_v7(), "pending", true);
    let link = InvoiceOperation::Purchase(purchase.id);
    let finance =
        FakeFinanceDirectory::default().with_purchase(world.company_id, Some(note), purchase);
    let world = with_finance(world, supplier(), finance);

    let restored = imported(&world, bytes).await;

    assert_eq!(restored, note);
    assert_eq!(link_of(&world, note).await, Some(link));
}

#[sqlx::test(migrations = false)]
async fn a_note_sent_again_comes_back_linked_to_the_purchase_of_supplies_it_opened(pool: PgPool) {
    let mut world = world(&pool).await;
    for (number, status) in [(125, "registered"), (126, "reverted"), (127, "canceled")] {
        let bytes = received_xml(number).1;
        let opened = fixtures::purchase(Uuid::now_v7(), status, true);
        let link = InvoiceOperation::InputPurchase(opened.id);
        let note = removed_with(&world, bytes.clone(), link).await;
        let finance = FakeFinanceDirectory::default().with_input_purchase(
            world.company_id,
            Some(note),
            opened,
        );
        world = with_finance(world, supplier(), finance);

        let restored = imported(&world, bytes).await;

        assert_eq!(restored, note);
        let kept = (status != "canceled").then_some(link);
        assert_eq!(link_of(&world, note).await, kept, "{status}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_note_sent_again_goes_to_no_other_operation_than_its_purchase(pool: PgPool) {
    let world = world(&pool).await;
    let company_id = world.company_id;
    let [own, other] = [(); 2].map(|()| Uuid::now_v7());
    let finance = FakeFinanceDirectory::default()
        .with_purchase(company_id, None, fixtures::purchase(own, "pending", false))
        .with_operation(company_id, OperationKind::Purchase, own)
        .with_operation(company_id, OperationKind::Purchase, other);
    let world = with_finance(world, supplier(), finance);
    let bytes = received_xml(122).1;
    let note = removed_with(&world, bytes.clone(), InvoiceOperation::Purchase(own)).await;
    let usecase = attach_usecase(&world);
    let linked_to = |purchase: Uuid| AttachInvoiceRequest {
        xml: Some(bytes.clone()),
        operation: Some("purchase".to_string()),
        operation_id: Some(purchase),
        ..AttachInvoiceRequest::default()
    };

    let refused = usecase.attach(&world.actor, linked_to(other)).await;
    let restored_by_the_refusal = live(&world, note).await;
    let restored = usecase.attach(&world.actor, linked_to(own)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Detailed(refusal)) if refusal.code == "invoice_has_purchase"
    ));
    assert!(!restored_by_the_refusal);
    assert_eq!(
        saved(restored.unwrap()).data.operation(),
        Some(InvoiceOperation::Purchase(own))
    );
}

#[sqlx::test(migrations = false)]
async fn the_history_of_a_note_sent_again_says_which_link_it_lost(pool: PgPool) {
    let world = world(&pool).await;
    let gone = Uuid::now_v7();

    links_once_sent_again(&world, [123, 124], InvoiceOperation::Purchase(gone)).await;

    let ended: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events
         WHERE payload->'payload'->'before'->>'operation_id' = $1
           AND payload->'payload'->'after'->'operation_id' = 'null'",
    )
    .bind(gone.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ended, 2);
}

#[sqlx::test(migrations = false)]
async fn a_hand_attach_restore_with_a_conflicting_xml_restores_nothing(pool: PgPool) {
    let world = world(&pool).await;
    let (_, bytes) = received_xml(52);
    let invoice_id = removed_import(&world, bytes.clone()).await;
    sqlx::query("UPDATE fiscal.received_invoice_details SET signed_digest = $1")
        .bind(OTHER_DIGEST)
        .execute(&pool)
        .await
        .unwrap();
    let world = World {
        deps: Arc::new(ImportDeps {
            reader: Arc::new(FakeNoteReader::default().verdict(
                received_xml(52).0.as_str(),
                SignatureVerdict::Absent,
                Some(DIGEST),
            )),
            imports: world.deps.imports.clone(),
            invoices: world.deps.invoices.clone(),
            storage: world.deps.storage.clone(),
            companies: world.deps.companies.clone(),
            partners: world.deps.partners.clone(),
            finance: world.deps.finance.clone(),
            documents: world.deps.documents.clone(),
            keys: world.deps.keys.clone(),
        }),
        ..world
    };

    let answer = attach_usecase(&world)
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(bytes),
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        answer,
        AttachOutcome::Refused(AttachRefusal::ConflictingContent)
    ));
    assert!(!live(&world, invoice_id).await);
}

fn with_xml(bytes: &[u8]) -> AttachInvoiceRequest {
    AttachInvoiceRequest {
        xml: Some(bytes.to_vec()),
        ..AttachInvoiceRequest::default()
    }
}

/// The XML of a CT-e, which names only the carrier.
fn cte_xml(key: &AccessKey, total: &str) -> Vec<u8> {
    format!(
        r#"<cteProc xmlns="http://www.portalfiscal.inf.br/cte"><CTe><infCte Id="CTe{}">
<ide><mod>57</mod><serie>1</serie><nCT>77</nCT><dhEmi>2026-10-01T08:00:00-03:00</dhEmi><tpAmb>1</tpAmb></ide>
<emit><CNPJ>{SUPPLIER_CNPJ}</CNPJ><xNome>Transportes Exemplo</xNome></emit>
<vPrest><vTPrest>{total}</vTPrest></vPrest></infCte></CTe></cteProc>"#,
        key.as_str()
    )
    .into_bytes()
}

async fn attached_and_removed(world: &World, request: AttachInvoiceRequest) -> Uuid {
    let answer = attach_usecase(world).attach(&world.actor, request).await;
    let note = saved(answer.unwrap()).data.id();
    remove(world, note).await;
    note
}

async fn comes_back_with_its_xml(world: &World, bytes: Vec<u8>) {
    let note = attached_and_removed(world, with_xml(&bytes)).await;

    let answer = attach_usecase(world)
        .attach(&world.actor, with_xml(&bytes))
        .await;

    let back = saved(answer.unwrap());
    assert!(back.restored);
    assert_eq!(back.data.id(), note);
    assert_eq!(back.ignored, ["xml"]);
    assert!(live(world, note).await);
}

#[sqlx::test(migrations = false)]
async fn a_removed_cte_comes_back_with_its_xml(pool: PgPool) {
    let bytes = cte_xml(&nfe_key(SUPPLIER_CNPJ, 131), "1500.00");

    comes_back_with_its_xml(&world(&pool).await, bytes).await;
}

#[sqlx::test(migrations = false)]
async fn a_removed_note_that_names_no_document_of_the_company_comes_back_with_its_xml(
    pool: PgPool,
) {
    let key = nfe_key(SUPPLIER_CNPJ, 132);
    let bytes = xml(&key, SUPPLIER_CNPJ, OTHER_CNPJ, "1500.00", 1, "");

    comes_back_with_its_xml(&world(&pool).await, bytes).await;
}

#[sqlx::test(migrations = false)]
async fn a_removed_note_of_the_test_environment_comes_back_with_its_xml(pool: PgPool) {
    let key = nfe_key(SUPPLIER_CNPJ, 133);
    let bytes = xml(&key, SUPPLIER_CNPJ, COMPANY_CNPJ, "1500.00", 2, "");

    comes_back_with_its_xml(&world(&pool).await, bytes).await;
}

#[sqlx::test(migrations = false)]
async fn a_removed_cte_does_not_come_back_with_another_content(pool: PgPool) {
    let world = world(&pool).await;
    let key = nfe_key(SUPPLIER_CNPJ, 134);
    let note = attached_and_removed(&world, with_xml(&cte_xml(&key, "1500.00"))).await;

    let answer = attach_usecase(&world)
        .attach(&world.actor, with_xml(&cte_xml(&key, "1500.01")))
        .await;

    assert!(matches!(
        answer,
        Ok(AttachOutcome::Refused(AttachRefusal::ConflictingContent))
    ));
    assert!(!live(&world, note).await);
}

#[sqlx::test(migrations = false)]
async fn a_removed_note_without_an_xml_takes_only_an_nfe_of_the_company(pool: PgPool) {
    let world = world(&pool).await;
    let [cte, other] = [135, 136].map(|number| nfe_key(SUPPLIER_CNPJ, number));
    for (key, bytes) in [
        (&cte, cte_xml(&cte, "1500.00")),
        (
            &other,
            xml(&other, SUPPLIER_CNPJ, OTHER_CNPJ, "1500.00", 1, ""),
        ),
    ] {
        let note = attached_and_removed(&world, pdf_with_key(key)).await;

        let answer = attach_usecase(&world)
            .attach(&world.actor, with_xml(&bytes))
            .await;

        assert!(matches!(
            answer,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "xml",
                ..
            }))
        ));
        assert!(!live(&world, note).await);
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_note_comes_back_only_to_its_company(pool: PgPool) {
    let world = world(&pool).await;
    let bytes = cte_xml(&nfe_key(SUPPLIER_CNPJ, 137), "1500.00");
    let note = attached_and_removed(&world, with_xml(&bytes)).await;
    let elsewhere = member(Uuid::now_v7(), &["invoice:create"]);

    let answer = attach_usecase(&world)
        .attach(&elsewhere, with_xml(&bytes))
        .await;

    let attached = saved(answer.unwrap());
    assert!(!attached.restored);
    assert_ne!(attached.data.id(), note);
    assert!(!live(&world, note).await);
}

#[sqlx::test(migrations = false)]
async fn an_unverified_xml_added_on_restore_needs_the_members_word(pool: PgPool) {
    let world = world(&pool).await;
    let (key, bytes) = received_xml(53);
    let usecase = attach_usecase(&world);
    let typed = usecase
        .attach(&world.actor, pdf_with_key(&key))
        .await
        .unwrap();
    let AttachOutcome::Saved(typed) = typed else {
        panic!("the typed note was not kept");
    };
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(typed.data.id())
        .execute(&pool)
        .await
        .unwrap();

    let refused = usecase
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(bytes.clone()),
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();
    let still_removed = !live(&world, typed.data.id()).await;
    let kept = usecase
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(bytes),
                keep_unverified_signature: true,
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        refused,
        AttachOutcome::Refused(AttachRefusal::SignatureNotVerified { ref reason, .. }) if reason == "absent"
    ));
    assert!(still_removed);
    assert!(
        matches!(kept, AttachOutcome::Saved(ref saved) if saved.restored && saved.ignored.is_empty())
    );
    let (source, kept_by): (String, Option<Uuid>) = sqlx::query_as(
        "SELECT source, signature_kept_by FROM fiscal.received_invoice_details WHERE invoice_id = $1",
    )
    .bind(typed.data.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(source, "xml");
    assert_eq!(kept_by, world.actor.user_id());
}

#[sqlx::test(migrations = false)]
async fn a_key_hand_attach_of_a_removed_key_answers_409_and_restores_nothing(pool: PgPool) {
    let member_world = world(&pool).await;
    let (key, bytes) = received_xml(54);
    let invoice_id = removed_import(&member_world, bytes.clone()).await;
    let world = World {
        actor: key_actor(member_world.company_id, &["invoice:create"]),
        ..member_world
    };

    let answer = attach_usecase(&world)
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(bytes),
                ..pdf_with_key(&key)
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        answer,
        AttachOutcome::Refused(AttachRefusal::RemovedNoteNeedsMember)
    ));
    assert!(!live(&world, invoice_id).await);
}

#[sqlx::test(migrations = false)]
async fn a_key_hand_attach_with_keep_unverified_is_refused(pool: PgPool) {
    let member_world = world(&pool).await;
    let (key, _) = received_xml(55);
    let usecase = attach_usecase(&member_world);
    let AttachOutcome::Saved(typed) = usecase
        .attach(&member_world.actor, pdf_with_key(&key))
        .await
        .unwrap()
    else {
        panic!("the typed note was not kept");
    };
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(typed.data.id())
        .execute(&pool)
        .await
        .unwrap();
    let key_actor = key_actor(member_world.company_id, &["invoice:create"]);

    let from_key = usecase
        .attach(
            &key_actor,
            AttachInvoiceRequest {
                xml: Some(received_xml(55).1),
                keep_unverified_signature: true,
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        from_key,
        AttachOutcome::Refused(AttachRefusal::RemovedNoteNeedsMember)
    ));
    assert!(!live(&member_world, typed.data.id()).await);
    assert_eq!(
        member_world
            .scalar("SELECT count(*) FROM fiscal.received_invoice_details")
            .await,
        0
    );
}

fn with_forged_signature(bytes: Vec<u8>) -> Vec<u8> {
    let forged = r##"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo><CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/><SignatureMethod Algorithm="http://www.w3.org/2000/09/xmldsig#rsa-sha1"/><Reference URI="#NFe"><DigestMethod Algorithm="http://www.w3.org/2000/09/xmldsig#sha1"/><DigestValue>AAAA</DigestValue></Reference></SignedInfo><SignatureValue>AAAA</SignatureValue><KeyInfo><X509Data><X509Certificate>AAAA</X509Certificate></X509Data></KeyInfo></Signature>"##;
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("</infNFe>"));
    text.replacen("</infNFe>", &format!("</infNFe>{forged}"), 1)
        .into_bytes()
}

fn real_reader_attach(world: &World) -> AttachInvoiceUseCase {
    AttachInvoiceUseCase::new(
        world.deps.invoices.clone(),
        world.deps.finance.clone(),
        Arc::new(KernelNoteReader::new(signature_anchors().unwrap())),
        world.deps.companies.clone(),
        world.storage.clone(),
    )
}

#[sqlx::test(migrations = false)]
async fn a_key_hand_attach_of_a_new_note_with_a_forged_signature_is_refused(pool: PgPool) {
    let world = world(&pool).await;
    let usecase = real_reader_attach(&world);
    let key = key_actor(world.company_id, &["invoice_import:create"]);
    let bytes = with_forged_signature(received_xml(56).1);

    let answer = usecase
        .attach(
            &key,
            AttachInvoiceRequest {
                xml: Some(bytes),
                keep_unverified_signature: true,
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();

    let AttachOutcome::Refused(AttachRefusal::SignatureNotVerified { reason, message }) = answer
    else {
        panic!("a key kept a note whose signature is not valid");
    };
    assert_ne!(reason, "valid");
    assert_eq!(message, signature_message(&reason));
    assert_eq!(
        world.scalar("SELECT count(*) FROM fiscal.invoices").await,
        0
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.received_invoice_details")
            .await,
        0
    );
    assert!(world.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_member_hand_attach_of_a_new_note_still_skips_the_signature_check(pool: PgPool) {
    let world = world(&pool).await;
    let member_answer = real_reader_attach(&world)
        .attach(
            &world.actor,
            AttachInvoiceRequest {
                xml: Some(with_forged_signature(received_xml(57).1)),
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(member_answer, AttachOutcome::Saved(_)));
}

#[sqlx::test(migrations = false)]
async fn a_key_hand_attach_of_a_new_note_with_a_valid_signature_is_kept(pool: PgPool) {
    let (valid_key, valid_bytes) = received_xml(58);
    let trusted = world_with(
        &pool,
        FakeNoteReader::default().verdict(valid_key.as_str(), valid(), Some(DIGEST)),
        FakeDocumentDirectory::default(),
    )
    .await;
    let key = key_actor(trusted.company_id, &["invoice_import:create"]);
    let key_answer = attach_usecase(&trusted)
        .attach(
            &key,
            AttachInvoiceRequest {
                xml: Some(valid_bytes),
                ..AttachInvoiceRequest::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(key_answer, AttachOutcome::Saved(_)));
}

fn retry() -> Option<shared_kernel::idempotency::RequestKey> {
    Some(shared_kernel::idempotency::RequestKey {
        key: Uuid::now_v7(),
        request_hash: "a".repeat(64),
    })
}

fn saved(answer: AttachOutcome) -> AttachInvoiceResponse {
    match answer {
        AttachOutcome::Saved(saved) => *saved,
        AttachOutcome::Refused(refusal) => panic!("refused: {refusal:?}"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_restore_sent_again_with_its_key_restores_once(pool: PgPool) {
    let world = world(&pool).await;
    let (_, bytes) = received_xml(63);
    let invoice_id = removed_import(&world, bytes.clone()).await;
    let usecase = attach_usecase(&world);
    let retry = retry();
    let request = || AttachInvoiceRequest {
        xml: Some(bytes.clone()),
        retry: retry.clone(),
        ..AttachInvoiceRequest::default()
    };

    let (one, two) = tokio::join!(
        usecase.attach(&world.actor, request()),
        usecase.attach(&world.actor, request())
    );
    let (one, two) = (saved(one.unwrap()), saved(two.unwrap()));
    let later = saved(usecase.attach(&world.actor, request()).await.unwrap());

    assert_ne!(one.replayed, two.replayed);
    for answer in [&one, &two] {
        assert_eq!(answer.data.id(), invoice_id);
        assert_eq!(answer.restored, !answer.replayed);
    }
    assert!(later.replayed && !later.restored && later.ignored.is_empty());
    assert_eq!(later.data.id(), invoice_id);
    assert!(live(&world, invoice_id).await);
    let restores = "SELECT count(*) FROM outbox.events
         WHERE payload::text LIKE '%fiscal.invoice.restore%'";
    assert_eq!(world.scalar(restores).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_restored_note_is_answered_again_to_who_cannot_read_the_notes_only_as_he_sent_it(
    pool: PgPool,
) {
    let world = world(&pool).await;
    let usecase = attach_usecase(&world);
    let blind = member(world.company_id, &["invoice:create"]);
    let (_, bytes) = received_xml(65);
    let same = removed_import(&world, bytes.clone()).await;
    let from_xml = AttachInvoiceRequest {
        xml: Some(bytes),
        retry: retry(),
        ..AttachInvoiceRequest::default()
    };
    let (key, bytes) = received_xml(66);
    let other = removed_import(&world, bytes).await;
    let mut typed = pdf_with_key(&key);
    typed.fields.issuer_name = Some("Outro emitente".to_string());
    typed.retry = retry();
    let again = |request: &AttachInvoiceRequest| AttachInvoiceRequest {
        xml: request.xml.clone(),
        pdf: request.pdf.clone(),
        fields: request.fields.clone(),
        retry: request.retry.clone(),
        ..AttachInvoiceRequest::default()
    };

    let first = saved(usecase.attach(&blind, again(&from_xml)).await.unwrap());
    let replayed = saved(usecase.attach(&blind, from_xml).await.unwrap());
    let restored = saved(usecase.attach(&blind, again(&typed)).await.unwrap());
    let repeated = saved(usecase.attach(&blind, typed).await.unwrap());

    assert!(first.restored && replayed.replayed && restored.restored && repeated.replayed);
    assert_eq!((first.data.id(), replayed.data.id()), (same, same));
    assert_eq!((restored.data.id(), repeated.data.id()), (other, other));
    assert!(!first.hidden && !replayed.hidden);
    assert!(restored.hidden && repeated.hidden);
}

#[sqlx::test(migrations = false)]
async fn a_refused_restore_leaves_its_key_free(pool: PgPool) {
    let world = world(&pool).await;
    let (key, bytes) = received_xml(64);
    let usecase = attach_usecase(&world);
    let typed = saved(
        usecase
            .attach(&world.actor, pdf_with_key(&key))
            .await
            .unwrap(),
    );
    sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
        .bind(typed.data.id())
        .execute(&pool)
        .await
        .unwrap();
    let retry = retry();
    let request = |keep_unverified_signature| AttachInvoiceRequest {
        xml: Some(bytes.clone()),
        keep_unverified_signature,
        retry: retry.clone(),
        ..AttachInvoiceRequest::default()
    };

    for _ in 0..2 {
        let refused = usecase.attach(&world.actor, request(false)).await.unwrap();
        assert!(matches!(
            refused,
            AttachOutcome::Refused(AttachRefusal::SignatureNotVerified { .. })
        ));
    }
    let keys = "SELECT count(*) FROM fiscal.write_idempotency";
    assert_eq!(world.scalar(keys).await, 0);
    let restored = saved(usecase.attach(&world.actor, request(true)).await.unwrap());

    assert!(restored.restored && !restored.replayed);
    assert_eq!(world.scalar(keys).await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_idempotency_key_is_per_batch_and_never_answers_a_file_of_another_batch(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let key = Uuid::now_v7();
    let (_, first) = world
        .upload_keyed(id, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();

    let (again, repeated) = world
        .upload_keyed(id, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();
    let other_file = world
        .upload_keyed(id, "b.xml", received_xml(62).1, Some(key))
        .await;
    let next = world.batch().await;
    let (in_next, next_row) = world
        .upload_keyed(next, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();
    let (replay_next, replayed_next) = world
        .upload_keyed(next, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();

    assert_eq!(again, UploadAnswer::SameBytes);
    assert_eq!(repeated["id"], first["id"]);
    assert_eq!(replay_next, UploadAnswer::SameBytes);
    assert_eq!(replayed_next["id"], next_row["id"]);
    assert_ne!(replayed_next["id"], first["id"]);
    assert!(matches!(
        other_file,
        Err(UseCaseError::Conflict {
            code: "idempotency_key_reused",
            ..
        })
    ));
    assert_ne!(in_next, UploadAnswer::SameBytes);
    assert_ne!(next_row["id"], first["id"]);
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_import_idempotency")
            .await,
        2
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_import_files")
            .await,
        2
    );
    assert_eq!(world.storage.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn an_expired_but_still_open_key_batch_keeps_the_key_at_one(pool: PgPool) {
    let world = key_world(&pool, FakeNoteReader::default()).await;
    let id = world.batch().await;
    sqlx::query(
        "UPDATE fiscal.invoice_imports
         SET created_at = now() - interval '2 days', expires_at = now() - interval '1 day'
         WHERE id = $1",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();

    let second = CreateImportUseCase::new(world.deps.clone())
        .handle(&world.actor)
        .await;

    assert!(matches!(
        second,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "invoice_import_limit",
            ..
        }))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_key_with_only_the_import_right_imports_a_batch(pool: PgPool) {
    let (key, bytes) = received_xml(71);
    let world = key_world(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
    )
    .await;
    let world = World {
        actor: key_actor(world.company_id, &["invoice_import:create"]),
        ..world
    };
    let id = world.batch().await;
    let (_, row) = world.upload(id, "n.xml", bytes).await.unwrap();
    let mut item = import(&row["id"]);
    item.keep_unverified_signature = false;
    item.restore = false;

    let summary = world.confirm(id, vec![item]).await.unwrap();

    assert_eq!(summary[0]["status"], "imported");
    let reader_only = key_actor(world.company_id, &["invoice:read"]);
    assert!(matches!(
        CreateImportUseCase::new(world.deps.clone())
            .handle(&reader_only)
            .await,
        Err(UseCaseError::Forbidden("invoice:create"))
    ));
}

// QA BE (Gabarito), Lince's note on d99002c3: the replay of the same key must work in the 2nd batch too.
#[sqlx::test(migrations = false)]
async fn qa_the_same_key_replays_inside_the_second_batch_without_touching_the_first(pool: PgPool) {
    let world = world(&pool).await;
    let first_batch = world.batch().await;
    let key = Uuid::now_v7();
    let (_, first_row) = world
        .upload_keyed(first_batch, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();

    let second_batch = world.batch().await;
    let (stored, second_row) = world
        .upload_keyed(second_batch, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();
    assert_ne!(
        stored,
        UploadAnswer::SameBytes,
        "a key of another batch is a new request"
    );

    // replay in the 2nd batch: same bytes, same row as the 2nd upload, never the first batch's file
    let (replay, replay_row) = world
        .upload_keyed(second_batch, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();
    assert_eq!(replay, UploadAnswer::SameBytes);
    assert_eq!(replay_row["id"], second_row["id"]);
    assert_ne!(replay_row["id"], first_row["id"]);

    // same key, other file, in the 2nd batch: 409 scoped to that batch
    let other = world
        .upload_keyed(second_batch, "b.xml", received_xml(62).1, Some(key))
        .await;
    assert!(matches!(
        other,
        Err(UseCaseError::Conflict {
            code: "idempotency_key_reused",
            ..
        })
    ));

    // the first batch still replays to its own file
    let (back, back_row) = world
        .upload_keyed(first_batch, "a.xml", received_xml(61).1, Some(key))
        .await
        .unwrap();
    assert_eq!(back, UploadAnswer::SameBytes);
    assert_eq!(back_row["id"], first_row["id"]);

    // nothing was duplicated by the replays
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_import_idempotency")
            .await,
        2
    );
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoice_import_files")
            .await,
        2
    );
    assert_eq!(world.storage.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_takes_a_new_note_late_and_its_xml_later_but_skips_an_existing_one(
    pool: PgPool,
) {
    use crate::application::ports::fakes::closed_months::FakeClosedMonths;

    let (key, bytes) = received_xml(9);
    let mut world = world_with(
        &pool,
        FakeNoteReader::default().verdict(key.as_str(), valid(), Some(DIGEST)),
        FakeDocumentDirectory::default(),
    )
    .await;
    let closed = FakeClosedMonths(["2026-10-01".parse().unwrap()].into());
    Arc::get_mut(&mut world.deps).unwrap().imports =
        Arc::new(PgImportRepository::new(pool.clone()).with_closed_months(Arc::new(closed)));
    let id = world.batch().await;
    let (_, pdf) = world
        .upload(id, "danfe.pdf", b"%PDF-1.7 danfe".to_vec())
        .await
        .unwrap();
    PatchImportFileUseCase::new(world.deps.clone())
        .handle(
            &world.actor,
            PatchImportFileRequest {
                id,
                file_id: pdf["id"].as_str().unwrap().parse().unwrap(),
                fields: PdfFieldsInput {
                    access_key: Some(key.as_str().to_string()),
                    number: Some("9".to_string()),
                    issuer_document: Some(SUPPLIER_CNPJ.to_string()),
                    issuer_name: Some("Agropecuária".to_string()),
                    issued_on: Some("2026-10-01".parse().unwrap()),
                    total: Some(150_000),
                    ..PdfFieldsInput::default()
                },
            },
        )
        .await
        .unwrap();
    let summary = world.confirm(id, vec![import(&pdf["id"])]).await.unwrap();
    assert_eq!(summary[0]["status"], "imported");
    assert_eq!(
        world
            .scalar("SELECT count(*) FROM fiscal.invoices WHERE late_remark IS NOT NULL")
            .await,
        1
    );
    let entered = |late: bool| {
        sqlx::query(
            "UPDATE fiscal.invoices
             SET recorded_month = CASE WHEN $1 THEN DATE '2026-12-01' END",
        )
        .bind(late)
        .execute(&pool)
    };

    entered(false).await.unwrap();
    let next = world.batch().await;
    let (_, row) = world.upload(next, "n.xml", bytes.clone()).await.unwrap();
    let summary = world.confirm(next, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "skipped");
    assert_eq!(summary[0]["result_code"], "month_closed");
    assert!(
        summary[0]["message"]
            .as_str()
            .unwrap()
            .contains("fechado no financeiro")
    );

    entered(true).await.unwrap();
    let last = world.batch().await;
    let (_, row) = world.upload(last, "n.xml", bytes).await.unwrap();
    let summary = world.confirm(last, vec![import(&row["id"])]).await.unwrap();

    assert_eq!(summary[0]["status"], "upgraded");
}
