mod camera;
pub(crate) mod internal;

pub const MEDIA_AUTH_PATH: &str = internal::AUTH_PATH;

use std::sync::Arc;

use axum::Router;
use axum::http::HeaderName;
use axum::http::header::{CACHE_CONTROL, PRAGMA};
use axum::routing::{get, post};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use super::MediaSettings;
use super::clock::SystemClock;
use crate::application::gateways::media_server::MediaServer;
use crate::application::ports::clock::Clock;
use crate::application::usecases::camera::get::GetCameraUseCase;
use crate::application::usecases::camera::issue_viewer_token::IssueViewerTokenUseCase;
use crate::application::usecases::camera::list::ListCamerasUseCase;
use crate::application::usecases::camera::register::RegisterCameraUseCase;
use crate::application::usecases::camera::remove::RemoveCameraUseCase;
use crate::application::usecases::camera::rotate_key::RotateCameraKeyUseCase;
use crate::application::usecases::camera::update::UpdateCameraUseCase;
use crate::application::usecases::media::authorize::AuthorizeMediaRequestUseCase;
use crate::infra::database::camera_repository::PgCameraRepository;
use crate::infra::database::stream_event_repository::PgStreamEventRepository;

const NO_STORE: [(HeaderName, &str); 2] = [(CACHE_CONTROL, "no-store"), (PRAGMA, "no-cache")];

pub(crate) struct UseCases {
    register: RegisterCameraUseCase,
    list: ListCamerasUseCase,
    get: GetCameraUseCase,
    update: UpdateCameraUseCase,
    rotate_key: RotateCameraKeyUseCase,
    remove: RemoveCameraUseCase,
    issue_viewer_token: IssueViewerTokenUseCase,
}

type MonitoringState = axum::extract::State<Arc<UseCases>>;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub fn router(pool: PgPool, settings: MediaSettings, media_server: Arc<dyn MediaServer>) -> Router {
    let cameras = Arc::new(PgCameraRepository::new(pool));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let usecases = UseCases {
        register: RegisterCameraUseCase::new(
            cameras.clone(),
            settings.endpoint.clone(),
            clock.clone(),
        ),
        list: ListCamerasUseCase::new(cameras.clone()),
        get: GetCameraUseCase::new(cameras.clone()),
        update: UpdateCameraUseCase::new(cameras.clone()),
        rotate_key: RotateCameraKeyUseCase::new(
            cameras.clone(),
            media_server.clone(),
            settings.endpoint.clone(),
            clock.clone(),
        ),
        remove: RemoveCameraUseCase::new(cameras.clone(), media_server, clock.clone()),
        issue_viewer_token: IssueViewerTokenUseCase::new(
            cameras,
            settings.viewer_key.clone(),
            &settings.public_url,
            clock,
        ),
    };
    camera_routes().with_state(Arc::new(usecases))
}

fn camera_routes() -> Router<Arc<UseCases>> {
    Router::new()
        .route("/cameras", post(camera::register).get(camera::list))
        .route(
            "/cameras/{id}",
            get(camera::get)
                .patch(camera::update)
                .delete(camera::remove),
        )
        .route("/cameras/{id}/rotate-key", post(camera::rotate_key))
        .route(
            "/cameras/{id}/viewer-tokens",
            post(camera::issue_viewer_token),
        )
}

pub fn internal_router(pool: PgPool, settings: MediaSettings) -> Router {
    let usecase = AuthorizeMediaRequestUseCase::new(
        Arc::new(PgCameraRepository::new(pool.clone())),
        Arc::new(PgStreamEventRepository::new(pool)),
        settings.viewer_key,
        settings.access,
        Arc::new(SystemClock),
    );
    internal::routes().with_state(Arc::new(usecase))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        camera::register,
        camera::list,
        camera::get,
        camera::update,
        camera::rotate_key,
        camera::remove,
        camera::issue_viewer_token,
    ),
    components(schemas(
        camera::RegisterCameraBody,
        camera::UpdateCameraBody,
        camera::ViewerTokenRequestBody,
        camera::CameraStatusData,
        camera::LastRejectionData,
        camera::CameraData,
        camera::PublishUrlsData,
        camera::CameraBody,
        camera::CameraWithPublishBody,
        camera::CameraListBody,
        camera::ViewerTokenData,
        camera::ViewerTokenBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "monitoring", description = "Câmeras"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
