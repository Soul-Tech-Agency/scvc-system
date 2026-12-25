use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::{Field, Multipart, MultipartError, MultipartRejection};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody, error_response};
use shared_kernel::storage::{ByteStream, MediaKind, MediaType};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tokio::sync::mpsc;
use tokio::time::Instant;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{AttachmentKindData, PersonData, TasksState, bad_query};
use crate::application::usecases::attachment::get_file::{
    GetAttachmentFileRequest, GetAttachmentFileResponse,
};
use crate::application::usecases::attachment::remove::RemoveAttachmentRequest;
use crate::application::usecases::attachment::send::SendAttachmentRequest;
use crate::application::usecases::labels::Labels;
use crate::enterprise::entities::attachment::Attachment;

pub const BODY_LIMIT: usize = 61 * 1024 * 1024;
const FILE_PART: &str = "file";
const CHUNKS_IN_FLIGHT: usize = 4;
const RATE_WINDOW: Duration = Duration::from_secs(30);
const PART_TIMEOUT: Duration = Duration::from_secs(30);
const SNIFF_BYTES: usize = 64;
const PHOTO_MIN_BYTES_PER_WINDOW: u64 = 18 * 1024 * 30;
const VIDEO_MIN_BYTES_PER_WINDOW: u64 = 128 * 1024 * 30;
const CACHE_CONTROL: &str = "private, max-age=86400";

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachmentData {
    id: Uuid,
    kind: AttachmentKindData,
    #[schema(example = "image/jpeg")]
    content_type: String,
    size_bytes: i64,
    uploaded_by: PersonData,
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    removed_by: Option<PersonData>,
    #[schema(required = true)]
    removed_at: Option<DateTime<Utc>>,
}

impl AttachmentData {
    fn new(attachment: &Attachment, labels: &Labels) -> Self {
        let removal = attachment.removal();
        Self {
            id: attachment.id(),
            kind: attachment.kind().into(),
            content_type: attachment.content_type().to_string(),
            size_bytes: attachment.size_bytes(),
            uploaded_by: PersonData::new(attachment.uploaded_by(), labels),
            uploaded_at: attachment.uploaded_at(),
            removed_by: removal.map(|removal| PersonData::new(removal.removed_by, labels)),
            removed_at: removal.map(|removal| removal.removed_at),
        }
    }

    pub(super) fn of(observation_id: Uuid, labels: &Labels) -> Vec<Self> {
        labels
            .attachments_of(observation_id)
            .iter()
            .map(|attachment| Self::new(attachment, labels))
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachmentBody {
    data: AttachmentData,
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SendAttachmentForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

enum Upload {
    Finished,
    Malformed,
    TooLarge,
    TooSlow,
}

struct Throughput {
    window_start: Instant,
    bytes: u64,
    min_bytes: u64,
}

impl Throughput {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            bytes: 0,
            min_bytes: PHOTO_MIN_BYTES_PER_WINDOW,
        }
    }

    fn set_kind(&mut self, kind: MediaKind) {
        self.min_bytes = match kind {
            MediaKind::Photo | MediaKind::Document | MediaKind::Archive | MediaKind::Office => {
                PHOTO_MIN_BYTES_PER_WINDOW
            }
            MediaKind::Video => VIDEO_MIN_BYTES_PER_WINDOW,
        };
    }

    fn deadline(&self) -> Instant {
        self.window_start + RATE_WINDOW
    }

    fn keeps_up(&mut self, received: usize) -> bool {
        self.bytes += received as u64;
        let now = Instant::now();
        if now < self.deadline() {
            return true;
        }
        if self.bytes < self.min_bytes {
            return false;
        }
        self.window_start = now;
        self.bytes = 0;
        true
    }
}

fn stopped() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(
        "the upload's body stopped".into(),
    ))
}

fn ended(error: &MultipartError) -> Upload {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Upload::TooLarge
    } else {
        Upload::Malformed
    }
}

async fn next_part(multipart: &mut Multipart) -> Result<Option<Field<'_>>, Upload> {
    match tokio::time::timeout(PART_TIMEOUT, multipart.next_field()).await {
        Ok(Ok(field)) => Ok(field),
        Ok(Err(error)) => Err(ended(&error)),
        Err(_) => Err(Upload::TooSlow),
    }
}

async fn refuse(sender: &mpsc::Sender<Result<Bytes, UseCaseError>>, upload: Upload) -> Upload {
    let _ = sender.send(Err(stopped())).await;
    upload
}

