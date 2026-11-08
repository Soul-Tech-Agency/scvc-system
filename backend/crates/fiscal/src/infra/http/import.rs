use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use futures_util::StreamExt;
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use tokio::sync::mpsc;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::bad_request;
use crate::application::usecases::import::confirm::{
    ConfirmImportUseCase, ConfirmItem, ConfirmRequest,
};
use crate::application::usecases::import::content::ImportFileContentUseCase;
use crate::application::usecases::import::create::CreateImportUseCase;
use crate::application::usecases::import::discard::DiscardImportUseCase;
use crate::application::usecases::import::get::{GetImportRequest, GetImportUseCase};
use crate::application::usecases::import::list::{ListImportsRequest, ListImportsUseCase};
use crate::application::usecases::import::patch::{
    PatchImportFileRequest, PatchImportFileUseCase, PdfFieldsInput,
};
use crate::application::usecases::import::summary::ImportSummaryUseCase;
use crate::application::usecases::import::upload::{
    UploadAnswer, UploadImportFileUseCase, UploadRequest,
};
use crate::application::usecases::import::view::batch_json;

pub struct ImportUseCases {
    pub create: CreateImportUseCase,
    pub list: ListImportsUseCase,
    pub get: GetImportUseCase,
    pub upload: UploadImportFileUseCase,
    pub patch: PatchImportFileUseCase,
    pub content: ImportFileContentUseCase,
    pub discard: DiscardImportUseCase,
    pub confirm: ConfirmImportUseCase,
    pub summary: ImportSummaryUseCase,
}

