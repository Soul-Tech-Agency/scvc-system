use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::{
    AliasRepository, CountAction, DiscountAliasFilter, ParticipantAliasFilter, ProductAliasFilter,
};
use crate::enterprise::entities::alias::ParticipantAliasParts;
use crate::enterprise::entities::{DiscountAlias, ParticipantAlias, ProductAlias};

#[derive(FromRow)]
struct ParticipantRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    partner_type: String,
    external_id: String,
    name: String,
    partner_id: Option<Uuid>,
    own_stock: bool,
    created_at: DateTime<Utc>,
}

impl ParticipantRow {
    fn into_alias(self) -> Result<ParticipantAlias, RepositoryError> {
        ParticipantAlias::restore(ParticipantAliasParts {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            partner_type: PartnerType::from_str(&self.partner_type).map_err(corrupt)?,
            external_id: self.external_id,
            name: self.name,
            partner_id: self.partner_id,
            own_stock: self.own_stock,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct ProductRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    product_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl From<ProductRow> for ProductAlias {
    fn from(row: ProductRow) -> Self {
        ProductAlias::restore(
            row.id,
            row.company_id,
            row.scale_id,
            row.external_id,
            row.name,
            row.product_id,
            row.created_at,
        )
    }
}

#[derive(FromRow)]
struct DiscountRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    created_at: DateTime<Utc>,
}

impl From<DiscountRow> for DiscountAlias {
    fn from(row: DiscountRow) -> Self {
        DiscountAlias::restore(
            row.id,
            row.company_id,
            row.scale_id,
            row.external_id,
            row.name,
            row.created_at,
        )
    }
}

macro_rules! participant_columns {
    () => {
        "SELECT id, company_id, scale_id, partner_type, external_id, name, partner_id, own_stock, created_at FROM weighing.participant_aliases "
    };
}

macro_rules! participant_filter {
    () => {
        "WHERE company_id = $1
  AND ($2::UUID IS NULL OR scale_id = $2)
  AND ($3::TEXT IS NULL OR partner_type = $3)
  AND ($4::BOOLEAN IS NULL OR (partner_id IS NOT NULL OR own_stock) = $4)
  AND ($5::UUID IS NULL OR partner_id = $5)
  AND ($6::TEXT IS NULL OR strpos(normalized_name, $6) > 0) "
    };
}

const FIND_PARTICIPANT: &str = concat!(participant_columns!(), "WHERE company_id = $1 AND id = $2");

const LIST_PARTICIPANTS: &str = concat!(
    participant_columns!(),
    participant_filter!(),
    "ORDER BY name, id LIMIT $7 OFFSET $8"
);

const COUNT_PARTICIPANTS: &str = concat!(
    "SELECT count(*) FROM weighing.participant_aliases ",
    participant_filter!()
);

const UPDATE_PARTICIPANT: &str = "
UPDATE weighing.participant_aliases SET partner_id = $3, own_stock = $4
WHERE id = $1 AND company_id = $2";

const UNLINK_PARTNER: &str = "
UPDATE weighing.participant_aliases SET partner_id = NULL
WHERE company_id = $1 AND partner_id = $2";

macro_rules! product_columns {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, product_id, created_at FROM weighing.product_aliases "
    };
}

macro_rules! product_filter {
    () => {
        "WHERE company_id = $1
  AND ($2::UUID IS NULL OR scale_id = $2)
  AND ($3::BOOLEAN IS NULL OR (product_id IS NOT NULL) = $3)
  AND ($4::UUID IS NULL OR product_id = $4)
  AND ($5::TEXT IS NULL OR strpos(normalized_name, $5) > 0) "
    };
}

const FIND_PRODUCT: &str = concat!(product_columns!(), "WHERE company_id = $1 AND id = $2");

const LIST_PRODUCTS: &str = concat!(
    product_columns!(),
    product_filter!(),
    "ORDER BY name, id LIMIT $6 OFFSET $7"
);

const COUNT_PRODUCTS: &str = concat!(
    "SELECT count(*) FROM weighing.product_aliases ",
    product_filter!()
);

const UPDATE_PRODUCT: &str =
    "UPDATE weighing.product_aliases SET product_id = $3 WHERE id = $1 AND company_id = $2";

const UNLINK_PRODUCT: &str = "
UPDATE weighing.product_aliases SET product_id = NULL
WHERE company_id = $1 AND product_id = $2";

macro_rules! discount_columns {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, created_at FROM weighing.discount_aliases "
    };
}

macro_rules! discount_filter {
    () => {
        "WHERE company_id = $1
  AND ($2::UUID IS NULL OR scale_id = $2)
  AND ($3::TEXT IS NULL OR strpos(normalized_name, $3) > 0) "
    };
}

const FIND_DISCOUNT: &str = concat!(discount_columns!(), "WHERE company_id = $1 AND id = $2");

const LIST_DISCOUNTS: &str = concat!(
    discount_columns!(),
    discount_filter!(),
    "ORDER BY name, id LIMIT $4 OFFSET $5"
);

const COUNT_DISCOUNTS: &str = concat!(
    "SELECT count(*) FROM weighing.discount_aliases ",
    discount_filter!()
);

pub(crate) struct PgAliasRepository {
    pool: PgPool,
}

impl PgAliasRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn unlink(
        &self,
        statement: &'static str,
        company_id: Uuid,
        linked_id: Uuid,
        action: CountAction,
        entry: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        let count = sqlx::query(statement)
            .bind(company_id)
            .bind(linked_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        outbox::enqueue(&mut tx, &action(count), &[]).await?;
        tx.commit().await?;
        Ok(Some(count))
    }

    async fn write(
        &self,
        query: sqlx::query::Query<'_, sqlx::Postgres, sqlx::postgres::PgArguments>,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if query.execute(&mut *tx).await?.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[async_trait]
impl AliasRepository for PgAliasRepository {
    async fn find_participant(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        sqlx::query_as::<_, ParticipantRow>(FIND_PARTICIPANT)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(ParticipantRow::into_alias)
            .transpose()
    }

    async fn list_participants(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError> {
        let partner_type = filter.partner_type.map(|t| t.as_str());
        let rows = sqlx::query_as::<_, ParticipantRow>(LIST_PARTICIPANTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(partner_type)
            .bind(filter.linked)
            .bind(filter.partner_id)
            .bind(filter.search.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT_PARTICIPANTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(partner_type)
            .bind(filter.linked)
            .bind(filter.partner_id)
            .bind(filter.search.as_deref())
            .persistent(false)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(ParticipantRow::into_alias)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn update_participant(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        self.write(
            sqlx::query(UPDATE_PARTICIPANT)
                .bind(alias.id())
                .bind(alias.company_id())
                .bind(alias.partner_id())
                .bind(alias.own_stock()),
            action,
        )
        .await
    }

    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        self.unlink(UNLINK_PARTNER, company_id, partner_id, action, inbox)
            .await
    }

    async fn find_product(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        Ok(sqlx::query_as::<_, ProductRow>(FIND_PRODUCT)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(ProductAlias::from))
    }

    async fn list_products(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError> {
        let rows = sqlx::query_as::<_, ProductRow>(LIST_PRODUCTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.linked)
            .bind(filter.product_id)
            .bind(filter.search.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT_PRODUCTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.linked)
            .bind(filter.product_id)
            .bind(filter.search.as_deref())
            .persistent(false)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows.into_iter().map(ProductAlias::from).collect(),
            total,
        })
    }

    async fn update_product(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        self.write(
            sqlx::query(UPDATE_PRODUCT)
                .bind(alias.id())
                .bind(alias.company_id())
                .bind(alias.product_id()),
            action,
        )
        .await
    }

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        self.unlink(UNLINK_PRODUCT, company_id, product_id, action, inbox)
            .await
    }

    async fn find_discount(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        Ok(sqlx::query_as::<_, DiscountRow>(FIND_DISCOUNT)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(DiscountAlias::from))
    }

    async fn list_discounts(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let rows = sqlx::query_as::<_, DiscountRow>(LIST_DISCOUNTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.search.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .persistent(false)
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT_DISCOUNTS)
            .bind(company_id)
            .bind(filter.scale_id)
            .bind(filter.search.as_deref())
            .persistent(false)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows.into_iter().map(DiscountAlias::from).collect(),
            total,
        })
    }
}
