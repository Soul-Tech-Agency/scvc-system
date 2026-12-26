use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartError, MultipartRejection};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::BytesMut;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody, error_response};
use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PrintableFormsState;
use crate::application::usecases::image::delete::DeleteImageRequest;
use crate::application::usecases::image::list::ListImagesRequest;
use crate::application::usecases::image::thumbnail::GetImageThumbnailRequest;
use crate::application::usecases::image::upload::UploadImageRequest;
use crate::application::usecases::template::by_assistant;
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
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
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

impl From<ImagePurposeData> for ImagePurpose {
    fn from(purpose: ImagePurposeData) -> Self {
        match purpose {
            ImagePurposeData::Logo => Self::Logo,
            ImagePurposeData::Image => Self::Image,
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct ListImagesQuery {
    #[param(inline)]
    pub purpose: Option<ImagePurposeData>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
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

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateImageListBody {
    data: Vec<TemplateImageData>,
    meta: PageMeta,
}

/// What an assistant knows of an image: enough to choose it (ADR 0035 A3.9).
#[derive(Debug, Serialize)]
pub struct AssistantImageData {
    id: Uuid,
    name: String,
    purpose: ImagePurposeData,
    width_px: u32,
    height_px: u32,
    uploaded_at: DateTime<Utc>,
}

impl From<TemplateImage> for AssistantImageData {
    fn from(image: TemplateImage) -> Self {
        Self {
            id: image.id,
            name: image.name.as_str().to_string(),
            purpose: image.purpose.into(),
            width_px: image.width_px,
            height_px: image.height_px,
            uploaded_at: image.uploaded_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ListedImagesBody {
    Library(TemplateImageListBody),
    Assistant {
        data: Vec<AssistantImageData>,
        meta: PageMeta,
    },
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

#[utoipa::path(
    get,
    path = "/printable-forms/images",
    operation_id = "printable_forms_image_list",
    tag = "printable_forms",
    security(("session" = [])),
    params(ListImagesQuery),
    responses(
        (status = 200, description = "The company's images and logos, newest first. An assistant doesn't get `media_type` and `size_bytes`", body = TemplateImageListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form_template:manage`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `page` or `per_page`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListImagesQuery>,
) -> Result<Json<ListedImagesBody>, UseCaseError> {
    let response = usecases
        .list_images
        .handle(
            &actor,
            ListImagesRequest {
                purpose: query.purpose.map(Into::into),
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(if by_assistant(&actor) {
        ListedImagesBody::Assistant {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    } else {
        ListedImagesBody::Library(TemplateImageListBody {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        })
    }))
}

#[utoipa::path(
    get,
    path = "/printable-forms/images/{id}/thumbnail",
    operation_id = "printable_forms_image_thumbnail",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The image's id")),
    responses(
        (status = 200, description = "The preview, at most 400 px on its longest side, a PNG or a JPEG as the image's `media_type`, with `Cache-Control: no-store`", content_type = "application/octet-stream"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form_template:manage`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such image in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn thumbnail(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .image_thumbnail
        .handle(&actor, GetImageThumbnailRequest { id })
        .await?;
    let disposition = match response.format {
        PrintFormat::Png => "inline; filename=\"imagem.png\"",
        PrintFormat::Jpeg => "inline; filename=\"imagem.jpg\"",
    };
    let headers = [
        (header::CONTENT_TYPE, response.format.mime()),
        (header::CONTENT_DISPOSITION, disposition),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, Body::from_stream(response.file.body)).into_response())
}

#[utoipa::path(
    delete,
    path = "/printable-forms/images/{id}",
    operation_id = "printable_forms_image_delete",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The image's id")),
    responses(
        (status = 204, description = "Deleted for good; its files follow at once"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form_template:manage`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such image in the company, or already deleted (`not_found`)", body = ErrorBody),
        (status = 409, description = "A version of a template uses it, published or draft, archived templates included (`image_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Another change of the company's images is under way (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn delete(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .delete_image
        .handle(&actor, DeleteImageRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
