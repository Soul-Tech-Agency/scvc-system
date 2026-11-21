use shared_kernel::RepositoryError;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::secrets::{hash_secret, is_secret_format, same};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticatedSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
}

#[derive(FromRow)]
struct SessionRow {
    id: Uuid,
    user_id: Uuid,
    token_hash: String,
}

pub async fn authenticate_session(
    pool: &PgPool,
    token: &str,
) -> Result<Option<AuthenticatedSession>, RepositoryError> {
    if !is_secret_format(token) {
        return Ok(None);
    }
    let token_hash = hash_secret(token);
    let row = sqlx::query_as::<_, SessionRow>(
        "SELECT id, user_id, token_hash FROM auth.sessions \
         WHERE token_hash = $1 AND ended_at IS NULL AND expires_at > now()",
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?;

    Ok(row
        .filter(|row| same(&row.token_hash, &token_hash))
        .map(|row| AuthenticatedSession {
            session_id: row.id,
            user_id: row.user_id,
        }))
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::application::repositories::traits::session_repository::SessionRepository;
    use crate::application::secrets::generate_secret;
    use crate::enterprise::entities::login_code::LoginCode;
    use crate::enterprise::entities::session::Session;
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::session_repository::PgSessionRepository;
    use crate::infra::database::test_support::create_outbox;

    async fn open(pool: &PgPool, created_at: chrono::DateTime<Utc>) -> (String, Session) {
        let action = ActionPerformed::new(
            &Caller::system(None),
            "auth.test",
            "session",
            Uuid::now_v7(),
        );
        let user_id = Uuid::now_v7();
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            created_at,
        )
        .unwrap();
        PgLoginCodeRepository::new(pool.clone())
            .register(&code, &action, &[], None, &[])
            .await
            .unwrap();
        let token = generate_secret().unwrap();
        let session = Session::new(user_id, hash_secret(&token), None, None, created_at).unwrap();
        PgSessionRepository::new(pool.clone())
            .register(&session, code.id(), &action, &[])
            .await
            .unwrap();
        (token, session)
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn authenticates_an_active_session(pool: PgPool) {
        create_outbox(&pool).await;
        let (token, session) = open(&pool, Utc::now()).await;

        assert_eq!(
            authenticate_session(&pool, &token).await.unwrap(),
            Some(AuthenticatedSession {
                session_id: session.id(),
                user_id: session.user_id(),
            })
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn rejects_an_ended_or_expired_session(pool: PgPool) {
        create_outbox(&pool).await;
        let (expired, _) = open(&pool, Utc::now() - Duration::days(31)).await;
        let (ended, mut session) = open(&pool, Utc::now()).await;
        session.end(Utc::now());
        PgSessionRepository::new(pool.clone())
            .end(
                &session,
                &ActionPerformed::new(&Caller::system(None), "auth.test", "session", session.id()),
            )
            .await
            .unwrap();

        assert_eq!(authenticate_session(&pool, &expired).await.unwrap(), None);
        assert_eq!(authenticate_session(&pool, &ended).await.unwrap(), None);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_malformed_or_unknown_token_is_none(pool: PgPool) {
        assert_eq!(authenticate_session(&pool, "").await.unwrap(), None);
        assert_eq!(
            authenticate_session(&pool, "not a token").await.unwrap(),
            None
        );
        assert_eq!(
            authenticate_session(&pool, &generate_secret().unwrap())
                .await
                .unwrap(),
            None
        );
    }
}
