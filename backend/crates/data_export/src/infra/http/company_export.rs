use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Caller, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{DataExportState, PageQuery};
use crate::application::usecases::company_export::download::DownloadCompanyExportRequest;
use crate::application::usecases::company_export::list::ListCompanyExportsRequest;
use crate::enterprise::entities::company_export::CompanyExport;
use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
use crate::enterprise::value_objects::company_export::refusal::Refusal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompanyExportStatus {
    Building,
    Ready,
    Expired,
}

impl From<ExportStatus> for CompanyExportStatus {
    fn from(status: ExportStatus) -> Self {
        match status {
            ExportStatus::Building => CompanyExportStatus::Building,
            ExportStatus::Ready => CompanyExportStatus::Ready,
            ExportStatus::Expired => CompanyExportStatus::Expired,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyExportData {
    id: Uuid,
    #[schema(example = "Fazenda Santa Rita")]
    company_name: String,
    status: CompanyExportStatus,
    #[schema(example = 1_048_576)]
    size_bytes: Option<i64>,
    ready_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    /// Why the file is not going to be built, in pt-BR, to show as it is; `null` otherwise
    refusal: Option<&'static str>,
}

impl From<&CompanyExport> for CompanyExportData {
    fn from(export: &CompanyExport) -> Self {
        Self {
            id: export.id(),
            company_name: export.company_name().to_string(),
            status: export.status().into(),
            size_bytes: export.file().map(|file| file.size_bytes()),
            ready_at: export.ready_at(),
            expires_at: export.expires_at(),
            refusal: export.refusal().map(Refusal::message),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyExportListBody {
    data: Vec<CompanyExportData>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/company-exports",
    operation_id = "data_export_company_export_list",
    tag = "data_export",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "The exports of the purged companies the user owned when the purge was requested, newest first: `building` while the .zip is being built, or with `refusal` when it is not going to be, `ready` while it can be downloaded (`size_bytes`, `ready_at`, and `expires_at`, 30 days later), and `expired` from `expires_at` on, even before its file is deleted, with `ready_at` and `expires_at` but no `size_bytes`", body = CompanyExportListBody),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): DataExportState,
    caller: Caller,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<CompanyExportListBody>, UseCaseError> {
    let response = usecases
        .list_company_exports
        .handle(
            &caller,
            ListCompanyExportsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(CompanyExportListBody {
        data: response.data.iter().map(CompanyExportData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/company-exports/{id}/download",
    operation_id = "data_export_company_export_download",
    tag = "data_export",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The export's id")),
    responses(
        (status = 200, description = "The .zip, streamed from the storage, as an attachment named `<company name>-<document>-<yyyy-mm-dd>.zip`", content_type = "application/zip", body = Vec<u8>,
            headers(
                ("Content-Disposition" = String, description = "`attachment; filename=\"<name>.zip\"`"),
                ("Cache-Control" = String, description = "`no-store`"),
            )),
        (status = 400, description = "Malformed id (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such export the user can download, or it is not ready, or its 30 days have passed (`not_found`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn download(
    State(usecases): DataExportState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .download_company_export
        .handle(&caller, DownloadCompanyExportRequest { id })
        .await?;
    let downloaded = response.data;
    let disposition = downloaded
        .export
        .file()
        .and_then(|file| {
            HeaderValue::from_str(&format!("attachment; filename=\"{}\"", file.name())).ok()
        })
        .unwrap_or_else(|| HeaderValue::from_static("attachment"));

    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    headers.insert(CONTENT_DISPOSITION, disposition);
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(size_bytes) = downloaded.content.size_bytes {
        headers.insert(CONTENT_LENGTH, HeaderValue::from(size_bytes));
    }

    Ok((headers, Body::from_stream(downloaded.content.body)).into_response())
}
