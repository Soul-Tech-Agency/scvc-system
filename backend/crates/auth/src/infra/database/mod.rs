use sqlx::PgPool;
use sqlx::migrate::Migrator;

use crate::application::usecases::clean_up::CleanUpUseCase;

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub(crate) fn clean_up_usecase(pool: PgPool) -> CleanUpUseCase {
    let _ = pool;
    todo!()
}
