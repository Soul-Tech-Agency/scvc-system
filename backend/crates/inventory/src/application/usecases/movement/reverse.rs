use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{registered, snapshot, subject_ids};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    MovementRepository, ProductRepository, WriteExtra, fixed_events, single_action,
};
use crate::application::usecases::accepted;
use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::MovementOrigin;
use crate::enterprise::value_objects::rules::movement_not_reversible;

pub(crate) struct ReverseMovementRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct ReverseMovementResponse {
    pub(crate) data: Movement,
}

pub(crate) struct ReverseMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    partners: Arc<dyn PartnerDirectory>,
}

impl ReverseMovementUseCase {
    pub(crate) fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            partners,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ReverseMovementRequest,
    ) -> Result<ReverseMovementResponse, UseCaseError> {
        actor.require("movement:create")?;

        let movement = self
            .movement_repository
            .find_visible(actor.company_id(), request.id)
            .await?
            .filter(|m| m.company_id() == actor.company_id())
            .ok_or(UseCaseError::NotFound("movement"))?;
        if !movement.is_reversible() || self.movement_repository.is_reversed(movement.id()).await? {
            return Err(movement_not_reversible().into());
        }
        let group = match movement.origin() {
            MovementOrigin::InputPurchase(_) => {
                let mut entries = Vec::new();
                for entry in self
                    .movement_repository
                    .find_by_origin(actor.company_id(), movement.origin())
                    .await?
                {
                    if !self.movement_repository.is_reversed(entry.id()).await? {
                        entries.push(entry);
                    }
                }
                entries
            }
            _ => vec![movement.clone()],
        };
        for line in group.iter().flat_map(Movement::lines) {
            if let Some(owner_id) = line.owner_id
                && !self
                    .partners
                    .exists_including_removed(line.company_id, owner_id)
                    .await?
            {
                return Err(UseCaseError::NotFound("partner"));
            }
        }

        let now = Utc::now();
        let mut reversals = Vec::with_capacity(group.len());
        let mut events = Vec::with_capacity(group.len());
        let mut subjects = Vec::new();
        for reversed in &group {
            let reversal = reversed.reversal(now);
            let product = self
                .product_repository
                .find_including_removed(actor.company_id(), reversal.lines()[0].product_id)
                .await?
                .ok_or(UseCaseError::NotFound("product"))?;
            events.push(registered(
                actor,
                &reversal,
                product.category().as_str(),
                Some(reversed),
            ));
            subjects.extend(subject_ids(&reversal));
            reversals.push(reversal);
        }
        let primary = reversals
            .iter()
            .find(|r| r.origin() == MovementOrigin::Reversal(movement.id()))
            .cloned()
            .ok_or(UseCaseError::NotFound("movement"))?;
        let base = ActionPerformed::new(
            actor,
            "inventory.movement.reverse",
            "movement",
            movement.id(),
        )
        .before(snapshot(&movement))
        .personal_fields(["/reason"])
        .subject_ids(subjects);
        let primary_id = primary.id();
        let action = single_action(move |saved: &[Movement]| {
            match saved.iter().find(|r| r.id() == primary_id) {
                Some(reversal) => base.after(snapshot(reversal)),
                None => base,
            }
        });
        let saved = accepted(
            self.movement_repository
                .register(
                    reversals,
                    action,
                    fixed_events(events),
                    WriteExtra::default(),
                )
                .await?,
        )?;
        let data = saved
            .into_iter()
            .find(|r| r.id() == primary.id())
            .ok_or(UseCaseError::NotFound("movement"))?;

        Ok(ReverseMovementResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::MovementRegistered;
    use shared_kernel::value_objects::{MovementKind, TransferPurpose};

    use super::*;
    use crate::application::usecases::movement::register::DestinationRequest;
    use crate::application::usecases::movement::register::tests::{Fixture, request};
    use crate::application::usecases::support::{is_not_found, owner, restricted, rule_code};
    use crate::enterprise::entities::{MovementDraft, MovementLine};

    fn usecase(f: &Fixture) -> ReverseMovementUseCase {
        ReverseMovementUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
    }

    async fn sale(f: &Fixture) -> Movement {
        f.inventory.set_balance(f.at(&f.diesel, None, None), 3, 10);
        let mut sale = request(MovementKind::Transfer, &f.diesel, 1);
        sale.transfer_purpose = Some(TransferPurpose::Sale);
        sale.destination = Some(DestinationRequest {
            company_id: None,
            product_id: None,
            owner_id: Some(f.partner),
            harvest_id: None,
        });
        f.usecase()
            .handle(&owner(f.company_id), sale)
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn reverses_a_sale_putting_the_stock_and_its_cost_back() {
        let f = Fixture::new();
        let sale = sale(&f).await;

        let reversal = usecase(&f)
            .handle(
                &restricted(f.company_id, &["movement:create"]),
                ReverseMovementRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reversal.origin(), MovementOrigin::Reversal(sale.id()));
        let own = f.inventory.balance(f.at(&f.diesel, None, None));
        assert_eq!((own.quantity, own.value), (3, 10));
        assert_eq!(
            f.inventory
                .balance(f.at(&f.diesel, Some(f.partner), None))
                .quantity,
            0
        );
        let event = f.inventory.events()[1]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(event.kind, MovementKind::Reversal);
        assert_eq!(event.reverses_id, Some(sale.id()));
        assert_eq!(event.reversed_kind, Some(MovementKind::Transfer));
        assert_eq!(event.reversed_transfer_purpose, Some(TransferPurpose::Sale));
        assert_eq!(
            f.inventory.actions()[1].action,
            "inventory.movement.reverse"
        );
        assert_eq!(
            f.inventory.actions()[1].personal_fields,
            vec!["/reason".to_string()]
        );
    }

    #[tokio::test]
    async fn a_movement_is_reversed_only_once_and_only_when_reversible() {
        let f = Fixture::new();
        let sale = sale(&f).await;
        let entry = f
            .usecase()
            .handle(
                &owner(f.company_id),
                request(MovementKind::Entry, &f.diesel, 1),
            )
            .await
            .unwrap()
            .data;
        let usecase = usecase(&f);
        usecase
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: sale.id() },
            )
            .await
            .unwrap();

        let again = usecase
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: sale.id() },
            )
            .await;
        let manual_entry = usecase
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: entry.id() },
            )
            .await;
        let other_company = usecase
            .handle(
                &owner(Uuid::now_v7()),
                ReverseMovementRequest { id: entry.id() },
            )
            .await;

        assert_eq!(rule_code(&again), Some("movement_not_reversible"));
        assert_eq!(rule_code(&manual_entry), Some("movement_not_reversible"));
        assert!(is_not_found(&other_company));
    }

    #[tokio::test]
    async fn reversing_a_sale_whose_stock_left_is_insufficient() {
        let f = Fixture::new();
        let sale = sale(&f).await;
        f.inventory
            .set_balance(f.at(&f.diesel, Some(f.partner), None), 0, 0);

        let result = usecase(&f)
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: sale.id() },
            )
            .await;

        assert_eq!(rule_code(&result), Some("insufficient_stock"));
    }

    #[tokio::test]
    async fn reversing_an_input_purchase_entry_reverses_every_entry_of_the_purchase() {
        let f = Fixture::new();
        let purchase = Uuid::now_v7();
        let entry = |quantity: i64, cost: i64| {
            Movement::new(
                MovementDraft {
                    company_id: f.company_id,
                    kind: MovementKind::Entry,
                    origin: MovementOrigin::InputPurchase(purchase),
                    transfer_purpose: None,
                    reason: None,
                    counterparty_id: None,
                    used_in_harvest_id: None,
                    occurred_at: Utc::now() - chrono::Duration::minutes(1),
                    grain: false,
                    lines: vec![MovementLine::new(
                        1,
                        f.company_id,
                        f.diesel.id(),
                        None,
                        None,
                        quantity,
                        cost,
                    )],
                },
                Utc::now(),
            )
            .unwrap()
        };
        let first = entry(10, 100);
        let second = entry(5, 60);
        f.inventory
            .state()
            .movements
            .extend([first.clone(), second]);
        f.inventory
            .set_balance(f.at(&f.diesel, None, None), 15, 160);

        usecase(&f)
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: first.id() },
            )
            .await
            .unwrap();

        let balance = f.inventory.balance(f.at(&f.diesel, None, None));
        assert_eq!((balance.quantity, balance.value), (0, 0));
        assert_eq!(f.inventory.movements().len(), 4);
        let input_purchase = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap()
            .input_purchase_id;
        assert_eq!(input_purchase, Some(purchase));
    }

    #[tokio::test]
    async fn reversing_a_movement_whose_owner_was_purged_is_not_found() {
        let f = Fixture::new();
        let sale = sale(&f).await;
        let events = f.inventory.events().len();
        f.directory.purge_partner(f.company_id, f.partner);

        let result = usecase(&f)
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: sale.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
        assert_eq!(f.inventory.events().len(), events);
        assert_eq!(
            f.inventory
                .balance(f.at(&f.diesel, Some(f.partner), None))
                .quantity,
            1
        );
    }

    #[tokio::test]
    async fn reversing_a_movement_whose_owner_was_only_removed_passes() {
        let f = Fixture::new();
        let sale = sale(&f).await;
        f.directory.remove_partner(f.company_id, f.partner);

        let reversal = usecase(&f)
            .handle(
                &owner(f.company_id),
                ReverseMovementRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reversal.origin(), MovementOrigin::Reversal(sale.id()));
        assert_eq!(
            f.inventory
                .balance(f.at(&f.diesel, Some(f.partner), None))
                .quantity,
            0
        );
    }
}
