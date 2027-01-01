use axum::Json;
use axum::body::HttpBody;
use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::extract::{FromRequest, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentRequest};
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::invoice_ticket::InvoiceTicketData;
use super::{FiscalState, UseCases, bad_request, double_option};
use crate::application::usecases::import::may_import;
use crate::application::usecases::invoice::InvoiceLabels;
use crate::application::usecases::invoice::attach::{
    AttachInvoiceRequest, AttachOutcome, TypedFields,
};
use crate::application::usecases::invoice::cancel::{
    CANCEL_STATUS_UNKNOWN, CANCEL_STATUS_UNKNOWN_MESSAGE, CancelInvoiceRequest, is_status_unknown,
};
use crate::application::usecases::invoice::correct::CorrectInvoiceRequest;
use crate::application::usecases::invoice::correction_file::DownloadCorrectionRequest;
use crate::application::usecases::invoice::correction_preview::PreviewCorrectionRequest;
use crate::application::usecases::invoice::detail::{InvoiceDetail, PurchaseView, TitleView};
use crate::application::usecases::invoice::download::{DownloadFormat, DownloadInvoiceRequest};
use crate::application::usecases::invoice::get::GetInvoiceRequest;
use crate::application::usecases::invoice::hand_restore::{
    AttachRefusal, CONFLICTING_CONTENT, LINK_NOT_ALLOWED, REMOVED_NEEDS_MEMBER,
};
use crate::application::usecases::invoice::issue::IssueInvoiceRequest;
use crate::application::usecases::invoice::issuing::VehicleInput;
use crate::application::usecases::invoice::list::ListInvoicesRequest;
use crate::application::usecases::invoice::partner_draft::PartnerDraftRequest;
use crate::application::usecases::invoice::preview::{InvoicePreview, PreviewInvoiceRequest};
use crate::application::usecases::invoice::purge::PurgeInvoiceRequest;
use crate::application::usecases::invoice::remove::RemoveInvoiceRequest;
use crate::application::usecases::invoice::retry::RetryInvoiceRequest;
use crate::application::usecases::invoice::update::UpdateInvoiceRequest;
use crate::enterprise::entities::correction::InvoiceCorrection;
use crate::enterprise::entities::invoice::Invoice;

