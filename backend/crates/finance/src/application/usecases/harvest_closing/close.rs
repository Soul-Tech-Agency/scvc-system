use std::collections::{BTreeSet, HashMap};

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, HarvestClosed, HarvestSurplus};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ClosingInput, ClosingView, Known, check_products, closing_json, prepare, subject_ids, view,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Ports, Repositories, invalid, period_lock};
use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct CloseHarvestRequest {
    pub harvest_id: Option<Uuid>,
    pub products: Vec<ClosingInput>,
}

pub struct CloseHarvestResponse {
    pub data: ClosingView,
}

pub struct CloseHarvestUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn surplus_event(closing: &HarvestClosing) -> Option<HarvestClosed> {
    let mut ticket_ids: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for ticket in closing
        .tickets()
        .iter()
        .filter(|each| each.refused.is_none())
    {
        ticket_ids
            .entry(ticket.product_id)
            .or_default()
            .push(ticket.ticket_id);
    }
    let surplus: Vec<HarvestSurplus> = closing
        .products()
        .iter()
        .filter_map(|product| {
            let ticket_ids = ticket_ids.remove(&product.product_id).unwrap_or_default();
            (product.surplus.quantity > 0 || !ticket_ids.is_empty()).then_some(HarvestSurplus {
                product_id: product.product_id,
                quantity: product.surplus.quantity,
                ticket_ids,
            })
        })
        .collect();
    (!surplus.is_empty()).then(|| HarvestClosed {
        closing_id: closing.id(),
        company_id: closing.company_id(),
        harvest_id: closing.harvest_id(),
        occurred_at: closing.closed_at(),
        surplus,
    })
}

impl CloseHarvestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseHarvestRequest,
    ) -> Result<CloseHarvestResponse, UseCaseError> {
        actor.require("harvest_closing:create")?;
        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra."))?;
        check_products(&request.products)?;
        let prepared = prepare(
            &self.repositories,
            &self.ports,
            actor,
            harvest_id,
            Some(&request.products),
            Utc::now(),
        )
        .await?;
        let closing = prepared.closing;
        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.harvest_closing.close",
                "harvest_closing",
                closing.id(),
            )
            .after(closing_json(&closing))
            .subject_ids(subject_ids(&closing)),
        );
        if let Some(event) = surplus_event(&closing) {
            changes.events.push(EventEnvelope::new(actor, &event));
        }
        changes.harvest_closings.push(Stored::New(closing.clone()));
        let months: BTreeSet<_> = closing
            .tickets()
            .iter()
            .filter(|ticket| ticket.refused.is_none())
            .filter_map(|ticket| {
                PeriodTouch::stock(actor.company_id(), date_of(ticket.second_weighing_at))
            })
            .collect();
        changes.periods.extend(months);
        period_lock::commit(&self.repositories, changes).await?;
        let data = view(
            &self.ports,
            actor,
            closing,
            Known {
                harvest: Some(prepared.harvest),
                board_prices: HashMap::new(),
                scale_codes: Some(prepared.scale_codes),
            },
        )
        .await?;
        Ok(CloseHarvestResponse { data })
    }
}
