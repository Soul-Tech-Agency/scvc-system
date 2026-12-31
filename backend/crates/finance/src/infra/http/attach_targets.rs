//! `GET /attach-targets` (ADR 0023 Decision 3): the targets of an attach link in one read.
use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::attach_target::{
    AttachTarget, AttachTargets, AttachTargetsRequest, ListAttachTargetsUseCase, TargetLabelData,
};
use crate::enterprise::entities::document::LIMIT_PER_TARGET;
use crate::infra::database::repositories;

pub fn attach_targets_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    app_url: Option<String>,
) -> Router {
    let usecase = ListAttachTargetsUseCase::new(repositories(&pool), partners, app_url);
    Router::new()
        .route("/attach-targets", get(list))
        .with_state(Arc::new(usecase))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AttachTargetsQuery {
    /// `title`, `settlement` or `contract`
    #[param(example = "settlement")]
    target: Option<String>,
    /// 1 to 50 UUIDs separated by commas (exactly 1 for `contract`); duplicates are dropped and the order kept
    ids: Option<String>,
    /// A suggested document type, echoed into `attach_url` only when every `ok` target accepts it; refused for `contract`
    #[serde(rename = "type")]
    #[param(rename = "type", example = "comprovante")]
    doc_type: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleLabelData {
    #[schema(example = "receivable")]
    kind: String,
    description: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "TX")]
    partner_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementLabelData {
    /// Cents: amount + interest - discount
    #[schema(example = 5_000_000)]
    net: i64,
    settled_on: NaiveDate,
    installment_number: i16,
    title_id: Uuid,
    #[schema(example = "receivable")]
    title_kind: String,
    title_description: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "TX")]
    partner_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractLabelData {
    #[schema(example = "sale")]
    kind: String,
    #[schema(required = true, example = "004/2026")]
    number: Option<String>,
    /// `open` or `closed`
    #[schema(example = "open")]
    status: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Agro Comércio")]
    partner_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum AttachLabelData {
    Title(TitleLabelData),
    Settlement(SettlementLabelData),
    Contract(ContractLabelData),
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachTargetData {
    id: Uuid,
    /// `ok`, `not_found`, `reversed` or `full`
    #[schema(example = "ok")]
    state: String,
    /// The API's own text for `reversed` and `full`; `null` otherwise
    #[schema(required = true)]
    message: Option<String>,
    /// Settlements only: `kind = offset`
    #[schema(required = true)]
    offset: Option<bool>,
    /// Live documents (account, settlement) or attachments not removed (contract); `null` for `not_found`, or when the account holds a Folha-restricted document and the caller lacks Folha
    #[schema(required = true)]
    documents_count: Option<i64>,
    #[schema(example = 10)]
    limit: i64,
    partner_ids: Vec<Uuid>,
    #[schema(required = true)]
    label: Option<AttachLabelData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachTargetsData {
    #[schema(example = "settlement")]
    target: String,
    /// The `doc_type`s every `ok` target accepts; `[]` for a contract
    types: Vec<String>,
    /// The `/anexar` link, only when every target is `ok`
    #[schema(required = true)]
    attach_url: Option<String>,
    targets: Vec<AttachTargetData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachTargetsBody {
    data: AttachTargetsData,
}

fn label_of(label: TargetLabelData) -> AttachLabelData {
    match label {
        TargetLabelData::Title {
            kind,
            description,
            partner_id,
            partner_name,
        } => AttachLabelData::Title(TitleLabelData {
            kind,
            description,
            partner_id,
            partner_name,
        }),
        TargetLabelData::Settlement {
            net,
            settled_on,
            installment_number,
            title_id,
            title_kind,
            title_description,
            partner_id,
            partner_name,
        } => AttachLabelData::Settlement(SettlementLabelData {
            net,
            settled_on,
            installment_number,
            title_id,
            title_kind,
            title_description,
            partner_id,
            partner_name,
        }),
        TargetLabelData::Contract {
            kind,
            number,
            status,
            partner_id,
            partner_name,
        } => AttachLabelData::Contract(ContractLabelData {
            kind,
            number,
            status: status.to_string(),
            partner_id,
            partner_name,
        }),
    }
}

fn target_of(target: AttachTarget) -> AttachTargetData {
    AttachTargetData {
        id: target.id,
        state: target.state.as_str().to_string(),
        message: target.message,
        offset: target.offset,
        documents_count: target.documents_count,
        limit: LIMIT_PER_TARGET,
        partner_ids: target.partner_ids,
        label: target.label.map(label_of),
    }
}

fn body_of(answer: AttachTargets) -> AttachTargetsBody {
    AttachTargetsBody {
        data: AttachTargetsData {
            target: answer.kind.as_str().to_string(),
            types: answer
                .types
                .iter()
                .map(|doc_type| doc_type.as_str().to_string())
                .collect(),
            attach_url: answer.attach_url,
            targets: answer.targets.into_iter().map(target_of).collect(),
        },
    }
}

#[utoipa::path(
    get,
    path = "/attach-targets",
    operation_id = "finance_attach_target_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(AttachTargetsQuery),
    responses(
        (status = 200, description = "One entry per target, in the order of `ids` after duplicates are dropped. Another company's, removed or (without Folha) payroll targets answer `not_found`. Read-only: no lock, no audit", body = AttachTargetsBody),
        (status = 400, description = "Malformed query string or no active company (`bad_request`, `company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller lacks the attach right for the kind (`forbidden`): `settlement:create` or `title:update` for titles, `settlement:create` for settlements, `contract:update` for contracts, checked before any target is looked up. The message names the kind (\"nesta conta\", \"nesta baixa\", \"neste contrato\") and is the same for existing, missing and foreign ids", body = ErrorBody),
        (status = 422, description = "`target`, `ids` or `type` missing or invalid (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecase): State<Arc<ListAttachTargetsUseCase>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<AttachTargetsQuery>,
) -> Result<Json<AttachTargetsBody>, UseCaseError> {
    let request = AttachTargetsRequest::parse(
        query.target.as_deref(),
        query.ids.as_deref(),
        query.doc_type.as_deref(),
    )?;
    Ok(Json(body_of(usecase.handle(&actor, request).await?)))
}
