use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::open_month::ensure_open;
use super::{conflict, corrupt};
use crate::application::ports::closed_months::ClosedMonths;
#[cfg(test)]
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::enterprise::entities::charge_profile::Stamp;
use crate::enterprise::entities::guide::{Guide, GuideLine, GuideTitle};
use crate::enterprise::value_objects::competence::Competence;

pub struct PgGuideRepository {
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
}

impl PgGuideRepository {
    pub fn new(pool: PgPool, closed_months: Arc<dyn ClosedMonths>) -> Self {
        Self {
            pool,
            closed_months,
        }
    }

    #[cfg(test)]
    pub fn with_open_months(pool: PgPool) -> Self {
        Self::new(pool, Arc::new(FakeClosedMonths::default()))
    }
}

#[derive(sqlx::FromRow)]
struct GuideRow {
    id: Uuid,
    company_id: Uuid,
    competence: NaiveDate,
    guide_kind: String,
    period: String,
    version: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    removed_at: Option<DateTime<Utc>>,
    removed_by: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct TitleRow {
    id: Uuid,
    guide_id: Uuid,
    title_id: Uuid,
    role: String,
    linked_by: Uuid,
    linked_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    id: Uuid,
    guide_id: Uuid,
    revenue_code_id: Uuid,
    amount: i64,
}

async fn load(
    conn: &mut PgConnection,
    company_id: Uuid,
    rows: Vec<GuideRow>,
) -> Result<Vec<Guide>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let titles: Vec<TitleRow> = sqlx::query_as(
        "SELECT id, guide_id, title_id, role, linked_by, linked_at FROM payroll.guide_titles
         WHERE company_id = $1 AND guide_id = ANY($2) AND unlinked_at IS NULL ORDER BY linked_at, id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let lines: Vec<LineRow> = sqlx::query_as(
        "SELECT id, guide_id, revenue_code_id, amount FROM payroll.guide_lines
         WHERE company_id = $1 AND guide_id = ANY($2) AND superseded_at IS NULL ORDER BY id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut titles_by: HashMap<Uuid, Vec<GuideTitle>> = HashMap::new();
    for title in titles {
        let role = title.role.parse().map_err(corrupt)?;
        titles_by
            .entry(title.guide_id)
            .or_default()
            .push(GuideTitle {
                id: title.id,
                title_id: title.title_id,
                role,
                linked_by: title.linked_by,
                linked_at: title.linked_at,
            });
    }
    let mut lines_by: HashMap<Uuid, Vec<GuideLine>> = HashMap::new();
    for line in lines {
        lines_by.entry(line.guide_id).or_default().push(GuideLine {
            id: line.id,
            revenue_code_id: line.revenue_code_id,
            amount: line.amount,
        });
    }
    rows.into_iter()
        .map(|row| {
            let restored: Result<Guide, DomainError> = (|| {
                Ok(Guide::restore(
                    row.id,
                    row.company_id,
                    Competence::new("competence", row.competence)?,
                    row.guide_kind.parse()?,
                    row.period.parse()?,
                    row.version,
                    titles_by.remove(&row.id).unwrap_or_default(),
                    lines_by.remove(&row.id).unwrap_or_default(),
                    row.created_by,
                    row.created_at,
                    row.removed_at
                        .zip(row.removed_by)
                        .map(|(at, by)| Stamp { at, by }),
                ))
            })();
            restored.map_err(corrupt)
        })
        .collect()
}

async fn insert_titles(
    conn: &mut PgConnection,
    guide: &Guide,
    titles: &[&GuideTitle],
) -> Result<(), RepositoryError> {
    for title in titles {
        sqlx::query(
            "INSERT INTO payroll.guide_titles (id, company_id, guide_id, title_id, role, linked_by, linked_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(title.id)
        .bind(guide.company_id())
        .bind(guide.id())
        .bind(title.title_id)
        .bind(title.role.as_str())
        .bind(title.linked_by)
        .bind(title.linked_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_lines(
    conn: &mut PgConnection,
    guide: &Guide,
    lines: &[&GuideLine],
    by: Uuid,
    at: DateTime<Utc>,
) -> Result<(), RepositoryError> {
    for line in lines {
        sqlx::query(
            "INSERT INTO payroll.guide_lines (id, company_id, guide_id, revenue_code_id, amount, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(line.id)
        .bind(guide.company_id())
        .bind(guide.id())
        .bind(line.revenue_code_id)
        .bind(line.amount)
        .bind(by)
        .bind(at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

const SELECT: &str =
    "SELECT id, company_id, competence, guide_kind, period, version, created_by, created_at,
       removed_at, removed_by
FROM payroll.guides";

#[async_trait]
impl GuideRepository for PgGuideRepository {
    async fn list(
        &self,
        company_id: Uuid,
        competence: Competence,
    ) -> Result<Vec<Guide>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<GuideRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND competence = $2 AND removed_at IS NULL ORDER BY created_at, id"
        )))
        .bind(company_id)
        .bind(competence.first_day())
        .fetch_all(&mut *conn)
        .await?;
        load(&mut conn, company_id, rows).await
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Guide>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<GuideRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(load(&mut conn, company_id, rows).await?.pop())
    }

    async fn linked_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT title_id FROM payroll.guide_titles
             WHERE company_id = $1 AND title_id = ANY($2) AND unlinked_at IS NULL",
        )
        .bind(company_id)
        .bind(title_ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn add(&self, guide: &Guide, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let month = guide.competence().first_day();
        ensure_open(
            &mut tx,
            self.closed_months.as_ref(),
            guide.company_id(),
            month,
        )
        .await?;
        sqlx::query(
            "INSERT INTO payroll.guides
               (id, company_id, competence, guide_kind, period, version, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, 1, $6, $7)",
        )
        .bind(guide.id())
        .bind(guide.company_id())
        .bind(guide.competence().first_day())
        .bind(guide.kind().as_str())
        .bind(guide.period().as_str())
        .bind(guide.created_by())
        .bind(guide.created_at())
        .execute(&mut *tx)
        .await?;
        let titles: Vec<&GuideTitle> = guide.titles().iter().collect();
        insert_titles(&mut tx, guide, &titles).await?;
        let lines: Vec<&GuideLine> = guide.lines().iter().collect();
        insert_lines(
            &mut tx,
            guide,
            &lines,
            guide.created_by(),
            guide.created_at(),
        )
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        base_version: i64,
        guide: &Guide,
        by: Uuid,
        at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let month = guide.competence().first_day();
        ensure_open(
            &mut tx,
            self.closed_months.as_ref(),
            guide.company_id(),
            month,
        )
        .await?;
        let bumped = sqlx::query(
            "UPDATE payroll.guides SET version = version + 1, removed_at = $4, removed_by = $5
             WHERE company_id = $1 AND id = $2 AND version = $3 AND removed_at IS NULL",
        )
        .bind(guide.company_id())
        .bind(guide.id())
        .bind(base_version)
        .bind(guide.removed().map(|stamp| stamp.at))
        .bind(guide.removed().map(|stamp| stamp.by))
        .execute(&mut *tx)
        .await?;
        if bumped.rows_affected() == 0 {
            return Err(conflict("payroll.guides"));
        }
        let live: Vec<Uuid> = if guide.is_live() {
            guide.titles().iter().map(|title| title.id).collect()
        } else {
            Vec::new()
        };
        sqlx::query(
            "UPDATE payroll.guide_titles SET unlinked_at = $4, unlinked_by = $5
             WHERE company_id = $1 AND guide_id = $2 AND unlinked_at IS NULL AND NOT (id = ANY($3))",
        )
        .bind(guide.company_id())
        .bind(guide.id())
        .bind(&live)
        .bind(at)
        .bind(by)
        .execute(&mut *tx)
        .await?;
        if guide.is_live() {
            let existing: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM payroll.guide_titles
                 WHERE company_id = $1 AND guide_id = $2 AND unlinked_at IS NULL",
            )
            .bind(guide.company_id())
            .bind(guide.id())
            .fetch_all(&mut *tx)
            .await?;
            let new: Vec<&GuideTitle> = guide
                .titles()
                .iter()
                .filter(|title| !existing.contains(&title.id))
                .collect();
            insert_titles(&mut tx, guide, &new).await?;
            let current: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
                "SELECT id, revenue_code_id, amount FROM payroll.guide_lines
                 WHERE company_id = $1 AND guide_id = $2 AND superseded_at IS NULL",
            )
            .bind(guide.company_id())
            .bind(guide.id())
            .fetch_all(&mut *tx)
            .await?;
            let gone: Vec<Uuid> = current
                .iter()
                .filter(|(_, code, amount)| {
                    !guide
                        .lines()
                        .iter()
                        .any(|line| line.revenue_code_id == *code && line.amount == *amount)
                })
                .map(|(id, _, _)| *id)
                .collect();
            sqlx::query(
                "UPDATE payroll.guide_lines SET superseded_at = $4
                 WHERE company_id = $1 AND guide_id = $2 AND id = ANY($3) AND superseded_at IS NULL",
            )
            .bind(guide.company_id())
            .bind(guide.id())
            .bind(&gone)
            .bind(at)
            .execute(&mut *tx)
            .await?;
            let added: Vec<&GuideLine> = guide
                .lines()
                .iter()
                .filter(|line| {
                    !current.iter().any(|(_, code, amount)| {
                        *code == line.revenue_code_id && *amount == line.amount
                    })
                })
                .collect();
            insert_lines(&mut tx, guide, &added, by, at).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
