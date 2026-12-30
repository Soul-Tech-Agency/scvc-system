use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::{Page, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::brokerage_repository::PgBrokerageRepository;
use super::contract_repository::PgContractRepository;
use crate::application::queries::contract_print::{
    ContractForPrint, ContractPrintBrokerage, ContractPrintCommission, ContractPrintKind,
    ContractPrintModality, ContractPrintPick, ContractPrintPricing,
};
use crate::application::repositories::traits::brokerage_repository::BrokerageRepository;
use crate::application::repositories::traits::contract_repository::ContractRepository;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

fn kind_text(kind: ContractPrintKind) -> &'static str {
    match kind {
        ContractPrintKind::Purchase => ContractKind::Purchase.as_str(),
        ContractPrintKind::Sale => ContractKind::Sale.as_str(),
    }
}

fn commission(rate: CommissionRate) -> ContractPrintCommission {
    match rate {
        CommissionRate::PerSack(cents) => ContractPrintCommission::PerSack { cents },
        CommissionRate::Percentage(hundredths) => ContractPrintCommission::Percentage {
            hundredths: i64::from(hundredths),
        },
        CommissionRate::Fixed(cents) => ContractPrintCommission::Fixed { cents },
    }
}

pub async fn find_contract_for_print(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<ContractForPrint>, RepositoryError> {
    let Some(contract) = PgContractRepository::new(pool.clone())
        .find_many(company_id, &[id])
        .await?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    let brokerage = PgBrokerageRepository::new(pool.clone())
        .current_of(company_id, &[id])
        .await?
        .into_iter()
        .next()
        .map(|brokerage| ContractPrintBrokerage {
            broker_id: brokerage.broker_id(),
            commission: commission(brokerage.rate()),
        });
    let (pricing, total_value) = match (contract.quantity(), contract.pricing()) {
        (Some(quantity_grams), Pricing::Fixed(price_per_sack)) => (
            ContractPrintPricing::Fixed { price_per_sack },
            Some(
                value_of(quantity_grams, price_per_sack)
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?,
            ),
        ),
        (Some(_), Pricing::ToBeFixed) => (ContractPrintPricing::ToBeFixed, None),
        (None, Pricing::Fixed(price_per_sack)) => (
            ContractPrintPricing::Fixed { price_per_sack },
            contract.agreed_value(),
        ),
        (None, Pricing::ToBeFixed) | (_, Pricing::BoardPrice) => {
            (ContractPrintPricing::BoardPrice, contract.agreed_value())
        }
    };
    let payment = contract.payment();
    Ok(Some(ContractForPrint {
        id: contract.id(),
        kind: match contract.kind() {
            ContractKind::Purchase => ContractPrintKind::Purchase,
            ContractKind::Sale => ContractPrintKind::Sale,
        },
        number: contract.number().map(|number| number.as_str().to_string()),
        partner_id: contract.partner_id(),
        product_id: contract.product_id(),
        harvest_id: contract.harvest_id(),
        quantity_grams: contract.quantity(),
        pricing,
        premium_per_sack: contract.premium(),
        total_value,
        payment_modality: match payment.modality() {
            PaymentModality::Term => ContractPrintModality::Term,
            PaymentModality::OnFixation => ContractPrintModality::OnFixation,
            PaymentModality::OnDelivery => ContractPrintModality::OnDelivery,
        },
        payment_term_days: payment
            .term_days()
            .and_then(|days| u32::try_from(days).ok()),
        payment_due_on: payment.due_on(),
        delivery_from: contract.delivery_from(),
        delivery_until: contract.delivery_until(),
        notes: contract.notes().map(str::to_string),
        brokerage,
        created_at: contract.created_at(),
        closed: contract.closed_at().is_some(),
        removed: contract.deleted_at().is_some(),
    }))
}

fn number_pattern(term: Option<&str>) -> Option<String> {
    let term = term?.trim();
    if term.is_empty() {
        return None;
    }
    let escaped: String = term
        .chars()
        .flat_map(|character| match character {
            '\\' | '%' | '_' => vec!['\\', character],
            other => vec![other],
        })
        .collect();
    Some(format!("%{escaped}%"))
}

#[derive(sqlx::FromRow)]
struct PickRow {
    id: Uuid,
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: Option<i64>,
    agreed_value: Option<i64>,
    closed: bool,
    created_at: DateTime<Utc>,
}

pub async fn search_contracts_for_print(
    pool: &PgPool,
    company_id: Uuid,
    kind: ContractPrintKind,
    number_term: Option<&str>,
    partner_ids: &[Uuid],
    page: &PageRequest,
) -> Result<Page<ContractPrintPick>, RepositoryError> {
    let pattern = number_pattern(number_term);
    let filtered = pattern.is_some() || !partner_ids.is_empty();
    let rows: Vec<PickRow> = sqlx::query_as(
        "SELECT id, number, partner_id, product_id, harvest_id, quantity, agreed_value,
                closed_at IS NOT NULL AS closed, created_at
         FROM finance.contracts
         WHERE company_id = $1 AND kind = $2 AND deleted_at IS NULL
           AND (NOT $3::boolean
                OR ($4::text IS NOT NULL AND number ILIKE $4 ESCAPE '\\')
                OR partner_id = ANY($5))
         ORDER BY created_at DESC, id DESC
         LIMIT $6 OFFSET $7",
    )
    .bind(company_id)
    .bind(kind_text(kind))
    .bind(filtered)
    .bind(&pattern)
    .bind(partner_ids)
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(pool)
    .await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.contracts
         WHERE company_id = $1 AND kind = $2 AND deleted_at IS NULL
           AND (NOT $3::boolean
                OR ($4::text IS NOT NULL AND number ILIKE $4 ESCAPE '\\')
                OR partner_id = ANY($5))",
    )
    .bind(company_id)
    .bind(kind_text(kind))
    .bind(filtered)
    .bind(&pattern)
    .bind(partner_ids)
    .fetch_one(pool)
    .await?;
    Ok(Page {
        items: rows
            .into_iter()
            .map(|row| ContractPrintPick {
                id: row.id,
                number: row.number,
                partner_id: row.partner_id,
                product_id: row.product_id,
                harvest_id: row.harvest_id,
                quantity_grams: row.quantity,
                agreed_value: row.agreed_value,
                closed: row.closed,
                created_at: row.created_at,
            })
            .collect(),
        total,
    })
}

#[cfg(test)]
mod tests;
