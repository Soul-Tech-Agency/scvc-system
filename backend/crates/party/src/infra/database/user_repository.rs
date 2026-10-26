use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Document, Email, Phone};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::company_repository::write_companies;
use super::{INBOX, corrupt};
use crate::application::repositories::traits::user_repository::{TakenFields, UserRepository};
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::{User, UserRecord};
use crate::enterprise::value_objects::contact::Contact;

macro_rules! select_users {
    () => {
        "SELECT id, name, email, phone, document, confirmed_at, created_at, deleted_at, replacements FROM party.users"
    };
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    name: String,
    email: Option<String>,
    phone: String,
    document: String,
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
            phone: Phone::new(&self.phone).map_err(corrupt)?,
            document: Document::new(&self.document).map_err(corrupt)?,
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

async fn insert_user(conn: &mut PgConnection, user: &User) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO party.users
           (id, name, email, phone, document, confirmed_at, created_at, deleted_at, replacements)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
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
                    " WHERE phone = $1 AND deleted_at IS NULL"
                ))
                .bind(phone.as_str())
                .fetch_optional(&self.pool)
                .await?
            }
        };
        row.map(UserRow::into_user).transpose()
    }

    async fn find_by_document(&self, document: &Document) -> Result<Option<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(concat!(
            select_users!(),
            " WHERE document = $1 AND deleted_at IS NULL"
        ))
        .bind(document.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(UserRow::into_user)
        .transpose()
    }

    async fn find_taken(
        &self,
        email: Option<&Email>,
        phone: &Phone,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<TakenFields, RepositoryError> {
        let (email, phone, document): (bool, bool, bool) = sqlx::query_as(
            "SELECT COALESCE(bool_or(email = $1), false),
                    COALESCE(bool_or(phone = $2), false),
                    COALESCE(bool_or(document = $3), false)
             FROM party.users
             WHERE deleted_at IS NULL AND id IS DISTINCT FROM $4
               AND (email = $1 OR phone = $2 OR document = $3)",
        )
        .bind(email.map(Email::as_str))
        .bind(phone.as_str())
        .bind(document.as_str())
        .bind(except)
        .fetch_one(&self.pool)
        .await?;

        Ok(TakenFields {
            email,
            phone,
            document,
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
        insert_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn replace_unconfirmed(
        &self,
        replaced: &User,
        purge: &ActionPerformed,
        purged: &[EventEnvelope],
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(
            "DELETE FROM party.users
             WHERE id = $1 AND confirmed_at IS NULL AND deleted_at IS NULL",
        )
        .bind(replaced.id())
        .execute(&mut *tx)
        .await?;
        unchanged(deleted.rows_affected())?;
        outbox::enqueue(&mut tx, purge, purged).await?;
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
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let updated = sqlx::query(
            "UPDATE party.users SET confirmed_at = $2
             WHERE id = $1 AND confirmed_at IS NULL AND deleted_at IS NULL",
        )
        .bind(user.id())
        .bind(user.confirmed_at())
        .execute(&mut *tx)
        .await?;
        let confirmed = updated.rows_affected() == 1;
        if confirmed {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(confirmed)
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
        ana, anonymous, bruno, company_owned_by, unconfirmed_user, unconfirmed_user_without_email,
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
            .find_taken(ana.email(), bruno.phone(), bruno.document(), None)
            .await
            .unwrap();

        assert_eq!(
            taken,
            TakenFields {
                email: true,
                phone: false,
                document: false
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
                None,
            )
            .await
            .unwrap();
        assert_eq!(taken, TakenFields::default());
        assert!(repository.find_by_id(second.id()).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn find_taken_ignores_the_user_to_replace(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let pending = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        registered(&repository, &pending).await;

        let ignoring = repository
            .find_taken(
                pending.email(),
                pending.phone(),
                pending.document(),
                Some(pending.id()),
            )
            .await
            .unwrap();
        let counting = repository
            .find_taken(pending.email(), pending.phone(), pending.document(), None)
            .await
            .unwrap();

        assert_eq!(ignoring, TakenFields::default());
        assert_eq!(
            counting,
            TakenFields {
                email: true,
                phone: true,
                document: true
            }
        );
    }

    #[sqlx::test(migrations = false)]
    async fn finds_a_user_by_document(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool);
        let user = ana();
        registered(&repository, &user).await;

        let found = repository.find_by_document(user.document()).await.unwrap();
        let other = repository
            .find_by_document(&Document::new("11144477735").unwrap())
            .await
            .unwrap();

        assert_eq!(found.map(|found| found.id()), Some(user.id()));
        assert!(other.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn ac9a_replace_unconfirmed_purges_the_old_user_and_registers_the_new_one(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let wrong = unconfirmed_user_without_email("José", "+5514999999998", "52998224725");
        registered(&repository, &wrong).await;
        let mut user = unconfirmed_user_without_email("José", "+5514999999999", "52998224725");
        user.replace(&wrong);
        let purged = EventEnvelope::new(
            &anonymous(),
            &UserPurged {
                user_id: wrong.id(),
            },
        );
        let registered_event = EventEnvelope::new(
            &anonymous(),
            &UserRegistered {
                user_id: user.id(),
                email: None,
                phone: user.phone().as_str().to_string(),
                confirmation_channel: Channel::WhatsApp,
            },
        );
        let before = outbox_types(&pool).await.len();

        repository
            .replace_unconfirmed(
                &wrong,
                &action(&wrong),
                &[purged],
                &user,
                &action(&user),
                &[registered_event],
            )
            .await
            .unwrap();

        assert!(repository.find_by_id(wrong.id()).await.unwrap().is_none());
        assert_eq!(
            repository.find_by_id(user.id()).await.unwrap(),
            Some(user.clone())
        );
        assert_eq!(user.replacements(), [user.created_at()]);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
            .bind(wrong.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
        let mut added = outbox_types(&pool).await;
        added.retain(|kind| kind != "ActionPerformed");
        assert_eq!(added, ["UserPurged", "UserRegistered"]);
        assert_eq!(outbox_types(&pool).await.len(), before + 4);
    }

    #[sqlx::test(migrations = false)]
    async fn ac9a_replace_unconfirmed_never_touches_a_confirmed_user(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let confirmed = ana();
        registered(&repository, &confirmed).await;
        let user = unconfirmed_user_without_email("Ana", "+5514911111111", "52998224725");
        let before = outbox_types(&pool).await;

        let result = repository
            .replace_unconfirmed(
                &confirmed,
                &action(&confirmed),
                &[],
                &user,
                &action(&user),
                &[],
            )
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert!(
            repository
                .find_by_id(confirmed.id())
                .await
                .unwrap()
                .is_some()
        );
        assert!(repository.find_by_id(user.id()).await.unwrap().is_none());
        assert_eq!(outbox_types(&pool).await, before);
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

    #[sqlx::test(migrations = false)]
    async fn confirm_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        registered(&repository, &user).await;
        user.confirm(Utc::now());
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.UserConfirmed",
        };

        assert!(
            repository
                .confirm(&user, &action(&user), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .confirm(&user, &action(&user), &entry)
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
