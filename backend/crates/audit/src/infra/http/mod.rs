mod change_records;
mod request_records;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use serde::Serialize;
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};

use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::application::usecases::{change_record, request_record};
use crate::enterprise::value_objects::ActorKind;
use crate::infra::database::{PgChangeRecordRepository, PgRequestRecordRepository};

#[derive(OpenApi)]
#[openapi(
    paths(
        request_records::list,
        request_records::get,
        change_records::list,
        change_records::get,
    ),
    components(schemas(shared_kernel::http::ErrorBody, shared_kernel::PageMeta)),
    tags((name = "audit", description = "Registros de requisições e de alterações"))
)]
pub struct ApiDoc;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActorKindData {
    User,
    Integration,
    System,
    Anonymous,
}

impl From<ActorKind> for ActorKindData {
    fn from(kind: ActorKind) -> Self {
        match kind {
            ActorKind::User => Self::User,
            ActorKind::Integration => Self::Integration,
            ActorKind::System => Self::System,
            ActorKind::Anonymous => Self::Anonymous,
        }
    }
}

pub(crate) struct UseCases {
    list_request_records: request_record::list::ListRequestRecordsUseCase,
    get_request_record: request_record::get::GetRequestRecordUseCase,
    list_change_records: change_record::list::ListChangeRecordsUseCase,
    get_change_record: change_record::get::GetChangeRecordUseCase,
}

impl UseCases {
    pub(crate) fn with(
        requests: Arc<dyn RequestRecordRepository>,
        changes: Arc<dyn ChangeRecordRepository>,
        directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            list_request_records: request_record::list::ListRequestRecordsUseCase::new(
                requests.clone(),
                directory.clone(),
            ),
            get_request_record: request_record::get::GetRequestRecordUseCase::new(
                requests,
                directory.clone(),
            ),
            list_change_records: change_record::list::ListChangeRecordsUseCase::new(
                changes.clone(),
                directory.clone(),
            ),
            get_change_record: change_record::get::GetChangeRecordUseCase::new(changes, directory),
        }
    }
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(pool: PgPool, directory: Arc<dyn ActorDirectory>) -> Router {
    routes(UseCases::with(
        Arc::new(PgRequestRecordRepository::new(pool.clone())),
        Arc::new(PgChangeRecordRepository::new(pool)),
        directory,
    ))
}

pub(crate) fn routes(usecases: UseCases) -> Router {
    Router::new()
        .route("/request-records", get(request_records::list))
        .route("/request-records/{id}", get(request_records::get))
        .route("/change-records", get(change_records::list))
        .route("/change-records/{id}", get(change_records::get))
        .with_state(Arc::new(usecases))
}
