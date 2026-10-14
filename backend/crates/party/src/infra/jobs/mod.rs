use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::user::purge_unconfirmed::{
    PurgeUnconfirmedUsersRequest, PurgeUnconfirmedUsersUseCase,
};
use crate::infra::database::user_repository::PgUserRepository;

pub async fn purge_unconfirmed_users(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = PurgeUnconfirmedUsersUseCase::new(Arc::new(PgUserRepository::new(pool)));
    let response = usecase
        .handle(&Caller::system(request_id), PurgeUnconfirmedUsersRequest)
        .await?;
    Ok(response.data.len())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::events::ActionPerformed;
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{anonymous, unconfirmed_user};
    use crate::enterprise::entities::user::{User, UserRecord};
    use crate::infra::database::testing::migrate;

    fn created_hours_ago(user: &User, hours: i64, confirmed: bool) -> User {
        let created_at = Utc::now() - TimeDelta::hours(hours);
        User::restore(UserRecord {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().clone(),
            phone: user.phone().clone(),
            document: user.document().clone(),
            confirmed_at: confirmed.then_some(created_at),
            created_at,
            deleted_at: None,
        })
        .unwrap()
    }

    async fn register(pool: &PgPool, user: &User) {
        PgUserRepository::new(pool.clone())
            .register(
                user,
                &ActionPerformed::new(&anonymous(), "party.user.register", "user", user.id()),
                &[],
            )
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purges_only_the_users_not_confirmed_within_24_hours(pool: PgPool) {
        migrate(&pool).await;
        let old = created_hours_ago(
            &unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725"),
            25,
            false,
        );
        let recent = created_hours_ago(
            &unconfirmed_user("Bia", "bia@example.com", "+5514988888888", "11144477735"),
            23,
            false,
        );
        let confirmed = created_hours_ago(
            &unconfirmed_user("Cia", "cia@example.com", "+5514977777777", "12345678909"),
            72,
            true,
        );
        for user in [&old, &recent, &confirmed] {
            register(&pool, user).await;
        }

        let purged = purge_unconfirmed_users(pool.clone(), None).await.unwrap();
        let again = purge_unconfirmed_users(pool.clone(), None).await.unwrap();

        assert_eq!(purged, 1);
        assert_eq!(again, 0);
        let left: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM party.users ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let mut expected = vec![recent.id(), confirmed.id()];
        expected.sort();
        assert_eq!(left, expected);
        let events: Vec<serde_json::Value> =
            sqlx::query_scalar("SELECT payload FROM outbox.events WHERE event_type = 'UserPurged'")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["payload"]["user_id"], serde_json::json!(old.id()));
        assert_eq!(events[0]["actor"], serde_json::json!({ "kind": "system" }));
    }

    #[sqlx::test(migrations = false)]
    async fn frees_the_email_the_phone_and_the_document_of_a_purged_user(pool: PgPool) {
        migrate(&pool).await;
        let old = created_hours_ago(
            &unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725"),
            30,
            false,
        );
        register(&pool, &old).await;

        purge_unconfirmed_users(pool.clone(), None).await.unwrap();

        let again = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        register(&pool, &again).await;
    }
}
