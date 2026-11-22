mod company_repository;
mod member_repository;
mod partner_repository;
mod user_purge_request_repository;
mod user_repository;

pub(crate) use company_repository::PgCompanyRepository;
pub(crate) use member_repository::PgMemberRepository;
pub(crate) use partner_repository::PgPartnerRepository;
pub(crate) use user_purge_request_repository::PgUserPurgeRequestRepository;
pub(crate) use user_repository::PgUserRepository;

use std::sync::Arc;

use sqlx::PgPool;

use crate::application::usecases::user::purge::PurgeUserUseCase;
use crate::application::usecases::user::purge_unconfirmed::PurgeUnconfirmedUsersUseCase;
use crate::application::usecases::user::start_scheduled_purges::StartScheduledUserPurgesUseCase;

pub(crate) fn purge_unconfirmed_users_usecase(pool: PgPool) -> PurgeUnconfirmedUsersUseCase {
    PurgeUnconfirmedUsersUseCase::new(Arc::new(PgUserRepository::new(pool, Arc::new([]))))
}

pub(crate) fn start_scheduled_user_purges_usecase(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
) -> StartScheduledUserPurgesUseCase {
    let purge_requests = Arc::new(PgUserPurgeRequestRepository::new(pool.clone()));
    StartScheduledUserPurgesUseCase::new(
        purge_requests.clone(),
        PurgeUserUseCase::new(
            Arc::new(PgUserRepository::new(
                pool.clone(),
                permission_catalog.clone(),
            )),
            Arc::new(PgCompanyRepository::new(pool, permission_catalog)),
            purge_requests,
        ),
    )
}

#[cfg(test)]
mod tests;
