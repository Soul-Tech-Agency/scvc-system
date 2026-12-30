use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use super::encontro::EncontroPurpose;
use crate::application::repositories::traits::settlement_repository::{
    EncontroFilter, EncontroLineSide, EncontroStatus, PayableAuthor,
};
use crate::application::usecases::encontro_list::{ListEncontrosUseCase, NamedEncontro};
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PayableAuthorParam {
    Same,
    Different,
    Unknown,
    System,
    Integration,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EncontroStatusParam {
    Live,
    Reversed,
    All,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EncontroListQuery {
    #[param(inline)]
    purpose: EncontroPurpose,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    partner_id: Option<Uuid>,
    /// Who recorded the encontro
    created_by: Option<Uuid>,
    /// Who entered the payable
    payable_created_by: Option<Uuid>,
    /// The payable's author against who recorded the encontro
    #[param(inline)]
    payable_author: Option<PayableAuthorParam>,
    /// Default `all`
    #[param(inline)]
    status: Option<EncontroStatusParam>,
    /// Ignored by the CSV
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    /// Ignored by the CSV
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

impl EncontroListQuery {
    fn filter(&self) -> Result<EncontroFilter, UseCaseError> {
        let EncontroPurpose::Encontro = self.purpose;
        Ok(EncontroFilter {
            period: DatePeriod::new(self.from, self.to)?,
            partner_id: self.partner_id,
            created_by: self.created_by,
            payable_created_by: self.payable_created_by,
            payable_author: self.payable_author.map(|author| match author {
                PayableAuthorParam::Same => PayableAuthor::Same,
                PayableAuthorParam::Different => PayableAuthor::Different,
                PayableAuthorParam::Unknown => PayableAuthor::Unknown,
                PayableAuthorParam::System => PayableAuthor::System,
                PayableAuthorParam::Integration => PayableAuthor::Integration,
            }),
            status: match self.status {
                Some(EncontroStatusParam::Live) => EncontroStatus::Live,
                Some(EncontroStatusParam::Reversed) => EncontroStatus::Reversed,
                Some(EncontroStatusParam::All) | None => EncontroStatus::All,
            },
            hide_payroll: true,
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroListSideData {
    title_id: Uuid,
    description: String,
    installment_number: i16,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroListReversalData {
    #[schema(required = true)]
    by_name: Option<String>,
    at: DateTime<Utc>,
    #[schema(required = true)]
    reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroListItemData {
    offset_id: Uuid,
    settled_on: NaiveDate,
    amount: i64,
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true)]
    partner_name: Option<String>,
    payable: EncontroListSideData,
    receivable: EncontroListSideData,
    #[schema(required = true)]
    created_by: Option<Uuid>,
    #[schema(required = true)]
    created_by_name: Option<String>,
    created_at: DateTime<Utc>,
    /// The member who entered the payable, or asked the assistant to
    #[schema(required = true)]
    payable_created_by: Option<Uuid>,
    /// `user`, `assistant`, `system`, `integration`, or `unknown`
    payable_created_by_kind: String,
    #[schema(required = true)]
    payable_created_by_name: Option<String>,
    payable_created_at: DateTime<Utc>,
    #[schema(required = true)]
    reversed: Option<EncontroListReversalData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroListBody {
    data: Vec<EncontroListItemData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroAuthorData {
    id: Uuid,
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EncontroAuthorListBody {
    data: Vec<EncontroAuthorData>,
}

fn side(side: EncontroLineSide) -> EncontroListSideData {
    EncontroListSideData {
        title_id: side.title_id,
        description: side.description,
        installment_number: side.installment_number,
    }
}

impl From<NamedEncontro> for EncontroListItemData {
    fn from(named: NamedEncontro) -> Self {
        let line = named.line;
        Self {
            offset_id: line.offset_id,
            settled_on: line.settled_on,
            amount: line.amount,
            reason: line.reason,
            partner_id: line.partner_id,
            partner_name: named.partner_name,
            payable: side(line.payable),
            receivable: side(line.receivable),
            created_by: line.created_by,
            created_by_name: named.created_by_name,
            created_at: line.created_at,
            payable_created_by: line.payable_created_by,
            payable_created_by_kind: line
                .payable_created_by_kind
                .unwrap_or_else(|| "unknown".to_string()),
            payable_created_by_name: named.payable_created_by_name,
            payable_created_at: line.payable_created_at,
            reversed: line.reversed_at.map(|at| EncontroListReversalData {
                by_name: named.reversed_by_name,
                at,
                reason: line.reversal_reason,
            }),
        }
    }
}

#[utoipa::path(
    get,
    path = "/offsets",
    operation_id = "finance_offset_list",
    tag = "finance",
    security(("session" = [])),
    params(EncontroListQuery),
    responses(
        (status = 200, description = "The encontros de contas, newest first; payroll titles only for who has `payroll:read`", body = EncontroListBody),
        (status = 400, description = "Malformed parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` or `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid period or page (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<EncontroListQuery>,
) -> Result<Json<EncontroListBody>, UseCaseError> {
    let request = PageRequest::new(query.page, query.per_page)?;
    let found = ListEncontrosUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, query.filter()?, &request)
        .await?;
    Ok(Json(EncontroListBody {
        meta: PageMeta::new(&request, found.total),
        data: found
            .items
            .into_iter()
            .map(EncontroListItemData::from)
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/offsets/export.csv",
    operation_id = "finance_offset_list_export",
    tag = "finance",
    security(("session" = [])),
    params(EncontroListQuery),
    responses(
        (status = 200, description = "The same list as a CSV file, cut at 10,000 lines with a last line `truncado`", body = String, content_type = "text/csv"),
        (status = 400, description = "Malformed parameter (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` or `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid period (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn export(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<EncontroListQuery>,
) -> Result<Response, UseCaseError> {
    let bytes = ListEncontrosUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .export(&actor, query.filter()?)
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"encontros.csv\"",
            ),
        ],
        bytes,
    )
        .into_response())
}

#[utoipa::path(
    get,
    path = "/offsets/encontro-authors",
    operation_id = "finance_offset_encontro_author_list",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Who recorded an encontro or entered its payable, by name; one the company no longer resolves is left out", body = EncontroAuthorListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` or `title:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn authors(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<EncontroAuthorListBody>, UseCaseError> {
    let authors = ListEncontrosUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .authors(&actor)
        .await?;
    Ok(Json(EncontroAuthorListBody {
        data: authors
            .into_iter()
            .map(|(id, name)| EncontroAuthorData { id, name })
            .collect(),
    }))
}