async fn forward(
    multipart: &mut Multipart,
    sender: mpsc::Sender<Result<Bytes, UseCaseError>>,
) -> Upload {
    let mut field = match next_part(multipart).await {
        Ok(Some(field)) if field.name() == Some(FILE_PART) => field,
        Ok(_) => return refuse(&sender, Upload::Malformed).await,
        Err(upload) => return refuse(&sender, upload).await,
    };
    let mut throughput = Throughput::new();
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    let mut sniffed = false;
    loop {
        let next = tokio::select! {
            _ = sender.closed() => return Upload::Finished,
            next = tokio::time::timeout_at(throughput.deadline(), field.chunk()) => next,
        };
        let (item, end) = match next {
            Err(_) if throughput.keeps_up(0) => continue,
            Err(_) => (Err(stopped()), Some(Upload::TooSlow)),
            Ok(Ok(None)) => break,
            Ok(Err(error)) => (Err(stopped()), Some(ended(&error))),
            Ok(Ok(Some(chunk))) if throughput.keeps_up(chunk.len()) => {
                if !sniffed {
                    head.extend_from_slice(&chunk[..chunk.len().min(SNIFF_BYTES - head.len())]);
                    if head.len() >= SNIFF_BYTES {
                        sniffed = true;
                        if let Ok(media) = MediaType::sniff(&head) {
                            throughput.set_kind(media.kind());
                        }
                    }
                }
                (Ok(chunk), None)
            }
            Ok(Ok(Some(_))) => (Err(stopped()), Some(Upload::TooSlow)),
        };
        if sender.send(item).await.is_err() {
            return end.unwrap_or(Upload::Finished);
        }
        if let Some(end) = end {
            return end;
        }
    }
    drop(field);
    match next_part(multipart).await {
        Ok(None) => Upload::Finished,
        Ok(Some(_)) => refuse(&sender, Upload::Malformed).await,
        Err(upload) => refuse(&sender, upload).await,
    }
}

fn received(receiver: mpsc::Receiver<Result<Bytes, UseCaseError>>) -> ByteStream {
    futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|item| (item, receiver))
    })
    .fuse()
    .boxed()
}

fn too_slow() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "timeout",
        "A requisição demorou demais. Tente novamente em instantes.",
    )
}

fn too_large() -> Response {
    MediaType::Mp4.check_size(u64::MAX).map_or_else(
        |error| UseCaseError::from(error).into_response(),
        |()| bad_query(),
    )
}

#[utoipa::path(
    post,
    path = "/observations/{id}/attachments",
    operation_id = "tasks_attachment_send",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The observation's id")),
    request_body(
        content = SendAttachmentForm,
        content_type = "multipart/form-data",
        description = "One part `file`: a photo (JPEG, PNG, or WebP, up to 10 MB) or a video (MP4, MOV, or WebM, up to 60 MB), told apart by its bytes; its name and type are ignored. One file per request"
    ),
    responses(
        (status = 201, description = "The attachment, stored with its preview when it is a photo", body = AttachmentBody),
        (status = 400, description = "Not a multipart form, an unknown part, a body cut midway, or a malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the observation's author nor holding `observation:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `observation:update`, no such observation in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Not a photo or video, empty, above its kind's limit, or a photo that can't be read (`invalid` on `file`), or the observation's photos or videos are full (`attachment_limit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn send(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let permit = match usecases.send_attachment.authorize(&actor, id).await {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let Ok(mut multipart) = multipart else {
        return bad_query();
    };
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let (result, upload) = tokio::join!(
        usecases.send_attachment.handle(
            &actor,
            SendAttachmentRequest {
                permit,
                body: received(receiver),
            },
        ),
        forward(&mut multipart, sender),
    );
    match (result, upload) {
        (Ok(response), _) => (
            StatusCode::CREATED,
            Json(AttachmentBody {
                data: AttachmentData::new(&response.data, &response.labels),
            }),
        )
            .into_response(),
        (Err(UseCaseError::Domain(error)), _) => UseCaseError::Domain(error).into_response(),
        (Err(_), Upload::Malformed) => bad_query(),
        (Err(_), Upload::TooLarge) => too_large(),
        (Err(_), Upload::TooSlow) => too_slow(),
        (Err(error), Upload::Finished) => error.into_response(),
    }
}

