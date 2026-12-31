use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError};
use std::collections::HashMap;

use sqlx::PgPool;
use uuid::Uuid;

use super::allocations::{self, WITHDRAWAL_WAIVER_ALLOCATIONS};
use super::corrupt;
use crate::application::repositories::traits::withdrawal_repository::{
    WithdrawalFilter, WithdrawalRepository,
};
use crate::enterprise::entities::withdrawal::{
    PartnerContractLink, Withdrawal, WithdrawalCharge, WithdrawalRecord, WithdrawalWaiverAllocation,
};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;

macro_rules! select_withdrawals {
    () => {
        "SELECT w.id, w.company_id, w.movement_id, w.ticket_id, w.producer_id, w.product_id,
                w.quantity, w.withdrawn_on, w.harvest_id, w.status, w.version, w.created_at,
                w.partner_contract_id, w.partner_contract_linked_at,
                w.partner_contract_linked_by, w.waived_by_service_contract_id,
                w.waived_quantity, w.fee_exemption, w.covered_quantity, c.fee_per_sack,
                c.value AS charge_value
         FROM finance.withdrawals w
         LEFT JOIN finance.withdrawal_charges c ON c.withdrawal_id = w.id"
    };
}

macro_rules! filter_withdrawals {
    () => {
        " WHERE w.company_id = $1
            AND ($2::uuid IS NULL OR w.producer_id = $2)
            AND ($3::uuid IS NULL OR w.product_id = $3)
            AND ($4::uuid IS NULL OR w.harvest_id = $4)
            AND ($5::text IS NULL OR w.status = $5)
            AND ($6::date IS NULL OR w.withdrawn_on >= $6)
            AND ($7::date IS NULL OR w.withdrawn_on <= $7)
            AND ($8::uuid IS NULL OR w.ticket_id = $8)
            AND ($9::uuid IS NULL OR w.movement_id = $9)
            AND ($10::uuid IS NULL OR w.partner_contract_id = $10)
            AND ($11::text IS NULL OR w.fee_exemption = $11)
            AND (NOT $12::boolean OR (
              w.status NOT IN ('canceled', 'reverted')
              AND EXISTS (SELECT 1 FROM finance.settings_shareholders s
                          WHERE s.company_id = w.company_id AND s.partner_id = w.producer_id)
              AND EXISTS (SELECT 1 FROM finance.withdrawal_charges wc
                          WHERE wc.withdrawal_id = w.id AND wc.value > 0)))"
    };
}

#[derive(sqlx::FromRow)]
struct WithdrawalRow {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    withdrawn_on: NaiveDate,
    harvest_id: Option<Uuid>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
    partner_contract_id: Option<Uuid>,
    partner_contract_linked_at: Option<DateTime<Utc>>,
    partner_contract_linked_by: Option<Uuid>,
    waived_by_service_contract_id: Option<Uuid>,
    waived_quantity: i64,
    fee_exemption: Option<String>,
    covered_quantity: Option<i64>,
    fee_per_sack: Option<i64>,
    charge_value: Option<i64>,
}

impl WithdrawalRow {
    fn into_withdrawal(
        self,
        waiver_allocations: Vec<WithdrawalWaiverAllocation>,
    ) -> Result<Withdrawal, RepositoryError> {
        let charge = match (self.fee_per_sack, self.charge_value) {
            (Some(fee), Some(value)) => {
                Some(WithdrawalCharge::restore(fee, value).map_err(corrupt)?)
            }
            _ => None,
        };
        Withdrawal::restore(WithdrawalRecord {
            id: self.id,
            company_id: self.company_id,
            movement_id: self.movement_id,
            ticket_id: self.ticket_id,
            producer_id: self.producer_id,
            product_id: self.product_id,
            quantity: self.quantity,
            withdrawn_on: self.withdrawn_on,
            harvest_id: self.harvest_id,
            charge,
            status: self.status.parse::<CommercialStatus>().map_err(corrupt)?,
            partner_contract: match (
                self.partner_contract_id,
                self.partner_contract_linked_at,
                self.partner_contract_linked_by,
            ) {
                (Some(contract_id), Some(at), Some(by)) => Some(PartnerContractLink {
                    contract_id,
                    at,
                    by,
                }),
                (None, None, None) => None,
                _ => {
                    return Err(corrupt(DomainError::Invalid {
                        field: "partner_contract_id",
                        message: "The partner contract link is half set.".to_string(),
                    }));
                }
            },
            waiver_allocations,
            waived_quantity: self.waived_quantity,
            waived_by_service_contract_id: self.waived_by_service_contract_id,
            fee_exemption: self
                .fee_exemption
                .as_deref()
                .map(str::parse::<FeeExemption>)
                .transpose()
                .map_err(corrupt)?,
            covered_quantity: self.covered_quantity,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgWithdrawalRepository {
    pool: PgPool,
}

impl PgWithdrawalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn one(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        let rows: Vec<WithdrawalRow> = sqlx::query_as(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .into_iter()
            .collect();
        Ok(self.assemble(company_id, rows).await?.pop())
    }

    async fn assemble(
        &self,
        company_id: Uuid,
        rows: Vec<WithdrawalRow>,
    ) -> Result<Vec<Withdrawal>, RepositoryError> {
        let waived: Vec<Uuid> = rows
            .iter()
            .filter(|row| row.waived_quantity > 0 || row.waived_by_service_contract_id.is_some())
            .map(|row| row.id)
            .collect();
        let mut shares: HashMap<Uuid, Vec<WithdrawalWaiverAllocation>> = if waived.is_empty() {
            HashMap::new()
        } else {
            let mut conn = self.pool.acquire().await?;
            allocations::load(
                &mut conn,
                &WITHDRAWAL_WAIVER_ALLOCATIONS,
                company_id,
                &waived,
            )
            .await?
        };
        rows.into_iter()
            .map(|row| {
                let own = shares.remove(&row.id).unwrap_or_default();
                row.into_withdrawal(own)
            })
            .collect()
    }
}

#[async_trait]
impl WithdrawalRepository for PgWithdrawalRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        self.one(
            concat!(
                select_withdrawals!(),
                " WHERE w.company_id = $1 AND w.id = $2"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        self.one(
            concat!(
                select_withdrawals!(),
                " WHERE w.company_id = $1 AND w.movement_id = $2"
            ),
            company_id,
            movement_id,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let exemption = filter.fee_exemption.map(|exemption| exemption.as_str());
        let rows = sqlx::query_as::<_, WithdrawalRow>(concat!(
            select_withdrawals!(),
            filter_withdrawals!(),
            " ORDER BY w.withdrawn_on DESC, w.created_at DESC, w.id DESC LIMIT $13 OFFSET $14"
        ))
        .bind(company_id)
        .bind(filter.producer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.ticket_id)
        .bind(filter.movement_id)
        .bind(filter.partner_contract_id)
        .bind(exemption)
        .bind(filter.shareholder_with_fee)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.assemble(company_id, rows).await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.withdrawals w",
            filter_withdrawals!()
        ))
        .bind(company_id)
        .bind(filter.producer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.ticket_id)
        .bind(filter.movement_id)
        .bind(filter.partner_contract_id)
        .bind(exemption)
        .bind(filter.shareholder_with_fee)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError> {
        let rows = sqlx::query_as::<_, WithdrawalRow>(concat!(
            select_withdrawals!(),
            " WHERE w.company_id = $1 AND w.status = 'pending'
              ORDER BY w.withdrawn_on, w.created_at, w.id"
        ))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(company_id, rows).await
    }
}
