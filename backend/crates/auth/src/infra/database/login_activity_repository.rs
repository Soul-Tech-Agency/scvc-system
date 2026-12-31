use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};

use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
use crate::enterprise::entities::login_activity::{
    CODE_REQUEST_WINDOW, CodeRequest, LoginActivity, SOURCE_CODE_REQUESTS, TRY_WINDOW, Tried,
    is_locked,
};

/// Runs in the transaction that uses the right code.
pub(super) async fn forget_try(
    conn: &mut PgConnection,
    activity: &LoginActivity,
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM auth.login_activity WHERE id = $1 OR ($2 AND account_key = $3)")
        .bind(activity.id())
        .bind(activity.clears_account())
        .bind(activity.account_key())
        .execute(conn)
        .await?;
    Ok(())
}

pub struct PgLoginActivityRepository {
    pool: PgPool,
}

impl PgLoginActivityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn code_requests(&self, request: &CodeRequest) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM auth.login_activity
             WHERE source_key = $1 AND kind = 'code_request' AND occurred_at > $2",
        )
        .bind(request.source_key())
        .bind(request.occurred_at() - CODE_REQUEST_WINDOW)
        .fetch_one(&self.pool)
        .await?)
    }
}

#[async_trait]
impl LoginActivityRepository for PgLoginActivityRepository {
    /// The row is committed before the count, never in one transaction with it: each try has to see
    /// every row committed before its own, or tries sent together would pass the limit.
    async fn record_try(&self, activity: &LoginActivity) -> Result<Tried, RepositoryError> {
        let now = activity.occurred_at();
        if self.is_source_locked(activity).await? {
            return Ok(Tried::Locked);
        }

        sqlx::query(
            "INSERT INTO auth.login_activity
               (id, kind, account_key, source_key, user_id, occurred_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(activity.id())
        .bind(activity.kind().as_str())
        .bind(activity.account_key())
        .bind(activity.source_key())
        .bind(activity.user_id())
        .bind(now)
        .execute(&self.pool)
        .await?;

        let (account, source): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE account_key = $1),
                    count(*) FILTER (WHERE source_key = $2)
             FROM auth.login_activity
             WHERE (account_key = $1 OR source_key = $2)
               AND kind <> 'code_request' AND occurred_at > $3",
        )
        .bind(activity.account_key())
        .bind(activity.source_key())
        .bind(now - TRY_WINDOW)
        .fetch_one(&self.pool)
        .await?;
        Ok(Tried::of(account, source))
    }

