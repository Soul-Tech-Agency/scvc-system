use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticatedSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
}

pub async fn authenticate_session(
    pool: &PgPool,
    token: &str,
) -> Result<Option<AuthenticatedSession>, RepositoryError> {
    let _ = (pool, token);
    todo!()
}
