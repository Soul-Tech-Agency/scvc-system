//! The documents routes (ADR 0016, API sketch). Registered by `documents_router`; `app`
//! merges it and sets the upload limits on `POST /documents` and `POST /documents/{id}/replace`
//! (slice S3).
use std::collections::BTreeMap;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::{Field, Multipart, MultipartRejection};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, ErrorDetail};
use shared_kernel::{Actor, UseCaseError};
use tokio::sync::{mpsc, oneshot};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::contract_attachment::{
    CACHE_CONTROL, CHUNKS_IN_FLIGHT, NOSNIFF, Throughput, Upload, already_held, bad_request, ended,
    next_part, received, stopped, too_slow,
};
use super::staged_upload::{
    FILE_NAME_PART, RequestUploads, Staging, UPLOAD_ID_PART, is_over, one_file, staged_file,
};
use crate::application::usecases::document::create::{
    CreateDocumentUseCase, CreateForm, CreateOutcome, CreatePermit,
};
use crate::application::usecases::document::fields::{
    UpdateDocumentRequest, UpdateDocumentUseCase,
};
use crate::application::usecases::document::link::{LinkDocumentUseCase, UnlinkDocumentUseCase};
use crate::application::usecases::document::read::{
    Bytes as Which, DocumentFileUseCase, DuplicatesRequest, DuplicatesUseCase, GetDocumentUseCase,
    ListDocumentsRequest, ListDocumentsUseCase, SettlementDocumentsAnswer,
    SettlementDocumentsUseCase, TitleDocumentsUseCase, VersionsUseCase,
};
use crate::application::usecases::document::replace::{
    ReplaceDocumentUseCase, ReplaceForm, ReplacePermit,
};
use crate::application::usecases::document::{DocumentAnswer, Documents, DuplicateAnswer};
use crate::application::usecases::staged_upload::record_key;
use crate::enterprise::entities::document::{
    DocumentVersion, FieldInput, Fields, LinkTarget, Satellite, all_field_keys,
};
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};
use shared_kernel::storage::{OriginalName, UploadPurpose};

pub const BODY_LIMIT: usize = 21 * 1024 * 1024;
const FILE_PART: &str = "file";
const TEXT_PART_LIMIT: usize = 16 * 1024;
const MAX_PARTS: usize = 64;
const IDEMPOTENCY_HEADER: &str = "idempotency-key";
/// Exactly `sandbox`: `app`'s response-headers middleware keeps a download's sandbox only for this
/// value and adds the `default-src` itself.
const SANDBOX_POLICY: &str = "sandbox";

pub type DocumentsState = State<std::sync::Arc<DocumentsHttp>>;

pub struct DocumentsHttp {
    pub documents: Documents,
}

fn finance_documents(state: &DocumentsHttp) -> Documents {
    state.documents.clone()
}

