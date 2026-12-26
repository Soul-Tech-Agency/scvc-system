use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::print_image::PrintFormat;
use shared_kernel::{RepositoryError, contention, outbox};
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::repositories::traits::company_logo_repository::{
    CompanyLogoRepository, LogoSet, MakeAction,
};
use crate::enterprise::entities::company_logo::CompanyLogo;

macro_rules! select_logos {
    () => {
        "SELECT l.company_id, l.file_id, l.media_type, l.width_px, l.height_px, l.size_bytes,
                l.sha256, l.updated_by, l.updated_at
         FROM party.company_logos l"
    };
}

#[derive(sqlx::FromRow)]
struct LogoRow {
    company_id: Uuid,
    file_id: Uuid,
    media_type: String,
    width_px: i32,
    height_px: i32,
    size_bytes: i32,
    sha256: Vec<u8>,
    updated_by: Uuid,
    updated_at: DateTime<Utc>,
}

fn converted<From, To: TryFrom<From>>(value: From) -> Result<To, RepositoryError> {
    To::try_from(value)
        .map_err(|_| RepositoryError::Unexpected("a number of a logo is out of range".into()))
}

impl LogoRow {
    fn into_logo(self) -> Result<CompanyLogo, RepositoryError> {
        let format = [PrintFormat::Png, PrintFormat::Jpeg]
            .into_iter()
            .find(|format| format.mime() == self.media_type)
            .ok_or_else(|| RepositoryError::Unexpected("unknown type of a logo".into()))?;
        Ok(CompanyLogo {
            company_id: self.company_id,
            file_id: self.file_id,
            format,
            width_px: converted(self.width_px)?,
            height_px: converted(self.height_px)?,
            size_bytes: converted(self.size_bytes)?,
            sha256: self.sha256,
            updated_by: self.updated_by,
            updated_at: self.updated_at,
        })
    }
}

/// The logo of the company, removed or not.
pub(super) async fn find_any(
    db: impl PgExecutor<'_>,
    company_id: Uuid,
) -> Result<Option<CompanyLogo>, RepositoryError> {
    sqlx::query_as::<_, LogoRow>(concat!(select_logos!(), " WHERE l.company_id = $1"))
        .bind(company_id)
        .fetch_optional(db)
        .await?
        .map(LogoRow::into_logo)
        .transpose()
}

/// The logo of a company not removed.
pub(super) async fn find_active(
    db: impl PgExecutor<'_>,
    company_id: Uuid,
) -> Result<Option<CompanyLogo>, RepositoryError> {
    sqlx::query_as::<_, LogoRow>(concat!(
        select_logos!(),
        " JOIN party.companies c ON c.id = l.company_id
          WHERE l.company_id = $1 AND c.deleted_at IS NULL"
    ))
    .bind(company_id)
    .fetch_optional(db)
    .await?
    .map(LogoRow::into_logo)
    .transpose()
}

pub struct PgCompanyLogoRepository {
    pool: PgPool,
    lock_timeout_ms: u64,
}

impl PgCompanyLogoRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            lock_timeout_ms: 5_000,
        }
    }

    #[cfg(test)]
    fn with_lock_timeout(mut self, milliseconds: u64) -> Self {
        self.lock_timeout_ms = milliseconds;
        self
    }

    /// A transaction that holds the company's row, and whether the company is active. It is READ
    /// COMMITTED, so the statements after the lock see what was committed during the wait. A purge
    /// or a removal of the company waits for it, or is seen by it.
    async fn locked(
        &self,
        company_id: Uuid,
    ) -> Result<(Transaction<'static, Postgres>, bool), RepositoryError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        sqlx::query("SELECT set_config('lock_timeout', $1, true)")
            .bind(format!("{}ms", self.lock_timeout_ms))
            .execute(&mut *tx)
            .await?;
        let active: Option<bool> = sqlx::query_scalar(
            "SELECT deleted_at IS NULL FROM party.companies WHERE id = $1 FOR NO KEY UPDATE",
        )
        .bind(company_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        Ok((tx, active.unwrap_or(false)))
    }
}

#[async_trait]
impl CompanyLogoRepository for PgCompanyLogoRepository {
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyLogo>, RepositoryError> {
        find_active(&self.pool, company_id).await
    }

    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError> {
        sqlx::query_as::<_, LogoRow>(concat!(select_logos!(), " WHERE l.company_id = ANY($1)"))
            .bind(company_ids)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(LogoRow::into_logo)
            .collect()
    }

