use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::discount_alias_repository::{
    ApplyAlias, DiscountAliasFilter, DiscountAliasRepository,
};
use crate::enterprise::entities::discount_alias::{DiscountAlias, DiscountAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, moisture, unit, created_at
         FROM weighing.discount_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        concat!(
            " WHERE company_id = $1
            AND scale_id IN (SELECT s.id FROM weighing.scales s
                             WHERE s.company_id = $1 AND s.kind = 'scale')
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($4::boolean IS NULL OR moisture = $4)
            AND ($3::text IS NULL OR normalized_name LIKE '%' || $3 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $3 || '%')"
        )
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct DiscountAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    moisture: bool,
    unit: Option<String>,
    created_at: DateTime<Utc>,
}

impl DiscountAliasRow {
    pub(super) fn into_alias(self) -> Result<DiscountAlias, RepositoryError> {
        DiscountAlias::restore(DiscountAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            name: self.name,
            moisture: self.moisture,
            unit: self.unit,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgDiscountAliasRepository {
    pool: PgPool,
}

impl PgDiscountAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DiscountAliasRepository for PgDiscountAliasRepository {
    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2
                AND scale_id IN (SELECT s.id FROM weighing.scales s
                                 WHERE s.company_id = $1 AND s.kind = 'scale')"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(DiscountAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .bind(filter.moisture)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.discount_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .bind(filter.moisture)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn update(
        &self,
        company_id: Uuid,
        id: Uuid,
        apply: &ApplyAlias<'_>,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let current = sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE id = $1 AND company_id = $2
                AND scale_id IN (SELECT s.id FROM weighing.scales s
                                 WHERE s.company_id = $2 AND s.kind = 'scale')
              FOR UPDATE"
        ))
        .bind(id)
        .bind(company_id)
        .fetch_optional(&mut *tx)
        .await?
        .map(DiscountAliasRow::into_alias)
        .transpose()?;
        let Some(current) = current else {
            return Ok(None);
        };
        let Some((alias, action)) = apply(&current).map_err(corrupt)? else {
            return Ok(Some(current));
        };
        sqlx::query(
            "UPDATE weighing.discount_aliases SET moisture = $3, unit = $4
             WHERE id = $1 AND company_id = $2",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .bind(alias.moisture())
        .bind(alias.unit())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Some(alias))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::infra::database::testing::migrate;

    fn mark(moisture: bool) -> impl Fn(&DiscountAlias) -> ApplyResult + Send + Sync {
        move |current: &DiscountAlias| {
            let mut alias = current.clone();
            alias.mark_moisture(moisture);
            Ok(Some((alias.clone(), action(alias.id()))))
        }
    }

    fn set_unit(unit: &'static str) -> impl Fn(&DiscountAlias) -> ApplyResult + Send + Sync {
        move |current: &DiscountAlias| {
            let mut alias = current.clone();
            alias.change_unit(Some(unit))?;
            Ok(Some((alias.clone(), action(alias.id()))))
        }
    }

    type ApplyResult = Result<Option<(DiscountAlias, ActionPerformed)>, shared_kernel::DomainError>;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "weighing.test", "test", id)
    }

    #[sqlx::test(migrations = false)]
    async fn two_changes_of_a_code_at_once_on_two_connections_both_survive(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, scale_id, id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Balança 1', $3, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, name, normalized_name, created_at)
             VALUES ($1, $2, $3, '01', 'UMIDADE', 'umidade', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(scale_id)
        .execute(&pool)
        .await
        .unwrap();
        let holder = PgDiscountAliasRepository::new(pool.clone());
        let mut lock = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM weighing.discount_aliases WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *lock)
            .await
            .unwrap();

        let unit = {
            let repository = PgDiscountAliasRepository::new(pool.clone());
            tokio::spawn(async move { repository.update(company_id, id, &set_unit("%")).await })
        };
        let moisture = {
            let repository = PgDiscountAliasRepository::new(pool.clone());
            tokio::spawn(async move { repository.update(company_id, id, &mark(true)).await })
        };
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        lock.commit().await.unwrap();
        unit.await.unwrap().unwrap().unwrap();
        moisture.await.unwrap().unwrap().unwrap();

        let stored = holder
            .find_scale_alias(company_id, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.unit(), Some("%"));
        assert!(stored.moisture());
    }

    #[sqlx::test(migrations = false)]
    async fn saves_the_moisture_mark_and_filters_by_it(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, scale_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Balança 1', $3, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let mut ids = Vec::new();
        for (code, name) in [("01", "UMIDADE"), ("02", "IMPUREZA")] {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.discount_aliases
                   (id, company_id, scale_id, external_id, name, normalized_name, created_at)
                 VALUES ($1, $2, $3, $4, $5, '', now())",
            )
            .bind(id)
            .bind(company_id)
            .bind(scale_id)
            .bind(code)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
            ids.push(id);
        }
        let repository = PgDiscountAliasRepository::new(pool.clone());
        let alias = repository
            .find_scale_alias(company_id, ids[0])
            .await
            .unwrap()
            .unwrap();
        assert!(!alias.moisture());

        repository
            .update(company_id, alias.id(), &mark(true))
            .await
            .unwrap();

        assert!(
            repository
                .find_scale_alias(company_id, ids[0])
                .await
                .unwrap()
                .unwrap()
                .moisture()
        );
        let marked = repository
            .list(
                company_id,
                &DiscountAliasFilter {
                    moisture: Some(true),
                    ..DiscountAliasFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(marked.total, 1);
        assert_eq!(marked.items[0].external_id(), "01");
        let unmarked = repository
            .list(
                company_id,
                &DiscountAliasFilter {
                    moisture: Some(false),
                    ..DiscountAliasFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unmarked.items[0].external_id(), "02");
    }
}
