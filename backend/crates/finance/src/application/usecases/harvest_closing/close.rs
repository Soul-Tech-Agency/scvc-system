use std::collections::HashMap;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, HarvestClosed, HarvestSurplus};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ClosingInput, ClosingView, Known, check_products, closing_json, prepare, subject_ids, view,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::entities::harvest_closing::HarvestClosing;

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
    let has_surplus = closing
        .products()
        .iter()
        .any(|product| product.surplus.quantity > 0);
    if closing.tickets().is_empty() && !has_surplus {
        return None;
    }
    let mut ticket_ids: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for ticket in closing.tickets() {
        ticket_ids
            .entry(ticket.product_id)
            .or_default()
            .push(ticket.ticket_id);
    }
    Some(HarvestClosed {
        closing_id: closing.id(),
        company_id: closing.company_id(),
        harvest_id: closing.harvest_id(),
        occurred_at: closing.closed_at(),
        surplus: closing
            .products()
            .iter()
            .filter_map(|product| {
                let ticket_ids = ticket_ids.remove(&product.product_id);
                if ticket_ids.is_none() && product.surplus.quantity <= 0 {
                    return None;
                }
                Some(HarvestSurplus {
                    product_id: product.product_id,
                    quantity: product.surplus.quantity,
                    ticket_ids: ticket_ids.unwrap_or_default(),
                })
            })
            .collect(),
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
        self.repositories.unit_of_work.commit(changes).await?;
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
