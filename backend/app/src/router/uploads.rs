use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRequest, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::storage::{StagedRefusal, UploadPrecheck, UploadPurpose};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::gateways::staged_uploads::{
    BYTES_IN_FLIGHT, LiveUpload, NewUpload, OpenedUpload, PART_SIZE, PgStagedUploads, UploadOwner,
    UploadPart, UploadSession, other_content,
};
use crate::middleware::company_kind::ActiveCompanyKind;

const OPEN_BODY_LIMIT: usize = 16 * 1024;
const PART_DIGEST: &str = "part-sha256";
const INVALID_PART: &str = "Não foi possível enviar o arquivo. Selecione o arquivo de novo.";
const DAMAGED_PART: &str = "A parte do arquivo chegou com erro. Envie de novo.";

/// The checks of each purpose's target route, by the module that serves it. A purpose without
/// one is refused as an unknown purpose.
pub type UploadPrechecks = HashMap<UploadPurpose, Arc<dyn UploadPrecheck>>;

#[derive(Clone)]
pub struct Uploads {
    staged: PgStagedUploads,
    prechecks: Arc<UploadPrechecks>,
}

pub fn router(staged: PgStagedUploads, prechecks: UploadPrechecks) -> Router {
    Router::new()
        .route(
            "/uploads",
            get(list)
                .post(open)
                .layer(DefaultBodyLimit::max(OPEN_BODY_LIMIT)),
        )
        .route("/uploads/{id}", get(find).delete(cancel))
        .route("/uploads/{id}/parts/{n}", put(put_part))
        .with_state(Uploads {
            staged,
            prechecks: Arc::new(prechecks),
        })
}

