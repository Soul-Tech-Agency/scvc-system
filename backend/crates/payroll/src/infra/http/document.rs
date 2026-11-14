#![allow(clippy::result_large_err)]

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::Multipart;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use super::common::read_form;
use super::run::RunDocumentData;
use crate::application::usecases::document::attach::AttachRunDocumentRequest;
use crate::application::usecases::document::detach::DetachRunDocumentRequest;
use crate::application::usecases::document::get_file::GetDocumentFileRequest;
use crate::application::usecases::{PAYROLL_CREATE, require_write};

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct AttachDocumentForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    #[schema(value_type = Option<String>, format = Date, example = "2026-10-31")]
    document_date: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunDocumentBody {
    data: RunDocumentData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct DocumentPath {
    id: Uuid,
    document_id: Uuid,
}

#[utoipa::path(
    post,
    path = "/payroll/runs/{id}/documents",
    operation_id = "payroll_run_document_attach",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body(content = AttachDocumentForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "The accountant's PDF, stored and attached to the run (kept 5 years)", body = RunDocumentBody),
        (status = 400, description = "Malformed form (`bad_request`)", body = ErrorBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run in the company (`not_found`)", body = ErrorBody),
        (status = 413, description = "Over the upload limit (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "Not a PDF, empty or over 20 MB (`invalid`, field `file`)", body = ErrorBody),
    )
)]
pub async fn attach(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    multipart: Multipart,
) -> Result<Response, Response> {
    // Checked before the body is read, so no PDF is buffered for a caller who gets 403
    // (QA Security PA-1, L-2); the use case checks again.
    require_write(&actor, PAYROLL_CREATE).map_err(IntoResponse::into_response)?;
    let form = read_form(multipart, &["document_date"]).await?;
    let document_date = form
        .fields
        .get("document_date")
        .map(|value| {
            value.trim().parse::<NaiveDate>().map_err(|_| {
                UseCaseError::from(DomainError::Invalid {
                    field: "document_date",
                    message: "Data do documento inválida.".to_string(),
                })
                .into_response()
            })
        })
        .transpose()?;
    let response = usecases
        .attach_document
        .handle(
            &actor,
            AttachRunDocumentRequest {
                run_id: path.id,
                document_date,
                bytes: form.file,
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    let (link, document) = &response.data;
    Ok((
        StatusCode::CREATED,
        Json(RunDocumentBody {
            data: RunDocumentData::new(link, document),
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/payroll/runs/{id}/documents/{document_id}",
    operation_id = "payroll_run_document_detach",
    tag = "payroll",
    security(("session" = [])),
    params(DocumentPath),
    responses(
        (status = 204, description = "Detached; the file stays until its retention date and cannot be attached again"),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The document isn't attached to the run (`not_found`)", body = ErrorBody),
    )
)]
pub async fn detach(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<DocumentPath>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .detach_document
        .handle(
            &actor,
            DetachRunDocumentRequest {
                run_id: path.id,
                document_id: path.document_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/payroll/documents/{id}/file",
    operation_id = "payroll_document_file",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    responses(
        (status = 200, description = "The stored file", content_type = "application/octet-stream"),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such document in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Deleted after its retention (`document_purged`)", body = ErrorBody),
    )
)]
pub async fn file(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .get_document_file
        .handle(&actor, GetDocumentFileRequest { id: path.id })
        .await?;
    let mut reply = Response::new(Body::from_stream(response.file.body));
    let headers = reply.headers_mut();
    if let Ok(value) = HeaderValue::from_str(response.data.media_type()) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment"),
    );
    if let Some(size) = response.file.size_bytes {
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    }
    Ok(reply)
}
