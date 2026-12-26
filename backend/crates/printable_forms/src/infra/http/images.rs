use axum::Json;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartError, MultipartRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bytes::BytesMut;
use chrono::{DateTime, Utc};
use serde::Serialize;
use shared_kernel::http::{ErrorBody, error_response};
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::PrintableFormsState;
use crate::application::usecases::image::upload::UploadImageRequest;
use crate::enterprise::entities::template_image::TemplateImage;

/// The file and the multipart's own bytes.
pub const BODY_LIMIT: usize = ImagePurpose::LARGEST_UPLOAD + 64 * 1024;

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct UploadImageForm {
    /// The image's name in the library, up to 60 characters
    #[schema(example = "Fachada", max_length = 60)]
    name: String,
    purpose: ImagePurposeData,
    /// A PNG or a JPEG up to 4096 × 4096 pixels, and up to 5 MB, or 1 MB for a logo
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

/// `logo` is offered only in the header, `image` only in the text
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImagePurposeData {
    Logo,
    Image,
}

impl From<ImagePurpose> for ImagePurposeData {
    fn from(purpose: ImagePurpose) -> Self {
        match purpose {
            ImagePurpose::Logo => Self::Logo,
            ImagePurpose::Image => Self::Image,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateImageData {
    id: Uuid,
    #[schema(example = "Fachada")]
    name: String,
    purpose: ImagePurposeData,
    /// `image/png` when the image has transparency, else `image/jpeg`
    #[schema(example = "image/jpeg")]
    media_type: &'static str,
    /// The size of the file kept, already reduced
    #[schema(example = 1600)]
    width_px: u32,
    #[schema(example = 900)]
    height_px: u32,
    #[schema(example = 312_000)]
    size_bytes: usize,
    uploaded_at: DateTime<Utc>,
}

impl From<TemplateImage> for TemplateImageData {
    fn from(image: TemplateImage) -> Self {
        Self {
            id: image.id,
            name: image.name.as_str().to_string(),
            purpose: image.purpose.into(),
            media_type: image.format.mime(),
            width_px: image.width_px,
            height_px: image.height_px,
            size_bytes: image.size_bytes,
            uploaded_at: image.uploaded_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateImageBody {
    data: TemplateImageData,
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
        Refused::Invalid(ImagePurpose::Image.too_large())
    } else {
        Refused::Malformed
    }
}

/// Reads the form and stops at the limit of the purpose, when it comes before the file. A missing
/// `name` or `purpose` is left empty for the usecase to refuse.
async fn read(mut multipart: Multipart) -> Result<UploadImageRequest, Refused> {
    let (mut name, mut purpose, mut file) = (None, None, None);
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|error| ended(&error))?
    {
        let text = match field.name() {
            Some("name") if name.is_none() => &mut name,
            Some("purpose") if purpose.is_none() => &mut purpose,
            Some("file") if file.is_none() => {
                let limits = purpose
                    .as_deref()
                    .and_then(ImagePurpose::parse)
                    .unwrap_or(ImagePurpose::Image);
                let mut bytes = BytesMut::new();
                while let Some(chunk) = field.chunk().await.map_err(|error| ended(&error))? {
                    limits
                        .check_upload_size(bytes.len() + chunk.len())
                        .map_err(Refused::Invalid)?;
                    bytes.extend_from_slice(&chunk);
                }
                file = Some(bytes.freeze());
                continue;
            }
            _ => return Err(Refused::Malformed),
        };
        *text = Some(field.text().await.map_err(|error| ended(&error))?);
    }
    Ok(UploadImageRequest {
        name: name.unwrap_or_default(),
        purpose: purpose.unwrap_or_default(),
        file: file.ok_or(Refused::Malformed)?,
    })
}

#[utoipa::path(
    post,
    path = "/printable-forms/images",
    operation_id = "printable_forms_image_upload",
    tag = "printable_forms",
    security(("session" = [])),
    request_body(
        content = UploadImageForm,
        content_type = "multipart/form-data",
        description = "An image or a logo for the templates' library. Send `name` and `purpose` before `file`. The file is decoded and written again: reduced to 1600 px on its longest side (600 px for a logo) and without its hidden data. The original is not kept."
    ),
    responses(
        (status = 200, description = "The company already has this same image with this name and purpose; nothing was stored", body = TemplateImageBody),
        (status = 201, description = "Stored", body = TemplateImageBody),
        (status = 400, description = "A malformed form, or one without `file` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form_template:manage`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company was removed during the sending (`not_found`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `name`, on `purpose`, or on `file`: not a PNG or a JPEG, unreadable, above the size or the pixels, still above 1 MB after it is reduced, or the company already has 200 images", body = ErrorBody),
        (status = 429, description = "More than 20 images sent in an hour (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
        (status = 503, description = "Too many files being sent at once (`busy`), or the body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn upload(
    State(usecases): PrintableFormsState,
    actor: Actor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    if let Err(error) = usecases.upload_image.check(&actor).await {
        return error.into_response();
    }
    let Ok(multipart) = multipart else {
        return Refused::Malformed.into_response();
    };
    let request = match read(multipart).await {
        Ok(request) => request,
        Err(refused) => return refused.into_response(),
    };
    match usecases.upload_image.handle(&actor, request).await {
        Ok(response) => {
            let status = if response.already_sent {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            let data = response.data.into();
            (status, Json(TemplateImageBody { data })).into_response()
        }
        Err(error) => error.into_response(),
    }
}
