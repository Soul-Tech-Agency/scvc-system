mod company_purged;
mod company_removed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::gateways::media_server::MediaServer;
use crate::application::usecases::company::purge::PurgeCompanyUseCase;
use crate::application::usecases::company::remove_cameras::RemoveCompanyCamerasUseCase;
use crate::infra::clock::SystemClock;
use crate::infra::database::camera_repository::PgCameraRepository;
use company_purged::CompanyPurgedSubscriber;
use company_removed::CompanyRemovedSubscriber;

pub fn subscribers(
    pool: PgPool,
    media_server: Option<Arc<dyn MediaServer>>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let cameras = Arc::new(PgCameraRepository::new(pool));
    vec![
        Arc::new(CompanyRemovedSubscriber::new(
            RemoveCompanyCamerasUseCase::new(cameras.clone(), media_server, Arc::new(SystemClock)),
        )),
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyUseCase::new(
            cameras,
        ))),
    ]
}
