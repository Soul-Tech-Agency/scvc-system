use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    EventEnvelope, InboxEntry, TicketStockReversalRejected, TicketStockReversed,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{
    INSUFFICIENT_STOCK, INVALID, MOVEMENT_NOT_FOUND, Outcome, PERIOD_CLOSED, PRODUCT_NOT_FOUND,
    movement_action, movement_registered, place_of, undone_operations,
};
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::undo_check::UndoCheck;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{require_system, unique};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct ReverseTicketStockRequest {
    pub ticket_id: Uuid,
    pub movement_id: Uuid,
    pub residue_movement_id: Option<Uuid>,
    /// The person who asked for it and when, whose acceptance it may use; `None` for an automatic
    /// process.
    pub asked: Option<(Uuid, DateTime<Utc>)>,
    pub inbox: InboxEntry,
}

pub struct ReverseTicketStockResponse {
    pub data: Outcome,
}

pub struct ReverseTicketStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    undo_check: Arc<dyn UndoCheck>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
}

impl ReverseTicketStockUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        undo_check: Arc<dyn UndoCheck>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            undo_check,
            harvest_closings,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseTicketStockRequest,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();

        let movement = self
            .movement_repository
            .find_by_id(company_id, request.movement_id)
            .await?;
        let Some(movement) = movement.filter(|movement| {
            movement.company_id() == company_id
                && matches!(movement.kind(), MovementKind::Entry | MovementKind::Exit)
                && movement.origin() == MovementOrigin::Ticket(request.ticket_id)
        }) else {
            return self.reject(actor, &request, MOVEMENT_NOT_FOUND, None).await;
        };
        // ADR 0046 R2.10: found by the ticket, so one that `weighing` lost track of leaves too.
        let residues = self
            .movement_repository
            .find_by_origin(company_id, MovementOrigin::TicketResidue(request.ticket_id))
            .await?;
        if let Some(reversal_id) = movement.reversed_by_id() {
            let residue_reversal_id = residues
                .iter()
                .find(|residue| Some(residue.id()) == request.residue_movement_id)
                .and_then(Movement::reversed_by_id);
            let event = self.reversed(actor, &request, reversal_id, residue_reversal_id);
            let answered = self
                .movement_repository
                .answer(&request.inbox, &[event])
                .await?;
            return Ok(ReverseTicketStockResponse {
                data: if answered {
                    Outcome::AlreadyReversed(reversal_id)
                } else {
                    Outcome::Duplicate
                },
            });
        }

        let Some(product) = self
            .product_repository
            .find_by_id(company_id, movement.first_line().product_id())
            .await?
        else {
            return self.reject(actor, &request, PRODUCT_NOT_FOUND, None).await;
        };

        let siblings = self
            .movement_repository
            .find_by_origin(company_id, movement.origin())
            .await?
            .into_iter()
            .filter(|posted| {
                posted.id() != movement.id()
                    && posted.kind() == movement.kind()
                    && posted.created_at() == movement.created_at()
                    && posted.reversed_by_id().is_none()
            });
        let residues: Vec<Movement> = residues
            .into_iter()
            .filter(|residue| residue.reversed_by_id().is_none())
            .collect();
        let residue_products = self
            .product_repository
            .find_many(
                company_id,
                &residues
                    .iter()
                    .map(|residue| residue.first_line().product_id())
                    .collect::<Vec<_>>(),
            )
            .await?;
        let moves = self
            .movement_repository
            .find_moves_of(company_id, movement.id())
            .await?;
        let undone_from = match movement.kind() {
            MovementKind::Entry => {
                let place = place_of(&movement, &moves);
                let accepted = self
                    .accepted(&movement, &moves, place.3, request.asked)
                    .await?;
                Some((place, accepted))
            }
            _ => None,
        };
        let posting: Vec<Movement> = moves
            .into_iter()
            .chain(std::iter::once(movement.clone()))
            .chain(siblings)
            .chain(residues)
            .collect();
        let Ok(reversals) = posting
            .iter()
            .map(|posted| {
                let reversal = Movement::reversal(posted, posted.occurred_at())?;
                Ok(match undone_from {
                    Some((place, accepted)) => reversal.undoing_from(place, accepted),
                    None => reversal,
                })
            })
            .collect::<Result<Vec<_>, DomainError>>()
        else {
            return self.reject(actor, &request, INVALID, None).await;
        };
        let category = |posted: &Movement| {
            residue_products
                .iter()
                .find(|cleaned| cleaned.id() == posted.first_line().product_id())
                .unwrap_or(&product)
                .category()
                .category()
        };
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|reversal| movement_action(actor, "reverse_ticket_stock", reversal, negatives))
                .collect(),
            events: saved
                .iter()
                .zip(&posting)
                .map(|(reversal, posted)| {
                    movement_registered(actor, reversal, category(posted), Some(posted))
                })
                .chain(
                    saved
                        .iter()
                        .find(|reversal| {
                            reversal.origin() == MovementOrigin::Reversal(movement.id())
                        })
                        .map(|reversal| {
                            let residue_reversal_id = saved
                                .iter()
                                .zip(&posting)
                                .rfind(|(_, posted)| {
                                    matches!(posted.origin(), MovementOrigin::TicketResidue(_))
                                })
                                .map(|(reversal, _)| reversal.id());
                            self.reversed(actor, &request, reversal.id(), residue_reversal_id)
                        }),
                )
                .collect(),
        };
        let accounts = match self
            .undo_check
            .check(actor, &undone_operations(&posting))
            .await
        {
            Ok(accounts) => accounts,
            Err(UseCaseError::Detailed(refusal)) => {
                let title_id = refusal
                    .details
                    .iter()
                    .find(|detail| detail.path == "title_id")
                    .and_then(|detail| detail.message.parse().ok());
                return self.reject(actor, &request, refusal.code, title_id).await;
            }
            Err(UseCaseError::PeriodClosed { .. }) => {
                return self.reject(actor, &request, PERIOD_CLOSED, None).await;
            }
            Err(error) => return Err(error),
        };
        match self
            .movement_repository
            .register_reversal(&reversals, Some(&request.inbox), &records, &accounts)
            .await?
        {
            Registration::Registered(saved, _) => Ok(ReverseTicketStockResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(_) => {
                self.reject(actor, &request, PRODUCT_NOT_FOUND, None).await
            }
            Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                self.reject(actor, &request, INSUFFICIENT_STOCK, None).await
            }
            Registration::Overflow(..) => self.reject(actor, &request, INVALID, None).await,
            Registration::PeriodClosed(_) => {
                self.reject(actor, &request, PERIOD_CLOSED, None).await
            }
            Registration::AlreadyProcessed => Ok(ReverseTicketStockResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    /// EST-12: the balance below zero the person who asked accepted to leave, while the grain is
    /// still where that person saw it and none of its harvests was closed since.
    async fn accepted(
        &self,
        entry: &Movement,
        moves: &[Movement],
        harvest_id: Option<Uuid>,
        asked: Option<(Uuid, DateTime<Utc>)>,
    ) -> Result<Option<i64>, UseCaseError> {
        let Some((user_id, asked_at)) = asked else {
            return Ok(None);
        };
        let company_id = entry.company_id();
        let Some(acceptance) = self
            .movement_repository
            .find_entry_reversal_acceptance(company_id, entry.id(), user_id)
            .await?
            .filter(|acceptance| {
                acceptance.harvest_id == harvest_id && acceptance.holds_at(asked_at)
            })
        else {
            return Ok(None);
        };
        let harvests = unique(
            std::iter::once(entry)
                .chain(moves)
                .flat_map(Movement::touched_harvests)
                .collect(),
        );
        let closed = self
            .harvest_closings
            .in_force(company_id, &harvests)
            .await?;
        Ok(closed.is_empty().then_some(acceptance.balance_after))
    }

    fn reversed(
        &self,
        actor: &Actor,
        request: &ReverseTicketStockRequest,
        reversal_id: Uuid,
        residue_reversal_id: Option<Uuid>,
    ) -> EventEnvelope {
        EventEnvelope::new(
            actor,
            &TicketStockReversed {
                residue_reversal_id,
                ticket_id: request.ticket_id,
                company_id: actor.company_id(),
                movement_id: reversal_id,
            },
        )
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &ReverseTicketStockRequest,
        code: &'static str,
        title_id: Option<Uuid>,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &TicketStockReversalRejected {
                ticket_id: request.ticket_id,
                company_id: actor.company_id(),
                code: code.to_string(),
                title_id,
            },
        );
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(ReverseTicketStockResponse {
            data: if answered {
                Outcome::Rejected(code)
            } else {
                Outcome::Duplicate
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::MovementRegistered;
    use shared_kernel::value_objects::TransferPurpose;

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;
    use crate::application::ports::undo_check::UndoAccounts;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, entry, inbox, member, soybean, soybean_residue, system,
    };
    use crate::enterprise::entities::movement::{BalanceKey, MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::stock_policy::company_negative;
    use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;

    fn ticket_entry(product: &Product, ticket_id: Uuid, quantity: i64) -> Movement {
        let manual = entry(product, None, None, quantity, 0);
        Movement::new(MovementDraft {
            company_id: manual.company_id(),
            kind: MovementKind::Entry,
            origin: MovementOrigin::Ticket(ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: manual.occurred_at(),
            lines: manual.lines().to_vec(),
        })
        .unwrap()
    }

    fn draft_of_ticket(product: &Product, ticket_id: Uuid) -> MovementDraft {
        let manual = entry(product, None, None, 1, 0);
        MovementDraft {
            company_id: manual.company_id(),
            kind: MovementKind::Entry,
            origin: MovementOrigin::Ticket(ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: manual.occurred_at(),
            lines: manual.lines().to_vec(),
        }
    }

    fn request(ticket_id: Uuid, movement_id: Uuid) -> ReverseTicketStockRequest {
        ReverseTicketStockRequest {
            ticket_id,
            movement_id,
            residue_movement_id: None,
            asked: None,
            inbox: inbox("inventory.TicketStockReversalRequested"),
        }
    }

    fn entry_in(product: &Product, ticket_id: Uuid, harvest_id: Uuid, quantity: i64) -> Movement {
        Movement::new(MovementDraft {
            lines: entry(product, None, Some(harvest_id), quantity, 0)
                .lines()
                .to_vec(),
            ..draft_of_ticket(product, ticket_id)
        })
        .unwrap()
    }

    fn moved(product: &Product, quantity: i64, from: Option<Uuid>, to: Option<Uuid>) -> Movement {
        let company_id = product.company_id();
        let line = |harvest_id, quantity| {
            MovementLine::new(
                company_id,
                product.id(),
                None,
                harvest_id,
                quantity,
                LineCost::Known(0),
            )
        };
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Correction),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line(from, -quantity), line(to, quantity)],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn an_entry_moved_to_no_harvest_leaves_from_there_and_its_harvest_keeps_the_rest() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let (ticket_id, harvest) = (Uuid::now_v7(), Uuid::now_v7());
        let posted = entry_in(&product, ticket_id, harvest, 500);
        let correction = moved(&product, 500, Some(harvest), None);
        let key = |harvest_id| (company_id, product.id(), None, harvest_id);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_move_of(posted.id(), correction.clone())
                .with_balance(key(Some(harvest)), 300, 0)
                .with_balance(key(None), 500, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert_eq!(movements.balance(key(Some(harvest))).0, 300);
        assert_eq!(movements.balance(key(None)).0, 0);
        let Outcome::Registered(reversals) = outcome else {
            panic!("expected the reversals")
        };
        assert_eq!(
            reversals.iter().map(Movement::origin).collect::<Vec<_>>(),
            [
                MovementOrigin::Reversal(correction.id()),
                MovementOrigin::Reversal(posted.id()),
            ]
        );
        let events = movements.events();
        assert_eq!(events.len(), 3);
        let of_the_correction: MovementRegistered = decode(&events[0]);
        assert_eq!(
            of_the_correction.reverses_transfer_purpose,
            Some(TransferPurpose::Correction)
        );
        assert_eq!(of_the_correction.source_ticket_id, None);
        let reversed: TicketStockReversed = decode(&events[2]);
        assert_eq!(reversed.movement_id, reversals[1].id());
    }

    /// Ana's ticket of 500, of which 50 are left without a harvest.
    struct Used {
        product: Product,
        ana: Uuid,
        person: Uuid,
        ticket_id: Uuid,
        posted: Movement,
    }

    impl Used {
        fn new() -> Self {
            let product = soybean(Uuid::now_v7());
            let (ana, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
            let posted = Movement::new(MovementDraft {
                lines: entry(&product, Some(ana), None, 500, 0).lines().to_vec(),
                ..draft_of_ticket(&product, ticket_id)
            })
            .unwrap();
            Self {
                product,
                ana,
                person: Uuid::now_v7(),
                ticket_id,
                posted,
            }
        }

        fn key(&self, harvest_id: Option<Uuid>) -> BalanceKey {
            (
                self.product.company_id(),
                self.product.id(),
                Some(self.ana),
                harvest_id,
            )
        }

        fn stock(&self, left: i64) -> FakeMovementRepository {
            FakeMovementRepository::default()
                .with_movement(self.posted.clone())
                .with_balance(self.key(None), left, 0)
        }

        fn acceptance(&self) -> EntryReversalAcceptance {
            EntryReversalAcceptance {
                company_id: self.product.company_id(),
                movement_id: self.posted.id(),
                accepted_by: self.person,
                harvest_id: None,
                balance_after: -450,
                accepted_at: Utc::now(),
            }
        }

        fn correction(&self, from: Option<Uuid>, to: Option<Uuid>) -> Movement {
            let (company_id, product_id, owner_id, _) = self.key(None);
            let line = |harvest_id, quantity| {
                MovementLine::new(
                    company_id,
                    product_id,
                    owner_id,
                    harvest_id,
                    quantity,
                    LineCost::Known(0),
                )
            };
            Movement::new(MovementDraft {
                kind: MovementKind::Transfer,
                origin: MovementOrigin::Manual,
                transfer_purpose: Some(TransferPurpose::Correction),
                lines: vec![line(from, -500), line(to, 500)],
                ..draft_of_ticket(&self.product, self.ticket_id)
            })
            .unwrap()
        }

        /// Asked by the person now, or by an automatic process.
        async fn undo(
            &self,
            movements: &Arc<FakeMovementRepository>,
            asked_by: Option<Uuid>,
        ) -> Outcome {
            self.undo_with(
                movements,
                asked_by,
                FakeUndoCheck::default(),
                FakeHarvestClosingDirectory::default(),
            )
            .await
        }

        async fn undo_with(
            &self,
            movements: &Arc<FakeMovementRepository>,
            asked_by: Option<Uuid>,
            undo_check: FakeUndoCheck,
            closings: FakeHarvestClosingDirectory,
        ) -> Outcome {
            ReverseTicketStockUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![self.product.clone()])),
                Arc::new(undo_check),
                Arc::new(closings),
            )
            .handle(
                &system(self.product.company_id()),
                ReverseTicketStockRequest {
                    asked: asked_by.map(|user_id| (user_id, Utc::now())),
                    ..request(self.ticket_id, self.posted.id())
                },
            )
            .await
            .unwrap()
            .data
        }
    }

    #[tokio::test]
    async fn an_accepted_undo_leaves_the_balance_below_zero_as_the_person_read() {
        let used = Used::new();
        let movements = Arc::new(used.stock(50).with_acceptance(used.acceptance()));

        let outcome = used.undo(&movements, Some(used.person)).await;

        let Outcome::Registered(reversals) = outcome else {
            panic!("expected the reversal, got {outcome:?}")
        };
        assert_eq!(
            reversals[0].origin(),
            MovementOrigin::Reversal(used.posted.id())
        );
        assert_eq!(movements.balance(used.key(None)), (-450, 0));
        let action = &movements.actions()[0];
        assert_eq!(action.action, "inventory.movement.reverse_ticket_stock");
        assert_eq!(
            action.after.as_ref().unwrap()["negative_balances"][0]["quantity"],
            -450
        );
        let reversed: TicketStockReversed = decode(&movements.events()[1]);
        assert_eq!(reversed.movement_id, reversals[0].id());
    }

    #[tokio::test]
    async fn an_acceptance_covers_only_its_person_its_entry_its_company_and_ten_minutes() {
        let used = Used::new();
        let accepted = used.acceptance();
        let elsewhere = Uuid::now_v7();

        for (acceptance, asked_by) in [
            (None, Some(used.person)),
            (Some(accepted.clone()), None),
            (Some(accepted.clone()), Some(elsewhere)),
            (
                Some(EntryReversalAcceptance {
                    movement_id: elsewhere,
                    ..accepted.clone()
                }),
                Some(used.person),
            ),
            (
                Some(EntryReversalAcceptance {
                    company_id: elsewhere,
                    ..accepted.clone()
                }),
                Some(used.person),
            ),
            (
                Some(EntryReversalAcceptance {
                    accepted_at: accepted.accepted_at - chrono::Duration::minutes(11),
                    ..accepted.clone()
                }),
                Some(used.person),
            ),
        ] {
            let stock = used.stock(50);
            let movements = Arc::new(match acceptance.clone() {
                Some(acceptance) => stock.with_acceptance(acceptance),
                None => stock,
            });

            let outcome = used.undo(&movements, asked_by).await;

            assert_eq!(
                outcome,
                Outcome::Rejected("insufficient_stock"),
                "{acceptance:?} {asked_by:?}"
            );
            assert_eq!(movements.balance(used.key(None)).0, 50);
            assert_eq!(movements.stored().len(), 1);
        }
    }

    #[tokio::test]
    async fn a_balance_that_moved_after_the_acceptance_refuses_the_undo_up_or_down() {
        let used = Used::new();

        for left in [40, 60] {
            let movements = Arc::new(used.stock(left).with_acceptance(used.acceptance()));

            let outcome = used.undo(&movements, Some(used.person)).await;

            assert_eq!(outcome, Outcome::Rejected("insufficient_stock"), "{left}");
            assert_eq!(movements.balance(used.key(None)).0, left);
        }
        let covered = Arc::new(used.stock(700).with_acceptance(used.acceptance()));
        let outcome = used.undo(&covered, Some(used.person)).await;
        assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
        assert_eq!(covered.balance(used.key(None)).0, 200);
    }

    #[tokio::test]
    async fn an_acceptance_is_used_once_since_posting_again_makes_another_entry() {
        let used = Used::new();
        let movements = Arc::new(used.stock(50).with_acceptance(used.acceptance()));
        used.undo(&movements, Some(used.person)).await;
        let again = Used {
            posted: Movement::new(MovementDraft {
                lines: used.posted.lines().to_vec(),
                ..draft_of_ticket(&used.product, used.ticket_id)
            })
            .unwrap(),
            ..used
        };
        movements
            .register(std::slice::from_ref(&again.posted), None, &|_, _| {
                MovementRecords {
                    actions: Vec::new(),
                    events: Vec::new(),
                }
            })
            .await
            .unwrap();
        assert_eq!(movements.balance(again.key(None)).0, 50);

        let outcome = again.undo(&movements, Some(again.person)).await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(movements.balance(again.key(None)).0, 50);
    }

    #[tokio::test]
    async fn accepting_never_opens_what_the_finance_refuses() {
        let used = Used::new();
        let title_id = Uuid::now_v7();

        for (undo_check, code) in [
            (FakeUndoCheck::paid(title_id), "title_has_settlements"),
            (FakeUndoCheck::closed(used.posted.month()), "period_closed"),
        ] {
            let movements = Arc::new(used.stock(50).with_acceptance(used.acceptance()));

            let outcome = used
                .undo_with(
                    &movements,
                    Some(used.person),
                    undo_check,
                    FakeHarvestClosingDirectory::default(),
                )
                .await;

            assert_eq!(outcome, Outcome::Rejected(code));
            assert_eq!(movements.balance(used.key(None)).0, 50);
        }
    }

    #[tokio::test]
    async fn a_harvest_closed_after_the_acceptance_refuses_what_it_would_leave_below_zero() {
        let used = Used::new();
        let company_id = used.product.company_id();
        let (left, now_in) = (Uuid::now_v7(), Uuid::now_v7());

        for (closed, in_place, passes) in [
            (now_in, 50, false),
            (left, 50, false),
            (Uuid::now_v7(), 50, true),
            (now_in, 500, true),
        ] {
            let movements = Arc::new(
                used.stock(0)
                    .with_move_of(used.posted.id(), used.correction(None, Some(left)))
                    .with_move_of(used.posted.id(), used.correction(Some(left), Some(now_in)))
                    .with_balance(used.key(Some(left)), 0, 0)
                    .with_balance(used.key(Some(now_in)), in_place, 0)
                    .with_acceptance(EntryReversalAcceptance {
                        harvest_id: Some(now_in),
                        ..used.acceptance()
                    }),
            );

            let outcome = used
                .undo_with(
                    &movements,
                    Some(used.person),
                    FakeUndoCheck::default(),
                    FakeHarvestClosingDirectory::default().closed(company_id, closed),
                )
                .await;

            let balance = movements.balance(used.key(Some(now_in))).0;
            if passes {
                assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
                assert_eq!(balance, in_place - 500);
            } else {
                assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
                assert_eq!(balance, in_place);
            }
        }
    }

    #[tokio::test]
    async fn accepting_never_takes_the_company_stock_below_zero() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let (ticket_id, person) = (Uuid::now_v7(), Uuid::now_v7());
        let posted = ticket_entry(&product, ticket_id, 500);
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&product))
                .with_movement(posted.clone())
                .with_balance(own, 50, 0)
                .with_acceptance(EntryReversalAcceptance {
                    company_id,
                    movement_id: posted.id(),
                    accepted_by: person,
                    harvest_id: None,
                    balance_after: -450,
                    accepted_at: Utc::now(),
                }),
        );
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        let undo = || ReverseTicketStockRequest {
            asked: Some((person, Utc::now())),
            ..request(ticket_id, posted.id())
        };

        let outcome = usecase.handle(&system(company_id), undo()).await.unwrap();
        assert_eq!(outcome.data, Outcome::Rejected("insufficient_stock"));
        assert_eq!(movements.balance(own).0, 50);

        let _next_release = company_negative::switch_on();
        let outcome = usecase.handle(&system(company_id), undo()).await.unwrap();
        assert!(matches!(outcome.data, Outcome::Registered(_)));
        assert_eq!(movements.balance(own).0, -450);
    }

    #[tokio::test]
    async fn an_entry_moved_after_the_acceptance_is_refused() {
        let used = Used::new();
        let other = Some(Uuid::now_v7());
        let movements = Arc::new(
            used.stock(50)
                .with_acceptance(used.acceptance())
                .with_move_of(used.posted.id(), used.correction(None, other))
                .with_balance(used.key(other), 50, 0),
        );

        let outcome = used.undo(&movements, Some(used.person)).await;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(movements.balance(used.key(other)).0, 50);
    }

    #[tokio::test]
    async fn the_balance_a_moved_entry_left_stays_as_it_was_even_below_zero() {
        let used = Used::new();
        let other = Some(Uuid::now_v7());

        for (in_place, accepted, left) in [(500, None, 0), (50, Some(-450), -450)] {
            let mut stock = used
                .stock(-300)
                .with_move_of(used.posted.id(), used.correction(None, other))
                .with_balance(used.key(other), in_place, 0);
            if let Some(balance_after) = accepted {
                stock = stock.with_acceptance(EntryReversalAcceptance {
                    harvest_id: other,
                    balance_after,
                    ..used.acceptance()
                });
            }
            let movements = Arc::new(stock);

            let outcome = used.undo(&movements, Some(used.person)).await;

            assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
            assert_eq!(movements.balance(used.key(None)).0, -300);
            assert_eq!(movements.balance(used.key(other)).0, left);
        }
    }

    #[tokio::test]
    async fn an_entry_moved_twice_leaves_from_the_last_place() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let [harvest, other] = [Uuid::now_v7(), Uuid::now_v7()];
        let posted = entry_in(&product, ticket_id, harvest, 500);
        let key = |harvest_id| (company_id, product.id(), None, harvest_id);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_move_of(posted.id(), moved(&product, 500, Some(harvest), None))
                .with_move_of(posted.id(), moved(&product, 500, None, Some(other)))
                .with_balance(key(Some(other)), 800, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert!(matches!(outcome, Outcome::Registered(reversals) if reversals.len() == 3));
        for (harvest_id, left) in [(Some(harvest), 0), (None, 0), (Some(other), 300)] {
            assert_eq!(movements.balance(key(harvest_id)).0, left);
        }
    }

    #[tokio::test]
    async fn a_moved_entry_whose_grain_left_its_new_place_is_refused_and_nothing_changes() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let (ticket_id, harvest) = (Uuid::now_v7(), Uuid::now_v7());
        let posted = entry_in(&product, ticket_id, harvest, 500);
        let key = |harvest_id| (company_id, product.id(), None, harvest_id);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_move_of(posted.id(), moved(&product, 500, Some(harvest), None))
                .with_balance(key(Some(harvest)), 900, 0)
                .with_balance(key(None), 499, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(movements.balance(key(Some(harvest))).0, 900);
        assert_eq!(movements.balance(key(None)).0, 499);
        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn an_entry_whose_move_was_undone_leaves_from_its_own_harvest() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let (ticket_id, harvest) = (Uuid::now_v7(), Uuid::now_v7());
        let posted = entry_in(&product, ticket_id, harvest, 500);
        let correction = moved(&product, 500, Some(harvest), None);
        let back = Movement::reversal(&correction, Utc::now()).unwrap();
        let key = (company_id, product.id(), None, Some(harvest));
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_move_of(posted.id(), correction)
                .with_movement(back)
                .with_balance(key, 500, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert!(matches!(outcome, Outcome::Registered(reversals) if reversals.len() == 1));
        assert_eq!(movements.balance(key).0, 0);
    }

    #[tokio::test]
    async fn reverses_every_exit_of_the_posting_and_none_of_another_one() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let (old, current) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let exit = |harvest_id, quantity: i64| {
            Movement::new(MovementDraft {
                kind: MovementKind::Exit,
                lines: vec![MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    harvest_id,
                    -quantity,
                    LineCost::Known(0),
                )],
                ..draft_of_ticket(&product, ticket_id)
            })
            .unwrap()
        };
        let earlier = exit(old, 7);
        let undone = Movement::reversal(&earlier, Utc::now()).unwrap();
        let apart = exit(old, 3);
        std::thread::sleep(std::time::Duration::from_millis(1));
        let posting = Movement::posted_together(vec![exit(old, 100), exit(current, 150)]);
        let other_ticket = Movement::posted_together(vec![
            posting[0].clone(),
            ticket_entry(&product, Uuid::now_v7(), 9),
        ])
        .remove(1);
        let mut movements = FakeMovementRepository::default();
        for movement in [
            &earlier,
            &undone,
            &apart,
            &posting[0],
            &posting[1],
            &other_ticket,
        ] {
            movements = movements.with_movement(movement.clone());
        }
        let movements = Arc::new(movements);
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        let outcome = usecase
            .handle(&system(company_id), request(ticket_id, posting[1].id()))
            .await
            .unwrap()
            .data;

        let Outcome::Registered(reversals) = outcome else {
            panic!("expected the reversals")
        };
        assert_eq!(
            reversals.iter().map(Movement::origin).collect::<Vec<_>>(),
            [
                MovementOrigin::Reversal(posting[1].id()),
                MovementOrigin::Reversal(posting[0].id()),
            ]
        );
        let balance = |harvest_id| movements.balance((company_id, product.id(), None, harvest_id));
        assert_eq!((balance(old).0, balance(current).0), (100, 150));
        let events = movements.events();
        assert_eq!(events.len(), 3);
        for (event, original) in events.iter().zip([&posting[1], &posting[0]]) {
            let registered: MovementRegistered = decode(event);
            assert_eq!(registered.reverses_id, Some(original.id()));
            assert_eq!(registered.source_ticket_id, Some(ticket_id));
        }
        let reversed: TicketStockReversed = decode(&events[2]);
        assert_eq!(reversed.movement_id, reversals[0].id());

        assert_eq!(
            usecase
                .handle(&system(company_id), request(ticket_id, posting[0].id()))
                .await
                .unwrap()
                .data,
            Outcome::AlreadyReversed(reversals[1].id())
        );
    }

    #[tokio::test]
    async fn reverses_the_entry_of_a_ticket() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance((company_id, product.id(), None, None), 1_000, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        let Outcome::Registered(reversals) = outcome else {
            panic!("expected a reversal")
        };
        assert_eq!(reversals[0].origin(), MovementOrigin::Reversal(posted.id()));
        assert_eq!(reversals[0].occurred_at(), posted.occurred_at());
        assert_eq!(
            movements.balance((company_id, product.id(), None, None)),
            (0, 0)
        );
        let events = movements.events();
        let registered: MovementRegistered = decode(&events[0]);
        assert_eq!(registered.source_ticket_id, Some(ticket_id));
        assert_eq!(registered.reverses_id, Some(posted.id()));
        let reversed: TicketStockReversed = decode(&events[1]);
        assert_eq!(reversed.movement_id, reversals[0].id());
        assert_eq!(
            movements.actions()[0].action,
            "inventory.movement.reverse_ticket_stock"
        );
    }

    #[tokio::test]
    async fn the_ticket_reversal_audit_record_has_the_reason_as_personal_data_and_the_owner_as_subject()
     {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let owner = Uuid::now_v7();
        let posted = Movement::new(MovementDraft {
            lines: entry(&product, Some(owner), None, 1_000, 0)
                .lines()
                .to_vec(),
            ..draft_of_ticket(&product, ticket_id)
        })
        .unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance((company_id, product.id(), Some(owner), None), 1_000, 0),
        );

        ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap();

        let action = &movements.actions()[0];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        assert_eq!(action.subject_ids, [owner]);
    }

    #[tokio::test]
    async fn a_movement_already_reversed_answers_with_that_reversal() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let reversal = Movement::reversal(&posted, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(reversal.clone()),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::default()),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::AlreadyReversed(reversal.id()));
        let reversed: TicketStockReversed = decode(&movements.events()[0]);
        assert_eq!(reversed.movement_id, reversal.id());
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_movement_that_is_not_of_this_ticket() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let posted = ticket_entry(&product, Uuid::now_v7(), 1_000);
        let manual = entry(&product, None, None, 10, 0);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(manual.clone()),
        );
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        for movement_id in [posted.id(), manual.id(), Uuid::now_v7()] {
            assert_eq!(
                usecase
                    .handle(&system(company_id), request(Uuid::now_v7(), movement_id))
                    .await
                    .unwrap()
                    .data,
                Outcome::Rejected("movement_not_found")
            );
        }
        let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "movement_not_found");
    }

    #[tokio::test]
    async fn rejects_when_the_product_was_removed_or_the_stock_is_gone() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let mut removed = soybean(company_id);
        removed.remove();
        let ticket_id = Uuid::now_v7();
        let of_removed = ticket_entry(&removed, ticket_id, 1_000);
        let spent = ticket_entry(&product, ticket_id, 1_000);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(of_removed.clone())
                .with_movement(spent.clone())
                .with_balance((company_id, product.id(), None, None), 999, 0),
        );
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product, removed])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );

        assert_eq!(
            usecase
                .handle(&system(company_id), request(ticket_id, of_removed.id()))
                .await
                .unwrap()
                .data,
            Outcome::Rejected("product_not_found")
        );
        assert_eq!(
            usecase
                .handle(&system(company_id), request(ticket_id, spent.id()))
                .await
                .unwrap()
                .data,
            Outcome::Rejected("insufficient_stock")
        );
        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn only_the_system_reverses_a_ticket() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            ReverseTicketStockUseCase::new(
                Arc::new(FakeMovementRepository::default()),
                Arc::new(FakeProductRepository::default()),
                Arc::new(FakeUndoCheck::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
            )
            .handle(
                &member(company_id, &["movement:create"]),
                request(Uuid::now_v7(), Uuid::now_v7())
            )
            .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    fn ticket_exit(
        product: &Product,
        ticket_id: Uuid,
        harvest_id: Uuid,
        quantity: i64,
    ) -> Movement {
        let manual = entry(product, None, Some(harvest_id), quantity, 0);
        let line = &manual.lines()[0];
        Movement::new(MovementDraft {
            company_id: manual.company_id(),
            kind: MovementKind::Exit,
            origin: MovementOrigin::Ticket(ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: manual.occurred_at(),
            lines: vec![crate::enterprise::entities::movement::MovementLine::new(
                line.company_id(),
                line.product_id(),
                line.owner_id(),
                line.harvest_id(),
                -quantity,
                crate::enterprise::value_objects::movement::line_cost::LineCost::Known(0),
            )],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn reversing_the_exit_of_a_ticket_puts_the_grain_back_in_the_same_harvest() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let posted = ticket_exit(&product, ticket_id, harvest_id, 700);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance((company_id, product.id(), None, Some(harvest_id)), 300, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        let Outcome::Registered(reversals) = outcome else {
            panic!("expected a reversal")
        };
        assert_eq!(reversals[0].lines()[0].quantity(), 700);
        assert_eq!(reversals[0].lines()[0].harvest_id(), Some(harvest_id));
        assert_eq!(
            movements.balance((company_id, product.id(), None, Some(harvest_id))),
            (1_000, 0)
        );
        let registered: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(registered.kind, MovementKind::Reversal);
        assert_eq!(registered.source_ticket_id, Some(ticket_id));
        assert_eq!(registered.changes[0].delta, 700);
        assert_eq!(registered.changes[0].harvest_id, Some(harvest_id));
    }

    #[tokio::test]
    async fn a_product_purged_while_the_ticket_is_reversed_is_rejected_and_recorded() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance((company_id, product.id(), None, None), 1_000, 0)
                .with_purged(&[product.id()]),
        );
        let request = request(ticket_id, posted.id());
        let entry = request.inbox;

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request)
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("product_not_found"));
        let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "product_not_found");
        assert!(movements.recorded(&entry));
        assert_eq!(movements.stored().len(), 1);
    }

    #[tokio::test]
    async fn a_reversal_that_would_overflow_the_balance_is_rejected_as_invalid_and_recorded() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest_id = Uuid::now_v7();
        let ticket_id = Uuid::now_v7();
        let posted = ticket_exit(&product, ticket_id, harvest_id, 700);
        let key = (company_id, product.id(), None, Some(harvest_id));
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance(key, i64::MAX - 699, 0),
        );
        let request = request(ticket_id, posted.id());
        let entry = request.inbox;

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request)
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("invalid"));
        let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "invalid");
        assert!(movements.recorded(&entry));
        assert!(movements.actions().is_empty());
        assert_eq!(movements.balance(key), (i64::MAX - 699, 0));
    }

    #[tokio::test]
    async fn the_same_event_twice_reverses_the_ticket_once() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_balance((company_id, product.id(), None, None), 1_000, 0),
        );
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        let first = request(ticket_id, posted.id());
        let again = ReverseTicketStockRequest {
            inbox: first.inbox,
            ..request(ticket_id, posted.id())
        };

        let outcomes = [
            usecase
                .handle(&system(company_id), first)
                .await
                .unwrap()
                .data,
            usecase
                .handle(&system(company_id), again)
                .await
                .unwrap()
                .data,
        ];

        assert!(matches!(outcomes[0], Outcome::Registered(_)));
        assert_eq!(outcomes[1], Outcome::Duplicate);
        assert_eq!(movements.stored().len(), 2);
        assert_eq!(movements.events().len(), 2);
        assert_eq!(movements.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_rejected_reversal_is_answered_once_per_event() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let spent = ticket_entry(&product, ticket_id, 1_000);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(spent.clone()));
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        let first = request(ticket_id, spent.id());
        let again = ReverseTicketStockRequest {
            inbox: first.inbox,
            ..request(ticket_id, spent.id())
        };

        let outcomes = [
            usecase
                .handle(&system(company_id), first)
                .await
                .unwrap()
                .data,
            usecase
                .handle(&system(company_id), again)
                .await
                .unwrap()
                .data,
        ];

        assert_eq!(outcomes[0], Outcome::Rejected("insufficient_stock"));
        assert_eq!(outcomes[1], Outcome::Duplicate);
        assert_eq!(movements.events().len(), 1);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_reversed_movement_of_another_ticket_is_rejected_as_not_found() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let posted = ticket_entry(&product, Uuid::now_v7(), 1_000);
        let reversal = Movement::reversal(&posted, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(reversal),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(company_id), request(Uuid::now_v7(), posted.id()))
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("movement_not_found"));
        let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "movement_not_found");
    }

    fn unflippable_exit(product: &Product, ticket_id: Uuid, quantity: i64, cost: i64) -> Movement {
        Movement::new(MovementDraft {
            company_id: product.company_id(),
            kind: MovementKind::Exit,
            origin: MovementOrigin::Ticket(ticket_id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![crate::enterprise::entities::movement::MovementLine::new(
                product.company_id(),
                product.id(),
                None,
                None,
                quantity,
                crate::enterprise::value_objects::movement::line_cost::LineCost::Known(cost),
            )],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_movement_that_cannot_be_flipped_is_rejected_as_invalid_and_recorded() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);

        for (quantity, cost) in [(i64::MIN, 0), (-1, i64::MIN)] {
            let ticket_id = Uuid::now_v7();
            let posted = unflippable_exit(&product, ticket_id, quantity, cost);
            let movements =
                Arc::new(FakeMovementRepository::default().with_movement(posted.clone()));
            let request = request(ticket_id, posted.id());
            let entry = request.inbox;

            let outcome = ReverseTicketStockUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![product.clone()])),
                Arc::new(FakeUndoCheck::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
            )
            .handle(&system(company_id), request)
            .await
            .unwrap()
            .data;

            assert_eq!(outcome, Outcome::Rejected("invalid"));
            let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
            assert_eq!(rejected.code, "invalid");
            assert_eq!(rejected.ticket_id, ticket_id);
            assert!(movements.recorded(&entry));
            assert_eq!(movements.stored().len(), 1);
            assert!(movements.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_movement_of_another_company_is_not_found_even_when_it_was_reversed() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let ticket_id = Uuid::now_v7();
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let reversal = Movement::reversal(&posted, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(reversal),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(&system(Uuid::now_v7()), request(ticket_id, posted.id()))
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("movement_not_found"));
    }

    fn posted_ticket() -> (Uuid, Product, Movement, Arc<FakeMovementRepository>) {
        let ticket_id = Uuid::now_v7();
        let product = soybean(Uuid::now_v7());
        let posted = ticket_entry(&product, ticket_id, 1_000);
        let movements = FakeMovementRepository::default()
            .with_movement(posted.clone())
            .with_balance((product.company_id(), product.id(), None, None), 1_000, 0);
        (ticket_id, product, posted, Arc::new(movements))
    }

    #[tokio::test]
    async fn a_ticket_whose_account_has_money_is_answered_once_and_stays_in_the_stock() {
        let (ticket_id, product, posted, movements) = posted_ticket();
        let title_id = Uuid::now_v7();
        let undo_check = Arc::new(FakeUndoCheck::paid(title_id));

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            undo_check.clone(),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(
            &system(product.company_id()),
            request(ticket_id, posted.id()),
        )
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("title_has_settlements"));
        assert_eq!(undo_check.asked()[0].movement_ids, [posted.id()]);
        assert_eq!(movements.stored().len(), 1);
        let events = movements.events();
        assert_eq!(events.len(), 1);
        let rejected: TicketStockReversalRejected = decode(&events[0]);
        assert_eq!(rejected.code, "title_has_settlements");
        assert_eq!(rejected.title_id, Some(title_id));
    }

    #[tokio::test]
    async fn a_ticket_whose_funrural_is_in_a_closed_month_is_answered_once() {
        let (ticket_id, product, posted, movements) = posted_ticket();

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::closed("2026-10-01".parse().unwrap())),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(
            &system(product.company_id()),
            request(ticket_id, posted.id()),
        )
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected(PERIOD_CLOSED));
        assert_eq!(movements.stored().len(), 1);
        let rejected: TicketStockReversalRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, PERIOD_CLOSED);
    }

    #[tokio::test]
    async fn the_reversal_of_a_ticket_holds_the_unpaid_account_it_undoes() {
        let (ticket_id, product, posted, movements) = posted_ticket();
        let account = Uuid::now_v7();

        ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeUndoCheck::default().with_account(account, 3)),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(
            &system(product.company_id()),
            request(ticket_id, posted.id()),
        )
        .await
        .unwrap();

        assert_eq!(movements.held(), [UndoAccounts::from([(account, 3)])]);
    }

    fn residue_entry(residue: &Product, ticket_id: Uuid, quantity: i64) -> Movement {
        Movement::new(MovementDraft {
            origin: MovementOrigin::TicketResidue(ticket_id),
            lines: entry(residue, None, None, quantity, 0).lines().to_vec(),
            ..draft_of_ticket(residue, ticket_id)
        })
        .unwrap()
    }

    #[tokio::test]
    async fn undoing_a_ticket_takes_its_residue_back_with_the_grain_even_when_it_was_sold() {
        let (ticket_id, product, posted, _) = posted_ticket();
        let company_id = product.company_id();
        let mut residue = soybean_residue(company_id);
        residue.remove();
        let entered = residue_entry(&residue, ticket_id, 600);
        let grain = (company_id, product.id(), None, None);
        let own = (company_id, residue.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(entered.clone())
                .with_balance(grain, 1_000, 0)
                .with_balance(own, 150, 0),
        );
        let usecase = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product, residue])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        );
        let undo = || ReverseTicketStockRequest {
            residue_movement_id: Some(entered.id()),
            ..request(ticket_id, posted.id())
        };

        let outcome = usecase
            .handle(&system(company_id), undo())
            .await
            .unwrap()
            .data;

        let Outcome::Registered(reversals) = &outcome else {
            panic!("expected the reversals, got {outcome:?}")
        };
        assert_eq!(
            reversals.iter().map(Movement::origin).collect::<Vec<_>>(),
            [
                MovementOrigin::Reversal(posted.id()),
                MovementOrigin::Reversal(entered.id()),
            ]
        );
        assert_eq!(reversals[1].occurred_at(), entered.occurred_at());
        assert_eq!(movements.balance(grain), (0, 0));
        assert_eq!(movements.balance(own), (-450, 0));
        let events = movements.events();
        assert_eq!(events.len(), 3);
        let sent: MovementRegistered = decode(&events[1]);
        assert_eq!(sent.category, "animal_feed");
        assert_eq!(sent.reverses_id, Some(entered.id()));
        assert_eq!(
            (sent.source_ticket_id, sent.residue_of_ticket_id),
            (None, Some(ticket_id))
        );
        let reversed: TicketStockReversed = decode(&events[2]);
        assert_eq!(reversed.movement_id, reversals[0].id());
        assert_eq!(reversed.residue_reversal_id, Some(reversals[1].id()));

        let again = usecase
            .handle(&system(company_id), undo())
            .await
            .unwrap()
            .data;

        assert_eq!(again, Outcome::AlreadyReversed(reversals[0].id()));
        let answer: TicketStockReversed = decode(movements.events().last().unwrap());
        assert_eq!(answer, reversed);
        assert_eq!(movements.balance(own), (-450, 0));
    }

    #[tokio::test]
    async fn an_undo_takes_every_residue_the_ticket_still_has_and_none_of_another_one() {
        let (ticket_id, product, posted, _) = posted_ticket();
        let company_id = product.company_id();
        let residue = soybean_residue(company_id);
        let forgotten = residue_entry(&residue, ticket_id, 500);
        let entered = residue_entry(&residue, ticket_id, 600);
        let of_another_ticket = residue_entry(&residue, Uuid::now_v7(), 70);
        let of_another_company = residue_entry(&soybean_residue(Uuid::now_v7()), ticket_id, 80);
        let own = (company_id, residue.id(), None, None);
        let mut movements = FakeMovementRepository::default()
            .with_balance((company_id, product.id(), None, None), 1_000, 0)
            .with_balance(own, 1_170, 0);
        for movement in [
            &posted,
            &forgotten,
            &entered,
            &of_another_ticket,
            &of_another_company,
        ] {
            movements = movements.with_movement(movement.clone());
        }
        let movements = Arc::new(movements);

        ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product, residue])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(
            &system(company_id),
            ReverseTicketStockRequest {
                residue_movement_id: Some(of_another_ticket.id()),
                ..request(ticket_id, posted.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(movements.balance(own), (70, 0));
        let stored = movements.stored();
        let reversal_of = |original: &Movement| {
            stored
                .iter()
                .find(|movement| movement.id() == original.id())
                .and_then(Movement::reversed_by_id)
        };
        assert!(reversal_of(&forgotten).is_some());
        assert_eq!(reversal_of(&of_another_ticket), None);
        assert_eq!(reversal_of(&of_another_company), None);
        let reversed: TicketStockReversed = decode(movements.events().last().unwrap());
        assert!(reversed.residue_reversal_id.is_some());
        assert_eq!(reversed.residue_reversal_id, reversal_of(&entered));
    }

    #[tokio::test]
    async fn a_refused_undo_leaves_the_residue_in_the_stock() {
        let (ticket_id, product, posted, _) = posted_ticket();
        let company_id = product.company_id();
        let residue = soybean_residue(company_id);
        let entered = residue_entry(&residue, ticket_id, 600);
        let own = (company_id, residue.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(posted.clone())
                .with_movement(entered.clone())
                .with_balance((company_id, product.id(), None, None), 999, 0)
                .with_balance(own, 600, 0),
        );

        let outcome = ReverseTicketStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product, residue])),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
        )
        .handle(
            &system(company_id),
            ReverseTicketStockRequest {
                residue_movement_id: Some(entered.id()),
                ..request(ticket_id, posted.id())
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(outcome, Outcome::Rejected("insufficient_stock"));
        assert_eq!(movements.stored().len(), 2);
        assert_eq!(movements.balance(own), (600, 0));
    }
}
