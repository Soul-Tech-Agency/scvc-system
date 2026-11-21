use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, refuse_conflict};
use crate::application::repositories::{
    CategoryFilter, CategoryRepository, CategoryTotals, Outcome, Refusal, SeedAction,
};
use crate::enterprise::entities::Category;
use crate::enterprise::value_objects::{CategoryKind, SystemCategory};

#[derive(FromRow)]
struct CategoryRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CategoryRow {
    fn into_category(self) -> Result<Category, RepositoryError> {
        Category::restore(
            self.id,
            self.company_id,
            &self.name,
            CategoryKind::parse(&self.kind).map_err(corrupt)?,
            self.system_key
                .as_deref()
                .map(SystemCategory::parse)
                .transpose()
                .map_err(corrupt)?,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct TotalsRow {
    #[sqlx(flatten)]
    category: CategoryRow,
    due: i64,
    done: i64,
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, name, kind, system_key, created_at, deleted_at FROM finance.categories"
    };
}

const SEED_LOCK: &str =
    "SELECT pg_advisory_xact_lock(hashtextextended('finance.categories:' || $1::TEXT, 0))";

const SYSTEM_KEYS: &str =
    "SELECT system_key FROM finance.categories WHERE company_id = $1 AND system_key IS NOT NULL";

const INSERT: &str = "
INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const SEED_SYSTEM: &str = "
INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING
RETURNING id";

const SEED_SUGGESTION: &str = "
INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT DO NOTHING
RETURNING id";

const FIND: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
);

const FIND_SYSTEM: &str = concat!(columns!(), " WHERE company_id = $1 AND system_key = $2");

const LIST: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND deleted_at IS NULL AND ($2::TEXT IS NULL OR kind = $2)
ORDER BY kind, name, id LIMIT $3 OFFSET $4"
);

const COUNT: &str = "
SELECT count(*) FROM finance.categories
WHERE company_id = $1 AND deleted_at IS NULL AND ($2::TEXT IS NULL OR kind = $2)";

const UPDATE: &str = "
UPDATE finance.categories SET name = $3, deleted_at = $4
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL";

const LOCK: &str = "
SELECT id FROM finance.categories
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
FOR UPDATE";

const IN_USE: &str = "
SELECT EXISTS (SELECT 1 FROM finance.titles WHERE company_id = $1 AND category_id = $2 AND deleted_at IS NULL)
    OR EXISTS (
      SELECT 1 FROM finance.transactions WHERE company_id = $1 AND category_id = $2 AND deleted_at IS NULL
    )";

const REPORT: &str = "
SELECT c.id, c.company_id, c.name, c.kind, c.system_key, c.created_at, c.deleted_at,
  COALESCE((
    SELECT SUM(i.amount) FROM finance.installments i
    JOIN finance.titles t ON t.id = i.title_id
    WHERE t.category_id = c.id AND t.deleted_at IS NULL AND i.due_on BETWEEN $2 AND $3
  ), 0)::BIGINT AS due,
  (COALESCE((
    SELECT SUM(s.amount + s.interest - s.discount) FROM finance.settlements s
    JOIN finance.titles t ON t.id = s.title_id
    WHERE t.category_id = c.id AND t.deleted_at IS NULL AND s.deleted_at IS NULL
      AND s.settled_on BETWEEN $2 AND $3
  ), 0) + COALESCE((
    SELECT SUM(x.amount) FROM finance.transactions x
    WHERE x.category_id = c.id AND x.deleted_at IS NULL AND x.occurred_on BETWEEN $2 AND $3
  ), 0))::BIGINT AS done
FROM finance.categories c
WHERE c.company_id = $1 AND c.deleted_at IS NULL
ORDER BY c.kind, c.name, c.id";

pub(crate) struct PgCategoryRepository {
    pool: PgPool,
}

