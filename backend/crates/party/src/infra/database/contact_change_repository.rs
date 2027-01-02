use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::contact_change_repository::ContactChangeRepository;
use crate::enterprise::entities::contact_change::{ContactChange, ContactChangeRecord};
use crate::enterprise::value_objects::contact::Contact;

#[derive(sqlx::FromRow)]
struct ContactChangeRow {
    id: Uuid,
    user_id: Uuid,
    channel: String,
    destination: String,
    created_at: DateTime<Utc>,
}

impl ContactChangeRow {
    fn into_contact_change(self) -> Result<ContactChange, RepositoryError> {
        ContactChange::restore(ContactChangeRecord {
            id: self.id,
            user_id: self.user_id,
            channel: self.channel.parse::<Channel>().map_err(corrupt)?,
            destination: self.destination,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgContactChangeRepository {
    pool: PgPool,
}

impl PgContactChangeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContactChangeRepository for PgContactChangeRepository {
    async fn find(
        &self,
        user_id: Uuid,
        channel: Channel,
    ) -> Result<Option<ContactChange>, RepositoryError> {
        sqlx::query_as::<_, ContactChangeRow>(
            "SELECT id, user_id, channel, destination, created_at FROM party.contact_changes
             WHERE user_id = $1 AND channel = $2",
        )
        .bind(user_id)
        .bind(channel.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(ContactChangeRow::into_contact_change)
        .transpose()
    }

    async fn register(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO party.contact_changes (id, user_id, channel, destination, created_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (user_id, channel) DO UPDATE SET
               id = EXCLUDED.id,
               destination = EXCLUDED.destination,
               created_at = EXCLUDED.created_at",
        )
        .bind(change.id())
        .bind(change.user_id())
        .bind(change.channel().as_str())
        .bind(change.destination())
        .bind(change.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn apply(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let deleted = sqlx::query("DELETE FROM party.contact_changes WHERE id = $1")
            .bind(change.id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            tx.commit().await?;
            return Ok(false);
        }

        let statement = match change.contact() {
            Contact::Email(_) => {
                "UPDATE party.users SET email = $2, email_proven_at = now()
                 WHERE id = $1 AND deleted_at IS NULL"
            }
            Contact::Phone(_) => {
                "UPDATE party.users SET phone = $2, phone_proven_at = now()
                 WHERE id = $1 AND deleted_at IS NULL"
            }
        };
        let updated = sqlx::query(statement)
            .bind(change.user_id())
            .bind(change.destination())
            .execute(&mut *tx)
            .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn remove(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let deleted = sqlx::query("DELETE FROM party.contact_changes WHERE id = $1")
            .bind(change.id())
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if deleted {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(deleted)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::ContactChangeRequested;

    use super::*;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, unconfirmed_user, unconfirmed_user_without_email,
    };
    use crate::enterprise::entities::user::User;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(
            &anonymous(),
            "party.contact_change.test",
            "contact_change",
            id,
        )
    }

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.ContactChangeConfirmed",
        }
    }

    fn change_of(user: &User, contact: &str) -> ContactChange {
        ContactChange::new(user.id(), Contact::parse(contact).unwrap()).unwrap()
    }

    async fn registered(pool: &PgPool, users: &[&User]) {
        let repository = PgUserRepository::new(pool.clone());
        for user in users {
            repository
                .register(user, &action(user.id()), &[])
                .await
                .unwrap();
        }
    }

    async fn email_of(pool: &PgPool, user: &User) -> String {
        sqlx::query_scalar("SELECT email FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn pending(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM party.contact_changes")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_finds_a_pending_change_with_its_event(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "(14) 97777-6666");
        let event = EventEnvelope::new(
            &anonymous(),
            &ContactChangeRequested {
                user_id: user.id(),
                channel: change.channel(),
                destination: change.destination().to_string(),
            },
        );

        repository
            .register(&change, &action(change.id()), &[event])
            .await
            .unwrap();

        let found = repository
            .find(user.id(), Channel::WhatsApp)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), change.id());
        assert_eq!(found.destination(), "+5514977776666");
        assert!(
            repository
                .find(user.id(), Channel::Email)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"ContactChangeRequested".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_request_of_the_same_channel_replaces_the_first(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let (first, second) = (
            change_of(&user, "primeira@example.com"),
            change_of(&user, "segunda@example.com"),
        );
        let other_channel = change_of(&user, "(14) 97777-6666");

        for change in [&first, &other_channel, &second] {
            repository
                .register(change, &action(change.id()), &[])
                .await
                .unwrap();
        }

        let found = repository
            .find(user.id(), Channel::Email)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), second.id());
        assert_eq!(found.destination(), "segunda@example.com");
        assert_eq!(pending(&pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn apply_changes_the_contact_and_deletes_the_change_once(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "nova@example.com");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();
        let entry = entry();

        assert!(
            repository
                .apply(&change, &action(user.id()), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .apply(&change, &action(user.id()), &entry)
                .await
                .unwrap()
        );

        assert_eq!(email_of(&pool, &user).await, "nova@example.com");
        assert_eq!(pending(&pool).await, 0);
        let phone: String = sqlx::query_scalar("SELECT phone FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(phone, "+5514999999999");
    }

    async fn email_proven_at(pool: &PgPool, user: &User) -> Option<chrono::DateTime<chrono::Utc>> {
        sqlx::query_scalar("SELECT email_proven_at FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac15_applying_an_email_proves_it_and_applying_a_phone_does_not(pool: PgPool) {
        migrate(&pool).await;
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "José",
            "jose@exemplo.com",
            "+5514999999999",
            "52998224725",
        );
        user.confirm(chrono::Utc::now(), Some(Channel::WhatsApp));
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let phone = change_of(&user, "(14) 97777-6666");
        let email = change_of(&user, "jose@exemplo.com");
        for change in [&phone, &email] {
            repository
                .register(change, &action(change.id()), &[])
                .await
                .unwrap();
        }

        repository
            .apply(&phone, &action(user.id()), &entry())
            .await
            .unwrap();
        assert_eq!(email_proven_at(&pool, &user).await, None);
        repository
            .apply(&email, &action(user.id()), &entry())
            .await
            .unwrap();

        assert!(email_proven_at(&pool, &user).await.is_some());
        assert_eq!(email_of(&pool, &user).await, "jose@exemplo.com");
    }

    async fn phone_proven_at(pool: &PgPool, user: &User) -> Option<chrono::DateTime<chrono::Utc>> {
        sqlx::query_scalar("SELECT phone_proven_at FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac22_applying_a_phone_proves_it_and_applying_an_email_does_not(pool: PgPool) {
        migrate(&pool).await;
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "Maria",
            "maria@exemplo.com",
            "+5514988887777",
            "52998224725",
        );
        user.confirm(chrono::Utc::now(), Some(Channel::Email));
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let email = change_of(&user, "nova@exemplo.com");
        let phone = change_of(&user, "(14) 98888-7777");
        for change in [&email, &phone] {
            repository
                .register(change, &action(change.id()), &[])
                .await
                .unwrap();
        }

        repository
            .apply(&email, &action(user.id()), &entry())
            .await
            .unwrap();
        assert_eq!(phone_proven_at(&pool, &user).await, None);
        repository
            .apply(&phone, &action(user.id()), &entry())
            .await
            .unwrap();

        assert!(phone_proven_at(&pool, &user).await.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn apply_of_a_replaced_change_records_only_the_inbox_entry(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let (older, newer) = (
            change_of(&user, "primeira@example.com"),
            change_of(&user, "segunda@example.com"),
        );
        for change in [&older, &newer] {
            repository
                .register(change, &action(change.id()), &[])
                .await
                .unwrap();
        }

        assert!(
            !repository
                .apply(&older, &action(user.id()), &entry())
                .await
                .unwrap()
        );

        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
        assert_eq!(pending(&pool).await, 1);
        let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(inbox, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn apply_of_a_contact_taken_meanwhile_is_a_conflict_that_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (user, other) = (ana(), bruno());
        registered(&pool, &[&user, &other]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "bruno@example.com");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();
        let before = outbox_types(&pool).await.len();

        assert!(matches!(
            repository
                .apply(&change, &action(user.id()), &entry())
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
        assert_eq!(pending(&pool).await, 1);
        assert_eq!(outbox_types(&pool).await.len(), before);
        let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(inbox, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn two_accounts_confirming_the_same_phone_at_the_same_time_leave_it_with_one(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let users = PgUserRepository::new(pool.clone());
        for round in 0..10 {
            let mut maria = unconfirmed_user(
                "Maria",
                "maria@example.com",
                "+5514999999999",
                "39053344705",
            );
            maria.confirm(Utc::now(), Some(Channel::Email));
            let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
            registered(&pool, &[&maria, &jose]).await;
            jose.confirm(Utc::now(), Some(Channel::WhatsApp));
            let change = change_of(&maria, "+5514999999999");
            repository
                .register(&change, &action(change.id()), &[])
                .await
                .unwrap();
            let (maria_action, jose_action) = (action(maria.id()), action(jose.id()));
            let (maria_entry, jose_entry) = (
                entry(),
                InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "party.UserConfirmed",
                },
            );

            let (changed, confirmed) = tokio::join!(
                repository.apply(&change, &maria_action, &maria_entry),
                users.confirm(&jose, &jose_action, &jose_entry, &[]),
            );

            assert!(changed.is_ok() != confirmed.is_ok(), "round {round}");
            assert!(
                matches!(changed.and(confirmed), Err(RepositoryError::Conflict(_))),
                "round {round}"
            );
            let proven: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.users
                 WHERE phone = '+5514999999999' AND phone_proven_at IS NOT NULL",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(proven, 1, "round {round}");
            sqlx::raw_sql("DELETE FROM party.contact_changes; DELETE FROM party.users")
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn remove_deletes_the_change_and_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "nova@example.com");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();
        let entry = entry();

        assert!(
            repository
                .remove(&change, &action(change.id()), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .remove(&change, &action(change.id()), &entry)
                .await
                .unwrap()
        );

        assert_eq!(pending(&pool).await, 0);
        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
    }

    #[sqlx::test(migrations = false)]
    async fn a_pending_change_does_not_reserve_the_contact_for_a_sign_up(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        let newcomer = unconfirmed_user("Bia", "nova@example.com", "+5514955555555", "11144477735");
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "nova@example.com");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();

        registered(&pool, &[&newcomer]).await;

        assert_eq!(pending(&pool).await, 1);
        assert!(matches!(
            repository
                .apply(&change, &action(user.id()), &entry())
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
        assert_eq!(pending(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn apply_to_a_removed_user_is_a_conflict_that_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let mut user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "nova@example.com");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();
        user.remove();
        PgUserRepository::new(pool.clone())
            .remove(&user, &[], &action(user.id()), &[])
            .await
            .unwrap();
        let before = outbox_types(&pool).await.len();

        assert!(matches!(
            repository
                .apply(&change, &action(user.id()), &entry())
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
        assert_eq!(pending(&pool).await, 1);
        assert_eq!(outbox_types(&pool).await.len(), before);
        let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(inbox, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_phone_of_a_confirmed_change_replaces_only_the_phone(pool: PgPool) {
        migrate(&pool).await;
        let user = ana();
        registered(&pool, &[&user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        let change = change_of(&user, "(14) 97777-6666");
        repository
            .register(&change, &action(change.id()), &[])
            .await
            .unwrap();

        assert!(
            repository
                .apply(&change, &action(user.id()), &entry())
                .await
                .unwrap()
        );

        let phone: String = sqlx::query_scalar("SELECT phone FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(phone, "+5514977776666");
        assert_eq!(email_of(&pool, &user).await, "ana@example.com");
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"ActionPerformed".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_user_deletes_their_pending_changes(pool: PgPool) {
        migrate(&pool).await;
        let (user, pending_user) = (
            ana(),
            unconfirmed_user("Bia", "bia@example.com", "+5514955555555", "11144477735"),
        );
        registered(&pool, &[&user, &pending_user]).await;
        let repository = PgContactChangeRepository::new(pool.clone());
        for change in [
            change_of(&user, "nova@example.com"),
            change_of(&pending_user, "outra@example.com"),
        ] {
            repository
                .register(&change, &action(change.id()), &[])
                .await
                .unwrap();
        }
        let users = PgUserRepository::new(pool.clone());

        users
            .purge(&user, &[], &action(user.id()), &[])
            .await
            .unwrap();
        users
            .purge_unconfirmed(&pending_user, &action(pending_user.id()), &[])
            .await
            .unwrap();

        assert_eq!(pending(&pool).await, 0);
    }
}
