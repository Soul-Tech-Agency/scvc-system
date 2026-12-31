use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, prepare, view};
use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::ports::stock_directory::GrainBalance;
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::value_objects::calendar::{date_of, end_of, start_of};
use crate::enterprise::value_objects::harvest_position::HarvestPosition;

pub struct PreviewHarvestClosingRequest {
    pub harvest_id: Option<Uuid>,
}

/// Grain of the company's own that the closing's figures don't use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideStock {
    /// `None`: it has no harvest ("Sem safra").
    pub harvest: Option<HarvestInfo>,
    pub quantity: i64,
    /// Without a harvest, or in one that started before the one being closed.
    pub earlier: bool,
}

pub struct PreviewHarvestClosingResponse {
    pub data: ClosingView,
    /// By product, only for who reads the balances. No figure uses it and nothing keeps it.
    pub outside_stock: Option<HashMap<Uuid, Vec<OutsideStock>>>,
    /// By product, for what is left of the contracts by value: a closing doesn't keep it.
    pub positions: HashMap<Uuid, HarvestPosition>,
    /// The refused tickets left out because the old ticket each may redo wasn't reviewed.
    pub tickets_in_review: usize,
    /// The tickets of the harvest typed by hand that nobody approved yet: the closing goes without
    /// them, and they don't hold it.
    pub tickets_awaiting_approval: i64,
}

pub struct PreviewHarvestClosingUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PreviewHarvestClosingUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewHarvestClosingRequest,
    ) -> Result<PreviewHarvestClosingResponse, UseCaseError> {
        actor.require("harvest_closing:create")?;
        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra."))?;
        let now = Utc::now();
        let prepared = prepare(
            &self.repositories,
            &self.ports,
            actor,
            harvest_id,
            None,
            now,
        )
        .await?;
        let tickets_awaiting_approval = self
            .ports
            .tickets
            .manual_tickets_awaiting_approval(
                actor.company_id(),
                &prepared.product_ids,
                harvest_id,
                start_of(prepared.harvest.starts_on),
                now.min(end_of(prepared.harvest.ends_on)),
            )
            .await?;
        let outside_stock = if actor.has("stock_balance:read") {
            let company_id = actor.company_id();
            Some(outside_stock(&self.ports, company_id, &prepared.harvest, date_of(now)).await?)
        } else {
            None
        };
        let tickets_in_review = prepared.tickets_in_review;
        let data = view(
            &self.ports,
            actor,
            prepared.closing,
            Known {
                harvest: Some(prepared.harvest),
                board_prices: prepared.board_prices,
                scale_codes: Some(prepared.scale_codes),
            },
        )
        .await?;
        Ok(PreviewHarvestClosingResponse {
            data,
            outside_stock,
            positions: prepared.positions,
            tickets_in_review,
            tickets_awaiting_approval,
        })
    }
}

/// The company's own grain without a harvest, first, and in the other harvests already started, in
/// the order they started.
async fn outside_stock(
    ports: &Ports,
    company_id: Uuid,
    closing: &HarvestInfo,
    today: NaiveDate,
) -> Result<HashMap<Uuid, Vec<OutsideStock>>, UseCaseError> {
    let own: Vec<GrainBalance> = ports
        .stock
        .grain_balances(company_id, None)
        .await?
        .into_iter()
        .filter(|balance| {
            balance.owner_id.is_none()
                && balance.quantity > 0
                && balance.harvest_id != Some(closing.id)
        })
        .collect();
    let harvest_ids: Vec<Uuid> = own
        .iter()
        .filter_map(|balance| balance.harvest_id)
        .collect();
    let harvests: HashMap<Uuid, HarvestInfo> = if harvest_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .harvests
            .find(company_id, &harvest_ids)
            .await?
            .into_iter()
            .filter(|harvest| harvest.starts_on <= today)
            .map(|harvest| (harvest.id, harvest))
            .collect()
    };
    let started = |harvest: &HarvestInfo| (harvest.starts_on, harvest.id);
    let mut outside: HashMap<Uuid, Vec<OutsideStock>> = HashMap::new();
    for balance in own {
        let harvest = balance.harvest_id.and_then(|id| harvests.get(&id).cloned());
        if balance.harvest_id.is_some() && harvest.is_none() {
            continue;
        }
        let earlier = harvest
            .as_ref()
            .is_none_or(|harvest| started(harvest) < started(closing));
        outside
            .entry(balance.product_id)
            .or_default()
            .push(OutsideStock {
                harvest,
                quantity: balance.quantity,
                earlier,
            });
    }
    for stock in outside.values_mut() {
        stock.sort_by_key(|stock| stock.harvest.as_ref().map(started));
    }
    Ok(outside)
}
