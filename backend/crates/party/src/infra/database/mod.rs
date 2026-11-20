use sqlx::PgPool;

use crate::application::usecases::user::purge_unconfirmed::PurgeUnconfirmedUsersUseCase;

pub(crate) fn purge_unconfirmed_users_usecase(_pool: PgPool) -> PurgeUnconfirmedUsersUseCase {
    PurgeUnconfirmedUsersUseCase::new()
}
