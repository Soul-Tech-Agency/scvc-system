use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::expense_refunds::{expense_refunds, refunded_by_category};
use super::figure_rules::{is_charged, is_own_category, settled_amount};
use crate::application::repositories::traits::category_repository::{
    CategoryRepository, CategoryTotals,
};
use crate::enterprise::entities::category::{Category, CategoryRecord};
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::system_category::SystemCategory;

macro_rules! select_categories {
    () => {
        "SELECT id, company_id, name, kind, system_key, is_payroll, created_at, deleted_at
         FROM finance.categories"
    };
}

#[derive(sqlx::FromRow)]
struct CategoryRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    system_key: Option<String>,
    is_payroll: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CategoryRow {
    fn into_category(self) -> Result<Category, RepositoryError> {
        Category::restore(CategoryRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            kind: self.kind.parse::<CategoryKind>().map_err(corrupt)?,
            system_key: self
                .system_key
                .map(|key| key.parse::<SystemCategory>())
                .transpose()
                .map_err(corrupt)?,
            is_payroll: self.is_payroll,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgCategoryRepository {
    pool: PgPool,
}

impl PgCategoryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CategoryRepository for PgCategoryRepository {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.categories WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&mut *tx)
        .await?;
        if exists {
            return Ok(());
        }
        let ids: Vec<Uuid> = defaults.iter().map(Category::id).collect();
        let names: Vec<String> = defaults
            .iter()
            .map(|category| category.name().to_string())
            .collect();
        let kinds: Vec<&str> = defaults
            .iter()
            .map(|category| category.kind().as_str())
            .collect();
        let keys: Vec<Option<&str>> = defaults
            .iter()
            .map(|category| category.system_key().map(|key| key.as_str()))
            .collect();
        let created: Vec<DateTime<Utc>> = defaults.iter().map(Category::created_at).collect();
        let inserted = sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
             SELECT id, $1, name, kind, system_key, created_at
             FROM unnest($2::uuid[], $3::text[], $4::text[], $5::text[], $6::timestamptz[])
               AS defaults (id, name, kind, system_key, created_at)
             ON CONFLICT DO NOTHING",
        )
        .bind(company_id)
        .bind(&ids)
        .bind(&names)
        .bind(&kinds)
        .bind(&keys)
        .bind(&created)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn ensure_system(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Category, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
             SELECT $1, $2,
                    CASE WHEN EXISTS (
                      SELECT 1 FROM finance.categories
                      WHERE company_id = $2 AND name = $3 AND deleted_at IS NULL)
                    THEN $3 || ' (sistema)' ELSE $3 END,
                    $4, $5, $6
             ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING",
        )
        .bind(category.id())
        .bind(category.company_id())
        .bind(category.name())
        .bind(category.kind().as_str())
        .bind(category.system_key().map(|key| key.as_str()))
        .bind(category.created_at())
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        let key = category
            .system_key()
            .ok_or_else(|| RepositoryError::Conflict("finance.categories".to_string()))?;
        self.system(category.company_id(), key)
            .await?
            .ok_or_else(|| RepositoryError::Conflict("finance.categories".to_string()))
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(concat!(
            select_categories!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(CategoryRow::into_category)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(concat!(
            select_categories!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CategoryRow::into_category)
        .collect()
    }

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(concat!(
            select_categories!(),
            " WHERE company_id = $1 AND system_key = $2"
        ))
        .bind(company_id)
        .bind(key.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(CategoryRow::into_category)
        .transpose()
    }

    async fn system_keys(&self, company_id: Uuid) -> Result<Vec<SystemCategory>, RepositoryError> {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT system_key FROM finance.categories
             WHERE company_id = $1 AND system_key IS NOT NULL",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        keys.iter()
            .map(|key| key.parse::<SystemCategory>().map_err(corrupt))
            .collect()
    }

    async fn by_name(
        &self,
        company_id: Uuid,
        name: &str,
    ) -> Result<Option<Category>, RepositoryError> {
        sqlx::query_as::<_, CategoryRow>(concat!(
            select_categories!(),
            " WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(name)
        .fetch_optional(&self.pool)
        .await?
        .map(CategoryRow::into_category)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<CategoryKind>,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError> {
        let kind = kind.map(|kind| kind.as_str());
        let items = sqlx::query_as::<_, CategoryRow>(concat!(
            select_categories!(),
            " WHERE company_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR kind = $2)
              ORDER BY kind, name, id LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(kind)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CategoryRow::into_category)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.categories
             WHERE company_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR kind = $2)",
        )
        .bind(company_id)
        .bind(kind)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.categories
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.titles
               WHERE company_id = $1 AND category_id = $2 AND deleted_at IS NULL)
             OR EXISTS (
               SELECT 1 FROM finance.transactions
               WHERE company_id = $1 AND category_id = $2 AND deleted_at IS NULL)
             OR EXISTS (
               SELECT 1 FROM finance.expense_refunds
               WHERE company_id = $1 AND origin = 'category' AND origin_id = $2
                 AND reversed_at IS NULL)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64, i64, i64)> = sqlx::query_as(concat!(
            "WITH ",
            expense_refunds!(),
            ", ",
            refunded_by_category!("$2", "$3"),
            " SELECT c.id,
                    COALESCE((
                      SELECT SUM(i.amount) FROM finance.titles t
                      JOIN finance.installments i ON i.title_id = t.id
                      WHERE t.category_id = c.id AND t.deleted_at IS NULL
                        AND i.due_on BETWEEN $2 AND $3), 0)::bigint AS due,
                    (COALESCE((
                      SELECT SUM(",
            settled_amount!(),
            ") FROM finance.titles t
                      JOIN finance.settlements s ON s.title_id = t.id
                      LEFT JOIN finance.offsets o
                        ON o.id = s.offset_id AND o.company_id = s.company_id
                      WHERE t.category_id = c.id AND t.deleted_at IS NULL
                        AND t.company_id = $1 AND s.company_id = $1
                        AND s.deleted_at IS NULL AND s.settled_on BETWEEN $2 AND $3
                        AND ",
            is_charged!(),
            "), 0)
                     + COALESCE((
                      SELECT SUM(x.amount) FROM finance.transactions x
                      WHERE x.category_id = c.id AND x.deleted_at IS NULL
                        AND x.occurred_on BETWEEN $2 AND $3), 0)
                     - COALESCE((
                      SELECT r.amount FROM refunded r WHERE r.category_id = c.id), 0))::bigint AS done,
                    COALESCE((
                      SELECT SUM(s.amount) FROM finance.titles t
                      JOIN finance.settlements s ON s.title_id = t.id
                      JOIN finance.offsets o
                        ON o.id = s.offset_id AND o.company_id = s.company_id
                      WHERE t.category_id = c.id AND t.deleted_at IS NULL
                        AND t.company_id = $1 AND s.company_id = $1
                        AND s.deleted_at IS NULL AND o.deleted_at IS NULL
                        AND s.settled_on BETWEEN $2 AND $3
                        AND o.purpose IN ('not_charged', 'creditor_forgave',
                                          'intercompany_not_charged')), 0)::bigint
                      AS not_charged,
                    COALESCE((
                      SELECT SUM(s.amount) FROM finance.titles t
                      JOIN finance.settlements s ON s.title_id = t.id
                      JOIN finance.offsets o
                        ON o.id = s.offset_id AND o.company_id = s.company_id
                      WHERE t.category_id = c.id AND t.deleted_at IS NULL
                        AND t.company_id = $1 AND s.company_id = $1
                        AND s.deleted_at IS NULL AND s.settled_on BETWEEN $2 AND $3
                        AND o.purpose = 'paid_by_other'), 0)::bigint AS paid_by_other
             FROM finance.categories c
             WHERE c.company_id = $1 AND c.deleted_at IS NULL
               AND ",
            is_own_category!(),
            "
             ORDER BY c.kind, c.name, c.id"
        ))
        .bind(company_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(category_id, due, done, not_charged, paid_by_other)| CategoryTotals {
                    category_id,
                    due,
                    done,
                    not_charged,
                    paid_by_other,
                },
            )
            .collect())
    }
}