fn request_documents(state: &DocumentsHttp, uploads: &RequestUploads) -> Documents {
    let mut documents = finance_documents(state);
    documents.file_storage = uploads.storage(documents.file_storage);
    documents
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentMemberData {
    user_id: Uuid,
    #[schema(required = true, example = "Ana")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentVersionData {
    id: Uuid,
    number: i16,
    #[schema(example = "pdf")]
    media: String,
    #[schema(example = "application/pdf")]
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: DocumentMemberData,
    uploaded_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentLinkData {
    id: Uuid,
    #[schema(example = "settlement")]
    target: String,
    /// The title: the target itself, or the settlement's
    title_id: Uuid,
    #[schema(required = true)]
    settlement_id: Option<Uuid>,
    /// "baixa estornada": the receipt stays, and no longer counts
    settlement_reversed: bool,
    /// Of a proof of a refund: the money came back on it, so it is not unlinked, replaced nor edited
    proves_refund: bool,
    /// The title's description, to name the target
    label: String,
    #[schema(example = "payable")]
    title_kind: String,
    linked_by: DocumentMemberData,
    linked_at: DateTime<Utc>,
}

/// A link to the payment of a credit card's bill
#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentCardBillPaymentData {
    /// The link's id
    id: Uuid,
    card_bill_payment_id: Uuid,
    /// The payment was undone: the receipt stays
    reversed: bool,
    /// Names the payment
    #[schema(example = "Pagamento da fatura Cartão Exemplo, vencimento 05/02/2026")]
    label: String,
    linked_by: DocumentMemberData,
    linked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DivergenceSettlementData {
    id: Uuid,
    net: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DivergenceData {
    amount: i64,
    linked_net_total: i64,
    settlements: Vec<DivergenceSettlementData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateWarningData {
    document_id: Uuid,
    #[schema(example = "same_file")]
    reason: String,
    file_name: String,
    /// Up to 3 targets the caller may see ("e mais {n}" for the rest)
    targets: Vec<DuplicateTargetData>,
    more_targets: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentWarningsData {
    #[schema(required = true)]
    divergence: Option<DivergenceData>,
    duplicates: Vec<DuplicateWarningData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentData {
    id: Uuid,
    #[serde(rename = "type")]
    #[schema(example = "comprovante")]
    doc_type: String,
    /// It proves that the money of a payment came back, not the payment ("Comprovante da devolução")
    refund: bool,
    /// The standardized name used for downloads: `<tipo>-<ref>-<n>.<ext>`
    #[schema(example = "comprovante-2026-11-01-1.pdf")]
    file_name: String,
    /// The name the user's file had (personal free text; never in a header)
    #[schema(required = true)]
    original_name: Option<String>,
    /// "Foto tirada em", sent by the device
    #[schema(required = true)]
    captured_at: Option<DateTime<Utc>>,
    /// The optimistic-lock counter for `PATCH` (unrelated to file versions)
    version: i64,
    #[schema(required = true)]
    description: Option<String>,
    current_version: DocumentVersionData,
    /// Owner only, else omitted
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_versions_count: Option<i64>,
    /// The type's fields, `null` for a type without fields
    #[schema(value_type = Option<Object>, required = true)]
    fields: Option<Value>,
    #[schema(required = true, example = "manual")]
    fields_source: Option<String>,
    locked_fields: Vec<String>,
    links: Vec<DocumentLinkData>,
    /// The payments of credit cards' bills it is linked to, apart from `links`
    card_bill_payments: Vec<DocumentCardBillPaymentData>,
    links_count: usize,
    warnings: DocumentWarningsData,
    #[schema(required = true)]
    fiscal_invoice_id: Option<Uuid>,
    /// A nota fiscal read from an XML: the stored verdict (`valid`, `valid_unchained`,
    /// `invalid`, `absent`); anything but `valid` shows "Assinatura não verificada"
    #[schema(required = true, example = "valid")]
    signature: Option<String>,
}

fn member(user_id: Uuid, answer: &DocumentAnswer) -> DocumentMemberData {
    DocumentMemberData {
        user_id,
        name: answer.names.get(&user_id).cloned(),
    }
}

fn number(value: Option<i64>) -> Value {
    value.map_or(Value::Null, |value| json!(value))
}

fn text(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |value| json!(value))
}

/// The fields with their JSON types: money as integer cents, dates and texts as strings.
pub fn fields_value(satellite: &Satellite) -> Value {
    let mut object = Map::new();
    match &satellite.fields {
        Fields::Invoice(fields) => {
            object.insert(
                "access_key".into(),
                text(fields.access_key.as_ref().map(|key| key.as_str())),
            );
            object.insert("number".into(), text(fields.number.as_deref()));
            object.insert("series".into(), text(fields.series.as_deref()));
            object.insert(
                "issuer_document".into(),
                text(fields.issuer_document.as_ref().map(|doc| doc.as_str())),
            );
            object.insert("issuer_name".into(), text(fields.issuer_name.as_deref()));
            object.insert(
                "recipient_document".into(),
                text(fields.recipient_document.as_ref().map(|doc| doc.as_str())),
            );
            object.insert("issued_on".into(), json!(fields.issued_on));
            object.insert("total".into(), number(fields.total));
            object.insert(
                "signature".into(),
                text(fields.signature.map(|signature| signature.as_str())),
            );
        }
        Fields::Boleto(fields) => {
            object.insert(
                "digitable_line".into(),
                text(fields.digitable_line.as_ref().map(|line| line.as_str())),
            );
            object.insert("due_on".into(), json!(fields.due_on));
            object.insert("amount".into(), number(fields.amount));
            object.insert(
                "beneficiary_name".into(),
                text(fields.beneficiary_name.as_deref()),
            );
            object.insert(
                "beneficiary_document".into(),
                text(fields.beneficiary_document.as_ref().map(|doc| doc.as_str())),
            );
        }
        Fields::PaymentProof(fields) => {
            object.insert("paid_on".into(), json!(fields.paid_on));
            object.insert("amount".into(), number(fields.amount));
            object.insert("bank".into(), text(fields.bank.as_deref()));
            object.insert(
                "transaction_id".into(),
                text(fields.transaction_id.as_ref().map(|id| id.as_str())),
            );
        }
        Fields::Receipt(fields) => {
            object.insert("issued_on".into(), json!(fields.issued_on));
            object.insert("amount".into(), number(fields.amount));
            object.insert(
                "establishment_name".into(),
                text(fields.establishment_name.as_deref()),
            );
            object.insert(
                "establishment_document".into(),
                text(
                    fields
                        .establishment_document
                        .as_ref()
                        .map(|doc| doc.as_str()),
                ),
            );
            object.insert(
                "nfce_access_key".into(),
                text(fields.nfce_access_key.as_ref().map(|key| key.as_str())),
            );
        }
    }
    Value::Object(object)
}

impl DocumentData {
    pub fn of(answer: &DocumentAnswer) -> Self {
        let view = &answer.view;
        let current = &view.current;
        let links: Vec<DocumentLinkData> = answer
            .seen_links()
            .filter_map(|link| {
                Some(DocumentLinkData {
                    id: link.link.id,
                    target: link.link.target.kind().as_str().to_string(),
                    title_id: link.title_id?,
                    settlement_id: link.link.target.settlement_id(),
                    settlement_reversed: link.settlement_reversed,
                    proves_refund: link.proves_refund,
                    label: link.title_description.clone(),
                    title_kind: link.title_kind.clone(),
                    linked_by: member(link.link.linked_by, answer),
                    linked_at: link.link.linked_at,
                })
            })
            .collect();
        let card_bill_payments = answer
            .seen_links()
            .filter_map(|link| {
                Some(DocumentCardBillPaymentData {
                    id: link.link.id,
                    card_bill_payment_id: link.link.target.card_bill_payment_id()?,
                    reversed: link.settlement_reversed,
                    label: link.title_description.clone(),
                    linked_by: member(link.link.linked_by, answer),
                    linked_at: link.link.linked_at,
                })
            })
            .collect();
        Self {
            id: view.document.id(),
            doc_type: view.document.doc_type().as_str().to_string(),
            refund: view.document.is_refund(),
            file_name: answer.file_name.clone(),
            original_name: current
                .original_name
                .as_ref()
                .map(|name| name.as_str().to_string()),
            captured_at: current.captured_at,
            version: view.document.version(),
            description: view.document.description().map(str::to_string),
            current_version: DocumentVersionData {
                id: current.id,
                number: current.number,
                media: current.media.as_str().to_string(),
                content_type: current.media.mime().to_string(),
                size_bytes: current.size_bytes,
                sha256: current.sha256.clone(),
                uploaded_by: member(current.uploaded_by, answer),
                uploaded_at: current.uploaded_at,
            },
            previous_versions_count: answer.owner.then_some(view.previous_versions),
            fields: view.satellite.as_ref().map(fields_value),
            fields_source: view
                .satellite
                .as_ref()
                .map(|satellite| satellite.source.as_str().to_string()),
            locked_fields: view
                .satellite
                .as_ref()
                .map(|satellite| {
                    satellite
                        .locked_fields()
                        .into_iter()
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            links_count: links.len(),
            links,
            card_bill_payments,
            warnings: DocumentWarningsData {
                divergence: answer.divergence().map(|(amount, linked)| DivergenceData {
                    amount,
                    linked_net_total: linked.total,
                    settlements: linked
                        .settlements
                        .iter()
                        .map(|(id, net)| DivergenceSettlementData { id: *id, net: *net })
                        .collect(),
                }),
                duplicates: answer
                    .duplicates
                    .iter()
                    .map(|found| {
                        let full = DuplicateData::of(found);
                        let more_targets = full.targets.len().saturating_sub(3);
                        DuplicateWarningData {
                            document_id: full.document_id,
                            reason: full.reason,
                            file_name: full.file_name,
                            targets: full.targets.into_iter().take(3).collect(),
                            more_targets,
                        }
                    })
                    .collect(),
            },
            fiscal_invoice_id: view
                .satellite
                .as_ref()
                .and_then(Satellite::invoice)
                .and_then(|fields| fields.fiscal_invoice_id),
            signature: view
                .satellite
                .as_ref()
                .and_then(Satellite::invoice)
                .and_then(|fields| fields.signature)
                .map(|signature| signature.as_str().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentBody {
    data: DocumentData,
    /// The nota fiscal was already attached: the same document was linked instead
    linked_existing: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentListMeta {
    page: u32,
    per_page: u32,
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentListBody {
    data: Vec<DocumentData>,
    meta: DocumentListMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateTargetData {
    #[schema(example = "title")]
    target: String,
    id: Uuid,
    title_id: Uuid,
    /// The title's description and kind, to name and link the target
    label: String,
    #[schema(example = "payable")]
    title_kind: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateData {
    document_id: Uuid,
    #[serde(rename = "type")]
    doc_type: String,
    file_name: String,
    #[schema(example = "same_file")]
    reason: String,
    targets: Vec<DuplicateTargetData>,
}

impl DuplicateData {
    fn of(found: &DuplicateAnswer) -> Self {
        Self {
            document_id: found.document_id,
            doc_type: found.doc_type.as_str().to_string(),
            file_name: found.file_name.clone(),
            reason: found.reason.as_str().to_string(),
            targets: found
                .targets
                .iter()
                .map(
                    |(target, title_id, label, title_kind)| DuplicateTargetData {
                        target: target.kind().as_str().to_string(),
                        id: target.id(),
                        title_id: *title_id,
                        label: label.clone(),
                        title_kind: title_kind.clone(),
                    },
                )
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicatesBody {
    duplicates: Vec<DuplicateData>,
    /// Matches the caller may not see in detail
    restricted_count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PossibleDuplicateBody {
    error: ErrorDetail,
    duplicates: Vec<DuplicateData>,
    restricted_count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExistingDocumentData {
    id: Uuid,
    file_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExistingDocumentBody {
    error: ErrorDetail,
    #[schema(required = true)]
    existing_document: Option<ExistingDocumentData>,
}

fn error_detail(code: &str, message: &str) -> ErrorDetail {
    ErrorBody::new(code, message).error
}

/// The parts before `file` of `POST /documents` and `POST /documents/{id}/replace`.
#[derive(ToSchema)]
#[allow(dead_code)]
pub struct CreateDocumentForm {
    /// `nota_fiscal`, `boleto`, `cupom`, `contrato`, `pedido`, `comprovante`, `recibo`, `outro`
    #[schema(example = "comprovante")]
    r#type: String,
    /// JSON `[ { "target": "title" | "settlement" | "card_bill_payment", "id" } ]`, 1 to 50
    #[schema(
        example = "[{\"target\":\"settlement\",\"id\":\"0192f1c2-7a3b-7c4d-8e5f-60718293a4b5\"}]"
    )]
    links: String,
    /// Contrato, pedido and outro only (up to 200)
    description: Option<String>,
    /// ISO 8601, photos only ("Foto tirada em")
    captured_at: Option<String>,
    confirm_duplicate: Option<bool>,
    confirm_unverified_signature: Option<bool>,
    link_existing: Option<bool>,
    upgrade_existing: Option<bool>,
    /// `true`: the money of the linked settlements came back; before their reversal. Needs `settlement:delete`
    refund: Option<bool>,
    /// The typed fields go as parts named after them (`amount`, `paid_on`, `access_key`, ...)
    /// Required without `upload_id`; never both
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
    /// The file sent in parts, in place of `file`; `file_name` goes with it
    upload_id: Option<Uuid>,
    /// The original name of the file sent in parts
    #[schema(max_length = 255)]
    file_name: Option<String>,
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct ReplaceDocumentForm {
    captured_at: Option<String>,
    confirm_unverified_signature: Option<bool>,
    /// Required without `upload_id`; never both
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
    /// The file sent in parts, in place of `file`; `file_name` goes with it
    upload_id: Option<Uuid>,
    /// The original name of the file sent in parts
    #[schema(max_length = 255)]
    file_name: Option<String>,
}

/// The text parts read before the file.
#[derive(Debug, Default)]
struct Head {
    parts: BTreeMap<String, String>,
    original_name: Option<OriginalName>,
    upload_id: Option<Uuid>,
}

impl Head {
    /// The form ended without a `file` part: it names a file sent in parts, or none.
    fn staged(mut self) -> Result<Self, HeadError> {
        let upload_id = self.parts.remove(UPLOAD_ID_PART);
        let file_name = self.parts.remove(FILE_NAME_PART);
        let upload_id = upload_id.ok_or_else(|| HeadError::Refused(one_file()))?;
        let (id, name) =
            staged_file(&upload_id, file_name.as_deref()).ok_or(HeadError::Malformed)?;
        self.upload_id = Some(id);
        self.original_name = name;
        Ok(self)
    }
}

enum HeadError {
    Malformed,
    Refused(UseCaseError),
    Upload(Upload),
}

async fn read_text(field: Field<'_>) -> Result<String, HeadError> {
    let bytes = field
        .bytes()
        .await
        .map_err(|error| HeadError::Upload(ended(&error)))?;
    if bytes.len() > TEXT_PART_LIMIT {
        return Err(HeadError::Malformed);
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| HeadError::Malformed)
}

/// Streams the file part to the use case, then expects nothing after it.
async fn stream_file(
    mut field: Field<'_>,
    sender: &mpsc::Sender<Result<Bytes, UseCaseError>>,
) -> Upload {
    let mut throughput = Throughput::new();
    loop {
        let next = tokio::select! {
            _ = sender.closed() => return Upload::Finished,
            next = tokio::time::timeout_at(throughput.deadline(), field.chunk()) => next,
        };
        let (item, end) = match next {
            Err(_) if throughput.keeps_up(0) => continue,
            Err(_) => (Err(stopped()), Some(Upload::TooSlow)),
            Ok(Ok(None)) => return Upload::Finished,
            Ok(Err(error)) => (Err(stopped()), Some(ended(&error))),
            Ok(Ok(Some(chunk))) if throughput.keeps_up(chunk.len()) => (Ok(chunk), None),
            Ok(Ok(Some(_))) => (Err(stopped()), Some(Upload::TooSlow)),
        };
        if sender.send(item).await.is_err() {
            return end.unwrap_or(Upload::Finished);
        }
        if let Some(end) = end {
            return end;
        }
    }
}

/// Reads the text parts up to `file`, hands them over, waits for the go-ahead (the checks
/// before the body), then streams the file and refuses any part after it.
async fn forward(
    multipart: &mut Multipart,
    head_sender: oneshot::Sender<Result<Head, HeadError>>,
    go: oneshot::Receiver<bool>,
    sender: mpsc::Sender<Result<Bytes, UseCaseError>>,
    takes_staged: bool,
) -> Upload {
    let mut head = Head::default();
    for _ in 0..=MAX_PARTS {
        let field = match next_part(multipart).await {
            Ok(Some(field)) => field,
            Ok(None) if takes_staged => {
                let _ = head_sender.send(head.staged());
                return Upload::Finished;
            }
            Ok(None) => break,
            Err(upload) => {
                let _ = head_sender.send(Err(HeadError::Upload(upload)));
                return Upload::Malformed;
            }
        };
        if field.name() == Some(FILE_PART) {
            if takes_staged && head.parts.contains_key(UPLOAD_ID_PART) {
                let _ = head_sender.send(Err(HeadError::Refused(one_file())));
                return Upload::Finished;
            }
            head.original_name = field.file_name().and_then(OriginalName::new);
            if head_sender.send(Ok(head)).is_err() {
                return Upload::Finished;
            }
            if go.await != Ok(true) {
                return Upload::Finished;
            }
            let upload = stream_file(field, &sender).await;
            if !matches!(upload, Upload::Finished) {
                return upload;
            }
            return match next_part(multipart).await {
                Ok(None) => Upload::Finished,
                Ok(Some(field)) if takes_staged && field.name() == Some(UPLOAD_ID_PART) => {
                    let _ = sender.send(Err(one_file())).await;
                    Upload::Malformed
                }
                Ok(Some(_)) => {
                    let _ = sender.send(Err(stopped())).await;
                    Upload::Malformed
                }
                Err(upload) => {
                    let _ = sender.send(Err(stopped())).await;
                    upload
                }
            };
        }
        let Some(name) = field.name().map(str::to_string) else {
            let _ = head_sender.send(Err(HeadError::Malformed));
            return Upload::Malformed;
        };
        match read_text(field).await {
            Ok(value) => {
                if head.parts.insert(name, value).is_some() {
                    let _ = head_sender.send(Err(HeadError::Malformed));
                    return Upload::Malformed;
                }
            }
            Err(error) => {
                let _ = head_sender.send(Err(error));
                return Upload::Malformed;
            }
        }
    }
    let _ = head_sender.send(Err(HeadError::Malformed));
    Upload::Malformed
}

fn too_large() -> Response {
    UseCaseError::Domain(shared_kernel::DomainError::Invalid {
        field: "file",
        message: "O arquivo passa de 20 MB.".to_string(),
    })
    .into_response()
}

fn idempotency_key(headers: &HeaderMap) -> Option<Uuid> {
    headers
        .get(IDEMPOTENCY_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok())
}

fn flag(head: &Head, name: &str) -> Result<bool, ()> {
    match head.parts.get(name).map(String::as_str) {
        None => Ok(false),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err(()),
    }
}

/// `captured_at` out of its bounds is ignored (Decision 4); malformed is ignored too.
fn captured_at(head: &Head) -> Option<DateTime<Utc>> {
    head.parts
        .get("captured_at")
        .and_then(|value| DateTime::parse_from_rfc3339(value.trim()).ok())
        .map(|at| at.with_timezone(&Utc))
}

#[derive(Deserialize)]
struct LinkInput {
    target: String,
    id: Uuid,
}

fn link_targets(value: &str) -> Result<Vec<LinkTarget>, UseCaseError> {
    let inputs: Vec<LinkInput> = serde_json::from_str(value)
        .map_err(|_| crate::application::usecases::invalid("links", "Destinos inválidos."))?;
    inputs
        .into_iter()
        .map(|input| {
            Ok(LinkTarget::new(
                input.target.parse::<TargetKind>()?,
                input.id,
            ))
        })
        .collect()
}

#[allow(clippy::result_large_err)]
fn create_form(head: &Head, key: Uuid) -> Result<CreateForm, Response> {
    const KNOWN: &[&str] = &[
        "type",
        "links",
        "description",
        "captured_at",
        "confirm_duplicate",
        "confirm_unverified_signature",
        "link_existing",
        "upgrade_existing",
        "refund",
    ];
    let field_keys = all_field_keys();
    if head
        .parts
        .keys()
        .any(|name| !KNOWN.contains(&name.as_str()) && !field_keys.contains(&name.as_str()))
    {
        return Err(bad_request());
    }
    let flags = (
        flag(head, "confirm_duplicate"),
        flag(head, "confirm_unverified_signature"),
        flag(head, "link_existing"),
        flag(head, "upgrade_existing"),
        flag(head, "refund"),
    );
    let (
        Ok(confirm_duplicate),
        Ok(confirm_unverified_signature),
        Ok(link_existing),
        Ok(upgrade_existing),
        Ok(refund),
    ) = flags
    else {
        return Err(bad_request());
    };
    let doc_type = head
        .parts
        .get("type")
        .ok_or_else(|| {
            crate::application::usecases::invalid("type", "Informe o tipo do documento.")
                .into_response()
        })?
        .parse::<DocType>()
        .map_err(|error| UseCaseError::from(error).into_response())?;
    let links = link_targets(head.parts.get("links").map_or("", String::as_str))
        .map_err(IntoResponse::into_response)?;
    let fields: FieldInput = head
        .parts
        .iter()
        .filter(|(name, _)| field_keys.contains(&name.as_str()))
        .map(|(name, value)| (name.clone(), Some(value.clone())))
        .collect();
    Ok(CreateForm {
        doc_type,
        fields,
        description: head.parts.get("description").cloned(),
        links,
        captured_at: captured_at(head),
        original_name: head.original_name.clone(),
        idempotency_key: key,
        confirm_duplicate,
        confirm_unverified_signature,
        link_existing,
        upgrade_existing,
        refund,
    })
}

fn upload_error(result: UseCaseError, upload: Upload) -> Response {
    match (result, upload) {
        (UseCaseError::Domain(error), _) => UseCaseError::Domain(error).into_response(),
        (_, Upload::Malformed) => bad_request(),
        (_, Upload::TooLarge) => too_large(),
        (_, Upload::TooSlow) => too_slow(),
        (error, Upload::Finished) => error.into_response(),
    }
}

fn head_error(error: HeadError) -> Response {
    match error {
        HeadError::Malformed | HeadError::Upload(Upload::Malformed | Upload::Finished) => {
            bad_request()
        }
        HeadError::Refused(error) => error.into_response(),
        HeadError::Upload(Upload::TooLarge) => too_large(),
        HeadError::Upload(Upload::TooSlow) => too_slow(),
    }
}

pub(super) fn outcome_response(outcome: CreateOutcome) -> Response {
    match outcome {
        CreateOutcome::Saved {
            answer,
            created,
            linked_existing,
        } => (
            if created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            },
            Json(DocumentBody {
                data: DocumentData::of(&answer),
                linked_existing,
            }),
        )
            .into_response(),
        CreateOutcome::PossibleDuplicate {
            duplicates,
            restricted_count,
        } => (
            StatusCode::CONFLICT,
            Json(PossibleDuplicateBody {
                error: error_detail(
                    "possible_duplicate",
                    "Este documento parece já estar anexado. Vincule o mesmo documento ou anexe mesmo assim.",
                ),
                duplicates: duplicates.iter().map(DuplicateData::of).collect(),
                restricted_count,
            }),
        )
            .into_response(),
        CreateOutcome::ConflictingContent { existing, message } => (
            StatusCode::CONFLICT,
            Json(ExistingDocumentBody {
                error: error_detail("conflicting_content", message),
                existing_document: existing
                    .map(|(id, file_name)| ExistingDocumentData { id, file_name }),
            }),
        )
            .into_response(),
        CreateOutcome::VerifiedXmlAvailable { existing } => (
            StatusCode::CONFLICT,
            Json(ExistingDocumentBody {
                error: error_detail(
                    "verified_xml_available",
                    "Este XML tem assinatura verificada. Substituir a nota anexada por ele?",
                ),
                existing_document: Some(ExistingDocumentData {
                    id: existing.0,
                    file_name: existing.1,
                }),
            }),
        )
            .into_response(),
    }
}

async fn create_staged(
    usecase: &CreateDocumentUseCase,
    actor: &Actor,
    permit: CreatePermit,
    uploads: &RequestUploads,
    upload_id: Uuid,
) -> Result<CreateOutcome, UseCaseError> {
    let purpose = UploadPurpose::FinanceDocument;
    let claimed = uploads
        .claim(actor, upload_id, purpose, permit.upload_key())
        .await;
    let (claim, body) = match claimed {
        Err(error) if is_over(&error) => {
            return usecase.replay(actor, &permit).await?.ok_or(error);
        }
        claimed => claimed?,
    };
    let result = usecase.handle(actor, permit, body).await;
    claim
        .finish(matches!(result, Ok(CreateOutcome::Saved { .. })))
        .await;
    result
}

async fn replace_staged(
    usecase: &ReplaceDocumentUseCase,
    actor: &Actor,
    document_id: Uuid,
    permit: ReplacePermit,
    form: ReplaceForm,
    (uploads, upload_id): (&RequestUploads, Uuid),
) -> Result<DocumentAnswer, UseCaseError> {
    let purpose = UploadPurpose::FinanceDocumentReplace;
    let claimed = uploads
        .claim(actor, upload_id, purpose, record_key(purpose, document_id))
        .await;
    let (claim, body) = match claimed {
        Err(error) if is_over(&error) => {
            let replay = usecase.replay(actor, &permit, form.idempotency_key).await?;
            return replay.ok_or(error);
        }
        claimed => claimed?,
    };
    let result = usecase.handle(actor, permit, form, body).await;
    claim.finish(result.is_ok()).await;
    result
}

#[utoipa::path(
    post,
    path = "/documents",
    operation_id = "finance_document_create",
    tag = "finance",
    security(("session" = [])),
    params(("Idempotency-Key" = Uuid, Header, description = "A UUID per attempt, kept for \"Tentar enviar de novo\"")),
    request_body(
        content = CreateDocumentForm,
        content_type = "multipart/form-data",
        description = "Parts in this order: `type`, the typed fields by their names, `links`, the optional `description`, `captured_at` and flags, then `file` last, or `upload_id` and `file_name` in its place for a file sent in parts (PDF up to 20 MB, JPEG/PNG up to 10 MB, NF-e XML up to 1 MB, told apart by its bytes). The file's name is kept as `original_name`, never in a header"
    ),
    responses(
        (status = 200, description = "A replay of the same `Idempotency-Key`, the same bytes already on every target, or a nota fiscal already attached that was linked instead (`linked_existing`)", body = DocumentBody),
        (status = 201, description = "The document, its first version and its links", body = DocumentBody),
        (status = 400, description = "Not a multipart form, an unknown part, a part after `file`, a missing or malformed `Idempotency-Key` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "May not attach to a target: `settlement:create`, or `title:update` for an account; the Folha permission for a payroll account (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A target doesn't exist in the company or was removed, or no such upload of the caller (`not_found`)", body = ErrorBody),
        (status = 409, description = "`possible_duplicate` (with `duplicates` and `restricted_count`; resend with `confirm_duplicate=true`), `conflicting_content` (with `existing_document` when the caller may link it: resend with `link_existing=true`; the message follows the caller's link right), `verified_xml_available` (with `existing_document`; resend with `upgrade_existing=true`), `note_already_attached` (the key is held, no proof of the same content and no link right; nothing kept), `restricted_note`, `conflict`, or, for `upload_id`, `upload_incomplete` or `upload_in_use`", body = PossibleDuplicateBody),
        (status = 410, description = "The upload named by `upload_id` ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "`invalid` (the file's type, size or content, both or neither of `file` and `upload_id`, a field, `links`), `upload_corrupt`, `attachment_limit`, `settlement_reversed`, `offset_has_no_payment`, `signature_not_verified` (resend with `confirm_unverified_signature=true`), or `idempotency_key_reused`; with `refund=true`: `refund_proof_not_asked` (not a payment of a purchase, sale, withdrawal or fixation), `refund_proof_is_payment_proof` or `period_closed`; without it: `payment_proof_is_refund_proof`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): DocumentsState,
    actor: Actor,
    staging: Staging,
    headers: HeaderMap,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let Some(key) = idempotency_key(&headers) else {
        return bad_request();
    };
    let Ok(mut multipart) = multipart else {
        return bad_request();
    };
    let uploads = RequestUploads::new(staging);
    let usecase = CreateDocumentUseCase::new(request_documents(&state, &uploads));
    let (head_sender, head_receiver) = oneshot::channel();
    let (go_sender, go_receiver) = oneshot::channel();
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let handle = async {
        let head = match head_receiver.await {
            Ok(Ok(head)) => head,
            Ok(Err(error)) => return Err(head_error(error)),
            Err(_) => return Err(bad_request()),
        };
        let form = create_form(&head, key)?;
        let permit = match usecase.authorize(&actor, form).await {
            Ok(permit) => permit,
            Err(error) => {
                let _ = go_sender.send(false);
                return Err(error.into_response());
            }
        };
        let _ = go_sender.send(true);
        let Some(upload_id) = head.upload_id else {
            return Ok(usecase.handle(&actor, permit, received(receiver)).await);
        };
        Ok(create_staged(&usecase, &actor, permit, &uploads, upload_id).await)
    };
    let (result, upload) = tokio::join!(
        handle,
        forward(
            &mut multipart,
            head_sender,
            go_receiver,
            sender,
            uploads.taken(),
        )
    );
    match result {
        Err(response) => response,
        Ok(Ok(outcome)) => outcome_response(outcome),
        Ok(Err(error)) => upload_error(error, upload),
    }
}

#[utoipa::path(
    post,
    path = "/documents/{id}/replace",
    operation_id = "finance_document_replace",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The document's id"),
        ("Idempotency-Key" = Uuid, Header, description = "A UUID per attempt"),
    ),
    request_body(content = ReplaceDocumentForm, content_type = "multipart/form-data", description = "`captured_at` and `confirm_unverified_signature` optional, then `file`, or `upload_id` and `file_name` in its place for a file sent in parts. An XML re-reads a nota fiscal's fields"),
    responses(
        (status = 200, description = "The document with its new current version; the previous one is kept for the owner", body = DocumentBody),
        (status = 400, description = "Malformed form or `Idempotency-Key` (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or the Folha permission for a payroll document (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document the caller may see, or no such upload of the caller (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`), or, for `upload_id`, `upload_incomplete` or `upload_in_use`", body = ErrorBody),
        (status = 410, description = "The upload named by `upload_id` ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `file` (both or neither of `file` and `upload_id` included), `upload_corrupt`, `signature_not_verified`, `idempotency_key_reused`, or `refund_proof_kept` (the proof a refund was made on)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn replace(
    State(state): DocumentsState,
    actor: Actor,
    staging: Staging,
    headers: HeaderMap,
    ApiPath(id): ApiPath<Uuid>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let Some(key) = idempotency_key(&headers) else {
        return bad_request();
    };
    let uploads = RequestUploads::new(staging);
    let usecase = ReplaceDocumentUseCase::new(request_documents(&state, &uploads));
    let permit = match usecase.authorize(&actor, id).await {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let Ok(mut multipart) = multipart else {
        return bad_request();
    };
    let (head_sender, head_receiver) = oneshot::channel();
    let (go_sender, go_receiver) = oneshot::channel();
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let handle = async {
        let head: Head = match head_receiver.await {
            Ok(Ok(head)) => head,
            Ok(Err(error)) => return Err(head_error(error)),
            Err(_) => return Err(bad_request()),
        };
        if head.parts.keys().any(|name| {
            !matches!(
                name.as_str(),
                "captured_at" | "confirm_unverified_signature"
            )
        }) {
            let _ = go_sender.send(false);
            return Err(bad_request());
        }
        let Ok(confirm_unverified_signature) = flag(&head, "confirm_unverified_signature") else {
            let _ = go_sender.send(false);
            return Err(bad_request());
        };
        let _ = go_sender.send(true);
        let form = ReplaceForm {
            captured_at: captured_at(&head),
            original_name: head.original_name.clone(),
            idempotency_key: key,
            confirm_unverified_signature,
        };
        let Some(upload_id) = head.upload_id else {
            return Ok(usecase
                .handle(&actor, permit, form, received(receiver))
                .await);
        };
        Ok(replace_staged(&usecase, &actor, id, permit, form, (&uploads, upload_id)).await)
    };
    let (result, upload) = tokio::join!(
        handle,
        forward(
            &mut multipart,
            head_sender,
            go_receiver,
            sender,
            uploads.taken(),
        )
    );
    match result {
        Err(response) => response,
        Ok(Ok(answer)) => Json(DocumentBody {
            data: DocumentData::of(&answer),
            linked_existing: false,
        })
        .into_response(),
        Ok(Err(error)) => upload_error(error, upload),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct XmlPreviewFiscalNoteData {
    invoice_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct XmlPreviewData {
    /// The nota fiscal fields read from the XML (they would be locked)
    #[schema(value_type = Object)]
    fields: Value,
    /// The real verdict of the shared verifier: `valid`, `valid_legacy_chain` (verified),
    /// `valid_unchained`, `invalid` or `absent` (not verified: saving needs
    /// `confirm_unverified_signature=true`)
    #[schema(example = "valid")]
    signature: String,
    /// What to show for a signature that is not verified (one text per verdict, invoice-import
    /// AC-35); `null` when verified
    #[schema(required = true)]
    signature_text: Option<String>,
    verified: bool,
    #[schema(required = true)]
    fiscal_note: Option<XmlPreviewFiscalNoteData>,
    /// The nota fiscal already attached with this key; `null` when none or the caller may not
    /// see it (a Folha-restricted one included)
    #[schema(required = true)]
    existing_document: Option<ExistingDocumentData>,
    duplicates: Vec<DuplicateData>,
    restricted_count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct XmlPreviewBody {
    data: XmlPreviewData,
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct XmlPreviewForm {
    /// The NF-e XML, up to 1 MB
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/documents/xml-preview",
    operation_id = "finance_document_xml_preview",
    tag = "finance",
    security(("session" = [])),
    request_body(content = XmlPreviewForm, content_type = "multipart/form-data", description = "One part `file`: the NF-e XML. Nothing is stored"),
    responses(
        (status = 200, description = "The fields, the real signature verdict, the fiscal note and the attached nota fiscal of the same key, and possible duplicates of the file", body = XmlPreviewBody),
        (status = 400, description = "Not a multipart form or an unknown part (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "May not attach anywhere (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Not an NF-e, a homologation note, over 1 MB, or hostile XML (`invalid` on `file`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn xml_preview(
    State(state): DocumentsState,
    actor: Actor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    use crate::application::usecases::document::preview::XmlPreviewUseCase;

    if let Err(error) = XmlPreviewUseCase::authorize(&actor) {
        return error.into_response();
    }
    let Ok(mut multipart) = multipart else {
        return bad_request();
    };
    let usecase = XmlPreviewUseCase::new(finance_documents(&state));
    let (head_sender, head_receiver) = oneshot::channel();
    let (go_sender, go_receiver) = oneshot::channel();
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let handle = async {
        let head: Head = match head_receiver.await {
            Ok(Ok(head)) => head,
            Ok(Err(error)) => return Err(head_error(error)),
            Err(_) => return Err(bad_request()),
        };
        if !head.parts.is_empty() {
            let _ = go_sender.send(false);
            return Err(bad_request());
        }
        let _ = go_sender.send(true);
        Ok(usecase.handle(&actor, received(receiver)).await)
    };
    let (result, upload) = tokio::join!(
        handle,
        forward(&mut multipart, head_sender, go_receiver, sender, false)
    );
    match result {
        Err(response) => response,
        Ok(Ok(preview)) => Json(XmlPreviewBody {
            data: XmlPreviewData {
                fields: fields_value(&preview.satellite),
                verified: preview.signature_text.is_none(),
                signature_text: preview.signature_text.map(str::to_string),
                signature: preview.signature.to_string(),
                fiscal_note: preview
                    .fiscal_invoice_id
                    .map(|invoice_id| XmlPreviewFiscalNoteData { invoice_id }),
                existing_document: preview
                    .existing_document
                    .map(|(id, file_name)| ExistingDocumentData { id, file_name }),
                duplicates: preview.duplicates.iter().map(DuplicateData::of).collect(),
                restricted_count: preview.restricted_count,
            },
        })
        .into_response(),
        Ok(Err(error)) => upload_error(error, upload),
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DuplicatesQuery {
    sha256: Option<String>,
    access_key: Option<String>,
    transaction_id: Option<String>,
}

#[utoipa::path(
    get,
    path = "/documents/duplicates",
    operation_id = "finance_document_duplicates",
    tag = "finance",
    security(("session" = [])),
    params(DuplicatesQuery),
    responses(
        (status = 200, description = "Documents of the company with the same file (the browser's SHA-256), access key or transaction id; a warning, never a block. Folha-restricted ones are left out for a caller without Folha; others the caller may not see count in `restricted_count`", body = DuplicatesBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 403, description = "May not attach anywhere (`forbidden`)", body = ErrorBody),
        (status = 422, description = "None of the three given, or one malformed (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn duplicates(
    State(state): DocumentsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<DuplicatesQuery>,
) -> Result<Json<DuplicatesBody>, UseCaseError> {
    let (duplicates, restricted_count) = DuplicatesUseCase::new(finance_documents(&state))
        .handle(
            &actor,
            DuplicatesRequest {
                sha256: query.sha256,
                access_key: query.access_key,
                transaction_id: query.transaction_id,
            },
        )
        .await?;
    Ok(Json(DuplicatesBody {
        duplicates: duplicates.iter().map(DuplicateData::of).collect(),
        restricted_count,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DocumentListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    /// The document type
    #[serde(rename = "type")]
    #[param(rename = "type", example = "comprovante")]
    doc_type: Option<String>,
    /// The document's own date (issue, due or payment date; else the upload day)
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    /// Documents of this account, its own and its settlements'
    title_id: Option<Uuid>,
    settlement_id: Option<Uuid>,
    /// Documents of this payment of a credit card's bill
    card_bill_payment_id: Option<Uuid>,
    /// Searches the original file name, case- and accent-insensitive
    q: Option<String>,
    /// `true`: only documents with a possible duplicate
    duplicate: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/documents",
    operation_id = "finance_document_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(DocumentListQuery),
    responses(
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 200, description = "The documents the caller may see, latest first", body = DocumentListBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, type or period (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): DocumentsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<DocumentListQuery>,
) -> Result<Json<DocumentListBody>, UseCaseError> {
    let response = ListDocumentsUseCase::new(finance_documents(&state))
        .handle(
            &actor,
            ListDocumentsRequest {
                page: query.page,
                per_page: query.per_page,
                doc_type: query.doc_type,
                from: query.from,
                to: query.to,
                title_id: query.title_id,
                settlement_id: query.settlement_id,
                card_bill_payment_id: query.card_bill_payment_id,
                q: query.q,
                duplicate: query.duplicate,
            },
        )
        .await?;
    Ok(Json(DocumentListBody {
        data: response.data.iter().map(DocumentData::of).collect(),
        meta: DocumentListMeta {
            page: response.meta.page,
            per_page: response.meta.per_page,
            total: response.meta.total,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/documents/{id}",
    operation_id = "finance_document_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    responses(
        (status = 200, description = "The document", body = DocumentBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` and `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's, purged, removed from the screens, or one the caller may not see (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<DocumentBody>, UseCaseError> {
    let answer = GetDocumentUseCase::new(finance_documents(&state))
        .handle(&actor, id)
        .await?;
    Ok(Json(DocumentBody {
        data: DocumentData::of(&answer),
        linked_existing: false,
    }))
}

fn patch_value(value: &Value) -> Result<Option<String>, ()> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        Value::Number(number) => Ok(Some(number.to_string())),
        _ => Err(()),
    }
}

#[utoipa::path(
    patch,
    path = "/documents/{id}",
    operation_id = "finance_document_update",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    request_body(content = Object, description = "Flat: the type's fields that change (`null` clears), `description` (contrato, pedido, outro), and `version`, which must be the current one when sent"),
    responses(
        (status = 200, description = "The document with the changes", body = DocumentBody),
        (status = 400, description = "An unknown field or a wrong JSON type (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or the Folha permission (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document the caller may see (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`), the key held by another note (`access_key_in_use`) or by a restricted one (`restricted_note`)", body = ErrorBody),
        (status = 422, description = "`invalid` on a field, `field_read_from_file`, or `refund_proof_kept` (the proof a refund was made on)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<Map<String, Value>>,
) -> Response {
    let field_keys = all_field_keys();
    let mut fields = FieldInput::new();
    let mut description = None;
    let mut version = None;
    for (name, value) in &body {
        match name.as_str() {
            "version" => match value.as_i64() {
                Some(number) => version = Some(number),
                None => return bad_request(),
            },
            "description" => match patch_value(value) {
                Ok(text) => description = Some(text),
                Err(()) => return bad_request(),
            },
            name if field_keys.contains(&name) => match patch_value(value) {
                Ok(text) => {
                    fields.insert(name.to_string(), text);
                }
                Err(()) => return bad_request(),
            },
            _ => return bad_request(),
        }
    }
    match UpdateDocumentUseCase::new(finance_documents(&state))
        .handle(
            &actor,
            UpdateDocumentRequest {
                id,
                fields,
                description,
                version,
            },
        )
        .await
    {
        Ok(answer) => Json(DocumentBody {
            data: DocumentData::of(&answer),
            linked_existing: false,
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LinkTargetBody {
    #[schema(example = "settlement")]
    target: String,
    id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkDocumentBody {
    /// 1 to 50 targets
    links: Vec<LinkTargetBody>,
    /// `true`: links in spite of `possible_duplicate`
    #[serde(default)]
    confirm_duplicate: bool,
}

#[utoipa::path(
    post,
    path = "/documents/{id}/links",
    operation_id = "finance_document_link",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    request_body = LinkDocumentBody,
    responses(
        (status = 200, description = "The document with its links (\"Ligar a mais contas\"); a target already linked is left as is", body = DocumentBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or the Folha permission (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document or target (`not_found`), or the document was purged", body = ErrorBody),
        (status = 409, description = "The proof of a refund already on another payment, and `confirm_duplicate` was not sent (`possible_duplicate`, with `duplicates` and `restricted_count`), or a change at the same time (`conflict`)", body = PossibleDuplicateBody),
        (status = 422, description = "`invalid` on `links`, `attachment_limit`, `settlement_reversed`, `offset_has_no_payment`, or `refund_proof_not_asked`", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<LinkDocumentBody>,
) -> Result<Response, UseCaseError> {
    let targets = body
        .links
        .into_iter()
        .map(|link| Ok(LinkTarget::new(link.target.parse::<TargetKind>()?, link.id)))
        .collect::<Result<Vec<_>, UseCaseError>>()?;
    let outcome = LinkDocumentUseCase::new(finance_documents(&state))
        .handle_unless_repeated(&actor, id, targets, body.confirm_duplicate)
        .await?;
    Ok(outcome_response(outcome))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UnlinkData {
    /// The document's last visible link went
    last_link: bool,
    /// `kept` (other links remain), `retained` (legal retention), `purged` (an `outro`)
    #[schema(example = "retained")]
    outcome: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UnlinkBody {
    data: UnlinkData,
}

#[utoipa::path(
    delete,
    path = "/documents/{id}/links/{link_id}",
    operation_id = "finance_document_unlink",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The document's id"),
        ("link_id" = Uuid, Path, description = "The link's id"),
    ),
    responses(
        (status = 200, description = "Unlinked from that target only (Q-3)", body = UnlinkBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or the Folha permission (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document or visible link (`not_found`)", body = ErrorBody),
        (status = 422, description = "The proof a refund was made on (`refund_proof_kept`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn unlink(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath((id, link_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<UnlinkBody>, UseCaseError> {
    let response = UnlinkDocumentUseCase::new(finance_documents(&state))
        .handle(&actor, id, link_id)
        .await?;
    Ok(Json(UnlinkBody {
        data: UnlinkData {
            last_link: response.last_link,
            outcome: response.outcome.as_str().to_string(),
        },
    }))
}

/// Every byte route (Amendment 5, M2): `attachment` with the system name, `nosniff`, a
/// sandboxing CSP and the fixed content type of the stored, sniffed media.
fn bytes_response(
    version: &DocumentVersion,
    file_name: &str,
    file: shared_kernel::storage::StoredFile,
    preview: bool,
    if_none_match: Option<&HeaderValue>,
) -> Response {
    let etag = if preview {
        format!("\"{}-preview\"", version.sha256)
    } else {
        format!("\"{}\"", version.sha256)
    };
    if already_held(if_none_match, &etag) {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .header(header::CACHE_CONTROL, CACHE_CONTROL)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    let (content_type, name) = if preview {
        let stem = file_name
            .rsplit_once('.')
            .map_or(file_name, |(stem, _)| stem);
        ("image/jpeg", format!("{stem}-preview.jpg"))
    } else {
        (version.media.mime(), file_name.to_string())
    };
    let ascii: String = name
        .chars()
        .filter(|character| character.is_ascii_graphic() && *character != '"' && *character != '\\')
        .collect();
    let mut built = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{ascii}\""),
        )
        .header(header::CACHE_CONTROL, CACHE_CONTROL)
        .header(header::ETAG, etag)
        .header(header::X_CONTENT_TYPE_OPTIONS, NOSNIFF)
        .header(header::CONTENT_SECURITY_POLICY, SANDBOX_POLICY);
    if let Some(size_bytes) = file.size_bytes {
        built = built.header(header::CONTENT_LENGTH, size_bytes);
    }
    built
        .body(Body::from_stream(file.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn serve(
    state: &DocumentsHttp,
    actor: &Actor,
    headers: &HeaderMap,
    id: Uuid,
    which: Which,
) -> Result<Response, UseCaseError> {
    let response = DocumentFileUseCase::new(finance_documents(state))
        .handle(actor, id, which)
        .await?;
    Ok(bytes_response(
        &response.version,
        &response.file_name,
        response.file,
        which == Which::Preview,
        headers.get(header::IF_NONE_MATCH),
    ))
}

#[utoipa::path(
    get,
    path = "/documents/{id}/file",
    operation_id = "finance_document_file",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    responses(
        (status = 200, description = "The current file: the stored type, `Content-Disposition: attachment` with the system name, `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'none'; sandbox`, `Cache-Control: private, no-cache`, `ETag`", content_type = "application/octet-stream"),
        (status = 304, description = "`If-None-Match` holds the `ETag`"),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` and `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document the caller may see (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn file(
    State(state): DocumentsState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    serve(&state, &actor, &headers, id, Which::Current).await
}

#[utoipa::path(
    get,
    path = "/documents/{id}/preview",
    operation_id = "finance_document_preview",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    responses(
        (status = 200, description = "A photo's preview (JPEG, 320 px), with the same headers as the file", content_type = "image/jpeg"),
        (status = 304, description = "`If-None-Match` holds the `ETag`"),
        (status = 404, description = "No such document, or not a photo (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(state): DocumentsState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    serve(&state, &actor, &headers, id, Which::Preview).await
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PriorVersionData {
    id: Uuid,
    number: i16,
    file_name: String,
    #[schema(example = "pdf")]
    media: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    #[schema(required = true)]
    original_name: Option<String>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    superseded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PriorVersionsBody {
    data: Vec<PriorVersionData>,
}

#[utoipa::path(
    get,
    path = "/documents/{id}/versions",
    operation_id = "finance_document_versions",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The document's id")),
    responses(
        (status = 200, description = "The prior versions (AC-28)", body = PriorVersionsBody),
        (status = 403, description = "Not the owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn versions(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PriorVersionsBody>, UseCaseError> {
    let versions = VersionsUseCase::new(finance_documents(&state))
        .handle(&actor, id)
        .await?;
    Ok(Json(PriorVersionsBody {
        data: versions
            .into_iter()
            .map(|(version, file_name)| PriorVersionData {
                id: version.id,
                number: version.number,
                file_name,
                media: version.media.as_str().to_string(),
                content_type: version.media.mime().to_string(),
                size_bytes: version.size_bytes,
                sha256: version.sha256.clone(),
                original_name: version
                    .original_name
                    .as_ref()
                    .map(|name| name.as_str().to_string()),
                uploaded_by: version.uploaded_by,
                uploaded_at: version.uploaded_at,
                superseded_at: version.superseded.map(|at| at.superseded_at),
            })
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/documents/{id}/versions/{number}/file",
    operation_id = "finance_document_version_file",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The document's id"),
        ("number" = i16, Path, description = "The prior version's number"),
    ),
    responses(
        (status = 200, description = "A prior version's file, with the same headers as the file", content_type = "application/octet-stream"),
        (status = 403, description = "Not the owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document or version (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn version_file(
    State(state): DocumentsState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath((id, number)): ApiPath<(Uuid, i16)>,
) -> Result<Response, UseCaseError> {
    serve(&state, &actor, &headers, id, Which::Version(number)).await
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OffsetNoteData {
    invoice_id: Uuid,
    #[schema(required = true)]
    access_key: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OffsetLinkData {
    id: Uuid,
    contract_id: Uuid,
    #[schema(required = true)]
    contract_number: Option<String>,
    sale_id: Uuid,
    fiscal_notes: Vec<OffsetNoteData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementDocumentsData {
    settlement_id: Uuid,
    reversed: bool,
    #[schema(example = "payment")]
    kind: String,
    net: i64,
    settled_on: NaiveDate,
    /// "Compensado na troca": the barter record is the proof
    #[schema(required = true)]
    offset: Option<OffsetLinkData>,
    /// `null` without `settlement:read`, or on an account touched by documents the caller may
    /// not see
    #[schema(required = true)]
    documents: Option<Vec<DocumentData>>,
}

impl SettlementDocumentsData {
    fn of(answer: &SettlementDocumentsAnswer) -> Self {
        let settlement = &answer.settlement;
        Self {
            settlement_id: settlement.id,
            reversed: settlement.reversed,
            kind: if settlement.offset_id.is_some() {
                "offset"
            } else {
                "payment"
            }
            .to_string(),
            net: settlement.net,
            settled_on: settlement.settled_on,
            offset: answer.offset.as_ref().map(|offset| OffsetLinkData {
                id: offset.id,
                contract_id: offset.contract_id,
                contract_number: offset.contract_number.clone(),
                sale_id: offset.sale_id,
                fiscal_notes: offset
                    .fiscal_notes
                    .iter()
                    .map(|(invoice_id, access_key)| OffsetNoteData {
                        invoice_id: *invoice_id,
                        access_key: access_key.clone(),
                    })
                    .collect(),
            }),
            documents: answer
                .documents
                .as_ref()
                .map(|documents| documents.iter().map(DocumentData::of).collect()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleDocumentGroupsData {
    own: Vec<DocumentData>,
    settlements: Vec<SettlementDocumentsData>,
    /// Counts by type of the documents shown (AC-4)
    #[schema(value_type = Object)]
    by_type: BTreeMap<String, usize>,
    documents_restricted: bool,
    /// Fiscal's notes counting for the account (issued for its sale or imported and linked),
    /// for "Nota fiscal: registrada em Notas fiscais" linking to `/invoices/{invoice_id}`
    fiscal_notes: Vec<OffsetNoteData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleDocumentsBody {
    data: TitleDocumentGroupsData,
}

#[utoipa::path(
    get,
    path = "/titles/{id}/documents",
    operation_id = "finance_title_documents",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The title's id")),
    responses(
        (status = 200, description = "The account's documents (`own`) and each settlement's, reversed ones included, with the barter link of an offset", body = TitleDocumentsBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn title_documents(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TitleDocumentsBody>, UseCaseError> {
    let response = TitleDocumentsUseCase::new(finance_documents(&state))
        .handle(&actor, id)
        .await?;
    Ok(Json(TitleDocumentsBody {
        data: TitleDocumentGroupsData {
            own: response.own.iter().map(DocumentData::of).collect(),
            settlements: response
                .settlements
                .iter()
                .map(SettlementDocumentsData::of)
                .collect(),
            by_type: response
                .by_type
                .into_iter()
                .map(|(doc_type, count)| (doc_type.as_str().to_string(), count))
                .collect(),
            documents_restricted: response.documents_restricted,
            fiscal_notes: response
                .fiscal_notes
                .into_iter()
                .map(|(invoice_id, access_key)| OffsetNoteData {
                    invoice_id,
                    access_key,
                })
                .collect(),
        },
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementDocumentsBody {
    data: SettlementOnlyDocumentsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementOnlyDocumentsData {
    settlement_id: Uuid,
    reversed: bool,
    net: i64,
    documents: Vec<DocumentData>,
}

#[utoipa::path(
    get,
    path = "/settlements/{id}/documents",
    operation_id = "finance_settlement_documents",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The settlement's id, reversed ones included")),
    responses(
        (status = 200, description = "One settlement's documents", body = SettlementDocumentsBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such settlement in the company (`not_found`)", body = ErrorBody),
        (status = 400, description = "Malformed id or parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn settlement_documents(
    State(state): DocumentsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SettlementDocumentsBody>, UseCaseError> {
    let (brief, documents) = SettlementDocumentsUseCase::new(finance_documents(&state))
        .handle(&actor, id)
        .await?;
    Ok(Json(SettlementDocumentsBody {
        data: SettlementOnlyDocumentsData {
            settlement_id: brief.id,
            reversed: brief.reversed,
            net: brief.net,
            documents: documents.iter().map(DocumentData::of).collect(),
        },
    }))
}