/// The company kinds each purpose's target route serves.
fn company_kinds(purpose: UploadPurpose) -> &'static [CompanyKind] {
    match purpose {
        UploadPurpose::FinanceDocument
        | UploadPurpose::FinanceDocumentReplace
        | UploadPurpose::FinanceContractAttachment
        | UploadPurpose::FinancePartnerContractAttachment => finance::COMPANY_KINDS,
        UploadPurpose::FinanceServiceContractAttachment => finance::SERVICE_COMPANY_KINDS,
        UploadPurpose::PayrollRunDocument => payroll::COMPANY_KINDS,
        UploadPurpose::TasksTaskFile | UploadPurpose::TasksObservationAttachment => {
            tasks::COMPANY_KINDS
        }
        UploadPurpose::ProcurementQuoteFile => procurement::COMPANY_KINDS,
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UploadOpenInput {
    #[schema(value_type = UploadPurpose)]
    purpose: String,
    /// The record the file is for, by purpose: `{ links: [{ target: "title" | "settlement" |
    /// "card_bill_payment", id }], type }` for `finance_document`, `{ document_id }` for `finance_document_replace`,
    /// `{ contract_id }`, `{ partner_contract_id }`, `{ service_contract_id }` for the contracts'
    /// attachments, `{ run_id }` for `payroll_run_document`, `{ task_id }` for `tasks_task_file`,
    /// `{ request_id, quote_id }` for `procurement_quote_file`, and `{ observation_id }` for
    /// `tasks_observation_attachment`
    #[schema(value_type = Object)]
    target: serde_json::Value,
    #[schema(minimum = 1, maximum = 62_914_560, example = 7_340_032)]
    size_bytes: i64,
    /// The whole file's SHA-256, in lowercase hex
    #[schema(pattern = "^[0-9a-f]{64}$")]
    sha256: String,
}

#[derive(Serialize, ToSchema)]
pub struct UploadSessionData {
    id: Uuid,
    purpose: UploadPurpose,
    size_bytes: u64,
    #[schema(example = 1_048_576)]
    part_size: u64,
    #[schema(minimum = 1, maximum = 60)]
    parts_total: i32,
    /// The parts already stored
    received: Vec<i32>,
    /// `open`, `complete`, `claimed`, `settled`, `expired`, `canceled` or `failed`
    #[schema(example = "open")]
    state: String,
    expires_at: DateTime<Utc>,
}

impl From<UploadSession> for UploadSessionData {
    fn from(session: UploadSession) -> Self {
        Self {
            id: session.id,
            purpose: session.purpose,
            size_bytes: session.size_bytes,
            part_size: PART_SIZE,
            parts_total: session.parts_total,
            received: session.received,
            state: session.state.as_str().to_string(),
            expires_at: session.expires_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct UploadSessionBody {
    data: UploadSessionData,
}

#[derive(Serialize, ToSchema)]
pub struct LiveUploadData {
    id: Uuid,
    purpose: UploadPurpose,
    size_bytes: u64,
    /// The bytes of the parts already stored
    received_bytes: u64,
    /// `open`, `complete` or `claimed` (its file is being attached: it can't be canceled)
    #[schema(example = "open")]
    state: String,
    /// When its last part arrived, or its opening while it has none
    last_activity_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl From<LiveUpload> for LiveUploadData {
    fn from(upload: LiveUpload) -> Self {
        Self {
            id: upload.id,
            purpose: upload.purpose,
            size_bytes: upload.size_bytes,
            received_bytes: upload.received_bytes,
            state: upload.state.as_str().to_string(),
            last_activity_at: upload.last_activity_at,
            expires_at: upload.expires_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LiveUploadListMeta {
    /// The most that the member's uploads hold together, in every company
    #[schema(example = 104_857_600)]
    limit_bytes: u64,
    /// What the member's uploads in this company hold of the limit
    held_bytes: u64,
    /// What the member's uploads in other companies hold of the limit
    held_elsewhere_bytes: u64,
}

#[derive(Serialize, ToSchema)]
pub struct LiveUploadListBody {
    data: Vec<LiveUploadData>,
    meta: LiveUploadListMeta,
}

#[derive(Serialize, ToSchema)]
pub struct UploadPartData {
    received: Vec<i32>,
    /// `open`, `complete` or `claimed`
    #[schema(example = "open")]
    state: String,
    expires_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct UploadPartBody {
    data: UploadPartData,
}

impl From<UploadSession> for UploadPartBody {
    fn from(session: UploadSession) -> Self {
        Self {
            data: UploadPartData {
                received: session.received,
                state: session.state.as_str().to_string(),
                expires_at: session.expires_at,
            },
        }
    }
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
    .into()
}

fn part_order() -> UseCaseError {
    UseCaseError::Conflict {
        code: "part_order",
        message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo.".to_string(),
    }
}

fn digest_of(text: &str) -> Option<[u8; 32]> {
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let text: &[u8; 64] = text.as_bytes().try_into().ok()?;
    let mut digest = [0; 32];
    for (byte, pair) in digest.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = nibble(pair[0])? << 4 | nibble(pair[1])?;
    }
    Some(digest)
}

fn content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

#[utoipa::path(
    post,
    path = "/uploads",
    operation_id = "app_upload_open",
    tag = "app",
    security(("session" = [])),
    request_body = UploadOpenInput,
    responses(
        (status = 200, description = "The live upload of the same file on the same target (a resume), with the parts already stored", body = UploadSessionBody),
        (status = 201, description = "The upload, opened; it expires in 1 hour until its first part, then 24 hours after the opening", body = UploadSessionBody),
        (status = 400, description = "A malformed body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user session, or the target route's own refusal (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The purpose's module does not serve the company's kind, or the target route's own refusal (`not_found`)", body = ErrorBody),
        (status = 422, description = "An unknown purpose, a size above the purpose's largest limit or a malformed digest (`invalid`), or the target route's own refusal", body = ErrorBody),
        (status = 429, description = "More than 200 uploads opened in an hour or 120 requests in 10 minutes (`too_many_requests`), or more than 100 MB in flight in every company of the member (`upload_budget`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Another upload of the member is being opened (`busy`)", body = ErrorBody),
    )
)]
pub async fn open(State(uploads): State<Uploads>, actor: Actor, request: Request) -> Response {
    let owner = match UploadOwner::of(&actor) {
        Ok(owner) => owner,
        Err(refusal) => return refusal.into_response(),
    };
    let kind = request.extensions().get::<ActiveCompanyKind>().copied();
    let input = match ApiJson::<UploadOpenInput>::from_request(request, &()).await {
        Ok(ApiJson(input)) => input,
        Err(rejection) => return rejection,
    };
    let (status, session) = match open_upload(&uploads, &actor, owner, kind, input).await {
        Ok(OpenedUpload::New(session)) => (StatusCode::CREATED, session),
        Ok(OpenedUpload::Resumed(session)) => (StatusCode::OK, session),
        Err(refusal) => return refusal.into_response(),
    };
    let data = session.into();
    (status, Json(UploadSessionBody { data })).into_response()
}

async fn open_upload(
    uploads: &Uploads,
    actor: &Actor,
    owner: UploadOwner,
    kind: Option<ActiveCompanyKind>,
    input: UploadOpenInput,
) -> Result<OpenedUpload, UseCaseError> {
    let purpose: UploadPurpose = input.purpose.parse()?;
    if !kind.is_some_and(|ActiveCompanyKind(kind)| company_kinds(purpose).contains(&kind)) {
        return Err(UseCaseError::NotFound("route"));
    }
    let precheck = uploads.prechecks.get(&purpose).ok_or_else(|| {
        invalid(
            "purpose",
            "Não foi possível enviar o arquivo. Selecione o arquivo de novo.",
        )
    })?;
    let size_bytes = u64::try_from(input.size_bytes).unwrap_or_default();
    purpose.check_declared_size(size_bytes)?;
    let sha256 = digest_of(&input.sha256)
        .ok_or_else(|| invalid("sha256", "Arquivo inválido. Selecione o arquivo de novo."))?;
    let target = precheck.check(actor, &input.target, size_bytes).await?;
    let upload = NewUpload {
        purpose,
        target,
        size_bytes,
        sha256,
    };
    uploads.staged.open(owner, &upload).await
}

#[utoipa::path(
    get,
    path = "/uploads",
    operation_id = "app_upload_list",
    tag = "app",
    security(("session" = [])),
    responses(
        (status = 200, description = "The member's own live uploads in this company, the largest first and at most 100, and what the member's uploads hold of the limit", body = LiveUploadListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user session (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(uploads): State<Uploads>,
    actor: Actor,
) -> Result<Json<LiveUploadListBody>, UseCaseError> {
    let owner = UploadOwner::of(&actor)?;
    let (live, room) = uploads.staged.live(owner).await?;
    Ok(Json(LiveUploadListBody {
        data: live.into_iter().map(LiveUploadData::from).collect(),
        meta: LiveUploadListMeta {
            limit_bytes: BYTES_IN_FLIGHT,
            held_bytes: room.here,
            held_elsewhere_bytes: room.elsewhere,
        },
    }))
}

async fn owned(
    uploads: &Uploads,
    owner: UploadOwner,
    id: Uuid,
) -> Result<UploadSession, UseCaseError> {
    uploads
        .staged
        .find(owner, id)
        .await?
        .ok_or(UseCaseError::NotFound("upload"))
}

#[utoipa::path(
    get,
    path = "/uploads/{id}",
    operation_id = "app_upload_get",
    tag = "app",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The upload's id")),
    responses(
        (status = 200, description = "The upload", body = UploadSessionBody),
        (status = 400, description = "A malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user session (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such upload of this member in this company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn find(
    State(uploads): State<Uploads>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<UploadSessionBody>, UseCaseError> {
    let owner = UploadOwner::of(&actor)?;
    let data = owned(&uploads, owner, id).await?.into();
    Ok(Json(UploadSessionBody { data }))
}

#[utoipa::path(
    delete,
    path = "/uploads/{id}",
    operation_id = "app_upload_cancel",
    tag = "app",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The upload's id")),
    responses(
        (status = 204, description = "Canceled, or already ended; its parts are deleted at once, or within a few minutes when the storage fails"),
        (status = 400, description = "A malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user session (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such upload of this member in this company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The file is being attached (`upload_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(uploads): State<Uploads>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    let owner = UploadOwner::of(&actor)?;
    uploads.staged.cancel(owner, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/uploads/{id}/parts/{n}",
    operation_id = "app_upload_part_put",
    tag = "app",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The upload's id"),
        ("n" = i32, Path, minimum = 1, maximum = 60, description = "The part's number, from 1; part 1 goes alone first"),
        ("Part-Sha256" = String, Header, description = "The part's SHA-256, in lowercase hex"),
    ),
    request_body(
        content = Vec<u8>,
        content_type = "application/octet-stream",
        description = "The part: exactly `part_size` bytes, except the last one"
    ),
    responses(
        (status = 200, description = "The part is stored, now or by an earlier request with the same bytes", body = UploadPartBody),
        (status = 400, description = "A malformed path (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user session (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such upload of this member in this company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The part was already received with other bytes (`conflict`), or part 1 has not passed yet (`part_order`)", body = ErrorBody),
        (status = 410, description = "The upload expired, was canceled, failed, or was already used (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "Another number, size or digest, or no `Content-Length` (`invalid` on `part`), or part 1 shows a type the target does not take or a size above its limit (`invalid` on `file`, and the upload ends)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn put_part(
    State(uploads): State<Uploads>,
    actor: Actor,
    ApiPath((id, number)): ApiPath<(Uuid, i32)>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<UploadPartBody>, UseCaseError> {
    let owner = UploadOwner::of(&actor)?;
    let session = owned(&uploads, owner, id).await?;
    if !session.state.is_live() {
        return Err(StagedRefusal::expired());
    }
    let size = session
        .part_size(number)
        .filter(|size| content_length(&headers) == Some(*size))
        .ok_or_else(|| invalid("part", INVALID_PART))?;
    let sha256 = headers
        .get(PART_DIGEST)
        .and_then(|value| value.to_str().ok())
        .and_then(digest_of)
        .ok_or_else(|| invalid("part", INVALID_PART))?;
    if number != 1 && !session.first_part_passed() {
        return Err(part_order());
    }
    if let Some(stored) = uploads.staged.part_digest(id, number).await? {
        return if stored == sha256 {
            Ok(Json(session.into()))
        } else {
            Err(other_content())
        };
    }

    let limit = usize::try_from(size).unwrap_or_default();
    let bytes = axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| invalid("part", DAMAGED_PART))?;
    if bytes.len() != limit || Sha256::digest(&bytes)[..] != sha256[..] {
        return Err(invalid("part", DAMAGED_PART));
    }
    let media_type = if number == 1 {
        match session
            .purpose
            .check_first_bytes(&bytes, session.size_bytes)
        {
            Ok(media_type) => Some(media_type),
            Err(refusal) => {
                uploads.staged.refuse_first_part(owner, id).await?;
                return Err(refusal.into());
            }
        }
    } else {
        None
    };
    let part = UploadPart {
        number,
        sha256,
        bytes,
        media_type,
    };
    uploads.staged.store_part(owner, id, part).await?;
    let session = owned(&uploads, owner, id).await?;
    if !session.state.is_live() {
        return Err(StagedRefusal::expired());
    }
    Ok(Json(session.into()))
}

#[cfg(test)]
mod tests;