pub type ImportState = State<Arc<ImportUseCases>>;

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportBody {
    #[schema(value_type = Object)]
    data: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportListBody {
    #[schema(value_type = Vec<Object>)]
    data: Vec<Value>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportSummaryBody {
    data: ImportSummaryData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportSummaryData {
    #[schema(value_type = Vec<Object>)]
    summary: Vec<Value>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListImportsQuery {
    status: Option<String>,
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GetImportQuery {
    page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ImportPath {
    id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ImportFilePath {
    id: Uuid,
    file_id: Uuid,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PdfFieldsBody {
    access_key: Option<String>,
    number: Option<String>,
    series: Option<String>,
    issuer_document: Option<String>,
    issuer_name: Option<String>,
    recipient_document: Option<String>,
    issued_on: Option<NaiveDate>,
    total: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchImportFileBody {
    fields: PdfFieldsBody,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmItemBody {
    file_id: Uuid,
    #[schema(example = "import")]
    action: String,
    #[serde(default)]
    keep_unverified_signature: bool,
    #[serde(default)]
    restore: bool,
    #[serde(default)]
    upgrade: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmImportBody {
    analysis_sha256: String,
    items: Vec<ConfirmItemBody>,
}

#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct ImportFileForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

pub fn byte_headers(
    content_type: &'static str,
    file_name: &str,
) -> [(header::HeaderName, HeaderValue); 4] {
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{file_name}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    [
        (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
        (header::CONTENT_DISPOSITION, disposition),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        ),
    ]
}

#[utoipa::path(
    post,
    path = "/invoice-imports",
    operation_id = "fiscal_invoice_import_register",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 201, description = "The batch, open for 24 hours, with the upload page", body = ImportBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "`invoice_import_limit`: 3 open batches per member, 10 per company", body = ErrorBody),
    )
)]
pub async fn create(
    State(usecases): ImportState,
    actor: Actor,
) -> Result<(StatusCode, Json<ImportBody>), UseCaseError> {
    let batch = usecases.create.handle(&actor).await?.data;
    let mut data = batch_json(&batch);
    data["upload_path"] = Value::String(format!("/fiscal/importar/{}", batch.id));
    Ok((StatusCode::CREATED, Json(ImportBody { data })))
}

#[utoipa::path(
    get,
    path = "/invoice-imports",
    operation_id = "fiscal_invoice_import_list",
    tag = "fiscal",
    params(ListImportsQuery),
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "The caller's own batches", body = ImportListBody),
        (status = 422, description = "Invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): ImportState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListImportsQuery>,
) -> Result<Json<ImportListBody>, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    let found = usecases
        .list
        .handle(
            &actor,
            ListImportsRequest {
                status: query.status,
                page,
            },
        )
        .await?;
    Ok(Json(ImportListBody {
        data: found.items.iter().map(batch_json).collect(),
        meta: PageMeta::new(&page, found.total),
    }))
}

#[utoipa::path(
    get,
    path = "/invoice-imports/{id}",
    operation_id = "fiscal_invoice_import_get",
    tag = "fiscal",
    params(ImportPath, GetImportQuery),
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "The batch with progress, counts, `analysis_sha256` and one row per file (100 per page)", body = ImportBody),
        (status = 404, description = "Not the caller's batch", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportPath>,
    ApiQuery(query): ApiQuery<GetImportQuery>,
) -> Result<Json<ImportBody>, UseCaseError> {
    let found = usecases
        .get
        .handle(
            &actor,
            GetImportRequest {
                id: path.id,
                page: query.page.unwrap_or(1),
            },
        )
        .await?;
    Ok(Json(ImportBody { data: found.data }))
}

#[utoipa::path(
    post,
    path = "/invoice-imports/{id}/files",
    operation_id = "fiscal_invoice_import_file_upload",
    tag = "fiscal",
    params(
        ImportPath,
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional; the same key and file in the same batch answers the same row"),
    ),
    security(("session" = []), ("integration_key" = [])),
    request_body(content = ImportFileForm, content_type = "multipart/form-data", description = "One `file` part: an NF-e XML (1 MB), a PDF (5 MB) or a .zip (50 MB)"),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not the caller's batch", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 201, description = "The new row (an XML is analysed at once)", body = ImportBody),
        (status = 200, description = "The same bytes were already in the batch: the existing row", body = ImportBody),
        (status = 202, description = "A .zip, being opened", body = ImportBody),
        (status = 409, description = "`invoice_import_in_progress`, or the `Idempotency-Key` header (a UUID) was already used with another file in this batch (`idempotency_key_reused`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `file` (type, size, empty), `invoice_import_limit`, `invoice_import_closed`", body = ErrorBody),
    )
)]
pub async fn upload(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportPath>,
    headers: HeaderMap,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, UseCaseError> {
    crate::application::usecases::import::may_import(&actor)?;
    let Ok(mut multipart) = multipart else {
        return Ok(bad_request());
    };
    let idempotency_key = match headers.get("idempotency-key") {
        None => None,
        Some(value) => match value
            .to_str()
            .ok()
            .and_then(|text| text.parse::<Uuid>().ok())
        {
            Some(key) => Some(key),
            None => return Ok(bad_request()),
        },
    };
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let mut field = loop {
        match multipart.next_field().await {
            Ok(Some(field)) if field.name() == Some("file") => break field,
            Ok(Some(_)) => continue,
            Ok(None) | Err(_) => return Ok(bad_request()),
        }
    };
    let file_name = field.file_name().map(str::to_string);
    let (sender, receiver) = mpsc::channel::<Result<Bytes, UseCaseError>>(4);
    let body = stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|chunk| (chunk, receiver))
    })
    .fuse()
    .boxed();
    let feed = async move {
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    if sender.send(Ok(chunk)).await.is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    let _ = sender
                        .send(Err(crate::application::usecases::invalid(
                            "file",
                            "O envio do arquivo foi interrompido. Tente de novo.",
                        )))
                        .await;
                    break;
                }
            }
        }
    };
    let handle = usecases.upload.handle(
        &actor,
        UploadRequest {
            id: path.id,
            file_name,
            declared_length: declared,
            idempotency_key,
            body,
        },
    );
    let (_, uploaded) = tokio::join!(feed, handle);
    let uploaded = uploaded?;
    let status = match uploaded.answer {
        UploadAnswer::Created => StatusCode::CREATED,
        UploadAnswer::SameBytes => StatusCode::OK,
        UploadAnswer::Expanding => StatusCode::ACCEPTED,
    };
    Ok((
        status,
        Json(ImportBody {
            data: uploaded.data,
        }),
    )
        .into_response())
}

#[utoipa::path(
    patch,
    path = "/invoice-imports/{id}/files/{file_id}",
    operation_id = "fiscal_invoice_import_file_update",
    tag = "fiscal",
    params(ImportFilePath),
    security(("session" = [])),
    request_body = PatchImportFileBody,
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "The PDF row after its key (or its typed fields) was checked", body = ImportBody),
        (status = 404, description = "Not the caller's batch or file", body = ErrorBody),
        (status = 409, description = "`invoice_import_in_progress`", body = ErrorBody),
        (status = 422, description = "`invalid` on `fields.*`, `invoice_import_closed`", body = ErrorBody),
    )
)]
pub async fn patch(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportFilePath>,
    ApiJson(body): ApiJson<PatchImportFileBody>,
) -> Result<Json<ImportBody>, UseCaseError> {
    let fields = body.fields;
    let data = usecases
        .patch
        .handle(
            &actor,
            PatchImportFileRequest {
                id: path.id,
                file_id: path.file_id,
                fields: PdfFieldsInput {
                    access_key: fields.access_key,
                    number: fields.number,
                    series: fields.series,
                    issuer_document: fields.issuer_document,
                    issuer_name: fields.issuer_name,
                    recipient_document: fields.recipient_document,
                    issued_on: fields.issued_on,
                    total: fields.total,
                },
            },
        )
        .await?;
    Ok(Json(ImportBody { data }))
}

