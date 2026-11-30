use std::fmt;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{MonitoringState, NO_STORE, present};
use crate::application::usecases::camera::PublishUrls;
use crate::application::usecases::camera::get::GetCameraRequest;
use crate::application::usecases::camera::issue_viewer_token::{
    IssueViewerTokenRequest, ViewerTokenGrant,
};
use crate::application::usecases::camera::list::ListCamerasRequest;
use crate::application::usecases::camera::register::RegisterCameraRequest;
use crate::application::usecases::camera::remove::RemoveCameraRequest;
use crate::application::usecases::camera::rotate_key::RotateCameraKeyRequest;
use crate::application::usecases::camera::update::UpdateCameraRequest;
use crate::enterprise::entities::camera::Camera;
use crate::enterprise::value_objects::camera_stream::CameraStatus;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCameraBody {
    #[schema(example = "Portaria", min_length = 1, max_length = 100)]
    name: String,
    #[schema(example = "Silo 2", max_length = 100)]
    location: Option<String>,
    #[schema(example = 7, minimum = 1, maximum = 30, default = 7)]
    retention_days: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCameraBody {
    #[schema(example = "Portaria", min_length = 1, max_length = 100)]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, max_length = 100)]
    location: Option<Option<String>>,
    #[schema(example = 14, minimum = 1, maximum = 30)]
    retention_days: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewerTokenRequestBody {
    #[schema(example = "read")]
    action: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CameraStatusData {
    #[schema(example = "online")]
    state: &'static str,
    #[schema(required = true)]
    since: Option<DateTime<Utc>>,
    #[schema(required = true, example = "H264")]
    codec: Option<String>,
}

impl From<CameraStatus> for CameraStatusData {
    fn from(status: CameraStatus) -> Self {
        Self {
            state: status.state.as_str(),
            since: status.since,
            codec: status.codec,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LastRejectionData {
    #[schema(example = "invalid_credential")]
    reason: &'static str,
    #[schema(required = true)]
    codec: Option<String>,
    occurred_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CameraData {
    id: Uuid,
    name: String,
    #[schema(required = true)]
    location: Option<String>,
    retention_days: i16,
    status: CameraStatusData,
    #[schema(required = true)]
    last_rejection: Option<LastRejectionData>,
    audio_detected: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Camera> for CameraData {
    fn from(camera: &Camera) -> Self {
        Self {
            id: camera.id(),
            name: camera.name().to_string(),
            location: camera.location().map(str::to_string),
            retention_days: camera.retention_days(),
            status: camera.status().into(),
            last_rejection: camera.last_rejection().map(|rejection| LastRejectionData {
                reason: rejection.reason.as_str(),
                codec: rejection.codec.clone(),
                occurred_at: rejection.occurred_at,
            }),
            audio_detected: camera.audio_detected(),
            created_at: camera.created_at(),
            deleted_at: camera.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PublishUrlsData {
    #[schema(
        example = "rtmp://media.exemplo.com.br:1935/in/0a000000-0000-4000-8000-000000000001?user=scvc&pass=<secret>"
    )]
    url: String,
    #[schema(
        example = "rtmp://media.exemplo.com.br:1935/in/0a000000-0000-4000-8000-000000000001/<secret>"
    )]
    path_form_url: String,
}

impl From<PublishUrls> for PublishUrlsData {
    fn from(urls: PublishUrls) -> Self {
        Self {
            url: urls.url,
            path_form_url: urls.path_form_url,
        }
    }
}

impl fmt::Debug for PublishUrlsData {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PublishUrlsData([redacted])")
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CameraBody {
    data: CameraData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CameraWithPublishBody {
    data: CameraData,
    publish: PublishUrlsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CameraListBody {
    data: Vec<CameraData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct ViewerTokenData {
    #[schema(example = "v1.eyJjYW0iOiIwYTAwIn0.c2lnbmF0dXJl")]
    token: String,
    expires_at: DateTime<Utc>,
    #[schema(example = 900)]
    session_seconds: i64,
    whep_url: String,
    hls_url: String,
    status: CameraStatusData,
}

impl From<ViewerTokenGrant> for ViewerTokenData {
    fn from(grant: ViewerTokenGrant) -> Self {
        Self {
            token: grant.token,
            expires_at: grant.expires_at,
            session_seconds: grant.session_seconds,
            whep_url: grant.whep_url,
            hls_url: grant.hls_url,
            status: grant.status.into(),
        }
    }
}

impl fmt::Debug for ViewerTokenData {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ViewerTokenData")
            .field("token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ViewerTokenBody {
    data: ViewerTokenData,
}

#[utoipa::path(
    post,
    path = "/cameras",
    operation_id = "monitoring_camera_register",
    tag = "monitoring",
    security(("session" = [])),
    request_body = RegisterCameraBody,
    responses(
        (status = 201, description = "The camera, and its publish URLs, shown only this once (both forms; the query form is the default)", body = CameraWithPublishBody,
            headers(
                ("Cache-Control" = String, description = "`no-store`: the publish secret is never kept by a cache"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed request or unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:create` (`forbidden`); an integration key never holds it", body = ErrorBody),
        (status = 404, description = "The company does not exist or its kind has no cameras (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another camera of the company, not removed, has the name (`camera_name_in_use`); a race gets `conflict`", body = ErrorBody),
        (status = 422, description = "Invalid `name`, `location` or `retention_days` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCameraBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .register
        .handle(
            &actor,
            RegisterCameraRequest {
                name: body.name,
                location: body.location,
                retention_days: body.retention_days,
            },
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        NO_STORE,
        Json(CameraWithPublishBody {
            data: CameraData::from(&response.data),
            publish: response.publish.into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/cameras",
    operation_id = "monitoring_camera_list",
    tag = "monitoring",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "The company's cameras not removed, newest first (`created_at DESC, id DESC`); never a secret nor an IP", body = CameraListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist or its kind has no cameras (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<CameraListBody>, UseCaseError> {
    let response = usecases
        .list
        .handle(
            &actor,
            ListCamerasRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(CameraListBody {
        data: response.data.iter().map(CameraData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/cameras/{id}",
    operation_id = "monitoring_camera_get",
    tag = "monitoring",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The camera")),
    responses(
        (status = 200, description = "The camera, with its derived status; never a secret nor an IP", body = CameraBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No camera of the company with this id, or removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CameraBody>, UseCaseError> {
    let response = usecases.get.handle(&actor, GetCameraRequest { id }).await?;
    Ok(Json(CameraBody {
        data: CameraData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/cameras/{id}",
    operation_id = "monitoring_camera_update",
    tag = "monitoring",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The camera")),
    request_body(content = UpdateCameraBody, description = "Only the fields that change; `location: null` clears it. A change of nothing writes nothing"),
    responses(
        (status = 200, description = "The camera as saved", body = CameraBody),
        (status = 400, description = "Malformed request or unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No camera of the company with this id, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another camera of the company has the name (`camera_name_in_use`); a race gets `conflict`", body = ErrorBody),
        (status = 422, description = "Invalid `name`, `location` or `retention_days` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCameraBody>,
) -> Result<Json<CameraBody>, UseCaseError> {
    let response = usecases
        .update
        .handle(
            &actor,
            UpdateCameraRequest {
                id,
                name: body.name,
                location: body.location,
                retention_days: body.retention_days,
            },
        )
        .await?;
    Ok(Json(CameraBody {
        data: CameraData::from(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/cameras/{id}/rotate-key",
    operation_id = "monitoring_camera_rotate_key",
    tag = "monitoring",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The camera")),
    responses(
        (status = 200, description = "The camera and its new publish URLs, shown only this once; the old secret stops working at once and the live publish is cut (best effort)", body = CameraWithPublishBody,
            headers(
                ("Cache-Control" = String, description = "`no-store`: the publish secret is never kept by a cache"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No camera of the company with this id, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The camera changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn rotate_key(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .rotate_key
        .handle(&actor, RotateCameraKeyRequest { id })
        .await?;
    Ok((
        NO_STORE,
        Json(CameraWithPublishBody {
            data: CameraData::from(&response.data),
            publish: response.publish.into(),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/cameras/{id}",
    operation_id = "monitoring_camera_remove",
    tag = "monitoring",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The camera")),
    responses(
        (status = 200, description = "The camera with `deleted_at`; its secret stops working at once and its live publish is cut (best effort)", body = CameraBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No camera of the company with this id, or already removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The camera changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CameraBody>, UseCaseError> {
    let response = usecases
        .remove
        .handle(&actor, RemoveCameraRequest { id })
        .await?;
    Ok(Json(CameraBody {
        data: CameraData::from(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/cameras/{id}/viewer-tokens",
    operation_id = "monitoring_camera_issue_viewer_token",
    tag = "monitoring",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The camera")),
    request_body(content = ViewerTokenRequestBody, description = "`action`: `read` (slice 1); any other string is 422 on `action`"),
    responses(
        (status = 200, description = "A 60 s viewer token and where to use it; the media server ends the session 15 min after it starts. Issued for an offline camera too. The request record of this route is written before the response", body = ViewerTokenBody,
            headers(
                ("Cache-Control" = String, description = "`no-store`"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed body, unknown field, `action` missing or not a string (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `camera:watch`, or the caller is an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No camera of the company with this id, or removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "`action` other than `read` (`invalid`, field `action`, \"Ação inválida.\")", body = ErrorBody),
        (status = 500, description = "Unexpected error, or the view start could not be recorded (`internal`); no token was issued", body = ErrorBody),
    )
)]
pub async fn issue_viewer_token(
    State(usecases): MonitoringState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ViewerTokenRequestBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .issue_viewer_token
        .handle(
            &actor,
            IssueViewerTokenRequest {
                id,
                action: body.action,
            },
        )
        .await?;
    Ok((
        NO_STORE,
        Json(ViewerTokenBody {
            data: response.data.into(),
        }),
    ))
}