    async fn is_source_locked(&self, activity: &LoginActivity) -> Result<bool, RepositoryError> {
        let now = activity.occurred_at();
        let tries: Vec<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT occurred_at FROM auth.login_activity
             WHERE source_key = $1 AND kind <> 'code_request' AND occurred_at > $2
             ORDER BY occurred_at",
        )
        .bind(activity.source_key())
        .bind(now - TRY_WINDOW * 2)
        .fetch_all(&self.pool)
        .await?;
        Ok(is_locked(&tries, now))
    }

    /// Committed before it is counted, as in `record_try`.
    async fn record_code_request(&self, request: &CodeRequest) -> Result<bool, RepositoryError> {
        if self.code_requests(request).await? >= SOURCE_CODE_REQUESTS {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO auth.login_activity (id, kind, source_key, occurred_at)
             VALUES ($1, 'code_request', $2, $3)",
        )
        .bind(request.id())
        .bind(request.source_key())
        .bind(request.occurred_at())
        .execute(&self.pool)
        .await?;
        Ok(self.code_requests(request).await? <= SOURCE_CODE_REQUESTS)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use chrono::TimeDelta;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
    use crate::enterprise::entities::login_activity::Source;
    use crate::enterprise::value_objects::contact::Contact;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
    use crate::enterprise::value_objects::secret::SecretHash;
    use crate::infra::database::testing::migrate;

    fn secret() -> CodeSecret {
        CodeSecret::new(&[7; 32]).unwrap()
    }

    fn office() -> Source {
        Source::address("203.0.113.7".parse().unwrap()).unwrap()
    }

    fn login(contact: &str, source: Option<&Source>, now: DateTime<Utc>) -> LoginActivity {
        LoginActivity::login_try(
            &secret(),
            &Contact::parse(contact).unwrap(),
            None,
            source,
            now,
        )
    }

    fn waits(seconds: u64) -> Tried {
        Tried::Counted {
            delay: Duration::from_secs(seconds),
        }
    }

    async fn rows_on(pool: &PgPool, account_key: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_activity WHERE account_key = $1")
            .bind(account_key)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn thirty_tries_lock_their_source_for_one_hour(repository: &dyn LoginActivityRepository) {
        let start = shared_kernel::now();
        let at = |minute: i64| start + TimeDelta::minutes(minute);
        let elsewhere = Source::address("198.51.100.4".parse().unwrap()).unwrap();
        for minute in 0..30 {
            let contact = format!("pessoa{minute}@example.com");
            let activity = login(&contact, Some(&office()), at(minute));
            assert_ne!(
                repository.record_try(&activity).await.unwrap(),
                Tried::Locked,
                "minute {minute}"
            );
        }

        for minute in [30, 59, 88] {
            let insisted = login("ana@example.com", Some(&office()), at(minute));
            assert_eq!(
                repository.record_try(&insisted).await.unwrap(),
                Tried::Locked,
                "minute {minute}"
            );
        }
        let from_another = login("ana@example.com", Some(&elsewhere), at(59));
        let after_one_hour = login("ana@example.com", Some(&office()), at(90));
        assert_eq!(
            repository.record_try(&from_another).await.unwrap(),
            waits(0)
        );
        assert_eq!(
            repository.record_try(&after_one_hour).await.unwrap(),
            waits(0)
        );
    }

    async fn without_a_source_only_the_account_counts(repository: &dyn LoginActivityRepository) {
        let now = shared_kernel::now();
        let mut last = waits(0);
        for _ in 0..40 {
            last = repository
                .record_try(&login("ana@example.com", None, now))
                .await
                .unwrap();
        }
        let another_contact = repository
            .record_try(&login("bia@example.com", None, now))
            .await
            .unwrap();

        assert_eq!(last, waits(30));
        assert_eq!(another_contact, waits(0));
    }

    async fn a_locked_source_is_known_without_a_try(repository: &dyn LoginActivityRepository) {
        let now = shared_kernel::now();
        let elsewhere = Source::address("198.51.100.4".parse().unwrap()).unwrap();
        for number in 0..30 {
            let from_the_office = login("ana@example.com", Some(&office()), now);
            assert!(
                !repository.is_source_locked(&from_the_office).await.unwrap(),
                "try {number}"
            );
            repository.record_try(&from_the_office).await.unwrap();
        }

        for (source, minutes, locked) in [
            (Some(&office()), 0, true),
            (Some(&office()), 59, true),
            (Some(&office()), 61, false),
            (Some(&elsewhere), 0, false),
            (None, 0, false),
        ] {
            let asked = login("ana@example.com", source, now + TimeDelta::minutes(minutes));
            assert_eq!(
                repository.is_source_locked(&asked).await.unwrap(),
                locked,
                "{source:?} {minutes}"
            );
        }
    }

    async fn twenty_requests_for_a_code_per_source_in_24_hours(
        repository: &dyn LoginActivityRepository,
    ) {
        let start = shared_kernel::now();
        let elsewhere = Source::address("198.51.100.4".parse().unwrap()).unwrap();
        let asked = |source: &Source, hours: i64| {
            CodeRequest::new(&secret(), source, start + TimeDelta::hours(hours))
        };
        for number in 0..20 {
            assert!(
                repository
                    .record_code_request(&asked(&office(), 0))
                    .await
                    .unwrap(),
                "request {number}"
            );
        }

        for (source, hours, allowed) in [
            (&office(), 1, false),
            (&office(), 23, false),
            (&elsewhere, 1, true),
            (&office(), 25, true),
        ] {
            assert_eq!(
                repository
                    .record_code_request(&asked(source, hours))
                    .await
                    .unwrap(),
                allowed,
                "{source:?} {hours}"
            );
        }
        let tried = login("ana@example.com", Some(&office()), start);
        assert_eq!(repository.record_try(&tried).await.unwrap(), waits(0));
    }

    #[sqlx::test(migrations = false)]
    async fn a_locked_source_is_known_before_any_try_is_recorded(pool: PgPool) {
        migrate(&pool).await;

        a_locked_source_is_known_without_a_try(&PgLoginActivityRepository::new(pool)).await;
        a_locked_source_is_known_without_a_try(&FakeLoginActivityRepository::default()).await;
    }

    #[sqlx::test(migrations = false)]
    async fn the_21st_request_for_a_code_of_a_source_is_refused_and_leaves_no_row(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginActivityRepository::new(pool.clone());
        let fake = FakeLoginActivityRepository::default();

        twenty_requests_for_a_code_per_source_in_24_hours(&repository).await;
        twenty_requests_for_a_code_per_source_in_24_hours(&fake).await;

        let kept: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.login_activity
             WHERE kind = 'code_request' AND account_key IS NULL AND user_id IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((kept, fake.code_requests().len()), (22, 22));
    }

    #[sqlx::test(migrations = false)]
    async fn of_thirty_requests_for_a_code_at_once_at_most_twenty_are_allowed(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginActivityRepository::new(pool));
        let requests: Vec<_> = (0..30)
            .map(|_| {
                let repository = repository.clone();
                let request = CodeRequest::new(&secret(), &office(), shared_kernel::now());
                tokio::spawn(async move { repository.record_code_request(&request).await.unwrap() })
            })
            .collect();

        let mut allowed = 0;
        for request in requests {
            allowed += i32::from(request.await.unwrap());
        }
        let next = CodeRequest::new(&secret(), &office(), shared_kernel::now());

        assert!(allowed <= 20, "{allowed} requests were allowed");
        assert!(!repository.record_code_request(&next).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn a_source_is_locked_for_one_hour_after_its_thirtieth_try_however_much_it_insists(
        pool: PgPool,
    ) {
        migrate(&pool).await;

        thirty_tries_lock_their_source_for_one_hour(&PgLoginActivityRepository::new(pool)).await;
        thirty_tries_lock_their_source_for_one_hour(&FakeLoginActivityRepository::default()).await;
    }

    #[sqlx::test(migrations = false)]
    async fn tries_without_a_source_never_lock_and_never_meet_each_other(pool: PgPool) {
        migrate(&pool).await;

        without_a_source_only_the_account_counts(&PgLoginActivityRepository::new(pool)).await;
        without_a_source_only_the_account_counts(&FakeLoginActivityRepository::default()).await;
    }

    #[sqlx::test(migrations = false)]
    async fn of_forty_tries_at_once_at_most_thirty_are_compared_and_the_next_one_is_locked(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginActivityRepository::new(pool));
        let now = shared_kernel::now();
        let tries: Vec<_> = (0..40)
            .map(|_| {
                let repository = repository.clone();
                tokio::spawn(async move {
                    repository
                        .record_try(&login("ana@example.com", Some(&office()), now))
                        .await
                        .unwrap()
                })
            })
            .collect();

        let mut compared = 0;
        for tried in tries {
            if tried.await.unwrap() != Tried::Locked {
                compared += 1;
            }
        }
        let next = repository
            .record_try(&login("ana@example.com", Some(&office()), now))
            .await
            .unwrap();

        assert!(compared <= 30, "{compared} tries were compared");
        assert_eq!(next, Tried::Locked);
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_repository_on_the_same_database_goes_on_with_the_count(pool: PgPool) {
        migrate(&pool).await;
        let first = PgLoginActivityRepository::new(pool.clone());
        let second = PgLoginActivityRepository::new(pool);
        let now = shared_kernel::now();
        let one_more = || login("ana@example.com", Some(&office()), now);
        for _ in 0..5 {
            assert_eq!(first.record_try(&one_more()).await.unwrap(), waits(0));
        }

        assert_eq!(second.record_try(&one_more()).await.unwrap(), waits(2));
        assert_eq!(first.record_try(&one_more()).await.unwrap(), waits(4));
    }

    #[sqlx::test(migrations = false)]
    async fn each_kind_of_try_is_kept_with_its_keys_and_its_user(pool: PgPool) {
        type Row = (String, String, Option<String>, Option<Uuid>, DateTime<Utc>);
        migrate(&pool).await;
        let repository = PgLoginActivityRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let now = shared_kernel::now();
        let tries = [
            LoginActivity::login_try(
                &secret(),
                &Contact::parse("ana@example.com").unwrap(),
                Some(user_id),
                Some(&office()),
                now,
            ),
            LoginActivity::confirmation_try(&secret(), user_id, None, now),
        ];

        for activity in &tries {
            repository.record_try(activity).await.unwrap();
            let stored: Row = sqlx::query_as(
                "SELECT kind, account_key, source_key, user_id, occurred_at
                 FROM auth.login_activity WHERE id = $1",
            )
            .bind(activity.id())
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(stored.0, activity.kind().as_str());
            assert_eq!(stored.1, activity.account_key());
            assert_eq!(stored.2.as_deref(), activity.source_key());
            assert_eq!(stored.3, Some(user_id));
            assert_eq!(stored.4, now);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_right_code_forgets_its_own_try_and_every_earlier_one_of_a_known_browser(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgLoginActivityRepository::new(pool.clone());
        let browser = Source::Browser(SecretHash::of("known"));
        let now = shared_kernel::now();
        let mut right = Vec::new();
        for source in [browser, office()] {
            for _ in 0..3 {
                let activity = login("ana@example.com", Some(&source), now);
                repository.record_try(&activity).await.unwrap();
                right.push(activity);
            }
        }
        let on_another_account = login(
            "bia@example.com",
            Some(&Source::Browser(SecretHash::of("known"))),
            now,
        );
        repository.record_try(&on_another_account).await.unwrap();
        let (at_the_browser, at_the_office) = (&right[2], &right[5]);

        let mut conn = pool.acquire().await.unwrap();
        forget_try(&mut conn, at_the_browser).await.unwrap();
        forget_try(&mut conn, at_the_office).await.unwrap();
        drop(conn);

        assert_eq!(rows_on(&pool, at_the_browser.account_key()).await, 0);
        assert_eq!(rows_on(&pool, at_the_office.account_key()).await, 2);
        assert_eq!(rows_on(&pool, on_another_account.account_key()).await, 1);
    }
}
