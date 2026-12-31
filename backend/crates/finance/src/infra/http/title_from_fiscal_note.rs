//! "Criar conta a pagar/receber a partir das duplicatas" over HTTP (ADR 0018 Decision 9).
//! Its own router, as the documents', because it needs the `FiscalNoteReader` that `app` wires
//! in slice S5.
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use super::ActiveCompanyHeader;
use super::title::TitleDetailData;
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::purchase_request_directory::PurchaseRequestDirectory;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::queries::operation::OperationKind;
use crate::application::usecases::Ports;
use crate::application::usecases::title::from_fiscal_note::{
    CreateTitleFromFiscalNoteRequest, CreateTitleFromFiscalNoteUseCase, ExistingTitle,
    FromNoteDeps, Registered, TitleDraftFromFiscalNoteUseCase, TitleDraftRequest,
};
use crate::enterprise::value_objects::calendar::today;
use crate::infra::database::fiscal_note_titles::PgFiscalNoteTitles;
use crate::infra::database::repositories;

type NoteTitlesState = State<Arc<FromNoteDeps>>;

#[allow(clippy::too_many_arguments)]
pub fn fiscal_note_titles_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    notes: Arc<dyn FiscalNoteReader>,
) -> Router {
    let deps = FromNoteDeps {
        repositories: repositories(&pool),
        ports: Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
        notes,
        titles: Arc::new(PgFiscalNoteTitles::new(pool)),
    };
    Router::new()
        .route("/fiscal-notes/{invoice_id}/title-draft", get(title_draft))
        .route("/titles/from-fiscal-note", post(create))
        .with_state(Arc::new(deps))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftPartnerData {
    id: Uuid,
    #[schema(required = true, example = "Posto Estrada")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftInstallmentData {
    #[schema(example = 1)]
    number: i16,
    #[schema(example = "2026-12-10")]
    due_on: NaiveDate,
    #[schema(example = 150_000)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftPastDueData {
    /// Installments due before today (an old note)
    #[schema(example = 2)]
    count: usize,
}

/// A purchase, sale, input purchase, freight or account the note's partner already has
#[derive(Debug, Serialize, ToSchema)]
pub struct DraftRegisteredData {
    /// `purchase`, `sale`, `input_purchase`, `freight`, or `title` for an account typed by hand
    #[schema(example = "purchase")]
    kind: String,
    /// `null` without the permission to read its kind
    #[schema(required = true)]
    id: Option<Uuid>,
    /// `null` without the permission to read its kind
    #[schema(required = true, example = "Compra de 10/12/2026")]
    label: Option<String>,
    #[schema(example = "2026-12-10")]
    date: NaiveDate,
    #[schema(example = 300_000)]
    amount: i64,
}

impl DraftRegisteredData {
    fn of(found: &Registered) -> Self {
        Self {
            kind: match found.kind {
                OperationKind::Purchase => "purchase",
                OperationKind::Sale => "sale",
                OperationKind::InputPurchase => "input_purchase",
                OperationKind::Freight => "freight",
                OperationKind::Title => "title",
            }
            .to_string(),
            id: found.id,
            label: found.label.clone(),
            date: found.date,
            amount: found.amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftWarningsData {
    /// The installments' sum differs from the note's total
    total_differs: bool,
    /// `null` when no installment is past due
    #[schema(required = true)]
    past_due: Option<DraftPastDueData>,
    /// Registered with the same partner for the note's amount, up to 30 days from its date: maybe
    /// the same bill, so creating the account needs `confirm_duplicate`
    registered: Vec<DraftRegisteredData>,
    /// The bill of a producer: the account comes out without the Funrural
    from_producer: bool,
    /// The kept file can't be read any more, so nothing says whether this is an entry note:
    /// creating the account needs `confirm_duplicate`
    file_unread: bool,
}

/// The title already made from the note: `{ id, kind, description }`, or `{ hidden: true }`
/// without `title:read` (or a payroll title without `payroll:read`).
#[derive(Debug, Serialize, ToSchema)]
pub struct ExistingTitleData {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "payable")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
}

impl ExistingTitleData {
    fn of(existing: &ExistingTitle) -> Self {
        match existing {
            ExistingTitle::Visible {
                id,
                kind,
                description,
            } => Self {
                id: Some(*id),
                kind: Some(kind.as_str().to_string()),
                description: Some(description.clone()),
                hidden: None,
            },
            ExistingTitle::Hidden => Self {
                id: None,
                kind: None,
                description: None,
                hidden: Some(true),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleDraftData {
    invoice_id: Uuid,
    /// `payable` when the company is the note's recipient, `receivable` when its issuer
    #[schema(example = "payable")]
    kind: String,
    /// The note's partner; `null` with `partner_missing`
    #[schema(required = true)]
    partner: Option<DraftPartnerData>,
    /// No partner of the company has the note's document: register it first
    partner_missing: bool,
    /// The duplicatas, by due date, numbered 1..n
    installments: Vec<DraftInstallmentData>,
    #[schema(example = 300_000)]
    total: i64,
    #[schema(example = 300_000)]
    note_total: i64,
    /// The default description, "NF-e {número} – {parceiro}"
    #[schema(example = "NF-e 1234 – Posto Estrada")]
    description: String,
    /// The note's mark next to the installments: `verified`, `signature_not_verified`
    /// ("Assinatura não verificada"), or `without_xml` ("Sem XML")
    #[schema(example = "verified")]
    note_mark: String,
    warnings: DraftWarningsData,
    #[schema(required = true)]
    existing_title: Option<ExistingTitleData>,
    /// Sent back by the confirm; a different draft answers 409 `fiscal_note_draft_changed`
    draft_sha256: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleDraftBody {
    data: TitleDraftData,
}

#[utoipa::path(
    get,
    path = "/fiscal-notes/{invoice_id}/title-draft",
    operation_id = "finance_fiscal_note_title_draft",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("invoice_id" = Uuid, Path, description = "The fiscal note's id")),
    responses(
        (status = 200, description = "The preview of the title the note's duplicatas would make; nothing is created", body = TitleDraftBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner and missing `title:create` or `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, removed, or hidden by the payroll rule (`not_found`)", body = ErrorBody),
        (status = 422, description = "The note has no duplicatas (`fiscal_note_without_duplicatas`), is an entry note, its issuer's purchase (`fiscal_note_is_entry`), is one of a sale for future delivery, by the CFOP of its items (`fiscal_note_future_delivery`), is linked to a purchase, sale, input purchase or freight that makes its own title (`invoice_operation_has_title`), or to a manual account (`invoice_linked_to_title`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The fiscal module did not answer (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn title_draft(
    State(deps): NoteTitlesState,
    actor: Actor,
    ApiPath(invoice_id): ApiPath<Uuid>,
) -> Result<Json<TitleDraftBody>, UseCaseError> {
    let response = TitleDraftFromFiscalNoteUseCase::new((*deps).clone())
        .handle(
            &actor,
            TitleDraftRequest {
                invoice_id,
                today: today(),
            },
        )
        .await?;
    let draft = &response.draft;
    Ok(Json(TitleDraftBody {
        data: TitleDraftData {
            invoice_id: draft.invoice_id,
            kind: draft.kind.as_str().to_string(),
            partner: draft.partner_id.map(|id| DraftPartnerData {
                id,
                name: response.partner_name.clone(),
            }),
            partner_missing: draft.partner_id.is_none(),
            installments: draft
                .installments
                .iter()
                .map(|installment| DraftInstallmentData {
                    number: installment.number,
                    due_on: installment.due_on,
                    amount: installment.amount,
                })
                .collect(),
            total: draft.total,
            note_total: draft.note_total,
            description: response.description.clone(),
            note_mark: draft.mark.as_str().to_string(),
            warnings: DraftWarningsData {
                total_differs: draft.total_differs(),
                past_due: (response.past_due > 0).then_some(DraftPastDueData {
                    count: response.past_due,
                }),
                registered: response
                    .registered
                    .iter()
                    .map(DraftRegisteredData::of)
                    .collect(),
                from_producer: response.from_producer,
                file_unread: response.file_unread,
            },
            existing_title: response.existing_title.as_ref().map(ExistingTitleData::of),
            draft_sha256: response.draft_sha256.clone(),
        },
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTitleFromFiscalNoteBody {
    invoice_id: Uuid,
    /// An expense category for a payable, an income one for a receivable
    category_id: Uuid,
    /// Defaults to "NF-e {número} – {parceiro}"
    #[schema(example = "NF-e 1234 – Posto Estrada")]
    description: Option<String>,
    /// The `draft_sha256` of the preview the member confirmed
    draft_sha256: String,
    /// `true`: the person saw what `possible_duplicate_title` or `fiscal_note_unread` warns about
    /// and saves anyway
    #[serde(default)]
    confirm_duplicate: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleFromFiscalNoteBody {
    /// `false`: the note had a title already, answered instead of a second one
    created: bool,
    /// The title; `null` only when it already existed and the caller may not see it (no
    /// `title:read`, or a payroll title without `payroll:read`)
    #[schema(required = true)]
    data: Option<TitleDetailData>,
}

#[utoipa::path(
    post,
    path = "/titles/from-fiscal-note",
    operation_id = "finance_title_from_fiscal_note",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = CreateTitleFromFiscalNoteBody,
    responses(
        (status = 201, description = "The manual title made from the note's duplicatas (`created: true`), one installment per duplicata, numbered by due date", body = TitleFromFiscalNoteBody),
        (status = 200, description = "The note already had a live title: that title, `created: false`; never a second one", body = TitleFromFiscalNoteBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner and missing `title:create` or `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such note in the company, removed, or hidden by the payroll rule, or the category or the partner doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The draft changed since the preview (`fiscal_note_draft_changed`), `confirm_duplicate` was not sent and a live title looks the same (`possible_duplicate_title`, with `duplicates`), something is already registered with the note's amount (`possible_duplicate_title`) or the note's kept file can't be read (`fiscal_note_unread`), or the category was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "No partner with the note's document (`partner_missing`), no duplicatas (`fiscal_note_without_duplicatas`), an entry note, its issuer's purchase (`fiscal_note_is_entry`), one of a sale for future delivery (`fiscal_note_future_delivery`), linked to an operation that makes its own title (`invoice_operation_has_title`) or to a manual account (`invoice_linked_to_title`), an income category on a payable or an expense one on a receivable (`category_kind_mismatch`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The fiscal module did not answer (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn create(
    State(deps): NoteTitlesState,
    actor: Actor,
    ApiJson(body): ApiJson<CreateTitleFromFiscalNoteBody>,
) -> Result<(StatusCode, Json<TitleFromFiscalNoteBody>), UseCaseError> {
    let response = CreateTitleFromFiscalNoteUseCase::new((*deps).clone())
        .handle(
            &actor,
            CreateTitleFromFiscalNoteRequest {
                invoice_id: body.invoice_id,
                category_id: body.category_id,
                description: body.description,
                draft_sha256: body.draft_sha256,
                confirm_duplicate: body.confirm_duplicate,
            },
        )
        .await?;
    Ok((
        if response.created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(TitleFromFiscalNoteBody {
            created: response.created,
            data: response
                .data
                .as_ref()
                .map(|view| TitleDetailData::new(view, &response.labels)),
        }),
    ))
}

#[derive(OpenApi)]
#[openapi(
    paths(title_draft, create),
    components(schemas(
        TitleDraftBody,
        TitleDraftData,
        DraftPartnerData,
        DraftInstallmentData,
        DraftWarningsData,
        DraftPastDueData,
        DraftRegisteredData,
        ExistingTitleData,
        CreateTitleFromFiscalNoteBody,
        TitleFromFiscalNoteBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "finance", description = "A payable or receivable made from a fiscal note's duplicatas"))
)]
pub struct FiscalNoteTitlesApiDoc;
