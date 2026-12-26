use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::storage::OriginalName;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{ResponsibleData, TaskFileKindData, TasksState};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::task_file::attach::AttachTaskFileRequest;
use crate::application::usecases::task_file::get_file::{GetTaskFileRequest, GetTaskFileResponse};
use crate::application::usecases::task_file::list::ListTaskFilesRequest;
use crate::application::usecases::task_file::remove::RemoveTaskFileRequest;
use crate::application::usecases::task_file::{TaskFileView, TaskFilesResponse};
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::task_file_kind::TaskFileKind;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachTaskFileBody {
    /// The file sent in parts with the purpose `tasks_task_file`.
    upload_id: Uuid,
    /// The name the file had; kept only as `name`.
    #[schema(example = "orcamento.pdf")]
    file_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskFileData {
    id: Uuid,
    kind: TaskFileKindData,
    #[schema(required = true, example = "orcamento.pdf")]
    name: Option<String>,
    #[schema(example = "application/pdf")]
    content_type: String,
    size_bytes: i64,
    uploaded_by: ResponsibleData,
    uploaded_at: DateTime<Utc>,
    /// Whether the caller may remove it.
    removable: bool,
}

impl TaskFileData {
    fn new(view: &TaskFileView, labels: &Labels) -> Self {
        let file = &view.file;
        let person = labels.normalized(PersonRef::Member(file.uploaded_by));
        Self {
            id: file.id,
            kind: file.kind.into(),
            name: file
                .original_name
                .as_ref()
                .map(OriginalName::as_str)
                .map(str::to_string),
            content_type: file.content_type.clone(),
            size_bytes: file.size_bytes,
            uploaded_by: ResponsibleData::new(&labels.responsible(person)),
            uploaded_at: file.uploaded_at,
            removable: view.removable,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskFileBody {
    data: TaskFileData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaskFileListBody {
    data: Vec<TaskFileData>,
}

fn all(response: &TaskFilesResponse) -> Vec<TaskFileData> {
    response
        .data
        .iter()
        .map(|view| TaskFileData::new(view, &response.labels))
        .collect()
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/files",
    operation_id = "tasks_task_file_list",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    responses(
        (status = 200, description = "The task's files not removed, in the order they were sent", body = TaskFileListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read` or `task:update`: a task he isn't responsible for or one that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read` or `task:update`, no such task in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaskFileListBody>, UseCaseError> {
    let response = usecases
        .list_task_files
        .handle(&actor, ListTaskFilesRequest { task_id: id })
        .await?;
    Ok(Json(TaskFileListBody {
        data: all(&response),
    }))
}

#[utoipa::path(
    post,
    path = "/tasks/{id}/files",
    operation_id = "tasks_task_file_send",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The task's id")),
    request_body(content = AttachTaskFileBody, description = "The upload of a photo (JPG, PNG or WEBP, up to 10 MB), a PDF, a Word (DOCX) or an Excel (XLSX) file (up to 20 MB), told by their content"),
    responses(
        (status = 201, description = "The file, on the task", body = TaskFileBody),
        (status = 200, description = "The task already has the same bytes: the file already there, nothing stored again", body = TaskFileBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a task he isn't responsible for (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "With `task:read` or `task:update`, no such task in the company, or no such upload of the caller (`not_found`, field `upload_id`)", body = ErrorBody),
        (status = 409, description = "The upload has parts missing (`upload_incomplete`) or is being attached (`upload_in_use`)", body = ErrorBody),
        (status = 410, description = "The upload expired or ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "Another type, one with macros, or a photo that can't be read (`invalid` on `file`); an upload of another record (`invalid` on `upload_id`); bytes that don't match (`upload_corrupt`); 20 files already (`task_file_limit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn send(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<AttachTaskFileBody>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .attach_task_file
        .handle(
            &actor,
            AttachTaskFileRequest {
                task_id: id,
                upload_id: body.upload_id,
                original_name: body.file_name.as_deref().and_then(OriginalName::new),
            },
        )
        .await?;
    let data = all(&response.files)
        .pop()
        .ok_or(UseCaseError::NotFound("file"))?;
    let status = if response.already_attached {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(TaskFileBody { data })).into_response())
}

/// Never by the name the file had. A photo opens in place; the others are only downloaded. With no
/// `Cache-Control` of its own, `app` answers `no-store`: the right to open the task can end.
fn file_response(response: GetTaskFileResponse, preview: bool) -> Response {
    let data = &response.data;
    let (content_type, extension) = if preview {
        ("image/jpeg", "jpg")
    } else {
        (data.content_type.as_str(), data.extension())
    };
    let disposition = if data.kind == TaskFileKind::Photo {
        "inline"
    } else {
        "attachment"
    };
    let mut built = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "{disposition}; filename=\"tarefa-{}.{extension}\"",
                response.task_number
            ),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if disposition == "attachment" {
        built = built.header(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
    }
    if let Some(size_bytes) = response.file.size_bytes {
        built = built.header(header::CONTENT_LENGTH, size_bytes);
    }
    built
        .body(Body::from_stream(response.file.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn serve(
    State(usecases): TasksState,
    actor: Actor,
    (task_id, file_id): (Uuid, Uuid),
    preview: bool,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .get_task_file
        .handle(
            &actor,
            GetTaskFileRequest {
                task_id,
                file_id,
                preview,
            },
        )
        .await?;
    Ok(file_response(response, preview))
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/files/{file_id}",
    operation_id = "tasks_task_file_file",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with its `Content-Type`, `Content-Disposition` `inline` for a photo and `attachment` for the others (with `Content-Security-Policy: sandbox`), each with `filename=\"tarefa-<number>.<ext>\"`, and `Cache-Control: no-store`", content_type = "application/octet-stream"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read` or `task:update`: a task he isn't responsible for or one that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such file on the task, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn file(
    usecases: TasksState,
    actor: Actor,
    ApiPath(ids): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(usecases, actor, ids, false).await
}

#[utoipa::path(
    get,
    path = "/tasks/{id}/files/{file_id}/preview",
    operation_id = "tasks_task_file_preview",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side, with `Cache-Control: no-store`", content_type = "image/jpeg"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:read` or `task:update`: a task he isn't responsible for or one that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such file on the task, removed, or not a photo (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn preview(
    usecases: TasksState,
    actor: Actor,
    ApiPath(ids): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(usecases, actor, ids, true).await
}

#[utoipa::path(
    delete,
    path = "/tasks/{id}/files/{file_id}",
    operation_id = "tasks_task_file_remove",
    tag = "tasks",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The task's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 204, description = "Removed for good: the file and its preview are deleted"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `task:update`: a file someone else sent, or a task he can no longer open (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such file on the task, or it was already removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath((id, file_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_task_file
        .handle(
            &actor,
            RemoveTaskFileRequest {
                task_id: id,
                file_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
