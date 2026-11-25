use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::MediaSettings;
use super::clock::SystemClock;
use crate::application::gateways::media_server::MediaServer;
use crate::application::repositories::traits::stream_event_repository::PruneCount;
use crate::application::usecases::stream_event::prune::{
    PruneStreamEventsRequest, PruneStreamEventsUseCase,
};
use crate::application::usecases::stream_event::watch::{
    WatchStreamsRequest, WatchStreamsUseCase, WatchSummary,
};
use crate::infra::database::stream_event_repository::PgStreamEventRepository;

pub struct StreamWatch {
    usecase: WatchStreamsUseCase,
}

impl StreamWatch {
    pub fn new(pool: PgPool, settings: &MediaSettings, media_server: Arc<dyn MediaServer>) -> Self {
        Self {
            usecase: WatchStreamsUseCase::new(
                Arc::new(PgStreamEventRepository::new(pool)),
                media_server,
                settings.codecs,
                Arc::new(SystemClock),
            ),
        }
    }

    pub async fn run(&self, request_id: Option<Uuid>) -> Result<WatchSummary, UseCaseError> {
        Ok(self
            .usecase
            .handle(&Caller::system(request_id), WatchStreamsRequest)
            .await?
            .data)
    }
}

pub async fn prune_stream_events(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<Vec<PruneCount>, UseCaseError> {
    Ok(PruneStreamEventsUseCase::new(
        Arc::new(PgStreamEventRepository::new(pool)),
        Arc::new(SystemClock),
    )
    .handle(&Caller::system(request_id), PruneStreamEventsRequest)
    .await?
    .data)
}
