use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::company_repository::write_companies;
use super::{INBOX, corrupt};
use crate::application::repositories::traits::user_repository::{
    Purge, TakenFields, UserRepository,
};
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::{User, UserRecord};
use crate::enterprise::value_objects::contact::Contact;

macro_rules! select_users {
    () => {
        "SELECT id, name, email, email_proven_at, phone, phone_proven_at, document, confirmation_channel, confirmed_at, created_at, deleted_at, replacements FROM party.users"
    };
}

macro_rules! holds_phone {
    () => {
        "(phone_proven_at IS NOT NULL OR (confirmed_at IS NULL AND confirmation_channel IS DISTINCT FROM 'email'))"
    };
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    name: String,
    email: Option<String>,
    email_proven_at: Option<DateTime<Utc>>,
    phone: String,
    phone_proven_at: Option<DateTime<Utc>>,
    document: String,
    confirmation_channel: Option<String>,
    confirmed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    replacements: Vec<DateTime<Utc>>,
}

impl UserRow {
    fn into_user(self) -> Result<User, RepositoryError> {
        User::restore(UserRecord {
            id: self.id,
            name: self.name,
            email: self
                .email
                .as_deref()
                .map(Email::new)
                .transpose()
                .map_err(corrupt)?,
            email_proven_at: self.email_proven_at,
            phone: Phone::new(&self.phone).map_err(corrupt)?,
            phone_proven_at: self.phone_proven_at,
            document: Document::new(&self.document).map_err(corrupt)?,
            confirmation_channel: self
                .confirmation_channel
                .map(|channel| channel.parse::<Channel>())
                .transpose()
                .map_err(corrupt)?,
            confirmed_at: self.confirmed_at,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            replacements: self.replacements,
        })
        .map_err(corrupt)
    }
}

pub struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn lock_document(
    conn: &mut PgConnection,
    document: &Document,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('party.users.document'), hashtext($1))")
        .bind(document.as_str())
        .execute(conn)
        .await?;
    Ok(())
}

async fn lock_phone(conn: &mut PgConnection, phone: &Phone) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('party.users.phone'), hashtext($1))")
        .bind(phone.as_str())
        .execute(conn)
        .await?;
    Ok(())
}

async fn insert_user(conn: &mut PgConnection, user: &User) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO party.users
           (id, name, email, phone, document, confirmed_at, created_at, deleted_at, replacements,
            email_proven_at, confirmation_channel, phone_proven_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(user.id())
    .bind(user.name())
    .bind(user.email().map(Email::as_str))
    .bind(user.phone().as_str())
    .bind(user.document().as_str())
    .bind(user.confirmed_at())
    .bind(user.created_at())
    .bind(user.deleted_at())
    .bind(user.replacements())
    .bind(user.email_proven_at())
    .bind(user.confirmation_channel().map(|channel| channel.as_str()))
    .bind(user.phone_proven_at())
    .execute(conn)
    .await?;
    Ok(())
}

fn unchanged(rows: u64) -> Result<(), RepositoryError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(RepositoryError::Conflict("party.users".to_string()))
    }
}