    async fn company_is_active(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM party.companies WHERE id = $1 AND deleted_at IS NULL)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn is_saved(&self, company_id: Uuid, file_id: Uuid) -> Result<bool, RepositoryError> {
        let (mut tx, _) = self.locked(company_id).await?;
        let logo = find_any(&mut *tx, company_id).await?;
        tx.commit().await?;
        Ok(logo.is_some_and(|logo| logo.file_id == file_id))
    }

    async fn set(
        &self,
        logo: &CompanyLogo,
        action: MakeAction<'_>,
    ) -> Result<LogoSet, RepositoryError> {
        let (mut tx, active) = self.locked(logo.company_id).await?;
        if !active {
            return Ok(LogoSet::NoCompany);
        }
        let current = find_any(&mut *tx, logo.company_id).await?;
        if let Some(same) = current.as_ref().filter(|kept| kept.sha256 == logo.sha256) {
            return Ok(LogoSet::Same(same.clone()));
        }
        sqlx::query(
            "INSERT INTO party.company_logos
               (company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                updated_by, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (company_id) DO UPDATE SET
               file_id = EXCLUDED.file_id,
               media_type = EXCLUDED.media_type,
               width_px = EXCLUDED.width_px,
               height_px = EXCLUDED.height_px,
               size_bytes = EXCLUDED.size_bytes,
               sha256 = EXCLUDED.sha256,
               updated_by = EXCLUDED.updated_by,
               updated_at = EXCLUDED.updated_at",
        )
        .bind(logo.company_id)
        .bind(logo.file_id)
        .bind(logo.format.mime())
        .bind(converted::<_, i32>(logo.width_px)?)
        .bind(converted::<_, i32>(logo.height_px)?)
        .bind(converted::<_, i32>(logo.size_bytes)?)
        .bind(&logo.sha256)
        .bind(logo.updated_by)
        .bind(logo.updated_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action(current.as_ref()), &[]).await?;
        tx.commit().await?;
        Ok(LogoSet::Saved(current))
    }

    async fn remove(
        &self,
        company_id: Uuid,
        action: MakeAction<'_>,
    ) -> Result<Option<CompanyLogo>, RepositoryError> {
        let (mut tx, active) = self.locked(company_id).await?;
        let current = find_any(&mut *tx, company_id).await?;
        if !active || current.is_none() {
            return Ok(None);
        }
        sqlx::query("DELETE FROM party.company_logos WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, &action(current.as_ref()), &[]).await?;
        tx.commit().await?;
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{ActionPerformed, InboxEntry};
    use shared_kernel::export::ExportContent;
    use shared_kernel::value_objects::{CompanyKind, Document};
    use shared_kernel::{CONTENTION, Caller};

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        anonymous, bruno, company_logo, company_owned_by,
    };
    use crate::enterprise::entities::company::Company;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::export::export_company;
    use crate::infra::database::queries::find_company_logo;
    use crate::infra::database::testing::{migrate, wait_for_a_row_lock_wait};
    use crate::infra::database::user_repository::PgUserRepository;

    struct Scenario {
        pool: PgPool,
        repository: PgCompanyLogoRepository,
        company: Company,
        other: Company,
    }

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.company.test", "company", id)
    }

    fn hash_before(before: Option<&CompanyLogo>) -> ActionPerformed {
        let action = action(Uuid::now_v7());
        match before {
            Some(logo) => action.before(serde_json::json!(logo.sha256[0])),
            None => action,
        }
    }

    async fn scenario(pool: PgPool) -> Scenario {
        migrate(&pool).await;
        let owner = bruno();
        PgUserRepository::new(pool.clone())
            .register(&owner, &action(owner.id()), &[])
            .await
            .unwrap();
        let company = company_owned_by(owner.id());
        let other = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        let companies = PgCompanyRepository::new(pool.clone());
        for company in [&company, &other] {
            companies
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        sqlx::query("DELETE FROM outbox.events")
            .execute(&pool)
            .await
            .unwrap();
        Scenario {
            repository: PgCompanyLogoRepository::new(pool.clone()),
            pool,
            company,
            other,
        }
    }

    impl Scenario {
        async fn set(&self, logo: &CompanyLogo) -> LogoSet {
            self.repository.set(logo, &hash_before).await.unwrap()
        }

        async fn befores(&self) -> Vec<Option<i64>> {
            let mut befores: Vec<Option<i64>> = sqlx::query_scalar(
                "SELECT (payload->'payload'->>'before')::bigint FROM outbox.events
                 WHERE event_type = 'ActionPerformed'",
            )
            .fetch_all(&self.pool)
            .await
            .unwrap();
            befores.sort();
            befores
        }

        async fn remove_company(&self) {
            let companies = PgCompanyRepository::new(self.pool.clone());
            let mut company = companies
                .find_by_id(self.company.id())
                .await
                .unwrap()
                .unwrap();
            company.remove();
            companies
                .save(&company, &action(company.id()), &[])
                .await
                .unwrap();
        }
    }

    /// Postgres keeps microseconds.
    fn stored(logo: &CompanyLogo) -> CompanyLogo {
        CompanyLogo {
            updated_at: DateTime::from_timestamp_micros(logo.updated_at.timestamp_micros())
                .unwrap(),
            ..logo.clone()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn sets_replaces_and_removes_the_logo_of_one_company(pool: PgPool) {
        let s = scenario(pool).await;
        let first = stored(&company_logo(s.company.id(), 1));
        let second = CompanyLogo {
            format: PrintFormat::Jpeg,
            ..stored(&company_logo(s.company.id(), 2))
        };
        let other = stored(&company_logo(s.other.id(), 1));

        assert_eq!(s.set(&first).await, LogoSet::Saved(None));
        assert_eq!(s.set(&other).await, LogoSet::Saved(None));
        assert_eq!(s.set(&second).await, LogoSet::Saved(Some(first.clone())));

        assert_eq!(
            s.repository.find(s.company.id()).await.unwrap(),
            Some(second.clone())
        );
        assert!(
            s.repository
                .is_saved(s.company.id(), second.file_id)
                .await
                .unwrap()
        );
        for (company, file) in [
            (s.company.id(), first.file_id),
            (s.other.id(), second.file_id),
        ] {
            assert!(!s.repository.is_saved(company, file).await.unwrap());
        }
        let mut many = s
            .repository
            .find_many(&[s.company.id(), s.other.id(), Uuid::now_v7()])
            .await
            .unwrap();
        many.sort_by_key(|logo| logo.company_id != s.company.id());
        assert_eq!(many, [second.clone(), other.clone()]);

        let removed = s.repository.remove(s.company.id(), &hash_before).await;
        assert_eq!(removed.unwrap(), Some(second));
        let again = s.repository.remove(s.company.id(), &hash_before).await;
        assert_eq!(again.unwrap(), None);
        assert_eq!(s.repository.find(s.company.id()).await.unwrap(), None);
        assert_eq!(s.repository.find(s.other.id()).await.unwrap(), Some(other));
        assert_eq!(s.befores().await, [None, None, Some(1), Some(2)]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_file_again_writes_nothing(pool: PgPool) {
        let s = scenario(pool).await;
        let first = stored(&company_logo(s.company.id(), 1));
        s.set(&first).await;

        assert_eq!(
            s.set(&company_logo(s.company.id(), 1)).await,
            LogoSet::Same(first)
        );
        assert_eq!(s.befores().await, [None]);
    }

    #[sqlx::test(migrations = false)]
    async fn two_logos_sent_at_once_leave_one_and_the_last_tells_which_it_replaced(pool: PgPool) {
        let s = scenario(pool).await;
        let mut holder = s.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM party.companies WHERE id = $1 FOR UPDATE")
            .bind(s.company.id())
            .execute(&mut *holder)
            .await
            .unwrap();
        let (one, two) = (
            stored(&company_logo(s.company.id(), 1)),
            stored(&company_logo(s.company.id(), 2)),
        );

        let (first, second, ()) = tokio::join!(s.set(&one), s.set(&two), async {
            wait_for_a_row_lock_wait(&s.pool).await;
            holder.commit().await.unwrap();
        });

        let kept = s.repository.find(s.company.id()).await.unwrap().unwrap();
        let (last, replaced, earlier) = if kept == one {
            (first, two, second)
        } else {
            assert_eq!(kept, two);
            (second, one, first)
        };
        assert_eq!(earlier, LogoSet::Saved(None));
        let hash = i64::from(replaced.sha256[0]);
        assert_eq!(last, LogoSet::Saved(Some(replaced)));
        assert_eq!(s.befores().await, [None, Some(hash)]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_lock_held_too_long_is_contention_and_only_for_its_company(pool: PgPool) {
        let mut s = scenario(pool).await;
        s.repository = PgCompanyLogoRepository::new(s.pool.clone()).with_lock_timeout(100);
        let mut holder = s.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM party.companies WHERE id = $1 FOR UPDATE")
            .bind(s.company.id())
            .execute(&mut *holder)
            .await
            .unwrap();

        let refused = s
            .repository
            .set(&company_logo(s.company.id(), 1), &hash_before)
            .await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(what)) if what == CONTENTION));
        assert_eq!(
            s.set(&company_logo(s.other.id(), 1)).await,
            LogoSet::Saved(None)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_company_takes_no_logo_and_shows_none_but_still_exports_it(pool: PgPool) {
        let s = scenario(pool).await;
        let logo = stored(&company_logo(s.company.id(), 1));
        assert!(
            s.repository
                .company_is_active(s.company.id())
                .await
                .unwrap()
        );
        s.set(&logo).await;
        let printed = find_company_logo(&s.pool, s.company.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(printed.file_key, logo.key());
        assert_eq!(printed.media_type, "image/png");
        assert_eq!((printed.width_px, printed.height_px), (300, 100));
        assert_eq!(printed.sha256, logo.sha256);
        assert_eq!(
            find_company_logo(&s.pool, s.other.id()).await.unwrap(),
            None
        );

        s.remove_company().await;

        assert!(
            !s.repository
                .company_is_active(s.company.id())
                .await
                .unwrap()
        );
        assert_eq!(
            s.set(&company_logo(s.company.id(), 2)).await,
            LogoSet::NoCompany
        );
        let removed = s.repository.remove(s.company.id(), &hash_before).await;
        assert_eq!(removed.unwrap(), None);
        assert_eq!(s.repository.find(s.company.id()).await.unwrap(), None);
        assert_eq!(
            find_company_logo(&s.pool, s.company.id()).await.unwrap(),
            None
        );
        assert_eq!(
            s.repository.find_many(&[s.company.id()]).await.unwrap(),
            std::slice::from_ref(&logo)
        );
        let files = export_company(&s.pool, s.company.id()).await.unwrap();
        let exported = files.last().unwrap();
        assert_eq!(exported.path(), "companhia/logotipo.png");
        assert_eq!(
            *exported.content(),
            ExportContent::Stored { key: logo.key() }
        );
        let check = exported.stored_check().unwrap();
        assert_eq!(check.size_bytes, 1_234);
        assert_eq!(check.sha256, "01".repeat(32));
        let others = export_company(&s.pool, s.other.id()).await.unwrap();
        assert!(others.iter().all(|file| !file.path().contains("logotipo")));
    }

    #[sqlx::test(migrations = false)]
    async fn the_purge_deletes_the_row_of_its_company_only(pool: PgPool) {
        let s = scenario(pool).await;
        s.set(&company_logo(s.company.id(), 1)).await;
        s.set(&company_logo(s.other.id(), 1)).await;

        let purged = PgCompanyRepository::new(s.pool.clone())
            .purge(
                &s.company,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "party.company.purge",
                    "company",
                    s.company.id(),
                ),
                &[],
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "party.test",
                },
            )
            .await
            .unwrap();

        assert!(purged);
        let left: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM party.company_logos")
            .fetch_all(&s.pool)
            .await
            .unwrap();
        assert_eq!(left, [s.other.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_refuses_what_no_logo_can_be(pool: PgPool) {
        let s = scenario(pool).await;

        for (column, value) in [
            ("media_type", "'image/svg+xml'"),
            ("width_px", "0"),
            ("height_px", "0"),
            ("size_bytes", "0"),
            ("sha256", "'\\x00'::bytea"),
            ("company_id", "gen_random_uuid()"),
        ] {
            s.set(&company_logo(s.company.id(), 1)).await;
            let update = format!("UPDATE party.company_logos SET {column} = {value}");
            let refused = sqlx::query(sqlx::AssertSqlSafe(update))
                .execute(&s.pool)
                .await;
            assert!(refused.is_err(), "{column}");
        }
    }
}
