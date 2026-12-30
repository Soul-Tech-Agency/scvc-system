use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::product_alias_repository::{
    ProductAliasFilter, ProductAliasRepository,
};
use crate::enterprise::entities::product_alias::{ProductAlias, ProductAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, product_id, no_stock, created_at
         FROM weighing.product_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        concat!(
            " WHERE company_id = $1
            AND scale_id IN (SELECT s.id FROM weighing.scales s
                             WHERE s.company_id = $1 AND s.kind = 'scale')
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($3::boolean IS NULL OR (product_id IS NOT NULL OR no_stock) = $3)
            AND ($4::uuid IS NULL OR product_id = $4)
            AND ($5::boolean IS NULL OR no_stock = $5)
            AND ($6::text IS NULL OR normalized_name LIKE '%' || $6 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $6 || '%')"
        )
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct ProductAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    product_id: Option<Uuid>,
    no_stock: bool,
    created_at: DateTime<Utc>,
}

impl ProductAliasRow {
    pub(super) fn into_alias(self) -> Result<ProductAlias, RepositoryError> {
        ProductAlias::restore(ProductAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            name: self.name,
            product_id: self.product_id,
            no_stock: self.no_stock,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgProductAliasRepository {
    pool: PgPool,
}

impl PgProductAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ProductAliasRepository for PgProductAliasRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductAliasRow::into_alias)
        .transpose()
    }

    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2
                AND scale_id IN (SELECT s.id FROM weighing.scales s
                                 WHERE s.company_id = $1 AND s.kind = 'scale')"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ProductAlias>, RepositoryError> {
        sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, ProductAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(filter.linked)
        .bind(filter.product_id)
        .bind(filter.no_stock)
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.product_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(filter.linked)
        .bind(filter.product_id)
        .bind(filter.no_stock)
        .bind(search)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn save(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let stored: Option<(Option<Uuid>, bool)> = sqlx::query_as(
            "SELECT product_id, no_stock FROM weighing.product_aliases
             WHERE id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        let Some((stored_product_id, stored_no_stock)) = stored else {
            return Err(RepositoryError::Conflict(
                "weighing.product_aliases".to_string(),
            ));
        };
        if (alias.no_stock() && stored_product_id.is_some())
            || (alias.product_id().is_some() && stored_no_stock)
        {
            return Err(RepositoryError::Conflict(
                "weighing.product_aliases".to_string(),
            ));
        }
        sqlx::query(
            "UPDATE weighing.product_aliases SET product_id = $3, no_stock = $4
             WHERE id = $1 AND company_id = $2",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .bind(alias.product_id())
        .bind(alias.no_stock())
        .execute(&mut *tx)
        .await?;
        let mut action = action.clone();
        if alias.no_stock() {
            let skipped = sqlx::query(
                "WITH skipped AS (
                   UPDATE weighing.ticket_stock k SET stock_status = 'skipped'
                   FROM weighing.ticket_products p, weighing.tickets t
                   WHERE k.stock_status = 'awaiting_links'
                     AND p.ticket_id = k.ticket_id AND p.alias_id = $1
                     AND t.id = k.ticket_id AND t.company_id = $2 AND t.deleted_at IS NULL
                   RETURNING k.ticket_id)
                 UPDATE weighing.tickets t SET version = t.version + 1
                 FROM skipped WHERE t.id = skipped.ticket_id",
            )
            .bind(alias.id())
            .bind(alias.company_id())
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if let Some(serde_json::Value::Object(after)) = action.after.as_mut() {
                after.insert("tickets_skipped".to_string(), skipped.into());
            }
        }
        let action = &action;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn count_linked(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM weighing.product_aliases
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(company_id)
        .bind(product_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn linked_product_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT product_id FROM weighing.product_aliases
             WHERE company_id = $1 AND product_id IS NOT NULL",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE weighing.product_aliases SET product_id = NULL
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(company_id)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use crate::infra::database::testing::{PgWorld, action, published};
    use shared_kernel::events::ActionPerformed;

    async fn the_alias(pg: &PgWorld) -> ProductAlias {
        PgProductAliasRepository::new(pg.pool.clone())
            .find_by_id(
                pg.company_id(),
                sqlx::query_scalar(
                    "SELECT id FROM weighing.product_aliases WHERE external_id = '3'",
                )
                .fetch_one(&pg.pool)
                .await
                .unwrap(),
            )
            .await
            .unwrap()
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn marking_skips_only_the_awaiting_tickets_of_the_code_and_lists_it_as_linked(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool).await;
        let waiting = pg.import(pg.request()).await;
        let mut other = pg.request();
        other.external_id = "9002".to_string();
        let posted = pg.import(other).await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'posted', stock_movement_id = $2
             WHERE ticket_id = $1",
        )
        .bind(posted.id())
        .bind(Uuid::now_v7())
        .execute(&pg.pool)
        .await
        .unwrap();
        let repository = PgProductAliasRepository::new(pg.pool.clone());
        let mut alias = the_alias(&pg).await;

        alias.mark_no_stock(true).unwrap();
        repository.save(&alias, &action(alias.id())).await.unwrap();

        let waiting_after = pg.stored(waiting.id()).await;
        assert_eq!(waiting_after.stock().status(), StockStatus::Skipped);
        assert_eq!(waiting_after.version(), waiting.version() + 1);
        assert_eq!(waiting_after.net_weight_kg(), waiting.net_weight_kg());
        assert_eq!(
            pg.stored(posted.id()).await.stock().status(),
            StockStatus::Posted
        );
        assert!(the_alias(&pg).await.no_stock());
        let page = PageRequest::new(None, None).unwrap();
        for (filter, expected) in [
            (
                ProductAliasFilter {
                    linked: Some(true),
                    ..Default::default()
                },
                1,
            ),
            (
                ProductAliasFilter {
                    linked: Some(false),
                    ..Default::default()
                },
                0,
            ),
            (
                ProductAliasFilter {
                    no_stock: Some(true),
                    ..Default::default()
                },
                1,
            ),
            (
                ProductAliasFilter {
                    no_stock: Some(false),
                    ..Default::default()
                },
                0,
            ),
        ] {
            let listed = repository
                .list(pg.company_id(), &filter, &page)
                .await
                .unwrap();
            assert_eq!(listed.total, expected, "{filter:?}");
        }

        alias.mark_no_stock(false).unwrap();
        repository.save(&alias, &action(alias.id())).await.unwrap();
        assert_eq!(
            pg.stored(waiting.id()).await.stock().status(),
            StockStatus::Skipped
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_refuses_a_marked_code_linked_to_a_product(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        pg.import(pg.request()).await;

        let refused =
            sqlx::query("UPDATE weighing.product_aliases SET no_stock = true, product_id = $1")
                .bind(Uuid::now_v7())
                .execute(&pg.pool)
                .await;

        assert!(refused.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn the_audit_counts_the_swept_tickets_and_a_concurrent_link_is_a_conflict(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        pg.import(pg.request()).await;
        let repository = PgProductAliasRepository::new(pg.pool.clone());
        let mut alias = the_alias(&pg).await;
        let mut marked = alias.clone();
        marked.mark_no_stock(true).unwrap();
        let action = action(alias.id()).after(serde_json::json!({ "no_stock": true }));
        sqlx::query("UPDATE weighing.product_aliases SET product_id = $1")
            .bind(pg.world.soybean)
            .execute(&pg.pool)
            .await
            .unwrap();

        let refused = repository.save(&marked, &action).await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        sqlx::query("UPDATE weighing.product_aliases SET product_id = NULL")
            .execute(&pg.pool)
            .await
            .unwrap();
        repository.save(&marked, &action).await.unwrap();
        let actions = published::<ActionPerformed>(&pg.pool).await;
        let payload = actions.last().unwrap();
        assert_eq!(payload.after.as_ref().unwrap()["tickets_skipped"], 1);
        alias.relink(Some(pg.world.soybean)).unwrap();
        assert!(matches!(
            repository.save(&alias, &action).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn marking_waits_for_an_import_holding_the_code_so_the_new_ticket_is_swept(pool: PgPool) {
        let pg = PgWorld::new(pool).await;
        pg.import(pg.request()).await;
        let repository = PgProductAliasRepository::new(pg.pool.clone());
        let mut alias = the_alias(&pg).await;
        alias.mark_no_stock(true).unwrap();
        let mut importing = pg.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM weighing.product_aliases WHERE external_id = '3' FOR SHARE")
            .fetch_all(&mut *importing)
            .await
            .unwrap();

        let marking = tokio::spawn({
            let alias = alias.clone();
            async move { repository.save(&alias, &action(alias.id())).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!marking.is_finished());
        importing.commit().await.unwrap();

        marking.await.unwrap().unwrap();
    }
}