#[async_trait]
impl UserRepository for PgUserRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(concat!(
            select_users!(),
            " WHERE id = $1 AND deleted_at IS NULL"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(UserRow::into_user)
        .transpose()
    }

    async fn find_by_contact(&self, contact: &Contact) -> Result<Option<User>, RepositoryError> {
        let row = match contact {
            Contact::Email(email) => {
                sqlx::query_as::<_, UserRow>(concat!(
                    select_users!(),
                    " WHERE email = $1 AND deleted_at IS NULL"
                ))
                .bind(email.as_str())
                .fetch_optional(&self.pool)
                .await?
            }
            Contact::Phone(phone) => {
                sqlx::query_as::<_, UserRow>(concat!(
                    select_users!(),
                    " WHERE phone = $1 AND deleted_at IS NULL
                      ORDER BY phone_proven_at IS NULL, confirmed_at IS NOT NULL,
                               confirmation_channel IS NOT DISTINCT FROM 'email', created_at, id
                      LIMIT 1"
                ))
                .bind(phone.as_str())
                .fetch_optional(&self.pool)
                .await?
            }
        };
        row.map(UserRow::into_user).transpose()
    }

    async fn list_by_document(&self, document: &Document) -> Result<Vec<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(concat!(
            select_users!(),
            " WHERE document = $1 AND deleted_at IS NULL ORDER BY created_at, id"
        ))
        .bind(document.as_str())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(UserRow::into_user)
        .collect()
    }

    async fn find_taken(
        &self,
        email: Option<&Email>,
        phone: &Phone,
        document: &Document,
    ) -> Result<TakenFields, RepositoryError> {
        let (email, phone, document, pending_document): (bool, bool, bool, bool) =
            sqlx::query_as(concat!(
                "SELECT COALESCE(bool_or(email = $1), false),
                        COALESCE(bool_or(phone = $2 AND ",
                holds_phone!(),
                "), false),
                        COALESCE(bool_or(document = $3 AND confirmed_at IS NOT NULL), false),
                        COALESCE(bool_or(document = $3 AND confirmed_at IS NULL), false)
                 FROM party.users
                 WHERE deleted_at IS NULL
                   AND (email = $1 OR phone = $2 OR document = $3)",
            ))
            .bind(email.map(Email::as_str))
            .bind(phone.as_str())
            .bind(document.as_str())
            .fetch_one(&self.pool)
            .await?;

        Ok(TakenFields {
            email,
            phone,
            document,
            pending_document,
        })
    }

    async fn list_unconfirmed(
        &self,
        created_before: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(concat!(
            select_users!(),
            " WHERE confirmed_at IS NULL AND deleted_at IS NULL AND created_at < $1",
            " ORDER BY created_at, id"
        ))
        .bind(created_before)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(UserRow::into_user)
        .collect()
    }

    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_document(&mut tx, user.document()).await?;
        lock_phone(&mut tx, user.phone()).await?;
        let taken: bool = sqlx::query_scalar(concat!(
            "SELECT EXISTS (SELECT 1 FROM party.users
             WHERE deleted_at IS NULL
               AND ((document = $1 AND confirmed_at IS NOT NULL) OR (phone = $2 AND ",
            holds_phone!(),
            ")))"
        ))
        .bind(user.document().as_str())
        .bind(user.phone().as_str())
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        insert_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated =
            sqlx::query("UPDATE party.users SET name = $2 WHERE id = $1 AND deleted_at IS NULL")
                .bind(user.id())
                .bind(user.name())
                .execute(&mut *tx)
                .await?;
        unchanged(updated.rows_affected())?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn confirm(
        &self,
        user: &User,
        action: &ActionPerformed,
        entry: &InboxEntry,
        purges: &[Purge],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        lock_document(&mut tx, user.document()).await?;
        let held: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, confirmed_at IS NOT NULL FROM party.users
             WHERE document = $1 AND deleted_at IS NULL
             ORDER BY id
             FOR UPDATE",
        )
        .bind(user.document().as_str())
        .fetch_all(&mut *tx)
        .await?;
        if !held.contains(&(user.id(), false)) {
            tx.commit().await?;
            return Ok(false);
        }
        let mut others: Vec<Uuid> = held
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| *id != user.id())
            .collect();
        let mut purged: Vec<Uuid> = purges.iter().map(|purge| purge.user_id).collect();
        others.sort();
        purged.sort();
        if others != purged || held.iter().any(|(_, confirmed)| *confirmed) {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }

        sqlx::query(
            "UPDATE party.users SET confirmed_at = $2, email_proven_at = $3, phone_proven_at = $4
             WHERE id = $1",
        )
        .bind(user.id())
        .bind(user.confirmed_at())
        .bind(user.email_proven_at())
        .bind(user.phone_proven_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        sqlx::query("DELETE FROM party.users WHERE id = ANY($1)")
            .bind(&purged)
            .execute(&mut *tx)
            .await?;
        for purge in purges {
            outbox::enqueue(&mut tx, &purge.action, &purge.events).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        write_companies(&mut tx, companies).await?;
        let updated = sqlx::query(
            "UPDATE party.users SET deleted_at = $2 WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(user.id())
        .bind(user.deleted_at())
        .execute(&mut *tx)
        .await?;
        unchanged(updated.rows_affected())?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        write_companies(&mut tx, companies).await?;
        let deleted = sqlx::query("DELETE FROM party.users WHERE id = $1 AND deleted_at IS NULL")
            .bind(user.id())
            .execute(&mut *tx)
            .await?;
        unchanged(deleted.rows_affected())?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM party.users WHERE id = $1 AND confirmed_at IS NULL")
            .bind(user.id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::events::{UserPurged, UserRegistered};
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, confirmed_user, unconfirmed_user,
        unconfirmed_user_without_email,
    };
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn action(user: &User) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.user.test", "user", user.id())
    }

    async fn registered(repository: &PgUserRepository, user: &User) {
        repository.register(user, &action(user), &[]).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_finds_a_user_by_id_and_contact(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let user = ana();
        let event = EventEnvelope::new(
            &anonymous(),
            &UserRegistered {
                user_id: user.id(),
                email: user.email().map(|email| email.as_str().to_string()),
                phone: user.phone().as_str().to_string(),
                confirmation_channel: Channel::Email,
            },
        );

        repository
            .register(&user, &action(&user), &[event])
            .await
            .unwrap();

        let found = repository.find_by_id(user.id()).await.unwrap().unwrap();
        assert_eq!(found.id(), user.id());
        assert_eq!(found.email(), user.email());
        assert_eq!(found.document(), user.document());
        assert!(found.is_confirmed());
        let by_phone = repository
            .find_by_contact(&Contact::Phone(user.phone().clone()))
            .await
            .unwrap();
        assert_eq!(by_phone.map(|user| user.id()), Some(user.id()));
        let by_email = repository
            .find_by_contact(&Contact::Email(user.email().unwrap().clone()))
            .await
            .unwrap();
        assert_eq!(by_email.map(|user| user.id()), Some(user.id()));
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "UserRegistered"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_taken_flags_each_field_and_ignores_removed_users(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let (ana, mut bruno) = (ana(), bruno());
        registered(&repository, &ana).await;
        registered(&repository, &bruno).await;
        bruno.remove();
        repository
            .remove(&bruno, &[], &action(&bruno), &[])
            .await
            .unwrap();

        let taken = repository
            .find_taken(ana.email(), bruno.phone(), bruno.document())
            .await
            .unwrap();

        assert_eq!(
            taken,
            TakenFields {
                email: true,
                ..TakenFields::default()
            }
        );
        assert!(repository.find_by_id(bruno.id()).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_registers_and_finds_a_user_without_email(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let user = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");

        registered(&repository, &user).await;

        let found = repository.find_by_id(user.id()).await.unwrap().unwrap();
        assert_eq!(found, user);
        assert_eq!(found.email(), None);
        let by_phone = repository
            .find_by_contact(&Contact::Phone(user.phone().clone()))
            .await
            .unwrap();
        assert_eq!(by_phone, Some(user));
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_several_users_without_email_live_side_by_side(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let first = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        let second = unconfirmed_user_without_email("Maria", "+5514988888888", "11144477735");

        registered(&repository, &first).await;
        registered(&repository, &second).await;

        let taken = repository
            .find_taken(
                None,
                &Phone::new("+5514977777777").unwrap(),
                &Document::new("12345678909").unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(taken, TakenFields::default());
        assert!(repository.find_by_id(second.id()).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn find_taken_tells_a_confirmed_document_from_a_pending_one(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let pending = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let confirmed = bruno();
        registered(&repository, &pending).await;
        registered(&repository, &confirmed).await;
        let phone = Phone::new("+5514977777777").unwrap();

        let claimed = repository
            .find_taken(None, &phone, pending.document())
            .await
            .unwrap();
        let taken = repository
            .find_taken(None, &phone, confirmed.document())
            .await
            .unwrap();

        assert_eq!(
            claimed,
            TakenFields {
                pending_document: true,
                ..TakenFields::default()
            }
        );
        assert_eq!(
            taken,
            TakenFields {
                document: true,
                ..TakenFields::default()
            }
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_users_of_a_document(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let first = unconfirmed_user_without_email("José", "+5514999999998", "52998224725");
        let second = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        registered(&repository, &first).await;
        registered(&repository, &second).await;
        registered(&repository, &bruno()).await;

        let listed = repository.list_by_document(first.document()).await.unwrap();

        assert_eq!(listed, [first, second]);
    }

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        }
    }

    fn purge_of(user: &User) -> Purge {
        Purge {
            user_id: user.id(),
            action: action(user),
            events: vec![EventEnvelope::new(
                &anonymous(),
                &UserPurged { user_id: user.id() },
            )],
        }
    }

    async fn count_users(pool: &PgPool, user: &User) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
            .bind(user.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac9a_confirm_purges_the_other_pending_users_of_the_document(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let wrong = unconfirmed_user_without_email("José", "+5514999999998", "52998224725");
        let mut user = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        registered(&repository, &wrong).await;
        registered(&repository, &user).await;
        user.confirm(Utc::now(), None);
        let before = outbox_types(&pool).await.len();

        assert!(
            repository
                .confirm(&user, &action(&user), &entry(), &[purge_of(&wrong)])
                .await
                .unwrap()
        );

        assert_eq!(count_users(&pool, &wrong).await, 0);
        assert!(
            repository
                .find_by_id(user.id())
                .await
                .unwrap()
                .unwrap()
                .is_confirmed()
        );
        let added = outbox_types(&pool).await[before..].to_vec();
        assert_eq!(added, ["ActionPerformed", "ActionPerformed", "UserPurged"]);
    }

    async fn hold_document_lock(
        pool: &PgPool,
        document: &str,
    ) -> sqlx::Transaction<'static, sqlx::Postgres> {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext('party.users.document'), hashtext($1))")
            .bind(document)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx
    }

    #[sqlx::test(migrations = false)]
    async fn l2_a_claim_registered_while_the_document_is_confirmed_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let pedro = unconfirmed_user_without_email("Pedro", "+5514988888888", "52998224725");
        registered(&repository, &pedro).await;
        let mut confirming = hold_document_lock(&pool, "52998224725").await;
        let claim = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        let register = tokio::spawn({
            let repository = PgUserRepository::new(pool.clone());
            let claim = claim.clone();
            async move { repository.register(&claim, &action(&claim), &[]).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!register.is_finished());

        sqlx::query("UPDATE party.users SET confirmed_at = now() WHERE id = $1")
            .bind(pedro.id())
            .execute(&mut *confirming)
            .await
            .unwrap();
        confirming.commit().await.unwrap();

        assert!(matches!(
            register.await.unwrap(),
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(count_users(&pool, &claim).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn l2_a_confirm_waits_for_a_claim_being_registered_and_then_refuses(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        registered(&repository, &jose).await;
        let mut registering = hold_document_lock(&pool, "52998224725").await;
        let claim = unconfirmed_user_without_email("Pedro", "+5514988888888", "52998224725");
        insert_user(&mut registering, &claim).await.unwrap();
        jose.confirm(Utc::now(), None);
        let confirm = tokio::spawn({
            let repository = PgUserRepository::new(pool.clone());
            let jose = jose.clone();
            async move {
                repository
                    .confirm(&jose, &action(&jose), &entry(), &[])
                    .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!confirm.is_finished());

        registering.commit().await.unwrap();

        assert!(matches!(
            confirm.await.unwrap(),
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            !repository
                .find_by_id(jose.id())
                .await
                .unwrap()
                .unwrap()
                .is_confirmed()
        );
        assert_eq!(count_users(&pool, &claim).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn stores_the_confirmation_channel_and_the_proof_of_the_email(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        registered(&repository, &user).await;
        user.confirm(Utc::now(), Some(Channel::Email));

        repository
            .confirm(&user, &action(&user), &entry(), &[])
            .await
            .unwrap();

        let stored = repository.find_by_id(user.id()).await.unwrap().unwrap();
        assert_eq!(stored.confirmation_channel(), Some(Channel::Email));
        assert!(stored.email_proven_at().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn stores_the_proof_of_the_phone_only_for_a_whatsapp_confirmation(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut by_whatsapp =
            unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        let mut by_email =
            unconfirmed_user("Ana", "ana@example.com", "+5514988888888", "11144477735");
        registered(&repository, &by_whatsapp).await;
        registered(&repository, &by_email).await;
        by_whatsapp.confirm(Utc::now(), Some(Channel::WhatsApp));
        by_email.confirm(Utc::now(), Some(Channel::Email));

        for user in [&by_whatsapp, &by_email] {
            repository
                .confirm(user, &action(user), &entry(), &[])
                .await
                .unwrap();
        }

        let proven = repository
            .find_by_id(by_whatsapp.id())
            .await
            .unwrap()
            .unwrap();
        let unproven = repository.find_by_id(by_email.id()).await.unwrap().unwrap();
        assert!(proven.phone_proven_at().is_some());
        assert_eq!(unproven.phone_proven_at(), None);
        assert!(unproven.email_proven_at().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn ac9b_confirm_refuses_when_the_pending_users_changed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let pedro = unconfirmed_user_without_email("Pedro", "+5514988888888", "52998224725");
        let late = unconfirmed_user_without_email("Pedro", "+5514977777777", "52998224725");
        let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        registered(&repository, &pedro).await;
        registered(&repository, &jose).await;
        registered(&repository, &late).await;
        jose.confirm(Utc::now(), None);
        let before = outbox_types(&pool).await;

        let result = repository
            .confirm(&jose, &action(&jose), &entry(), &[purge_of(&pedro)])
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(count_users(&pool, &pedro).await, 1);
        assert!(
            !repository
                .find_by_id(jose.id())
                .await
                .unwrap()
                .unwrap()
                .is_confirmed()
        );
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn ac9b_confirm_refuses_when_another_user_confirmed_the_document(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let pedro = confirmed_user(
            "Pedro",
            "pedro@example.com",
            "+5514988888888",
            "52998224725",
        );
        let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        registered(&repository, &pedro).await;
        insert_user(&mut pool.acquire().await.unwrap(), &jose)
            .await
            .unwrap();
        jose.confirm(Utc::now(), None);

        let result = repository
            .confirm(&jose, &action(&jose), &entry(), &[])
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert!(
            !repository
                .find_by_id(jose.id())
                .await
                .unwrap()
                .unwrap()
                .is_confirmed()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac9b_two_confirmations_at_the_same_time_leave_one_user_with_the_document(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        for round in 0..10 {
            let document = ["52998224725", "11144477735"][round % 2];
            let mut jose = unconfirmed_user_without_email("José", "+5514999999999", document);
            let mut pedro = unconfirmed_user_without_email("Pedro", "+5514988888888", document);
            registered(&repository, &jose).await;
            registered(&repository, &pedro).await;
            jose.confirm(Utc::now(), None);
            pedro.confirm(Utc::now(), None);

            let (jose_action, pedro_action) = (action(&jose), action(&pedro));
            let (jose_entry, pedro_entry) = (entry(), entry());
            let (purge_pedro, purge_jose) = ([purge_of(&pedro)], [purge_of(&jose)]);
            let (first, second) = tokio::join!(
                repository.confirm(&jose, &jose_action, &jose_entry, &purge_pedro),
                repository.confirm(&pedro, &pedro_action, &pedro_entry, &purge_jose),
            );

            let (first, second) = (first.unwrap(), second.unwrap());
            assert!(first != second, "round {round}");
            let left = repository.list_by_document(jose.document()).await.unwrap();
            assert_eq!(left.len(), 1, "round {round}");
            assert!(left[0].is_confirmed(), "round {round}");
            sqlx::query("DELETE FROM party.users")
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    const BEFORE_CONFIRMED_DOCUMENT: i64 = 20261026120000;

    #[sqlx::test(migrations = false)]
    async fn ac9a_the_document_index_migration_keeps_every_row_and_lets_claims_coexist(
        pool: PgPool,
    ) {
        let migrator = sqlx::migrate!();
        migrator
            .run_to(BEFORE_CONFIRMED_DOCUMENT, &pool)
            .await
            .unwrap();
        let insert =
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
                      VALUES ($1, $2, $3, $4, '52998224725', $5, now())";
        let user = |name: &str, email: Option<&str>, phone: &str, confirmed: bool| {
            sqlx::query(insert)
                .bind(Uuid::now_v7())
                .bind(name.to_string())
                .bind(email.map(str::to_string))
                .bind(phone.to_string())
                .bind(confirmed.then(Utc::now))
        };
        user("José", None, "+5514999999998", false)
            .execute(&pool)
            .await
            .unwrap();
        let snapshot = "SELECT string_agg(concat_ws('|', id, name, email, phone, document, confirmed_at, created_at, deleted_at, replacements), ',' ORDER BY id) FROM party.users";
        let before: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();

        migrator.run(&pool).await.unwrap();

        let after: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(after, before);
        user("José", None, "+5514999999999", false)
            .execute(&pool)
            .await
            .unwrap();
        user("Ana", Some("ana@example.com"), "+5514911111111", true)
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            user("Outra", Some("outra@example.com"), "+5514922222222", true)
                .execute(&pool)
                .await
                .is_err()
        );

        assert!(
            migrator
                .undo(&pool, BEFORE_CONFIRMED_DOCUMENT)
                .await
                .is_err()
        );
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kept, 3);

        sqlx::query("DELETE FROM party.users WHERE phone <> '+5514999999998'")
            .execute(&pool)
            .await
            .unwrap();
        migrator
            .undo(&pool, BEFORE_CONFIRMED_DOCUMENT)
            .await
            .unwrap();
        let undone: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(undone, before);
    }

    const BEFORE_OPTIONAL_EMAIL: i64 = 20261017201232;

    const BEFORE_REPLACEMENTS: i64 = 20261017230000;

    #[sqlx::test(migrations = false)]
    async fn the_replacements_migration_adds_an_empty_list_and_keeps_every_row(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(BEFORE_REPLACEMENTS, &pool).await.unwrap();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
             VALUES ($1, 'Ana', 'ana@example.com', '+5514999999999', '52998224725', now(), now()),
                    ($2, 'José', NULL, '+5514999999998', '11144477735', NULL, now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let snapshot = "SELECT string_agg(concat_ws('|', id, name, email, phone, document, confirmed_at, created_at, deleted_at), ',' ORDER BY id) FROM party.users";
        let before: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();

        migrator.run(&pool).await.unwrap();

        let empty: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.users WHERE replacements = '{}'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(empty, 2);
        let after: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(after, before);

        migrator.undo(&pool, BEFORE_REPLACEMENTS).await.unwrap();

        let undone: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(undone, before);
    }

    #[sqlx::test(migrations = false)]
    async fn ac10_a_user_stored_before_the_email_became_optional_keeps_it(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run_to(BEFORE_OPTIONAL_EMAIL, &pool).await.unwrap();
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
             VALUES ($1, 'Ana', 'ana@example.com', '+5514999999999', '52998224725', now(), now())",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

        migrator.run(&pool).await.unwrap();

        let user = PgUserRepository::new(pool)
            .find_by_id(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(user.email().unwrap().as_str(), "ana@example.com");
        assert!(user.is_confirmed());
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_migration_refuses_while_a_user_has_no_email(pool: PgPool) {
        let migrator = sqlx::migrate!();
        migrator.run(&pool).await.unwrap();
        let user = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, created_at)
             VALUES ($1, 'José', NULL, '+5514999999999', '52998224725', now())",
        )
        .bind(user.id())
        .execute(&pool)
        .await
        .unwrap();

        assert!(migrator.undo(&pool, BEFORE_OPTIONAL_EMAIL).await.is_err());
        let kept: Option<String> =
            sqlx::query_scalar("SELECT email FROM party.users WHERE id = $1")
                .bind(user.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(kept, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_active_user_with_the_same_email_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        registered(&repository, &ana()).await;
        let twin = unconfirmed_user("Ana", "ana@example.com", "+5514911111111", "11144477735");

        assert!(matches!(
            repository.register(&twin, &action(&twin), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    fn typed_by_email(name: &str, document: &str) -> User {
        let mut user = unconfirmed_user(
            name,
            &format!("{document}@example.com"),
            "+5514999999999",
            document,
        );
        user.confirm(shared_kernel::now(), Some(Channel::Email));
        user
    }

    #[sqlx::test(migrations = false)]
    async fn a_phone_typed_by_several_accounts_is_found_by_the_one_that_confirmed_it(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let phone = Contact::Phone(Phone::new("+5514999999999").unwrap());
        let found = async || {
            let user = repository.find_by_contact(&phone).await.unwrap().unwrap();
            let summary = crate::infra::database::queries::find_user_by_contact(&pool, &phone)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(summary.id, user.id());
            user.id()
        };
        let maria = typed_by_email("Maria", "39053344705");
        let ana = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "11144477735");
        let mut jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");

        registered(&repository, &maria).await;
        registered(&repository, &ana).await;
        let typed = repository
            .find_taken(None, jose.phone(), jose.document())
            .await
            .unwrap();
        registered(&repository, &jose).await;
        let waiting = repository
            .find_taken(None, jose.phone(), &Document::new("12345678909").unwrap())
            .await
            .unwrap();
        assert_eq!(found().await, jose.id());
        jose.confirm(Utc::now(), Some(Channel::WhatsApp));
        assert!(
            repository
                .confirm(&jose, &action(&jose), &entry(), &[])
                .await
                .unwrap()
        );

        assert!(!typed.phone);
        assert!(waiting.phone);
        assert_eq!(found().await, jose.id());
        assert_eq!(
            repository.find_by_id(maria.id()).await.unwrap(),
            Some(maria)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn two_whatsapp_sign_ups_of_a_phone_at_the_same_time_leave_one(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        for round in 0..10 {
            let jose = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
            let maria = unconfirmed_user_without_email("Maria", "+5514999999999", "11144477735");
            let (jose_action, maria_action) = (action(&jose), action(&maria));

            let (first, second) = tokio::join!(
                repository.register(&jose, &jose_action, &[]),
                repository.register(&maria, &maria_action, &[]),
            );

            assert!(first.is_ok() != second.is_ok(), "round {round}");
            assert!(
                matches!(first.and(second), Err(RepositoryError::Conflict(_))),
                "round {round}"
            );
            sqlx::query("DELETE FROM party.users")
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn confirm_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        registered(&repository, &user).await;
        user.confirm(Utc::now(), None);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        };

        assert!(
            repository
                .confirm(&user, &action(&user), &entry, &[])
                .await
                .unwrap()
        );
        assert!(
            !repository
                .confirm(&user, &action(&user), &entry, &[])
                .await
                .unwrap()
        );

        assert!(
            repository
                .find_by_id(user.id())
                .await
                .unwrap()
                .unwrap()
                .is_confirmed()
        );
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn remove_soft_deletes_the_user_and_writes_the_companies(pool: PgPool) {
        migrate(&pool).await;
        let users = PgUserRepository::new(pool.clone());
        let companies = PgCompanyRepository::new(pool.clone());
        let (owner, mut ana) = (bruno(), ana());
        registered(&users, &owner).await;
        registered(&users, &ana).await;
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies.register(&company, &action(&owner)).await.unwrap();
        let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.remove_member_of(ana.id()).unwrap();
        ana.remove();

        users
            .remove(&ana, &[loaded], &action(&ana), &[])
            .await
            .unwrap();

        let stored = companies.find_by_id(company.id()).await.unwrap().unwrap();
        assert!(stored.active_member_of(ana.id()).is_none());
        assert_eq!(stored.version(), company.version() + 1);
        assert!(users.find_by_id(ana.id()).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_user_and_every_membership(pool: PgPool) {
        migrate(&pool).await;
        let users = PgUserRepository::new(pool.clone());
        let companies = PgCompanyRepository::new(pool.clone());
        let (owner, ana) = (bruno(), ana());
        registered(&users, &owner).await;
        registered(&users, &ana).await;
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies.register(&company, &action(&owner)).await.unwrap();
        let mut loaded = companies.list_with_user(ana.id()).await.unwrap();
        loaded[0].purge_members_of(ana.id()).unwrap();
        let event = EventEnvelope::new(&anonymous(), &UserPurged { user_id: ana.id() });

        users
            .purge(&ana, &loaded, &action(&ana), &[event])
            .await
            .unwrap();

        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.members WHERE user_id = $1")
            .bind(ana.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
            .bind(ana.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_unconfirmed_never_deletes_a_confirmed_user(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let confirmed = ana();
        let pending = unconfirmed_user("Bia", "bia@example.com", "+5514988888888", "11144477735");
        registered(&repository, &confirmed).await;
        registered(&repository, &pending).await;

        assert!(
            !repository
                .purge_unconfirmed(&confirmed, &action(&confirmed), &[])
                .await
                .unwrap()
        );
        assert!(
            repository
                .purge_unconfirmed(&pending, &action(&pending), &[])
                .await
                .unwrap()
        );
        assert!(
            repository
                .find_by_id(confirmed.id())
                .await
                .unwrap()
                .is_some()
        );
        assert!(repository.find_by_id(pending.id()).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_unconfirmed_users_created_before_a_time(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let pending = unconfirmed_user("Bia", "bia@example.com", "+5514988888888", "11144477735");
        registered(&repository, &ana()).await;
        registered(&repository, &pending).await;

        let listed = repository
            .list_unconfirmed(Utc::now() + chrono::TimeDelta::seconds(1))
            .await
            .unwrap();
        let none = repository
            .list_unconfirmed(pending.created_at())
            .await
            .unwrap();

        assert_eq!(
            listed.iter().map(User::id).collect::<Vec<_>>(),
            [pending.id()]
        );
        assert!(none.is_empty());
    }
}
