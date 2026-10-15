use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::contract_link_repository::{
    ContractLinkFilter, ContractLinkRepository,
};
use crate::enterprise::entities::contract_link::{ContractLink, ContractLinkRecord};

macro_rules! select_links {
    () => {
        "SELECT id, company_id, sale_contract_id, purchase_contract_id, quantity, created_at
         FROM finance.contract_links"
    };
}

#[derive(sqlx::FromRow)]
struct LinkRow {
    id: Uuid,
    company_id: Uuid,
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    quantity: i64,
    created_at: DateTime<Utc>,
}

impl LinkRow {
    fn into_link(self) -> Result<ContractLink, RepositoryError> {
        ContractLink::restore(ContractLinkRecord {
            id: self.id,
            company_id: self.company_id,
            sale_contract_id: self.sale_contract_id,
            purchase_contract_id: self.purchase_contract_id,
            quantity: self.quantity,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgContractLinkRepository {
    pool: PgPool,
}

impl PgContractLinkRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContractLinkRepository for PgContractLinkRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractLink>, RepositoryError> {
        sqlx::query_as::<_, LinkRow>(concat!(
            select_links!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(LinkRow::into_link)
        .transpose()
    }

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractLink>, RepositoryError> {
        sqlx::query_as::<_, LinkRow>(concat!(
            select_links!(),
            " WHERE company_id = $1
                AND (sale_contract_id = ANY($2) OR purchase_contract_id = ANY($2))
              ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(contract_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LinkRow::into_link)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractLinkFilter,
        page: &PageRequest,
    ) -> Result<Page<ContractLink>, RepositoryError> {
        let items = sqlx::query_as::<_, LinkRow>(concat!(
            select_links!(),
            " WHERE company_id = $1
                AND ($2::uuid IS NULL OR sale_contract_id = $2)
                AND ($3::uuid IS NULL OR purchase_contract_id = $3)
              ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(filter.sale_contract_id)
        .bind(filter.purchase_contract_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LinkRow::into_link)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.contract_links
             WHERE company_id = $1
               AND ($2::uuid IS NULL OR sale_contract_id = $2)
               AND ($3::uuid IS NULL OR purchase_contract_id = $3)",
        )
        .bind(company_id)
        .bind(filter.sale_contract_id)
        .bind(filter.purchase_contract_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }
}
