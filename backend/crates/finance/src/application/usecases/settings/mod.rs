pub mod default_due;
pub mod get;
pub mod update;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::Ports;
use crate::enterprise::entities::settings::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shareholder {
    pub partner_id: Uuid,
    pub partner_name: Option<String>,
}

pub async fn shareholders(
    ports: &Ports,
    actor: &Actor,
    settings: &Settings,
) -> Result<Vec<Shareholder>, UseCaseError> {
    let ids = settings.shareholder_ids();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    if !actor.has("partner:read") && !actor.has("receiving_capacity:read") {
        let mut list: Vec<Shareholder> = ids
            .iter()
            .map(|&partner_id| Shareholder {
                partner_id,
                partner_name: None,
            })
            .collect();
        list.sort_by_key(|shareholder| shareholder.partner_id);
        return Ok(list);
    }
    let mut names = ports.partners.names(settings.company_id(), ids).await?;
    let mut list: Vec<Shareholder> = ids
        .iter()
        .map(|&partner_id| Shareholder {
            partner_id,
            partner_name: names.remove(&partner_id),
        })
        .collect();
    list.sort_by(|a, b| {
        (a.partner_name.is_none(), &a.partner_name, a.partner_id).cmp(&(
            b.partner_name.is_none(),
            &b.partner_name,
            b.partner_id,
        ))
    });
    Ok(list)
}

pub fn settings_json(settings: &Settings) -> serde_json::Value {
    json!({
        "company_id": settings.company_id(),
        "withdrawal_markup_per_sack": settings.withdrawal_markup_per_sack(),
        "drying_cleaning_fee_per_sack": settings.drying_cleaning_fee_per_sack(),
        "shareholder_ids": settings.shareholder_ids(),
        "buyer_payment_business_days": settings.buyer_payment_business_days(),
        "producer_payment_business_days": settings.producer_payment_business_days(),
        "shortfall_charge_term_business_days": settings.shortfall_charge_term_business_days(),
        "shareholder_withdrawals_fee_free": settings.shareholder_withdrawals_fee_free(),
    })
}