impl PgCategoryRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn insert(
    conn: &mut PgConnection,
    sql: &'static str,
    category: &Category,
) -> Result<(), RepositoryError> {
    sqlx::query(sql)
        .bind(category.id())
        .bind(category.company_id())
        .bind(category.name())
        .bind(category.kind().as_str())
        .bind(category.system_key().map(|k| k.as_str()))
        .bind(category.created_at())
        .bind(category.deleted_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn write_update(
    conn: &mut PgConnection,
    category: &Category,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query(UPDATE)
        .bind(category.company_id())
        .bind(category.id())
        .bind(category.name())
        .bind(category.deleted_at())
        .execute(&mut *conn)
        .await?
        .rows_affected()
        > 0)
}

async fn system_keys<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    company_id: Uuid,
) -> Result<Vec<String>, RepositoryError> {
    Ok(sqlx::query_scalar(SYSTEM_KEYS)
        .bind(company_id)
        .fetch_all(executor)
        .await?)
}

async fn seed(
    conn: &mut PgConnection,
    sql: &'static str,
    category: &Category,
) -> Result<bool, RepositoryError> {
    let id: Option<Uuid> = sqlx::query_scalar(sql)
        .bind(category.id())
        .bind(category.company_id())
        .bind(category.name())
        .bind(category.kind().as_str())
        .bind(category.system_key().map(|k| k.as_str()))
        .bind(category.created_at())
        .bind(category.deleted_at())
        .fetch_optional(&mut *conn)
        .await?;
    Ok(id.is_some())
}

fn name_in_use(error: RepositoryError) -> Result<Outcome<()>, RepositoryError> {
    refuse_conflict(
        error,
        "categories_company_name_key",
        Refusal::CategoryNameInUse,
    )
}

#[async_trait]
impl CategoryRepository for PgCategoryRepository {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: SeedAction,
    ) -> Result<(), RepositoryError> {
        let existing = system_keys(&self.pool, company_id).await?;
        if existing.len() == SystemCategory::ALL.len() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query(SEED_LOCK)
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        let existing = system_keys(&mut *tx, company_id).await?;
        let first = existing.is_empty();
        let mut inserted = Vec::new();
        for category in defaults {
            let sql = match category.system_key() {
                Some(key) if existing.contains(&key.as_str().to_string()) => continue,
                Some(_) => SEED_SYSTEM,
                None if first => SEED_SUGGESTION,
                None => continue,
            };
            if seed(&mut tx, sql, category).await? {
                inserted.push(category.clone());
            }
        }
        if !inserted.is_empty() {
            outbox::enqueue(&mut tx, &action(&inserted), &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(CategoryRow::into_category)
            .transpose()
    }

    async fn find_system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(FIND_SYSTEM)
            .bind(company_id)
            .bind(key.as_str())
            .fetch_optional(&self.pool)
            .await?
            .map(CategoryRow::into_category)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CategoryFilter,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError> {
        let kind = filter.kind.map(|k| k.as_str());
        let rows = sqlx::query_as::<_, CategoryRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(kind)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(kind)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(CategoryRow::into_category)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Err(error) = insert(&mut tx, INSERT, category).await {
            return name_in_use(error);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        match write_update(&mut tx, category).await {
            Ok(true) => {}
            Ok(false) => return Ok(Outcome::Refused(Refusal::CategoryNotFound)),
            Err(error) => return name_in_use(error),
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(LOCK)
            .bind(category.company_id())
            .bind(category.id())
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Ok(Outcome::Refused(Refusal::CategoryNotFound));
        }
        let in_use: bool = sqlx::query_scalar(IN_USE)
            .bind(category.company_id())
            .bind(category.id())
            .fetch_one(&mut *tx)
            .await?;
        if in_use {
            return Ok(Outcome::Refused(Refusal::CategoryInUse));
        }
        if !write_update(&mut tx, category).await? {
            return Ok(Outcome::Refused(Refusal::CategoryNotFound));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        sqlx::query_as::<_, TotalsRow>(REPORT)
            .persistent(false)
            .bind(company_id)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|row| {
                Ok(CategoryTotals {
                    category: row.category.into_category()?,
                    due: row.due,
                    done: row.done,
                })
            })
            .collect()
    }
}
