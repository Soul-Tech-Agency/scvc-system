mod company_repository;
mod member_repository;
mod partner_repository;
mod user_repository;

pub(crate) use company_repository::PgCompanyRepository;
pub(crate) use member_repository::PgMemberRepository;
pub(crate) use partner_repository::PgPartnerRepository;
pub(crate) use user_repository::PgUserRepository;

use std::sync::Arc;

use sqlx::PgPool;

use crate::application::usecases::user::purge_unconfirmed::PurgeUnconfirmedUsersUseCase;

pub(crate) fn purge_unconfirmed_users_usecase(pool: PgPool) -> PurgeUnconfirmedUsersUseCase {
    PurgeUnconfirmedUsersUseCase::new(Arc::new(PgUserRepository::new(pool, Arc::new([]))))
}

#[cfg(test)]
mod tests;