#[utoipa::path(
    get,
    path = "/invoice-imports/{id}/files/{file_id}/content",
    operation_id = "fiscal_invoice_import_file_content",
    tag = "fiscal",
    params(ImportFilePath),
    security(("session" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "The staged XML or PDF, as an attachment"),
        (status = 404, description = "Not the caller's batch or file, or no longer kept", body = ErrorBody),
    )
)]
pub async fn content(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportFilePath>,
) -> Result<Response, UseCaseError> {
    let file = usecases
        .content
        .handle(&actor, path.id, path.file_id)
        .await?;
    Ok((byte_headers(file.content_type, &file.file_name), file.bytes).into_response())
}

#[utoipa::path(
    delete,
    path = "/invoice-imports/{id}",
    operation_id = "fiscal_invoice_import_discard",
    tag = "fiscal",
    params(ImportPath),
    security(("session" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 204, description = "Discarded (also when it already was)"),
        (status = 404, description = "Not the caller's batch", body = ErrorBody),
        (status = 409, description = "`invoice_import_in_progress`", body = ErrorBody),
        (status = 422, description = "`invoice_import_closed` (confirmed or expired)", body = ErrorBody),
    )
)]
pub async fn discard(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportPath>,
) -> Result<StatusCode, UseCaseError> {
    usecases.discard.batch(&actor, path.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/invoice-imports/{id}/files/{file_id}",
    operation_id = "fiscal_invoice_import_file_discard",
    tag = "fiscal",
    params(ImportFilePath),
    security(("session" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 204, description = "The row left the batch (also when it already had)"),
        (status = 404, description = "Not the caller's batch or file", body = ErrorBody),
        (status = 409, description = "`invoice_import_in_progress`, or `invoice_import_changed` after one retry", body = ErrorBody),
        (status = 422, description = "`invoice_import_closed`", body = ErrorBody),
    )
)]
pub async fn discard_file(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportFilePath>,
) -> Result<StatusCode, UseCaseError> {
    usecases.discard.file(&actor, path.id, path.file_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/invoice-imports/{id}/confirm",
    operation_id = "fiscal_invoice_import_confirm",
    tag = "fiscal",
    params(ImportPath),
    security(("session" = []), ("integration_key" = [])),
    request_body = ConfirmImportBody,
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "The final row of every file", body = ImportSummaryBody),
        (status = 404, description = "Not the caller's batch", body = ErrorBody),
        (status = 409, description = "`invoice_import_changed` (the rows changed since `analysis_sha256`), `invoice_import_in_progress`", body = ErrorBody),
        (status = 422, description = "`invalid` on `items`, `invoice_import_closed`", body = ErrorBody),
    )
)]
pub async fn confirm(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportPath>,
    ApiJson(body): ApiJson<ConfirmImportBody>,
) -> Result<Json<ImportSummaryBody>, UseCaseError> {
    let confirmed = usecases
        .confirm
        .handle(
            &actor,
            ConfirmRequest {
                id: path.id,
                analysis_sha256: body.analysis_sha256,
                items: body
                    .items
                    .into_iter()
                    .map(|item| ConfirmItem {
                        file_id: item.file_id,
                        action: item.action,
                        keep_unverified_signature: item.keep_unverified_signature,
                        restore: item.restore,
                        upgrade: item.upgrade,
                    })
                    .collect(),
            },
        )
        .await?;
    Ok(Json(ImportSummaryBody {
        data: ImportSummaryData {
            summary: confirmed.summary,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/invoice-imports/{id}/summary.csv",
    operation_id = "fiscal_invoice_import_summary",
    tag = "fiscal",
    params(ImportPath),
    security(("session" = [])),
    responses(
        (status = 400, description = "A malformed request", body = ErrorBody),
        (status = 401, description = "No session", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` or `invoice_import:create` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "An unexpected error", body = ErrorBody),
        (status = 200, description = "One line per file, in CSV", content_type = "text/csv"),
        (status = 404, description = "Not the caller's batch", body = ErrorBody),
    )
)]
pub async fn summary(
    State(usecases): ImportState,
    actor: Actor,
    ApiPath(path): ApiPath<ImportPath>,
) -> Result<Response, UseCaseError> {
    let (name, bytes) = usecases.summary.handle(&actor, path.id).await?;
    Ok((byte_headers("text/csv; charset=utf-8", &name), bytes).into_response())
}
