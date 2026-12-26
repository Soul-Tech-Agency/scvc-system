use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartError, MultipartRejection};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared_kernel::http::{ErrorBody, error_response};
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::ToSchema;

use super::PartyState;
use crate::application::usecases::company_logo::get::{
    GetCompanyLogoRequest, GetCompanyLogoResponse,
};
use crate::application::usecases::company_logo::remove::RemoveCompanyLogoRequest;
use crate::application::usecases::company_logo::set::SetCompanyLogoRequest;
use crate::enterprise::entities::company_logo::CompanyLogo;

/// The file, up to 1 MB, and the multipart's own bytes.
pub const BODY_LIMIT: usize = 1024 * 1024 + 64 * 1024;

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SetCompanyLogoForm {
    /// A PNG or a JPEG up to 1 MB and 4096 × 4096 pixels
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLogoData {
    /// `image/png` when the logo has transparency, else `image/jpeg`
    #[schema(example = "image/png")]
    media_type: &'static str,
    /// The size of the file kept, already reduced
    #[schema(example = 600)]
    width_px: u32,
    #[schema(example = 200)]
    height_px: u32,
    updated_at: DateTime<Utc>,
}

impl From<&CompanyLogo> for CompanyLogoData {
    fn from(logo: &CompanyLogo) -> Self {
        Self {
            media_type: logo.format.mime(),
            width_px: logo.width_px,
            height_px: logo.height_px,
            updated_at: logo.updated_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLogoBody {
    data: CompanyLogoData,
}

enum Refused {
    Invalid(DomainError),
    Malformed,
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        match self {
            Self::Invalid(error) => UseCaseError::from(error).into_response(),
            Self::Malformed => error_response(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Requisição inválida.",
            ),
        }
    }
}

fn ended(error: &MultipartError) -> Refused {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Refused::Invalid(ImagePurpose::Logo.too_large())
    } else {
        Refused::Malformed
    }
}

/// Reads the form's one part, `file`, and stops at the limit.
async fn read(mut multipart: Multipart) -> Result<Bytes, Refused> {
    let mut file = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|error| ended(&error))?
    {
        if field.name() != Some("file") || file.is_some() {
            return Err(Refused::Malformed);
        }
        let mut bytes = BytesMut::new();
        while let Some(chunk) = field.chunk().await.map_err(|error| ended(&error))? {
            ImagePurpose::Logo
                .check_upload_size(bytes.len() + chunk.len())
                .map_err(Refused::Invalid)?;
            bytes.extend_from_slice(&chunk);
        }
        file = Some(bytes.freeze());
    }
    file.ok_or(Refused::Malformed)
}

/// The hashes in `If-None-Match`, from the `ETag`s this route gave.
fn held(headers: &HeaderMap) -> Vec<String> {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|tags| tags.to_str().ok())
        .into_iter()
        .flat_map(|tags| tags.split(','))
        .map(|tag| {
            tag.trim()
                .trim_start_matches("W/")
                .trim_matches('"')
                .to_string()
        })
        .collect()
}

fn image(response: GetCompanyLogoResponse) -> Response {
    let logo = &response.data;
    let built = Response::builder()
        .header(header::ETAG, format!("\"{}\"", hex::encode(&logo.sha256)))
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    let built = match response.file {
        None => built.status(StatusCode::NOT_MODIFIED).body(Body::empty()),
        Some(file) => built
            .header(header::CONTENT_TYPE, logo.format.mime())
            .header(
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{}\"", logo.file_name()),
            )
            .header(header::CONTENT_LENGTH, logo.size_bytes)
            .body(Body::from_stream(file.body)),
    };
    built.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[utoipa::path(
    get,
    path = "/company/logo",
    operation_id = "party_company_logo_get",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The company's logo, `inline`, with `nosniff` and an `ETag`", content((String = "image/png"), (String = "image/jpeg"))),
        (status = 304, description = "`If-None-Match` holds the `ETag`"),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company has no logo (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    let request = GetCompanyLogoRequest {
        held: held(&headers),
    };
    let response = usecases.get_company_logo.handle(&actor, request).await?;
    Ok(image(response))
}

#[utoipa::path(
    put,
    path = "/company/logo",
    operation_id = "party_company_logo_set",
    tag = "party",
    security(("session" = [])),
    request_body(
        content = SetCompanyLogoForm,
        content_type = "multipart/form-data",
        description = "Sets or replaces the company's one logo. The file is decoded and written again: reduced to 600 px on its longest side and without its hidden data. The original is not kept."
    ),
    responses(
        (status = 200, description = "The company's logo. The same image as the present one changes nothing", body = CompanyLogoBody),
        (status = 400, description = "A malformed form, or one without `file` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `company:update`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company was removed meanwhile (`not_found`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `file`: not a PNG or a JPEG, unreadable, above the size or the pixels, or still above 1 MB after it is reduced", body = ErrorBody),
        (status = 429, description = "More than 20 logos sent in an hour (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
        (status = 503, description = "Too many files being sent at once (`busy`), or the body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn set(
    State(usecases): PartyState,
    actor: Actor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    if let Err(error) = usecases.set_company_logo.check(&actor) {
        return error.into_response();
    }
    let Ok(multipart) = multipart else {
        return Refused::Malformed.into_response();
    };
    let file = match read(multipart).await {
        Ok(file) => file,
        Err(refused) => return refused.into_response(),
    };
    match usecases
        .set_company_logo
        .handle(&actor, SetCompanyLogoRequest { file })
        .await
    {
        Ok(response) => Json(CompanyLogoBody {
            data: CompanyLogoData::from(&response.data),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    delete,
    path = "/company/logo",
    operation_id = "party_company_logo_remove",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 204, description = "Removed, with its files"),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `company:update`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company has no logo (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was being changed for too long (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(State(usecases): PartyState, actor: Actor) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_company_logo
        .handle(&actor, RemoveCompanyLogoRequest)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