fn file_response(response: GetAttachmentFileResponse, preview: bool) -> Response {
    let attachment = &response.data;
    let (content_type, extension) = if preview {
        ("image/jpeg", "jpg")
    } else {
        (attachment.content_type(), attachment.extension())
    };
    let disposition = format!(
        "inline; filename=\"{}-{}.{extension}\"",
        response.date, response.position
    );
    let mut built = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, CACHE_CONTROL);
    if let Some(size_bytes) = response.file.size_bytes {
        built = built.header(header::CONTENT_LENGTH, size_bytes);
    }
    built
        .body(Body::from_stream(response.file.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn serve(
    usecases: TasksState,
    actor: Actor,
    observation_id: Uuid,
    attachment_id: Uuid,
    preview: bool,
) -> Result<Response, UseCaseError> {
    let State(usecases) = usecases;
    let response = usecases
        .get_attachment_file
        .handle(
            &actor,
            GetAttachmentFileRequest {
                observation_id,
                attachment_id,
                preview,
            },
        )
        .await?;
    Ok(file_response(response, preview))
}

#[utoipa::path(
    get,
    path = "/observations/{id}/attachments/{attachment_id}",
    operation_id = "tasks_attachment_file",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The observation's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with its `Content-Type`, `Content-Disposition: inline; filename=\"<date>-<n>.<ext>\"`, and `Cache-Control: private, max-age=86400`", content_type = "application/octet-stream"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `observation:read`: unable to get the observation (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such observation, or no such attachment on it, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn file(
    usecases: TasksState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(usecases, actor, id, attachment_id, false).await
}

#[utoipa::path(
    get,
    path = "/observations/{id}/attachments/{attachment_id}/preview",
    operation_id = "tasks_attachment_preview",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The observation's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side, with `Cache-Control: private, max-age=86400`", content_type = "image/jpeg"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `observation:read`: unable to get the observation (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such observation or attachment, removed, or a video (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn preview(
    usecases: TasksState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(usecases, actor, id, attachment_id, true).await
}

#[utoipa::path(
    delete,
    path = "/observations/{id}/attachments/{attachment_id}",
    operation_id = "tasks_attachment_remove",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The observation's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "The attachment, removed for good: its file and preview are deleted", body = AttachmentBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not its sender nor holding `observation:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `observation:update`, no such attachment on the observation, or already removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<AttachmentBody>, UseCaseError> {
    let response = usecases
        .remove_attachment
        .handle(
            &actor,
            RemoveAttachmentRequest {
                observation_id: id,
                attachment_id,
            },
        )
        .await?;
    Ok(Json(AttachmentBody {
        data: AttachmentData::new(&response.data, &response.labels),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_that_keeps_up_with_the_floor_ends_before_the_route_time_limit() {
        let slowest =
            (BODY_LIMIT as u64).div_ceil(VIDEO_MIN_BYTES_PER_WINDOW) * RATE_WINDOW.as_secs();

        assert!(slowest + 90 <= 10 * 60);
    }

    #[test]
    fn a_photo_that_keeps_up_with_the_floor_ends_before_the_route_time_limit() {
        let slowest =
            (10 * 1024 * 1024_u64).div_ceil(PHOTO_MIN_BYTES_PER_WINDOW) * RATE_WINDOW.as_secs();

        assert!(slowest <= 10 * 60, "{slowest}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_keeps_up_passes_and_a_slow_one_stops() {
        let mut fast = Throughput::new();
        let mut slow = Throughput::new();
        fast.set_kind(MediaKind::Video);
        slow.set_kind(MediaKind::Video);

        tokio::time::advance(RATE_WINDOW).await;

        assert!(fast.keeps_up(VIDEO_MIN_BYTES_PER_WINDOW as usize));
        assert!(!slow.keeps_up(VIDEO_MIN_BYTES_PER_WINDOW as usize - 1));
        assert!(fast.keeps_up(10));
        tokio::time::advance(RATE_WINDOW).await;
        assert!(!fast.keeps_up(0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_photo_is_held_to_the_lower_floor_and_a_video_to_the_higher() {
        let mut photo = Throughput::new();
        let mut video = Throughput::new();
        video.set_kind(MediaKind::Video);

        tokio::time::advance(RATE_WINDOW).await;

        assert!(photo.keeps_up(PHOTO_MIN_BYTES_PER_WINDOW as usize));
        assert!(!video.keeps_up(PHOTO_MIN_BYTES_PER_WINDOW as usize));
    }
}
