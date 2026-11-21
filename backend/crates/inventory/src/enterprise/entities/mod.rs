pub(crate) mod harvest;
pub(crate) mod movement;
pub(crate) mod product;
pub(crate) mod stock_balance;

pub(crate) use harvest::Harvest;
pub(crate) use movement::{Movement, MovementDraft, MovementLine};
pub(crate) use product::Product;
pub(crate) use stock_balance::{BalanceState, PricingError, StockBalance, price_lines};

use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;

pub(crate) fn micros(at: DateTime<Utc>) -> DateTime<Utc> {
    at.trunc_subsecs(6)
}

fn required_name(value: &str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid("name", "Informe o nome."));
    }
    Ok(trimmed.to_string())
}
