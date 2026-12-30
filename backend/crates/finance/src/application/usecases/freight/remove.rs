use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{freight_json, refuse_purchase_freight};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::period_lock::{due_months, refuse_closed};
use crate::application::usecases::reversal::{asked_by, reversals_json, reverse_title};
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RemoveFreightRequest {
    pub id: Uuid,
}

pub struct RemoveFreightResponse {
    pub data: Freight,
}

pub struct RemoveFreightUseCase {
    repositories: Repositories,
}

impl RemoveFreightUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveFreightRequest,
    ) -> Result<RemoveFreightResponse, UseCaseError> {
        actor.require("freight:delete")?;

        let stored = self
            .repositories
            .freights
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;
        refuse_purchase_freight(&self.repositories, &stored).await?;
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Freight(stored.id()),
        )
        .await?;
        let months: Vec<_> = title.iter().flat_map(due_months).collect();
        refuse_closed(&self.repositories, &months).await?;
        if let Some(settled) = title.as_ref().filter(|title| title.has_settlements()) {
            return Err(
                crate::application::usecases::not_charged::origin_guard::settled_refusal(
                    &self.repositories,
                    actor.company_id(),
                    &[settled.id()],
                    settled.settled_refusal(),
                )
                .await,
            );
        }
        let mut freight = stored.clone();
        freight.remove();

        let title_id = title.as_ref().map(|title| title.id());
        let mut changes = Changes::default();
        if let Some(title) = title {
            reverse_title(
                title,
                asked_by(actor, ReversalReason::FreightUndone),
                None,
                None,
                &mut changes,
            )?;
        }
        changes.actions.push(
            ActionPerformed::new(actor, "finance.freight.remove", "freight", freight.id())
                .before(freight_json(&stored))
                .after(json!({
                    "freight": freight_json(&freight),
                    "title_id": title_id,
                    "reversals": reversals_json(&changes),
                }))
                .subject_ids([freight.carrier_id()]),
        );
        changes.periods.extend(months);
        changes.freights.push(Stored::Changed(freight.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveFreightResponse { data: freight })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };

    #[tokio::test]
    async fn a_freight_due_in_a_closed_month_is_not_removed() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        assert!(matches!(
            RemoveFreightUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn removes_the_freight_and_reverses_its_payable() {
        let kit = Kit::new();
        let freight = kit.freight(true);

        let removed = RemoveFreightUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["freight:delete"]),
                RemoveFreightRequest { id: freight.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(kit.store.active_titles().is_empty());
        assert_eq!(
            kit.store.state().offsets[0].reason_code(),
            Some(ReversalReason::FreightUndone)
        );
    }

    #[tokio::test]
    async fn a_settled_payable_keeps_the_freight() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let mut title = kit.store.live_titles()[0].clone();
        title.settle(1, 1).unwrap();
        kit.store_title(&title);

        assert!(matches!(
            RemoveFreightUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_freight_of_a_standing_input_purchase_stays() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 600_000).unwrap()],
        })
        .unwrap();
        purchase.add_freight(80_000).unwrap();
        purchase.link_freight(freight.id());
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        let usecase = RemoveFreightUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "freight_of_input_purchase",
                ..
            }))
        ));

        kit.store.seed(|state| state.input_purchases[0].undo(true));

        assert!(
            usecase
                .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_freight_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveFreightUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["freight:update"]),
                    RemoveFreightRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("freight:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_carrier_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let freight = kit.freight(true);

        RemoveFreightUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.carrier]);
    }
}