#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct AttachInvoiceForm {
    #[schema(value_type = Option<String>, format = Binary)]
    xml: Option<Vec<u8>>,
    #[schema(value_type = Option<String>, format = Binary)]
    pdf: Option<Vec<u8>>,
    #[schema(example = "nfe")]
    kind: Option<String>,
    access_key: Option<String>,
    number: Option<String>,
    series: Option<String>,
    issuer_name: Option<String>,
    issuer_document: Option<String>,
    recipient_document: Option<String>,
    issued_on: Option<NaiveDate>,
    #[schema(example = 2_196_000)]
    total: Option<i64>,
    #[schema(example = "purchase")]
    operation: Option<String>,
    operation_id: Option<Uuid>,
    #[schema(example = false)]
    keep_unverified_signature: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum AttachedInvoiceData {
    Note(Box<InvoiceData>),
    Id { id: Uuid },
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachInvoiceBody {
    data: AttachedInvoiceData,
    restored: bool,
    #[schema(example = json!(["fields"]))]
    ignored: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VehicleBody {
    #[schema(example = "ABC1D23")]
    plate: String,
    #[schema(example = "SP")]
    uf: String,
}

fn vehicle_inputs(vehicles: Option<Vec<VehicleBody>>) -> Vec<VehicleInput> {
    vehicles
        .unwrap_or_default()
        .into_iter()
        .map(|vehicle| VehicleInput {
            plate: vehicle.plate,
            uf: vehicle.uf,
        })
        .collect()
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IssueInvoiceBody {
    sale_id: Uuid,
    /// Which CNPJ of the buyer (`GET /invoices/issue/recipients`), only needed when he has several
    recipient_document_id: Option<Uuid>,
    #[schema(example = "Pedido 123")]
    additional_info: Option<String>,
    #[schema(
        pattern = "^[0-9a-f]{64}$",
        example = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
    )]
    document_sha256: Option<String>,
    vehicles: Option<Vec<VehicleBody>>,
    /// `true`: the person saw the notes of `sale_has_outside_note` and wants another one
    #[serde(default)]
    confirm_second_note: bool,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RetryInvoiceBody {
    additional_info: Option<String>,
    #[schema(
        pattern = "^[0-9a-f]{64}$",
        example = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
    )]
    document_sha256: Option<String>,
    /// `true`: the person saw the notes of `sale_has_outside_note` and wants another one
    #[serde(default)]
    confirm_second_note: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuePreviewBody {
    sale_id: Uuid,
    /// Which CNPJ of the buyer (`GET /invoices/issue/recipients`), only needed when he has several
    recipient_document_id: Option<Uuid>,
    #[schema(example = "Pedido 123")]
    additional_info: Option<String>,
    vehicles: Option<Vec<VehicleBody>>,
    /// `true`: the person saw the notes of `sale_has_outside_note` and wants another one
    #[serde(default)]
    confirm_second_note: bool,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RetryPreviewBody {
    additional_info: Option<String>,
    /// `true`: the person saw the notes of `sale_has_outside_note` and wants another one
    #[serde(default)]
    confirm_second_note: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoicePreviewTaxRule {
    id: Uuid,
    #[schema(example = "Venda a produtor rural dentro do estado")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoicePreviewVehicle {
    #[schema(example = "tractor")]
    role: String,
    #[schema(example = "ABC1D23")]
    plate: String,
    #[schema(required = true, example = "SP")]
    uf: Option<String>,
    #[schema(required = true, example = "SP")]
    suggested_uf: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoicePreviewRecipient {
    id: Uuid,
    /// The branch
    #[schema(required = true, example = "Filial Sul")]
    unit_name: Option<String>,
    #[schema(example = "11222333000343")]
    document: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoicePreviewData {
    #[schema(example = "issue")]
    operation: String,
    sale_id: Uuid,
    #[schema(required = true)]
    invoice_id: Option<Uuid>,
    #[schema(example = "homologation")]
    environment: String,
    #[schema(example = 1)]
    series: i32,
    #[schema(example = 12)]
    expected_number: i64,
    buyer_id: Uuid,
    #[schema(example = "João da Silva")]
    buyer_name: String,
    /// Where the note goes
    recipient_document: InvoicePreviewRecipient,
    tax_rule: InvoicePreviewTaxRule,
    #[schema(value_type = Object)]
    document: serde_json::Value,
    notes: Vec<String>,
    vehicles: Vec<InvoicePreviewVehicle>,
    #[schema(example = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08")]
    document_sha256: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoicePreviewBody {
    data: InvoicePreviewData,
}

impl InvoicePreviewBody {
    fn new(preview: InvoicePreview) -> Self {
        Self {
            data: InvoicePreviewData {
                operation: preview.operation.as_str().to_string(),
                sale_id: preview.sale_id,
                invoice_id: preview.invoice_id,
                environment: preview.environment.as_str().to_string(),
                series: preview.series,
                expected_number: preview.expected_number,
                buyer_id: preview.buyer_id,
                buyer_name: preview.buyer_name,
                recipient_document: InvoicePreviewRecipient {
                    id: preview.recipient.id,
                    unit_name: preview.recipient.unit_name,
                    document: preview.recipient.document.as_str().to_string(),
                },
                tax_rule: InvoicePreviewTaxRule {
                    id: preview.tax_rule_id,
                    name: preview.tax_rule_name,
                },
                document: preview.document,
                notes: preview.notes,
                vehicles: preview
                    .vehicles
                    .into_iter()
                    .map(|vehicle| InvoicePreviewVehicle {
                        role: vehicle.role.as_str().to_string(),
                        plate: vehicle.plate,
                        uf: vehicle.uf.map(|uf| uf.as_str().to_string()),
                        suggested_uf: vehicle.suggested_uf.map(|uf| uf.as_str().to_string()),
                    })
                    .collect(),
                document_sha256: preview.document_sha256,
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelInvoiceBody {
    #[schema(example = "Venda desfeita a pedido do comprador")]
    reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInvoiceBody {
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true, example = "purchase")]
    operation: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    operation_id: Option<Option<Uuid>>,
    /// The operation the screen showed (`null`: none): another one now answers 409
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    expected_operation_id: Option<Option<Uuid>>,
    kind: Option<String>,
    access_key: Option<String>,
    number: Option<String>,
    series: Option<String>,
    issuer_name: Option<String>,
    issuer_document: Option<String>,
    recipient_document: Option<String>,
    issued_on: Option<NaiveDate>,
    total: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SefazAnswerData {
    #[schema(example = "transmission")]
    step: String,
    #[schema(example = "authorized")]
    result: String,
    #[schema(example = "100")]
    code: String,
    #[schema(example = "Autorizado o uso da NF-e")]
    message: String,
    #[schema(required = true, example = "141260000000001")]
    reference: Option<String>,
    answered_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceCancellationData {
    reason: String,
    protocol: String,
    canceled_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssueData {
    #[schema(example = "authorized")]
    status: String,
    #[schema(example = "homologation")]
    environment: String,
    tax_rule_id: Uuid,
    #[schema(required = true, example = "Venda a produtor rural dentro do estado")]
    tax_rule_name: Option<String>,
    answers: Vec<SefazAnswerData>,
    #[schema(required = true)]
    cancellation: Option<InvoiceCancellationData>,
    #[schema(required = true)]
    cancellation_pending_since: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceFileData {
    #[schema(example = "authorized_xml")]
    kind: String,
    #[schema(example = "application/xml")]
    content_type: String,
    size: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceData {
    id: Uuid,
    #[schema(example = "issued")]
    direction: String,
    #[schema(example = "nfe")]
    kind: String,
    #[schema(required = true)]
    access_key: Option<String>,
    number: String,
    #[schema(required = true)]
    series: Option<String>,
    issuer_document: String,
    issuer_name: String,
    #[schema(required = true)]
    recipient_document: Option<String>,
    /// The partner `recipient_name` names.
    recipient_id: Option<Uuid>,
    #[schema(required = true, example = "João da Silva")]
    recipient_name: Option<String>,
    /// The branch of the sale's buyer the note went to; `null` without `partner:read`
    #[schema(example = "Filial Sul")]
    recipient_unit_name: Option<String>,
    issued_on: NaiveDate,
    #[schema(example = 6_500_000)]
    total: i64,
    #[schema(required = true, example = "sale")]
    operation: Option<String>,
    #[schema(required = true)]
    operation_id: Option<Uuid>,
    #[schema(required = true)]
    issue: Option<IssueData>,
    files: Vec<InvoiceFileData>,
    #[schema(required = true, example = "xml")]
    source: Option<String>,
    #[schema(required = true, example = "valid")]
    signature: Option<String>,
    #[schema(required = true, example = "recipient")]
    company_role: Option<String>,
    /// Set on a received note recorded after its month was closed
    #[schema(required = true)]
    late_remark: Option<String>,
    #[schema(required = true)]
    retained_until: Option<NaiveDate>,
    #[schema(required = true)]
    retention_ended: Option<bool>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl InvoiceData {
    fn new(invoice: &Invoice, labels: &InvoiceLabels) -> Self {
        Self {
            id: invoice.id(),
            direction: invoice.direction().as_str().to_string(),
            kind: invoice.kind().as_str().to_string(),
            access_key: invoice.access_key().map(|key| key.as_str().to_string()),
            number: invoice.number().to_string(),
            series: invoice.series().map(str::to_string),
            issuer_document: invoice.issuer_document().as_str().to_string(),
            issuer_name: invoice.issuer_name().to_string(),
            recipient_document: invoice
                .recipient_document()
                .map(|document| document.as_str().to_string()),
            recipient_id: labels.recipient_id(invoice),
            recipient_name: labels.recipient(invoice).map(str::to_string),
            recipient_unit_name: labels.recipient_unit(invoice).map(str::to_string),
            issued_on: invoice.issued_on(),
            total: invoice.total(),
            operation: invoice
                .operation()
                .map(|operation| operation.kind().as_str().to_string()),
            operation_id: invoice.operation().map(|operation| operation.id()),
            issue: invoice.issue().map(|issue| IssueData {
                status: issue.status.as_str().to_string(),
                environment: issue.environment.as_str().to_string(),
                tax_rule_id: issue.tax_rule_id,
                tax_rule_name: labels.tax_rule(invoice).map(str::to_string),
                answers: issue
                    .answers
                    .iter()
                    .map(|answer| SefazAnswerData {
                        step: answer.step.as_str().to_string(),
                        result: answer.result.as_str().to_string(),
                        code: answer.code.clone(),
                        message: answer.message.clone(),
                        reference: answer.reference.clone(),
                        answered_at: answer.answered_at,
                    })
                    .collect(),
                cancellation: issue.cancellation.as_ref().map(|cancellation| {
                    InvoiceCancellationData {
                        reason: cancellation.reason().to_string(),
                        protocol: cancellation.protocol().to_string(),
                        canceled_at: cancellation.canceled_at(),
                    }
                }),
                cancellation_pending_since: issue
                    .unanswered_cancellation
                    .as_ref()
                    .map(|mark| mark.sent_at),
            }),
            files: labels
                .files(invoice)
                .iter()
                .map(|file| InvoiceFileData {
                    kind: file.kind.as_str().to_string(),
                    content_type: file.content_type.clone(),
                    size: file.size,
                })
                .collect(),
            source: labels.source(invoice).map(str::to_string),
            signature: labels.signature(invoice).map(str::to_string),
            company_role: labels.company_role(invoice).map(str::to_string),
            late_remark: labels.late_remark(invoice).map(str::to_string),
            retained_until: labels.retained_until(invoice),
            retention_ended: labels.retention_ended(invoice),
            created_at: invoice.created_at(),
            deleted_at: invoice.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceBody {
    data: InvoiceData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceProtocolData {
    #[schema(example = 100)]
    status: i16,
    #[schema(example = "135261000000001")]
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceDuplicatasData {
    #[schema(example = "read")]
    state: String,
    #[schema(required = true, example = 2)]
    count: Option<i64>,
    #[schema(required = true, example = 2_196_000)]
    total: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum InvoiceTitleData {
    Visible {
        id: Uuid,
        #[schema(example = "payable")]
        kind: String,
        description: String,
    },
    Hidden {
        hidden: bool,
    },
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum InvoicePurchaseData {
    Visible {
        id: Uuid,
        purchased_on: NaiveDate,
        #[schema(example = "priced")]
        status: String,
        /// Registered from this note, which links to nothing else until the purchase is canceled.
        opened_from_note: bool,
    },
    Hidden {
        hidden: bool,
    },
}

impl From<PurchaseView> for InvoicePurchaseData {
    fn from(view: PurchaseView) -> Self {
        match view {
            PurchaseView::Visible(purchase) => Self::Visible {
                id: purchase.id,
                purchased_on: purchase.purchased_on,
                status: purchase.status,
                opened_from_note: purchase.opened_from_note,
            },
            PurchaseView::Hidden => Self::Hidden { hidden: true },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkSuggestionData {
    #[schema(example = "purchase")]
    kind: String,
    id: Uuid,
    label: String,
    date: NaiveDate,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectInvoiceBody {
    #[schema(
        min_length = 15,
        max_length = 1000,
        example = "A transportadora correta é a Boa Viagem"
    )]
    text: String,
    #[schema(minimum = 1, maximum = 20, example = 1)]
    expected_sequence: i16,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectionPreviewRequestBody {
    #[schema(
        min_length = 15,
        max_length = 1000,
        example = "A transportadora correta é a Boa Viagem"
    )]
    text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceCorrectionData {
    id: Uuid,
    #[schema(example = 1)]
    sequence: i16,
    #[schema(example = "registered")]
    status: String,
    #[schema(example = "A transportadora correta é a Boa Viagem")]
    text: String,
    #[schema(required = true)]
    sent_by: Option<Uuid>,
    sent_at: DateTime<Utc>,
    #[schema(required = true, example = "141260000000088")]
    protocol: Option<String>,
    #[schema(required = true)]
    registered_at: Option<DateTime<Utc>>,
    #[schema(required = true, example = "135")]
    code: Option<String>,
    #[schema(required = true, example = "Evento registrado e vinculado a NF-e")]
    message: Option<String>,
}

impl InvoiceCorrectionData {
    fn new(letter: InvoiceCorrection) -> Self {
        let (protocol, registered_at) = letter
            .protocol
            .map(|protocol| (protocol.number, protocol.registered_at))
            .unzip();
        Self {
            id: letter.id,
            sequence: letter.sequence,
            status: letter.status.as_str().to_string(),
            text: letter.text,
            sent_by: letter.sent_by,
            sent_at: letter.sent_at,
            protocol,
            registered_at,
            code: letter.code,
            message: letter.message,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceCorrectionBody {
    data: InvoiceCorrectionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceCorrectionItemData {
    #[serde(flatten)]
    letter: InvoiceCorrectionData,
    in_force: bool,
    late: bool,
    #[schema(required = true, example = "Ana Souza")]
    sent_by_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CorrectionPreviewData {
    invoice_id: Uuid,
    #[schema(example = "homologation")]
    environment: String,
    number: String,
    #[schema(required = true)]
    series: Option<String>,
    #[schema(required = true)]
    access_key: Option<String>,
    #[schema(required = true, example = "João da Silva")]
    recipient_name: Option<String>,
    issued_on: NaiveDate,
    #[schema(example = 6_500_000)]
    total: i64,
    #[schema(required = true)]
    in_force: Option<InvoiceCorrectionData>,
    #[schema(example = "A transportadora correta é a Boa Viagem")]
    text: String,
    #[schema(example = 1)]
    expected_sequence: i16,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CorrectionPreviewBody {
    data: CorrectionPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceDetailData {
    #[serde(flatten)]
    note: InvoiceData,
    corrections: Vec<InvoiceCorrectionItemData>,
    #[schema(required = true, example = "digest_mismatch")]
    signature_problem: Option<String>,
    #[schema(required = true)]
    signature_kept_by: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    signature_kept_by_name: Option<String>,
    #[schema(required = true)]
    signature_kept_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    protocol: Option<InvoiceProtocolData>,
    #[schema(required = true)]
    duplicatas: Option<InvoiceDuplicatasData>,
    #[schema(required = true)]
    title: Option<InvoiceTitleData>,
    /// The one registered from the note, even before its link arrives, or the one linked to it.
    purchase: Option<InvoicePurchaseData>,
    /// Of supplies, as `purchase`.
    input_purchase: Option<InvoicePurchaseData>,
    /// Whether its XML is of its issuer's own entry (`tpNF` 0), which opens no purchase; `null` when no XML of it can be read
    is_entry: Option<bool>,
    #[schema(required = true)]
    link_suggestion: Option<LinkSuggestionData>,
    #[schema(required = true)]
    ticket: Option<InvoiceTicketData>,
    purge_on_removal: bool,
}

impl InvoiceDetailData {
    fn new(invoice: &Invoice, labels: &InvoiceLabels, detail: InvoiceDetail) -> Self {
        Self {
            note: InvoiceData::new(invoice, labels),
            corrections: detail
                .corrections
                .into_iter()
                .map(|view| InvoiceCorrectionItemData {
                    in_force: view.in_force,
                    late: view.letter.is_late(Utc::now()),
                    letter: InvoiceCorrectionData::new(view.letter),
                    sent_by_name: view.sent_by_name,
                })
                .collect(),
            signature_problem: detail.signature_problem,
            signature_kept_by: detail.signature_kept_by,
            signature_kept_by_name: detail.signature_kept_by_name,
            signature_kept_at: detail.signature_kept_at,
            protocol: detail.protocol.map(|protocol| InvoiceProtocolData {
                status: protocol.status,
                number: protocol.number,
            }),
            duplicatas: detail.duplicatas.map(|duplicatas| InvoiceDuplicatasData {
                state: duplicatas.state,
                count: duplicatas.count,
                total: duplicatas.total,
            }),
            title: detail.title.map(|title| match title {
                TitleView::Visible(title) => InvoiceTitleData::Visible {
                    id: title.id,
                    kind: title.kind.as_str().to_string(),
                    description: title.description,
                },
                TitleView::Hidden => InvoiceTitleData::Hidden { hidden: true },
            }),
            purchase: detail.purchase.map(InvoicePurchaseData::from),
            input_purchase: detail.input_purchase.map(InvoicePurchaseData::from),
            is_entry: detail.is_entry,
            link_suggestion: detail.link_suggestion.map(|operation| LinkSuggestionData {
                kind: operation.kind.as_str().to_string(),
                id: operation.id,
                label: operation.label,
                date: operation.date,
            }),
            ticket: detail.ticket.map(InvoiceTicketData::from),
            purge_on_removal: detail.purge_on_removal,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceDetailBody {
    data: InvoiceDetailData,
}

impl InvoiceBody {
    fn new(invoice: &Invoice, labels: &InvoiceLabels) -> Self {
        Self {
            data: InvoiceData::new(invoice, labels),
        }
    }
}

/// The note just saved, as `GET /invoices/{id}` shows it.
async fn saved(usecases: &UseCases, actor: &Actor, invoice: &Invoice) -> Json<InvoiceBody> {
    let labels = usecases.get_invoice.labels_of_saved(actor, invoice).await;
    Json(InvoiceBody::new(invoice, &labels))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceListBody {
    data: Vec<InvoiceData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InvoiceListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "issued")]
    direction: Option<String>,
    #[param(example = "nfe")]
    kind: Option<String>,
    #[param(example = "rejected")]
    status: Option<String>,
    #[param(example = "sale")]
    operation: Option<String>,
    operation_id: Option<Uuid>,
    #[param(example = "52998224725")]
    document: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    ticket_id: Option<Uuid>,
}

fn invalid(field: &'static str, message: &str) -> Response {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
    .into_response()
}

#[allow(clippy::result_large_err)]
async fn attach_form(mut multipart: Multipart) -> Result<AttachInvoiceRequest, Response> {
    let mut request = AttachInvoiceRequest::default();
    let mut fields = TypedFields::default();
    while let Some(field) = multipart.next_field().await.map_err(|_| bad_request())? {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "xml" => request.xml = Some(field.bytes().await.map_err(|_| bad_request())?.to_vec()),
            "pdf" => request.pdf = Some(field.bytes().await.map_err(|_| bad_request())?.to_vec()),
            _ => {
                let text = field.text().await.map_err(|_| bad_request())?;
                let value = Some(text.trim().to_string()).filter(|value| !value.is_empty());
                match name.as_str() {
                    "kind" => fields.kind = value,
                    "access_key" => fields.access_key = value,
                    "number" => fields.number = value,
                    "series" => fields.series = value,
                    "issuer_name" => fields.issuer_name = value,
                    "issuer_document" => fields.issuer_document = value,
                    "recipient_document" => fields.recipient_document = value,
                    "issued_on" => {
                        fields.issued_on = value
                            .map(|value| value.parse::<NaiveDate>())
                            .transpose()
                            .map_err(|_| invalid("issued_on", "Data inválida. Use aaaa-mm-dd."))?;
                    }
                    "total" => {
                        fields.total = value
                            .map(|value| value.parse::<i64>())
                            .transpose()
                            .map_err(|_| invalid("total", "Informe o valor total em centavos."))?;
                    }
                    "operation" => request.operation = value,
                    "keep_unverified_signature" => {
                        request.keep_unverified_signature = match value.as_deref() {
                            None | Some("false") => false,
                            Some("true") => true,
                            Some(_) => return Err(bad_request()),
                        };
                    }
                    "operation_id" => {
                        request.operation_id = value
                            .map(|value| value.parse::<Uuid>())
                            .transpose()
                            .map_err(|_| bad_request())?;
                    }
                    _ => return Err(bad_request()),
                }
            }
        }
    }
    request.fields = fields;
    Ok(request)
}

fn refused(refusal: AttachRefusal) -> Response {
    let (status, body) = match refusal {
        AttachRefusal::SignatureNotVerified { reason, message } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorBody::new("signature_not_verified", &message)
                .with_field("xml")
                .with_reason(&reason),
        ),
        AttachRefusal::ConflictingContent => (
            StatusCode::CONFLICT,
            ErrorBody::new("conflicting_content", CONFLICTING_CONTENT).with_field("xml"),
        ),
        AttachRefusal::RemovedNoteNeedsMember => (
            StatusCode::CONFLICT,
            ErrorBody::new("removed_note_needs_member", REMOVED_NEEDS_MEMBER),
        ),
        AttachRefusal::LinkNotAllowed => (
            StatusCode::FORBIDDEN,
            ErrorBody::new("invoice_link_not_allowed", LINK_NOT_ALLOWED).with_field("operation_id"),
        ),
    };
    (status, Json(body)).into_response()
}

#[utoipa::path(
    post,
    path = "/invoices",
    operation_id = "fiscal_invoice_attach",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per note, sent again with every retry of the same request. For 7 days, the same key, fields and files answer the note the first request saved, and save nothing")),
    request_body(
        content = AttachInvoiceForm,
        content_type = "multipart/form-data",
        description = "A note issued elsewhere: `xml` (up to 1 MB), `pdf` (up to 5 MB), or both. With an XML (NF-e or CT-e) the fields are read from it and any field sent must match it; with only a PDF the fields are typed (`kind`, `number`, `issuer_name`, `issuer_document`, `issued_on`, and `total` in cents are required, and `access_key` for NF-e and CT-e). `operation` (`sale`, `purchase`, `freight`, or `input_purchase`) with `operation_id` links it"
    ),
    responses(
        (status = 201, description = "The received note, with `restored: false`", body = AttachInvoiceBody),
        (status = 200, description = "A removed note with this access key came back (`restored: true`); `ignored` lists what was sent and not used (`fields`, `xml`, `pdf`). Or the same `Idempotency-Key`, fields and files again: the note the first request saved or restored, as it is now, always with `restored: false` and `ignored` empty; nothing is saved. For a caller without `invoice:read`, unless the note is as he sent it, `data` has only the `id`, and `ignored` never says `xml` nor `pdf`", body = AttachInvoiceBody),
        (status = 400, description = "Not a multipart form, an unknown part, a malformed `operation_id` or `Idempotency-Key` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`), or `operation_id` sent by a caller who may only import (`invoice_link_not_allowed` on `operation_id`; nothing is stored)", body = ErrorBody),
        (status = 404, description = "The linked operation does not exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A note with this access key is already kept (`conflict`), the XML differs from the removed note's (`conflicting_content` on `xml`; nothing is restored), or an integration key sent the key of a removed note (`removed_note_needs_member`)", body = ErrorBody),
        (status = 422, description = "No file, a file too big, an XML that is not a readable NF-e or CT-e or contradicts the fields sent, `keep_unverified_signature` from an integration key, or invalid data (`invalid`, with `field`); an unverified XML added to a removed note without `keep_unverified_signature=true` (`signature_not_verified` on `xml`, with `reason`); a link to an operation of a note whose title exists (`invoice_has_title`) or that has another purchase (`invoice_has_purchase`, with `purchase_id` or `input_purchase_id` for who may read it); the `Idempotency-Key` already saved another note (`idempotency_key_reused`), or that note was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 502, description = "finance could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn attach(
    State(usecases): FiscalState,
    actor: Actor,
    IdempotentRequest(retry): IdempotentRequest,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    if let Err(error) = may_import(&actor) {
        return error.into_response();
    }
    let Ok(multipart) = multipart else {
        return bad_request();
    };
    let request = match attach_form(multipart).await {
        Ok(request) => AttachInvoiceRequest { retry, ..request },
        Err(response) => return response,
    };
    match usecases.attach_invoice.attach(&actor, request).await {
        Ok(AttachOutcome::Saved(response)) => {
            let status = if response.restored || response.replayed {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            let body = AttachInvoiceBody {
                data: if response.hidden {
                    AttachedInvoiceData::Id {
                        id: response.data.id(),
                    }
                } else {
                    let Json(note) = saved(&usecases, &actor, &response.data).await;
                    AttachedInvoiceData::Note(Box::new(note.data))
                },
                restored: response.restored,
                ignored: response
                    .ignored
                    .iter()
                    .map(|item| item.to_string())
                    .collect(),
            };
            (status, Json(body)).into_response()
        }
        Ok(AttachOutcome::Refused(refusal)) => refused(refusal),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/invoices/issue",
    operation_id = "fiscal_invoice_issue",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = IssueInvoiceBody,
        description = "Issues the NF-e of a priced sale: the rule is chosen from the buyer and the sale, the next number is taken, and the note is signed and sent to SEFAZ in the same request (it can take several seconds). `vehicles` gives the UF of each plate of the sale's ticket (`plate` as the preview shows it, matched without hyphens, spaces, or case); every plate of the ticket needs one, and a plate not on the ticket is ignored. With `document_sha256` (the one `POST /invoices/issue/preview` answered), the note is issued only if what would be sent is still what the preview showed; the assistant must send it"
    ),
    responses(
        (status = 201, description = "The issued note: `authorized` (with its XML and DANFE), `rejected` or `denied` (SEFAZ's answer in `issue.answers`), or `processing` when SEFAZ has not answered yet (the 5-minute check resolves it)", body = InvoiceBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` (`forbidden`); for the assistant, also an issue without `document_sha256`", body = ErrorBody),
        (status = 404, description = "No such sale, product, or profile in the company (`not_found`), or `recipient_document_id` isn't in use by the sale's buyer (`not_found`, with this `field`)", body = ErrorBody),
        (status = 409, description = "Another note took the number at the same time, three times (`conflict`), the note changed after its preview (`invoice_preview_changed`; no number is taken), or the sale changed while its note was built (`sale_changed`; no number is taken; a sale that changes after the numbering answers 201 with the note `rejected`, never sent, its answer `sale_changed`, to be sent again with the same number)", body = ErrorBody),
        (status = 422, description = "`fiscal_profile_incomplete`, `sale_not_priced`, `sale_already_invoiced`, `sale_has_outside_note` (a note issued outside the system is linked to the sale, and `confirm_second_note` isn't `true`), `recipient_document_required` (field `recipient_document_id`: the buyer has several CNPJs, and none was chosen), `recipient_incomplete` (also a recipient without CPF/CNPJ), `carrier_incomplete` (the freight's carrier without CPF/CNPJ, or with several), `product_without_ncm`, `tax_rule_missing`, `nfe_data_pending` (one sentence per missing item: the profile's series, the counter of the note's environment, checked right after `fiscal_profile_incomplete`, or the taxes of the rule and the profile's payment means), `production_issuing_closed` (the note is of the production environment, not open yet), `nfe_not_buildable` (a text over its NF-e limit, a plate that is not 7 letters and digits, more than 5 trailers, or data the engine can't build), `vehicle_uf_missing` (field `vehicles`: a plate of the ticket without its UF), `series_exhausted`, or invalid data (`invalid`, with `field`, also a `document_sha256` that is not 64 lowercase hex characters, or a UF that is not one of the 27 states, field `vehicles`); no number is taken", body = ErrorBody),
        (status = 502, description = "finance, party, inventory, or weighing could not be read, or the note could not be signed (`gateway_error`); a note already numbered stays `processing` and is signed again by the 5-minute check", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn issue(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<IssueInvoiceBody>,
) -> Result<(StatusCode, Json<InvoiceBody>), UseCaseError> {
    let response = usecases
        .issue_invoice
        .handle(
            &actor,
            IssueInvoiceRequest {
                sale_id: body.sale_id,
                recipient_document_id: body.recipient_document_id,
                additional_info: body.additional_info,
                document_sha256: body.document_sha256,
                vehicles: vehicle_inputs(body.vehicles),
                confirm_second_note: body.confirm_second_note,
            },
        )
        .await?;
    let note = saved(&usecases, &actor, &response.data).await;
    Ok((StatusCode::CREATED, note))
}

const PREVIEW_422: &str = "The check that fails first, in the issue's order, with the issue's code and message: `fiscal_profile_incomplete`, `sale_not_priced`, `sale_already_invoiced`, `sale_has_outside_note` (without `confirm_second_note`), `recipient_document_required` (field `recipient_document_id`: the buyer has several CNPJs, and none was chosen), `recipient_incomplete` (also a recipient without CPF/CNPJ), `carrier_incomplete` (the freight's carrier without CPF/CNPJ, or with several), `product_without_ncm`, `tax_rule_missing`, `nfe_data_pending` (for an issue preview also the profile's empty series or counter of the note's environment, checked right after `fiscal_profile_incomplete`), `production_issuing_closed`, `nfe_not_buildable`, `series_exhausted`, or invalid data (`invalid`, with `field`)";

#[utoipa::path(
    post,
    path = "/invoices/issue/preview",
    operation_id = "fiscal_invoice_issue_preview",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = IssuePreviewBody,
        description = "The issue's body without `document_sha256`. Runs every check of the issue and builds the note it would send, without taking a number, saving, signing, or calling SEFAZ. `vehicles` is optional here: a plate without a UF is not refused, it comes back in `vehicles` with `uf` null"
    ),
    responses(
        (status = 200, description = "The note as it would be sent (`document`: emitter, recipient, items with their taxes, transport, installments, total, and additional information, in cents and grams; no number nor emission time), the series and the number it would take (`expected_number`, informative), the buyer's real name, the rule, the screen's notes, the plates of the sale's ticket in its order (`vehicles`: `role` tractor or trailer, `plate` as on the ticket, the `uf` sent, and `suggested_uf`, the last UF used with that plate on a note of the company, or null), and `document_sha256`, to send with the issue", body = InvoicePreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale, product, or profile in the company (`not_found`), or `recipient_document_id` isn't in use by the sale's buyer (`not_found`, with this `field`)", body = ErrorBody),
        (status = 422, description = PREVIEW_422, body = ErrorBody),
        (status = 502, description = "finance, party, inventory, or weighing could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn issue_preview(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<IssuePreviewBody>,
) -> Result<Json<InvoicePreviewBody>, UseCaseError> {
    let response = usecases
        .preview_invoice
        .handle(
            &actor,
            PreviewInvoiceRequest::Issue {
                sale_id: body.sale_id,
                recipient_document_id: body.recipient_document_id,
                additional_info: body.additional_info,
                vehicles: vehicle_inputs(body.vehicles),
                confirm_second_note: body.confirm_second_note,
            },
        )
        .await?;
    Ok(Json(InvoicePreviewBody::new(response.data)))
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/retry/preview",
    operation_id = "fiscal_invoice_retry_preview",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body(
        content = Option<RetryPreviewBody>,
        description = "Optional, as on the retry, without `document_sha256`. Runs every check of the retry and builds the note it would send again, with its own number, series, environment, and kept text, without saving, signing, or calling SEFAZ"
    ),
    responses(
        (status = 200, description = "The note as it would be sent again (see the issue's preview), with `invoice_id` and its own number in `expected_number`", body = InvoicePreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note, sale, product, or profile in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Not a rejected note (`invoice_not_rejected`), the codes of the retry (`fiscal_profile_incomplete`, `sale_not_priced`, `sale_already_invoiced`, `sale_has_outside_note` (without `confirm_second_note`), `recipient_document_removed` (the buyer has several CNPJs, and the note's is no longer his or was of more than one of them), `recipient_incomplete` (also a recipient without CPF/CNPJ), `carrier_incomplete` (the freight's carrier without CPF/CNPJ, or with several), `product_without_ncm`, `tax_rule_missing`, `nfe_data_pending`, `production_issuing_closed`, `nfe_not_buildable`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "Another module could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
#[allow(clippy::result_large_err)]
pub async fn retry_preview(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Request,
) -> Result<Json<InvoicePreviewBody>, Response> {
    let body = if request.body().size_hint().exact() == Some(0) {
        RetryPreviewBody::default()
    } else {
        let ApiJson(body) = ApiJson::<RetryPreviewBody>::from_request(request, &()).await?;
        body
    };
    let response = usecases
        .preview_invoice
        .handle(
            &actor,
            PreviewInvoiceRequest::Retry {
                id,
                additional_info: body.additional_info,
                confirm_second_note: body.confirm_second_note,
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(InvoicePreviewBody::new(response.data)))
}

#[utoipa::path(
    get,
    path = "/invoices",
    operation_id = "fiscal_invoice_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(InvoiceListQuery),
    responses(
        (status = 200, description = "The company's notes not removed, newest first (`created_at`, then `id`), with SEFAZ's answers, the rule's name, the buyer's name of an issued note, and the files kept; filters: `direction`, `kind`, `status`, `operation` with `operation_id`, `document` (issuer or recipient), `ticket_id`, and `from`/`to` on `issued_on`, both included", body = InvoiceListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or filter, `operation_id` without `operation`, or `to` before `from` (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "finance or party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<InvoiceListQuery>,
) -> Result<Json<InvoiceListBody>, UseCaseError> {
    let response = usecases
        .list_invoices
        .handle(
            &actor,
            ListInvoicesRequest {
                page: query.page,
                per_page: query.per_page,
                direction: query.direction,
                kind: query.kind,
                status: query.status,
                operation: query.operation,
                operation_id: query.operation_id,
                document: query.document,
                from: query.from,
                to: query.to,
                ticket_id: query.ticket_id,
            },
        )
        .await?;
    Ok(Json(InvoiceListBody {
        data: response
            .data
            .iter()
            .map(|invoice| InvoiceData::new(invoice, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/invoices/{id}",
    operation_id = "fiscal_invoice_get",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The note, an issued one with its answers, cancellation, and correction letters (`corrections`, newest first: `status` sending, registered or rejected; `in_force` on the latest registered one); a received one with its signature, protocol, duplicatas, title, purchase, link suggestion and scale ticket (null without `ticket:read`)", body = InvoiceDetailBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 502, description = "finance or party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<InvoiceDetailBody>, UseCaseError> {
    let response = usecases
        .get_invoice
        .handle(&actor, GetInvoiceRequest { id })
        .await?;
    Ok(Json(InvoiceDetailBody {
        data: InvoiceDetailData::new(&response.data, &response.labels, response.detail),
    }))
}

#[utoipa::path(
    patch,
    path = "/invoices/{id}",
    operation_id = "fiscal_invoice_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body(
        content = UpdateInvoiceBody,
        description = "Only a received note: its link (`operation` and `operation_id`, `null` to unlink) and, when it has no XML, its typed fields. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The note with the changes", body = InvoiceBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or the linked operation does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another kept note has this access key, or the note or its link was changed by somebody else (`conflict`)", body = ErrorBody),
        (status = 422, description = "An issued note (`invoice_issued`), typed fields of a note read from its XML (`invoice_read_from_xml`), a link of a note that already made a bill (`invoice_has_title`), a link changed or undone while the purchase registered from the note stands (`invoice_has_purchase`, with `purchase_id` or `input_purchase_id` for who may read it), a link to a purchase of supplies of a note whose scale ticket puts the load in the stock (`invoice_has_ticket`, with `ticket_id` for who may read it), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "finance could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateInvoiceBody>,
) -> Result<Json<InvoiceBody>, UseCaseError> {
    let response = usecases
        .update_invoice
        .handle(
            &actor,
            UpdateInvoiceRequest {
                id,
                operation: body.operation,
                operation_id: body.operation_id,
                expected_operation_id: body.expected_operation_id,
                fields: TypedFields {
                    kind: body.kind,
                    access_key: body.access_key,
                    number: body.number,
                    series: body.series,
                    issuer_name: body.issuer_name,
                    issuer_document: body.issuer_document,
                    recipient_document: body.recipient_document,
                    issued_on: body.issued_on,
                    total: body.total,
                },
            },
        )
        .await?;
    Ok(saved(&usecases, &actor, &response.data).await)
}

#[utoipa::path(
    delete,
    path = "/invoices/{id}",
    operation_id = "fiscal_invoice_remove",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The received note, removed", body = InvoiceBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An issued note is never removed (`invoice_issued`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<InvoiceBody>, UseCaseError> {
    let response = usecases
        .remove_invoice
        .handle(&actor, RemoveInvoiceRequest { id })
        .await?;
    Ok(saved(&usecases, &actor, &response.data).await)
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/retry",
    operation_id = "fiscal_invoice_retry",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body(
        content = Option<RetryInvoiceBody>,
        description = "Optional (an empty body sends it with the text kept with the note): the user's `additional_info`, which replaces the kept one, and `document_sha256` (the one `POST /invoices/{id}/retry/preview` answered), which sends the note only if it is still what the preview showed; the assistant must send it"
    ),
    responses(
        (status = 200, description = "The rejected note sent again with the same number, its rule chosen again", body = InvoiceBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` (`forbidden`); for the assistant, also a retry without `document_sha256`", body = ErrorBody),
        (status = 404, description = "No such note, sale, product, or profile in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`), the note changed after its preview (`invoice_preview_changed`; nothing is sent), or the sale changed while its note was built (`sale_changed`; nothing is sent; a change just before the sending answers 200 with the note still `rejected`, its last answer `sale_changed`)", body = ErrorBody),
        (status = 422, description = "Not a rejected note (`invoice_not_rejected`), the codes of the issue (`fiscal_profile_incomplete`, `sale_not_priced`, `sale_already_invoiced`, `sale_has_outside_note` (a note issued outside the system is linked to the sale, and `confirm_second_note` isn't `true`), `recipient_document_removed` (the buyer has several CNPJs, and the note's is no longer his or was of more than one of them), `recipient_incomplete` (also a recipient without CPF/CNPJ), `carrier_incomplete` (the freight's carrier without CPF/CNPJ, or with several), `product_without_ncm`, `tax_rule_missing`, `nfe_data_pending`, `production_issuing_closed`, `nfe_not_buildable`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "Another module could not be read, or the note could not be signed (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
#[allow(clippy::result_large_err)]
pub async fn retry(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Request,
) -> Result<Json<InvoiceBody>, Response> {
    let body = if request.body().size_hint().exact() == Some(0) {
        RetryInvoiceBody::default()
    } else {
        let ApiJson(body) = ApiJson::<RetryInvoiceBody>::from_request(request, &()).await?;
        body
    };
    let response = usecases
        .retry_invoice
        .handle(
            &actor,
            RetryInvoiceRequest {
                id,
                additional_info: body.additional_info,
                document_sha256: body.document_sha256,
                confirm_second_note: body.confirm_second_note,
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(saved(&usecases, &actor, &response.data).await)
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/cancel",
    operation_id = "fiscal_invoice_cancel",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body = CancelInvoiceBody,
    responses(
        (status = 200, description = "The note canceled at SEFAZ, with the cancellation and its event XML kept", body = InvoiceBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reason outside 15 to 255 characters (`invalid`), a note not authorized (`invoice_not_authorized`), no valid certificate (`fiscal_profile_incomplete`), or SEFAZ refused it (`cancel_rejected`, with SEFAZ's message; the note stays authorized with the refusal in its answers)", body = ErrorBody),
        (status = 502, description = "SEFAZ could not be reached (`gateway_error`; the note keeps a mark that a cancellation was sent without an answer, and the next cancellation asks SEFAZ first), or SEFAZ could not say whether an earlier unanswered cancellation was registered (`cancel_status_unknown`; nothing was sent)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CancelInvoiceBody>,
) -> Response {
    match usecases
        .cancel_invoice
        .handle(
            &actor,
            CancelInvoiceRequest {
                id,
                reason: body.reason,
            },
        )
        .await
    {
        Ok(response) => saved(&usecases, &actor, &response.data)
            .await
            .into_response(),
        Err(error) if is_status_unknown(&error) => (
            StatusCode::BAD_GATEWAY,
            Json(ErrorBody::new(
                CANCEL_STATUS_UNKNOWN,
                CANCEL_STATUS_UNKNOWN_MESSAGE,
            )),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/corrections",
    operation_id = "fiscal_invoice_correct",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body(
        content = CorrectInvoiceBody,
        description = "Sends a correction letter (CC-e) of an authorized note to SEFAZ, in the note's own environment. `text` has 15 to 1,000 characters in one line, only those of the event's official schema (from the space to `ÿ`), and replaces every earlier letter. `expected_sequence` is the one the preview answered: the letter is sent only if it is still the note's next sequence"
    ),
    responses(
        (status = 201, description = "The letter registered at SEFAZ, with its protocol", body = InvoiceCorrectionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The earlier letter has no answer yet (`correction_pending`), or the note changed after the preview: it is not authorized any more, has an unanswered cancellation, or has another next sequence (`correction_preview_changed`); nothing is sent", body = ErrorBody),
        (status = 422, description = "A text outside the limits or with a character SEFAZ does not accept (`invalid` on `text`), 20 numbers already taken (`correction_limit_reached`), no valid certificate (`fiscal_profile_incomplete`), or SEFAZ refused it (`correction_rejected`, with SEFAZ's message; the letter is kept as refused)", body = ErrorBody),
        (status = 502, description = "SEFAZ could not be reached (`gateway_error`): the letter stays `sending` and the 5-minute check settles it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn correct(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CorrectInvoiceBody>,
) -> Result<(StatusCode, Json<InvoiceCorrectionBody>), UseCaseError> {
    let response = usecases
        .correct_invoice
        .handle(
            &actor,
            CorrectInvoiceRequest {
                id,
                text: body.text,
                expected_sequence: body.expected_sequence,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(InvoiceCorrectionBody {
            data: InvoiceCorrectionData::new(response.data),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/corrections/preview",
    operation_id = "fiscal_invoice_correct_preview",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    request_body(
        content = CorrectionPreviewRequestBody,
        description = "Runs every check of the correction letter without saving, signing, or calling SEFAZ"
    ),
    responses(
        (status = 200, description = "The note, the letter in force that this one would replace, the text as it would be sent, and `expected_sequence`, to send with the letter", body = CorrectionPreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The earlier letter has no answer yet (`correction_pending`)", body = ErrorBody),
        (status = 422, description = "The letter's own codes: `invoice_not_correctable`, `invalid` on `text`, `correction_limit_reached`, `fiscal_profile_incomplete`", body = ErrorBody),
        (status = 502, description = "finance or party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn correct_preview(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CorrectionPreviewRequestBody>,
) -> Result<Json<CorrectionPreviewBody>, UseCaseError> {
    let response = usecases
        .preview_correction
        .handle(
            &actor,
            PreviewCorrectionRequest {
                id,
                text: body.text,
            },
        )
        .await?;
    let invoice = &response.invoice;
    Ok(Json(CorrectionPreviewBody {
        data: CorrectionPreviewData {
            invoice_id: invoice.id(),
            environment: response.environment.as_str().to_string(),
            number: invoice.number().to_string(),
            series: invoice.series().map(str::to_string),
            access_key: invoice.access_key().map(|key| key.as_str().to_string()),
            recipient_name: response.recipient_name,
            issued_on: invoice.issued_on(),
            total: invoice.total(),
            in_force: response.in_force.map(InvoiceCorrectionData::new),
            text: response.text,
            expected_sequence: response.expected_sequence,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/corrections/{sequence}/xml",
    operation_id = "fiscal_invoice_correction_download",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The note's id"),
        ("sequence" = i16, Path, description = "The letter's sequence in the note, 1 to 20")
    ),
    responses(
        (status = 200, description = "The registered letter's event XML (`procEventoNFe`), named `<access_key>-cce-<sequence>.xml`", content_type = "application/xml", body = String),
        (status = 400, description = "Malformed id or sequence (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or no registered letter with this sequence (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn correction_xml(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath((id, sequence)): ApiPath<(Uuid, i16)>,
) -> Result<Response, UseCaseError> {
    let file = usecases
        .download_correction
        .handle(&actor, DownloadCorrectionRequest { id, sequence })
        .await?;
    Ok(attachment(&file.file_name, "application/xml", file.data))
}

#[utoipa::path(
    post,
    path = "/invoices/{id}/purge",
    operation_id = "fiscal_invoice_purge",
    tag = "fiscal",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The received note as it was before being deleted for good, removed or not, with its files", body = InvoiceBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An issued note is never deleted (`invoice_issued`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<InvoiceBody>, UseCaseError> {
    let response = usecases
        .purge_invoice
        .handle(&actor, PurgeInvoiceRequest { id })
        .await?;
    Ok(Json(InvoiceBody::new(
        &response.data,
        &InvoiceLabels::default(),
    )))
}

async fn download(
    usecases: FiscalState,
    actor: Actor,
    id: Uuid,
    format: DownloadFormat,
) -> Result<Response, UseCaseError> {
    let State(usecases) = usecases;
    let response = usecases
        .download_invoice
        .handle(&actor, DownloadInvoiceRequest { id, format })
        .await?;
    Ok(attachment(
        &response.file_name,
        &response.data.info.content_type,
        response.data.bytes,
    ))
}

pub(super) fn attachment(file_name: &str, content_type: &str, bytes: Vec<u8>) -> Response {
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{file_name}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    let content_type = HeaderValue::from_str(content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response()
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/xml",
    operation_id = "fiscal_invoice_download",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The note's XML as a file named after its access key: the authorized one (`nfeProc`) of an issued note, or the one uploaded with a received note", content_type = "application/xml", body = String),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or it has no such file yet (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn xml(
    usecases: FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    download(usecases, actor, id, DownloadFormat::Xml).await
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/pdf",
    operation_id = "fiscal_invoice_download_pdf",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The note's PDF as a file named after its access key: the DANFE of an authorized note, or the one uploaded with a received note", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or it has no such file yet (`not_found`)", body = ErrorBody),
        (status = 502, description = "The DANFE could not be rendered (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn pdf(
    usecases: FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    download(usecases, actor, id, DownloadFormat::Pdf).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_body_refuses_the_issue_data_and_tells_an_unlink_from_no_change() {
        assert!(
            serde_json::from_value::<UpdateInvoiceBody>(
                serde_json::json!({ "status": "canceled" })
            )
            .is_err()
        );
        let unlink: UpdateInvoiceBody = serde_json::from_value(serde_json::json!({
            "operation": null,
            "operation_id": null,
            "expected_operation_id": null
        }))
        .unwrap();
        let untouched: UpdateInvoiceBody = serde_json::from_value(serde_json::json!({})).unwrap();

        assert_eq!(unlink.operation, Some(None));
        assert_eq!(unlink.expected_operation_id, Some(None));
        assert_eq!(untouched.operation, None);
        assert_eq!(untouched.expected_operation_id, None);
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDraftPartnerData {
    id: Uuid,
    name: String,
    removed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftAddressData {
    #[schema(required = true)]
    street: Option<String>,
    #[schema(required = true)]
    number: Option<String>,
    #[schema(required = true)]
    complement: Option<String>,
    #[schema(required = true)]
    district: Option<String>,
    #[schema(required = true)]
    city: Option<String>,
    #[schema(required = true, example = "4106902")]
    city_code: Option<String>,
    #[schema(required = true, example = "PR")]
    state: Option<String>,
    #[schema(required = true, example = "80000000")]
    zip: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDraftFieldsData {
    #[schema(required = true, example = "Agropecuária São João Ltda")]
    name: Option<String>,
    #[schema(example = "45723174000110")]
    document: String,
    #[schema(example = json!(["supplier"]))]
    types: Vec<String>,
    #[schema(required = true)]
    state_registration: Option<String>,
    #[schema(required = true)]
    address: Option<DraftAddressData>,
    #[schema(required = true)]
    phone: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDraftData {
    #[schema(required = true)]
    partner: Option<PartnerDraftPartnerData>,
    #[schema(required = true)]
    partner_draft: Option<PartnerDraftFieldsData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDraftBody {
    data: PartnerDraftData,
}

#[utoipa::path(
    get,
    path = "/invoices/{id}/partner-draft",
    operation_id = "fiscal_invoice_partner_draft",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The note's id")),
    responses(
        (status = 200, description = "The note's counterpart: the partner already registered with its document, or a draft for the partner form (from the stored XML, or the typed name and document)", body = PartnerDraftBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, or hidden by the payroll rule (`not_found`)", body = ErrorBody),
        (status = 422, description = "An issued note (`invalid`)", body = ErrorBody),
        (status = 502, description = "party or finance could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn partner_draft(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PartnerDraftBody>, UseCaseError> {
    let response = usecases
        .partner_draft
        .handle(&actor, PartnerDraftRequest { id })
        .await?;
    Ok(Json(PartnerDraftBody {
        data: PartnerDraftData {
            partner: response.partner.map(|partner| PartnerDraftPartnerData {
                id: partner.id,
                name: partner.name,
                removed: partner.removed,
            }),
            partner_draft: response.partner_draft.map(|draft| PartnerDraftFieldsData {
                name: draft.name,
                document: draft.document,
                types: draft.types,
                state_registration: draft.state_registration,
                address: draft.address.map(|address| DraftAddressData {
                    street: address.street,
                    number: address.number,
                    complement: address.complement,
                    district: address.district,
                    city: address.city,
                    city_code: address.city_code,
                    state: address.state,
                    zip: address.zip,
                }),
                phone: draft.phone,
            }),
        },
    }))
}
