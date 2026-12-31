use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::events::EventEnvelope;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{
    Actor, CallerKind, Detailed, DetailedStatus, DomainError, PathMessage, UseCaseError,
};
use uuid::Uuid;

use super::register::refusal;
use super::{
    movement_action, movement_labels, movement_registered_payload, refuse_a_closed_harvest,
    registered, undone_operations,
};
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::undo_check::{
    UnappliedCharge, UndoCheck, UndoneInputPurchase, UndoneOperations,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    ExitReversal, MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{Labels, unique};
use crate::enterprise::entities::movement::{Movement, NotReversible};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::grain_debt_reason::{WAIVE_REVERSAL, grain_debt_reason};
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const MOVEMENT_NOT_REVERSIBLE: &str = "movement_not_reversible";
pub const EXIT_COVERS_TICKET: &str = "exit_covers_ticket";

/// SOC-08: turned on only after a release in which `finance` undoes a charge's sale, asks for the
/// proof that the money went back and answers `UndoCheck::unapplied_charge`. Before that, the undo
/// would leave the receivable in force, or one still to be born.
pub const GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE: bool = false;

/// What the reversal of an entry of an input purchase undoes. A request that doesn't say, from a
/// screen opened before the receipts or from an integration key, undoes the whole purchase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReversalScope {
    Receipt,
    Purchase,
}

pub struct ReverseMovementRequest {
    pub id: Uuid,
    pub scope: Option<ReversalScope>,
    /// ADR 0032 D2: stored on the reversal, under the movement reason rule. The one of an input
    /// purchase goes to the finance, which keeps it once it answers with an `InputPurchaseHold`.
    pub reason: Option<String>,
    /// ADR 0032 D4: lets a manual reversal, or a purchase's on the company's
    /// own grain (EST-10), take a balance below zero; not honoured for an
    /// integration key or an assistant (D6).
    pub confirm_negative_balance: bool,
}

pub struct ReverseMovementResponse {
    pub data: Movement,
    pub labels: Labels,
    pub negative_balances: Vec<NegativeBalance>,
    /// Same rule as `RegisterMovementResponse::shows_balances`.
    pub shows_balances: bool,
}

pub struct ReverseMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
    undo_check: Arc<dyn UndoCheck>,
    charge_reversal: bool,
}

pub(in crate::application::usecases) fn not_reversible(why: NotReversible) -> UseCaseError {
    UseCaseError::Refused {
        code: MOVEMENT_NOT_REVERSIBLE,
        message: why.message().to_string(),
        reason: Some(why.reason()),
        harvest_id: None,
    }
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
    .into()
}

/// The receipt to undo alone, or `None` for everything else.
fn receipt_to_undo(
    movement: &Movement,
    request: &ReverseMovementRequest,
) -> Result<Option<Uuid>, UseCaseError> {
    let Some(scope) = request.scope else {
        return Ok(None);
    };
    let receipt_id = movement.input_receipt_id();
    if !matches!(movement.origin(), MovementOrigin::InputPurchase(_))
        || (scope == ReversalScope::Receipt && receipt_id.is_none())
    {
        return Err(invalid(
            "scope",
            "Este movimento não veio de um recebimento de insumo.",
        ));
    }
    let reason = request.reason.as_deref().unwrap_or_default();
    if reason.trim().is_empty() {
        return Err(invalid("reason", "Informe o motivo do estorno."));
    }
    Ok(receipt_id.filter(|_| scope == ReversalScope::Receipt))
}

fn covers_ticket(id: Uuid, code: &str) -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        EXIT_COVERS_TICKET,
        format!("Esta saída cobre o ticket {code}. Desfaça o “Não lançar” do ticket antes."),
    )
    .with_details(vec![
        PathMessage::new("ticket_id", id.to_string()),
        PathMessage::new("scale_code", code),
    ])
    .into()
}

fn charge_pending(charge: UnappliedCharge) -> UseCaseError {
    let message = match charge {
        UnappliedCharge::Waiting => {
            "O financeiro ainda está lançando a conta a receber desta cobrança. Tente de novo em alguns minutos."
        }
        UnappliedCharge::GaveUp => {
            "O financeiro não conseguiu lançar a conta a receber desta cobrança. Fale com o suporte: depois que a conta for lançada, estorne de novo."
        }
    };
    UseCaseError::Conflict {
        code: "grain_debt_charge_pending",
        message: message.to_string(),
    }
}

/// ADR 0032 D6: only a session may confirm a negative balance on a reversal;
/// an integration key (ADR 0031 L-2, "refuse") and an assistant may not.
pub(super) fn honours_confirmation(actor: &Actor) -> bool {
    let caller = actor.caller();
    !(matches!(caller.kind(), CallerKind::Integration(_))
        || caller.assistant_connection_id().is_some())
}

impl ReverseMovementUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
        undo_check: Arc<dyn UndoCheck>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            harvest_closings,
            undo_check,
            charge_reversal: GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseMovementRequest,
    ) -> Result<ReverseMovementResponse, UseCaseError> {
        actor.require("movement:create")?;
        if request.scope == Some(ReversalScope::Receipt)
            && actor.caller().assistant_connection_id().is_some()
        {
            return Err(UseCaseError::Forbidden("user"));
        }
        let company_id = actor.company_id();
        let mut movement = self
            .movement_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("movement"))?;
        if movement.company_id() != company_id {
            return Err(not_reversible(NotReversible::Other));
        }
        let charge = matches!(movement.origin(), MovementOrigin::GrainDebtAction(_))
            && movement.transfer_purpose() == Some(TransferPurpose::Sale);
        if charge && !self.charge_reversal {
            return Err(UseCaseError::Refused {
                code: "grain_debt_charge_reversal_unavailable",
                message: "Estornar a cobrança ainda não está disponível.".to_string(),
                reason: None,
                harvest_id: None,
            });
        }
        movement.reversibility().map_err(not_reversible)?;
        let reverser = match movement.origin() {
            MovementOrigin::GrainDebtAction(_) => {
                let user_id = actor.caller().require_user()?;
                if actor.caller().assistant_connection_id().is_some() {
                    return Err(UseCaseError::Forbidden("owner"));
                }
                actor.require_owner()?;
                Some(user_id)
            }
            _ => None,
        };
        let receipt_id = receipt_to_undo(&movement, &request)?;
        if movement.kind() == MovementKind::Transfer
            && movement.transfer_purpose() == Some(TransferPurpose::Purchase)
            && request
                .reason
                .as_deref()
                .unwrap_or_default()
                .trim()
                .is_empty()
        {
            return Err(invalid("reason", "Informe o motivo do estorno."));
        }
        let reason = if charge {
            let typed = request.reason.as_deref().unwrap_or_default();
            Some(grain_debt_reason(typed, WAIVE_REVERSAL)?)
        } else {
            request.reason
        };
        let manual = movement.is_manual_stock_change();
        let originals = match movement.origin() {
            MovementOrigin::InputPurchase(_) => self
                .movement_repository
                .find_by_origin(company_id, movement.origin())
                .await?
                .into_iter()
                .filter(|entry| {
                    entry.kind() == MovementKind::Entry
                        && entry.reversed_by_id().is_none()
                        && (receipt_id.is_none() || entry.input_receipt_id() == receipt_id)
                })
                .collect(),
            _ => vec![movement.clone()],
        };
        let operations = UndoneOperations {
            input_purchase: match movement.origin() {
                MovementOrigin::InputPurchase(id) => Some(UndoneInputPurchase {
                    id,
                    receipt_ids: unique(
                        originals
                            .iter()
                            .filter_map(Movement::input_receipt_id)
                            .collect(),
                    ),
                    whole: receipt_id.is_none(),
                    reason: reason.clone(),
                }),
                _ => None,
            },
            ..undone_operations(&originals)
        };
        let own_reason = reason
            .as_deref()
            .filter(|_| operations.input_purchase.is_none());
        let confirm = (manual || matches!(movement.origin(), MovementOrigin::Purchase(_)))
            && request.confirm_negative_balance
            && honours_confirmation(actor);
        let mut reversals = originals
            .iter()
            .map(|original| {
                Movement::reversal(original, original.occurred_at())?
                    .with_reason(own_reason)
                    .map(|reversal| {
                        let own_stock = reversal
                            .lines()
                            .iter()
                            .any(|line| line.owner_id().is_none() && line.quantity() < 0);
                        reversal
                            .confirming_negative_balance(confirm)
                            .keeping_within_balance(own_stock && !honours_confirmation(actor))
                            .reversing_as(reverser)
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let products = self.products_of(company_id, &originals).await?;
        let categories: Vec<&'static str> = products
            .iter()
            .map(|product| product.category().category())
            .collect();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|reversal| movement_action(actor, "reverse", reversal, negatives))
                .collect(),
            events: saved
                .iter()
                .zip(&originals)
                .zip(&categories)
                .map(|((reversal, original), category)| {
                    let mut event = movement_registered_payload(reversal, category, Some(original));
                    if receipt_id.is_some() {
                        event.input_purchase_id = None;
                    }
                    EventEnvelope::new(actor, &event)
                })
                .collect(),
        };
        let typed = match movement.origin() {
            MovementOrigin::Purchase(_) => Some("estornar esta compra"),
            _ if manual => Some("estornar este movimento"),
            _ => None,
        };
        if let Some(action) = typed {
            refuse_a_closed_harvest(
                self.harvest_closings.as_ref(),
                self.harvest_repository.as_ref(),
                company_id,
                &movement,
                action,
            )
            .await?;
        }
        if charge
            && let Some(unapplied) = self
                .undo_check
                .unapplied_charge(company_id, movement.id())
                .await?
        {
            return Err(charge_pending(unapplied));
        }
        let accounts = self.undo_check.check(actor, &operations).await?;
        if operations.input_purchase.is_some() && accounts.input_purchase.is_none() {
            if receipt_id.is_some() {
                return Err(UseCaseError::Refused {
                    code: "input_receipt_reversal_unavailable",
                    message: "Estornar só um recebimento ainda não está disponível.".to_string(),
                    reason: None,
                    harvest_id: None,
                });
            }
            reversals = reversals
                .into_iter()
                .map(|reversal| reversal.with_reason(reason.as_deref()))
                .collect::<Result<Vec<_>, _>>()?;
        }
        let registration = if manual && movement.kind() == MovementKind::Exit {
            match self
                .movement_repository
                .register_exit_reversal(company_id, movement.id(), &reversals, &records, &accounts)
                .await?
            {
                ExitReversal::Answered(registration) => registration,
                ExitReversal::CoversTicket { id, code } => return Err(covers_ticket(id, &code)),
            }
        } else {
            self.movement_repository
                .register_reversal(&reversals, None, &records, &accounts)
                .await?
        };
        let (saved, negative_balances) = match registration {
            Registration::NegativeUnconfirmed(_) => {
                return Err(refusal(actor, &products, registration, false));
            }
            Registration::InsufficientStock(_) if manual => {
                return Err(refusal(actor, &products, registration, false));
            }
            other => registered(other)?,
        };
        if let Some(reversal) = saved
            .iter()
            .find(|reversal| reversal.origin() == MovementOrigin::Reversal(movement.id()))
        {
            movement.mark_reversed_by(reversal.id());
        }
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            None,
            company_id,
            std::slice::from_ref(&movement),
        )
        .await?;

        Ok(ReverseMovementResponse {
            data: movement,
            labels,
            negative_balances,
            shows_balances: actor.has("stock_balance:read"),
        })
    }

    /// The product of each original, in order.
    async fn products_of(
        &self,
        company_id: Uuid,
        originals: &[Movement],
    ) -> Result<Vec<Product>, UseCaseError> {
        let product_ids: Vec<Uuid> = originals
            .iter()
            .map(|original| original.first_line().product_id())
            .collect();
        let found: HashMap<Uuid, Product> = self
            .product_repository
            .find_many(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id(), product))
            .collect();
        product_ids
            .iter()
            .map(|id| found.get(id).cloned())
            .collect::<Option<Vec<_>>>()
            .ok_or(UseCaseError::NotFound("product"))
    }
}

#[cfg(test)]
impl ReverseMovementUseCase {
    pub(crate) fn undoing_charges(self) -> Self {
        self.with_charge_reversal(true)
    }

    fn with_charge_reversal(self, charge_reversal: bool) -> Self {
        Self {
            charge_reversal,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;
    use crate::application::ports::undo_check::UndoAccounts;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, diesel, entry, integration, member, owner, soybean, urea,
    };
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine, MovementRecord};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;

    fn usecase(
        movements: Arc<FakeMovementRepository>,
        products: Vec<Product>,
    ) -> ReverseMovementUseCase {
        with_closings(movements, products, FakeHarvestClosingDirectory::default())
    }

    fn with_closings(
        movements: Arc<FakeMovementRepository>,
        products: Vec<Product>,
        closings: FakeHarvestClosingDirectory,
    ) -> ReverseMovementUseCase {
        ReverseMovementUseCase::new(
            movements,
            Arc::new(FakeProductRepository::with(products)),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(closings),
            Arc::new(FakeUndoCheck::default()),
        )
    }

    fn checking(
        movements: Arc<FakeMovementRepository>,
        product: &Product,
        undo_check: Arc<dyn UndoCheck>,
    ) -> ReverseMovementUseCase {
        ReverseMovementUseCase::new(
            movements,
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeHarvestClosingDirectory::default()),
            undo_check,
        )
    }

    fn request(id: Uuid) -> ReverseMovementRequest {
        ReverseMovementRequest {
            id,
            scope: None,
            reason: None,
            confirm_negative_balance: false,
        }
    }

    fn with_a_reason(id: Uuid) -> ReverseMovementRequest {
        ReverseMovementRequest {
            reason: Some("Compra em dobro".to_string()),
            ..request(id)
        }
    }

    fn sale(product: &Product, buyer: Uuid, quantity: i64) -> Movement {
        let company_id = product.company_id();
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    None,
                    -quantity,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(buyer),
                    None,
                    quantity,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap()
    }

    fn input_entry(product: &Product, purchase_id: Uuid, quantity: i64, cost: i64) -> Movement {
        Movement::new(MovementDraft {
            origin: MovementOrigin::InputPurchase(purchase_id),
            ..draft_of(&entry(product, None, None, quantity, cost))
        })
        .unwrap()
    }

    fn draft_of(movement: &Movement) -> MovementDraft {
        MovementDraft {
            company_id: movement.company_id(),
            kind: movement.kind(),
            origin: movement.origin(),
            transfer_purpose: movement.transfer_purpose(),
            reason: movement.reason().map(str::to_string),
            counterparty_id: movement.counterparty_id(),
            used_in_harvest_id: movement.used_in_harvest_id(),
            occurred_at: movement.occurred_at(),
            lines: movement.lines().to_vec(),
        }
    }

    #[tokio::test]
    async fn reversing_a_purchase_that_crossed_zero_gives_back_the_whole_cost() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let joao = Uuid::now_v7();
        let purchase = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(joao),
                    None,
                    -10_000,
                    LineCost::Known(-4_000),
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    None,
                    10_000,
                    LineCost::Known(4_000),
                ),
            ],
        })
        .unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(purchase.clone())
                .with_balance((company_id, product.id(), Some(joao), None), -6_000, 0)
                .with_balance((company_id, product.id(), None, None), 10_000, 4_000),
        );

        usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                with_a_reason(purchase.id()),
            )
            .await
            .unwrap();

        assert_eq!(
            movements.balance((company_id, product.id(), Some(joao), None)),
            (4_000, 4_000)
        );
        assert_eq!(
            movements.balance((company_id, product.id(), None, None)),
            (0, 0)
        );
    }

    #[tokio::test]
    async fn reverses_a_sale_and_marks_it_reversed() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        let reversed = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(sale.id()),
            )
            .await
            .unwrap()
            .data;

        let reversal_id = reversed.reversed_by_id().unwrap();
        let reversal = movements
            .stored()
            .into_iter()
            .find(|movement| movement.id() == reversal_id)
            .unwrap();
        assert_eq!(reversal.kind(), MovementKind::Reversal);
        assert_eq!(reversal.origin(), MovementOrigin::Reversal(sale.id()));
        assert_eq!(reversal.lines()[0].quantity(), 600);
        assert_eq!(
            movements.balance((company_id, product.id(), None, None)),
            (600, 0)
        );
        assert_eq!(
            movements.balance((company_id, product.id(), Some(buyer), None)),
            (0, 0)
        );
        assert_eq!(movements.actions()[0].action, "inventory.movement.reverse");
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.reverses_id, Some(sale.id()));
        assert_eq!(event.kind, MovementKind::Reversal);
        assert_eq!(event.category, "grain");
    }

    #[tokio::test]
    async fn the_reversal_audit_record_has_the_reason_as_personal_data_and_the_buyer_as_subject() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(sale.id()),
            )
            .await
            .unwrap();

        let action = &movements.actions()[0];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        assert_eq!(action.subject_ids, [buyer]);
    }

    #[tokio::test]
    async fn a_product_purged_while_the_movement_is_reversed_is_not_found_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0)
                .with_purged(&[product.id()]),
        );

        let result = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(sale.id()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_reversal_that_would_overflow_a_balance_is_invalid_on_that_line_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance(own, i64::MAX - 599, 0)
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        let result = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(sale.id()),
            )
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "lines.0.quantity");
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
        assert_eq!(movements.balance(own), (i64::MAX - 599, 0));
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn reverses_every_entry_of_an_input_purchase_together_with_their_costs() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let urea = urea(company_id);
        let purchase_id = Uuid::now_v7();
        let first = input_entry(&diesel, purchase_id, 1_000, 600);
        let second = input_entry(&urea, purchase_id, 5_000, 1_100);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(first.clone())
                .with_movement(second.clone())
                .with_balance((company_id, diesel.id(), None, None), 1_500, 900)
                .with_balance((company_id, urea.id(), None, None), 5_000, 1_100),
        );

        usecase(movements.clone(), vec![diesel.clone(), urea.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(second.id()),
            )
            .await
            .unwrap();

        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (500, 300)
        );
        assert_eq!(
            movements.balance((company_id, urea.id(), None, None)),
            (0, 0)
        );
        let events: Vec<MovementRegistered> = movements.events().iter().map(decode).collect();
        assert_eq!(events.len(), 2);
        assert!(
            events
                .iter()
                .all(|event| event.input_purchase_id == Some(purchase_id))
        );
    }

    #[tokio::test]
    async fn reverses_nothing_when_the_stock_no_longer_has_one_of_the_entries() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let urea = urea(company_id);
        let purchase_id = Uuid::now_v7();
        let first = input_entry(&diesel, purchase_id, 1_000, 600);
        let second = input_entry(&urea, purchase_id, 5_000, 1_100);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(first.clone())
                .with_movement(second)
                .with_balance((company_id, diesel.id(), None, None), 1_000, 600)
                .with_balance((company_id, urea.id(), None, None), 4_000, 900),
        );

        assert!(matches!(
            usecase(movements.clone(), vec![diesel.clone(), urea])
                .handle(
                    &member(company_id, &["movement:create"]),
                    request(first.id())
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "insufficient_stock",
                ..
            }))
        ));
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (1_000, 600)
        );
        assert!(movements.events().is_empty());
    }

    const SWAPPED: &str = "Nota trocada";

    /// A purchase of 2.000 kg of ureia and 500 l of diesel: 1.000 kg and the diesel came first.
    struct InParts {
        purchase_id: Uuid,
        receipts: [Uuid; 2],
        entries: [Movement; 3],
        products: Vec<Product>,
        movements: Arc<FakeMovementRepository>,
    }

    impl InParts {
        fn with_urea(left: i64) -> Self {
            let company_id = Uuid::now_v7();
            let (urea, diesel) = (urea(company_id), diesel(company_id));
            let purchase_id = Uuid::now_v7();
            let mut receipts = [Uuid::now_v7(), Uuid::now_v7()];
            receipts.sort();
            let came = |product, receipt, quantity| {
                input_entry(product, purchase_id, quantity, 0).with_input_receipt(Some(receipt))
            };
            let entries = [
                came(&urea, receipts[0], 1_000),
                came(&diesel, receipts[0], 500),
                came(&urea, receipts[1], 1_000),
            ];
            let movements = entries.iter().fold(
                FakeMovementRepository::default()
                    .with_balance((company_id, urea.id(), None, None), left, 0)
                    .with_balance((company_id, diesel.id(), None, None), 500, 0),
                |movements, entry| movements.with_movement(entry.clone()),
            );
            Self {
                purchase_id,
                receipts,
                entries,
                products: vec![urea, diesel],
                movements: Arc::new(movements),
            }
        }

        async fn undo(
            &self,
            entry: &Movement,
            scope: Option<ReversalScope>,
            reason: Option<&str>,
            finance: Arc<FakeUndoCheck>,
        ) -> Result<ReverseMovementResponse, UseCaseError> {
            ReverseMovementUseCase::new(
                self.movements.clone(),
                Arc::new(FakeProductRepository::with(self.products.clone())),
                Arc::new(FakeHarvestRepository::default()),
                Arc::new(FakePartnerDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
                finance,
            )
            .handle(
                &member(entry.company_id(), &["movement:create"]),
                ReverseMovementRequest {
                    scope,
                    reason: reason.map(str::to_string),
                    ..request(entry.id())
                },
            )
            .await
        }

        fn left(&self) -> [i64; 2] {
            [0, 1].map(|index| {
                let product = &self.products[index];
                let own = (product.company_id(), product.id(), None, None);
                self.movements.balance(own).0
            })
        }

        /// The receipt and the reason of each reversal.
        fn undone(&self) -> Vec<(Option<Uuid>, Option<String>)> {
            self.movements
                .stored()
                .iter()
                .filter(|movement| movement.kind() == MovementKind::Reversal)
                .map(|reversal| {
                    let reason = reversal.reason().map(str::to_string);
                    (reversal.input_receipt_id(), reason)
                })
                .collect()
        }

        /// The purchase each event of a reversal tells the finance to cancel.
        fn canceled(&self) -> Vec<Option<Uuid>> {
            self.movements
                .events()
                .iter()
                .map(|event| decode::<MovementRegistered>(event).input_purchase_id)
                .collect()
        }

        fn asked(
            &self,
            receipts: &[Uuid],
            whole: bool,
            reason: Option<&str>,
        ) -> UndoneInputPurchase {
            UndoneInputPurchase {
                id: self.purchase_id,
                receipt_ids: receipts.to_vec(),
                whole,
                reason: reason.map(str::to_string),
            }
        }

        fn keeping(&self, receipts: &[Uuid], whole: bool, reason: &str) -> Arc<FakeUndoCheck> {
            Arc::new(FakeUndoCheck::keeping(
                &member(self.entries[0].company_id(), &["movement:create"]),
                self.asked(receipts, whole, Some(reason)),
            ))
        }
    }

    #[tokio::test]
    async fn one_receipt_does_not_go_back_while_finance_keeps_no_undo() {
        let world = InParts::with_urea(2_000);
        let finance = Arc::new(FakeUndoCheck::default());

        let refused = world
            .undo(
                &world.entries[0],
                Some(ReversalScope::Receipt),
                Some(SWAPPED),
                finance.clone(),
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Refused {
                code: "input_receipt_reversal_unavailable",
                ..
            })
        ));
        assert_eq!(finance.asked().len(), 1);
        assert!(world.undone().is_empty());
        assert!(world.canceled().is_empty());
        assert_eq!(world.left(), [2_000, 500]);
    }

    #[tokio::test]
    async fn one_receipt_goes_back_alone_and_the_whole_purchase_only_while_all_of_it_is_there() {
        let world = InParts::with_urea(1_200);
        let finance = world.keeping(&world.receipts[1..], false, SWAPPED);
        let [_, _, last] = &world.entries;

        let whole = world
            .undo(
                last,
                Some(ReversalScope::Purchase),
                Some(SWAPPED),
                finance.clone(),
            )
            .await;

        assert!(matches!(
            whole,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "insufficient_stock",
                ..
            }))
        ));
        assert_eq!(world.left(), [1_200, 500]);

        let undone = world
            .undo(
                last,
                Some(ReversalScope::Receipt),
                Some(SWAPPED),
                finance.clone(),
            )
            .await
            .unwrap();

        assert!(undone.data.reversed_by_id().is_some());
        assert_eq!(world.left(), [200, 500]);
        assert_eq!(world.undone(), [(Some(world.receipts[1]), None)]);
        assert_eq!(world.canceled(), [None]);
        let asked: Vec<_> = finance
            .asked()
            .into_iter()
            .map(|operations| operations.input_purchase.unwrap())
            .collect();
        assert_eq!(
            asked,
            [
                world.asked(&world.receipts, true, Some(SWAPPED)),
                world.asked(&world.receipts[1..], false, Some(SWAPPED)),
            ]
        );
    }

    #[tokio::test]
    async fn the_whole_purchase_takes_back_every_receipt_still_in_the_stock() {
        let (receipt, purchase) = (Some(ReversalScope::Receipt), Some(ReversalScope::Purchase));
        for (scope, reason) in [(None, None), (purchase, Some(SWAPPED))] {
            for first_undone in [false, true] {
                let world = InParts::with_urea(2_000);
                let finance = Arc::new(FakeUndoCheck::default());
                let [first, _, last] = &world.entries;
                if first_undone {
                    let keeping = world.keeping(&world.receipts[..1], false, SWAPPED);
                    world
                        .undo(first, receipt, Some(SWAPPED), keeping)
                        .await
                        .unwrap();
                    assert_eq!(world.left(), [1_000, 0]);
                }

                world
                    .undo(last, scope, reason, finance.clone())
                    .await
                    .unwrap();

                assert_eq!(world.left(), [0, 0]);
                assert_eq!(world.undone().len(), 3);
                let (still_there, told) = match first_undone {
                    true => (
                        &world.receipts[1..],
                        vec![None, None, Some(world.purchase_id)],
                    ),
                    false => (&world.receipts[..], vec![Some(world.purchase_id); 3]),
                };
                assert_eq!(world.canceled(), told);
                assert_eq!(
                    finance.asked().last().unwrap().input_purchase,
                    Some(world.asked(still_there, true, reason))
                );
            }
        }
    }

    #[tokio::test]
    async fn a_scope_needs_an_input_purchase_its_receipt_and_a_reason() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let sold = sale(&diesel, Uuid::now_v7(), 10);
        let at_once = input_entry(&diesel, Uuid::now_v7(), 40, 0);
        let received = at_once.clone().with_input_receipt(Some(Uuid::now_v7()));
        let (receipt, purchase) = (ReversalScope::Receipt, ReversalScope::Purchase);
        let elsewhere = "Este movimento não veio de um recebimento de insumo.";
        let no_reason = "Informe o motivo do estorno.";

        for (movement, scope, reason, field, message) in [
            (&sold, receipt, Some(SWAPPED), "scope", elsewhere),
            (&sold, purchase, Some(SWAPPED), "scope", elsewhere),
            (&at_once, receipt, Some(SWAPPED), "scope", elsewhere),
            (&at_once, purchase, None, "reason", no_reason),
            (&received, receipt, None, "reason", no_reason),
            (&received, receipt, Some(" \n "), "reason", no_reason),
            (&received, purchase, Some(""), "reason", no_reason),
        ] {
            let movements = Arc::new(
                FakeMovementRepository::default()
                    .with_movement(movement.clone())
                    .with_balance((company_id, diesel.id(), None, None), 1_000, 0),
            );
            let finance = Arc::new(FakeUndoCheck::default());

            let result = checking(movements.clone(), &diesel, finance.clone())
                .handle(
                    &member(company_id, &["movement:create"]),
                    ReverseMovementRequest {
                        scope: Some(scope),
                        reason: reason.map(str::to_string),
                        ..request(movement.id())
                    },
                )
                .await;

            match result {
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: refused,
                    message: text,
                })) => assert_eq!((refused, text.as_str()), (field, message)),
                other => panic!("expected invalid, got {:?}", other.err()),
            }
            assert!(finance.asked().is_empty());
            assert_eq!(movements.stored().len(), 1);
        }
    }

    #[tokio::test]
    async fn an_assistant_undoes_the_whole_purchase_and_never_one_receipt() {
        let world = InParts::with_urea(2_000);
        let entry = &world.entries[0];
        let assistant = member(entry.company_id(), &["movement:create"])
            .with_assistant_connection(Uuid::now_v7());
        let usecase = usecase(world.movements.clone(), world.products.clone());

        let one = usecase
            .handle(
                &assistant,
                ReverseMovementRequest {
                    scope: Some(ReversalScope::Receipt),
                    reason: Some(SWAPPED.to_string()),
                    ..request(entry.id())
                },
            )
            .await;

        assert!(matches!(one, Err(UseCaseError::Forbidden("user"))));
        assert!(world.undone().is_empty());

        usecase
            .handle(&assistant, request(entry.id()))
            .await
            .unwrap();
        assert_eq!(world.undone().len(), 3);
    }

    #[tokio::test]
    async fn the_reason_stays_in_the_stock_until_finance_answers_that_it_keeps_it() {
        let typed = "Nota trocada.\nVeio outra ureia.";
        let whole = Some(ReversalScope::Purchase);
        let world = InParts::with_urea(2_000);
        let entry = &world.entries[0];

        match world
            .undo(
                entry,
                whole,
                Some(typed),
                Arc::new(FakeUndoCheck::default()),
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "reason");
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
        assert!(world.undone().is_empty());

        let keeping = world.keeping(&world.receipts, true, typed);
        world
            .undo(entry, whole, Some(typed), keeping.clone())
            .await
            .unwrap();

        let [first, last] = world.receipts;
        assert_eq!(
            world.undone(),
            [(Some(first), None), (Some(first), None), (Some(last), None)]
        );
        assert_eq!(world.movements.held(), [keeping.accounts().clone()]);
    }

    #[tokio::test]
    async fn a_manual_entry_a_correction_or_a_reversed_movement_is_not_reversible() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let manual = entry(&product, None, None, 10, 0);
        let sale = sale(&product, Uuid::now_v7(), 10);
        let reversal = Movement::reversal(&sale, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(manual.clone())
                .with_movement(sale.clone())
                .with_movement(reversal.clone()),
        );
        let usecase = usecase(movements, vec![product]);

        for id in [manual.id(), sale.id(), reversal.id()] {
            assert!(matches!(
                usecase
                    .handle(&member(company_id, &["movement:create"]), request(id))
                    .await,
                Err(UseCaseError::Refused {
                    code: "movement_not_reversible",
                    ..
                })
            ));
        }
    }

    #[tokio::test]
    async fn a_harvest_closing_adjustment_is_not_reversible() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let surplus = Movement::new(MovementDraft {
            kind: MovementKind::Adjustment,
            origin: MovementOrigin::HarvestClosing(Uuid::now_v7()),
            reason: Some("Sobra técnica do fechamento da safra Soja 2025/26".to_string()),
            ..draft_of(&entry(&product, None, None, 10, 0))
        })
        .unwrap();
        let movements = Arc::new(FakeMovementRepository::default().with_movement(surplus.clone()));

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                request(surplus.id()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Refused {
                code: "movement_not_reversible",
                ..
            })
        ));
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_field_application_exit_is_undone_only_through_its_application() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let exit = Movement::new(MovementDraft {
            kind: MovementKind::Exit,
            origin: MovementOrigin::FieldApplication(Uuid::now_v7()),
            used_in_harvest_id: Some(Uuid::now_v7()),
            lines: vec![MovementLine::new(
                company_id,
                product.id(),
                None,
                None,
                -10,
                LineCost::Known(-5),
            )],
            ..draft_of(&entry(&product, None, None, 10, 0))
        })
        .unwrap();
        let movements = Arc::new(FakeMovementRepository::default().with_movement(exit.clone()));

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                request(exit.id()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Refused {
                code: "movement_not_reversible",
                ..
            })
        ));
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_movement_of_another_company_is_not_found() {
        let product = soybean(Uuid::now_v7());
        let sale = sale(&product, Uuid::now_v7(), 10);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(sale.clone()));

        assert!(matches!(
            usecase(movements, vec![product])
                .handle(
                    &member(Uuid::now_v7(), &["movement:create"]),
                    request(sale.id())
                )
                .await,
            Err(UseCaseError::NotFound("movement"))
        ));
    }

    #[tokio::test]
    async fn the_reversal_of_a_grain_debt_charge_is_unavailable_and_writes_nothing() {
        let product = soybean(Uuid::now_v7());
        let charge = charge(&product, Uuid::now_v7(), 10);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(charge.clone()));

        let result = usecase(movements.clone(), vec![product.clone()])
            .with_charge_reversal(false)
            .handle(&owner(product.company_id()), request(charge.id()))
            .await;

        let Err(UseCaseError::Refused { code, message, .. }) = result else {
            panic!("expected a refusal");
        };
        assert_eq!(code, "grain_debt_charge_reversal_unavailable");
        assert_eq!(message, "Estornar a cobrança ainda não está disponível.");
        assert!(movements.events().is_empty());
    }

    const UNDONE: &str = "Quantidade digitada errada";

    fn charge(product: &Product, buyer: Uuid, quantity: i64) -> Movement {
        let manual = sale(product, buyer, quantity);
        Movement::restore(MovementRecord {
            id: manual.id(),
            company_id: manual.company_id(),
            kind: manual.kind(),
            origin: MovementOrigin::GrainDebtAction(Uuid::now_v7()),
            transfer_purpose: manual.transfer_purpose(),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: manual.occurred_at(),
            created_at: manual.created_at(),
            lines: manual.lines().to_vec(),
            reversed_by_id: None,
            input_receipt_id: None,
        })
        .unwrap()
    }

    fn undo_of(charge: &Movement, reason: &str) -> ReverseMovementRequest {
        ReverseMovementRequest {
            reason: Some(reason.to_string()),
            ..request(charge.id())
        }
    }

    fn charged(product: &Product, buyer: Uuid) -> (Movement, Arc<FakeMovementRepository>) {
        let charge = charge(product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(product))
                .with_movement(charge.clone())
                .with_balance(
                    (product.company_id(), product.id(), Some(buyer), None),
                    0,
                    0,
                ),
        );
        (charge, movements)
    }

    #[tokio::test]
    async fn the_owner_undoes_a_charge_with_a_reason_and_the_debt_in_sacks_returns() {
        let product = soybean(Uuid::now_v7());
        let buyer = Uuid::now_v7();
        let (charge, movements) = charged(&product, buyer);
        let check = Arc::new(FakeUndoCheck::default().with_account(Uuid::now_v7(), 3));
        let actor = owner(product.company_id());

        let undone = checking(movements.clone(), &product, check.clone())
            .undoing_charges()
            .handle(&actor, undo_of(&charge, &format!("  {UNDONE} ")))
            .await
            .unwrap();

        let key = |owner_id| (product.company_id(), product.id(), owner_id, None);
        assert_eq!(movements.balance(key(Some(buyer))), (-600, 0));
        assert_eq!(movements.balance(key(None)).0, 600);
        assert_eq!(movements.stored().len(), 2);
        assert!(undone.data.reversed_by_id().is_some());
        assert_eq!(check.asked()[0].movement_ids, [charge.id()]);
        assert_eq!(movements.held(), [check.accounts().clone()]);
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.reverses_id, Some(charge.id()));
        assert!(event.grain_debt_action_id.is_some());
        assert_eq!(event.reverses_transfer_purpose, Some(TransferPurpose::Sale));
        assert_eq!(event.actor_user_id, actor.user_id());
        let after = movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["reason"], UNDONE);
    }

    #[tokio::test]
    async fn undoing_a_charge_needs_a_reason_of_ten_characters() {
        let product = soybean(Uuid::now_v7());
        let (charge, movements) = charged(&product, Uuid::now_v7());

        for reason in [None, Some("   erro    ".to_string())] {
            let refused = usecase(movements.clone(), vec![product.clone()])
                .undoing_charges()
                .handle(
                    &owner(product.company_id()),
                    ReverseMovementRequest {
                        reason,
                        ..request(charge.id())
                    },
                )
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert_eq!(movements.stored().len(), 1);
    }

    #[tokio::test]
    async fn only_the_owner_in_person_undoes_a_charge_of_his_company() {
        let product = soybean(Uuid::now_v7());
        let company_id = product.company_id();
        let (charge, movements) = charged(&product, Uuid::now_v7());

        for actor in [
            member(company_id, &["movement:create"]),
            integration(company_id, &["movement:create"]),
            owner(company_id).with_assistant_connection(Uuid::now_v7()),
        ] {
            let refused = usecase(movements.clone(), vec![product.clone()])
                .undoing_charges()
                .handle(&actor, undo_of(&charge, UNDONE))
                .await;

            assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        }
        let other = usecase(movements.clone(), vec![product.clone()])
            .undoing_charges()
            .handle(&owner(Uuid::now_v7()), undo_of(&charge, UNDONE))
            .await;

        assert!(matches!(other, Err(UseCaseError::NotFound("movement"))));
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_received_charge_is_not_undone_and_a_second_undo_is_refused() {
        let product = soybean(Uuid::now_v7());
        let (charge, movements) = charged(&product, Uuid::now_v7());
        let actor = owner(product.company_id());
        let paid = Arc::new(FakeUndoCheck::paid(Uuid::now_v7()));

        let received = checking(movements.clone(), &product, paid)
            .undoing_charges()
            .handle(&actor, undo_of(&charge, UNDONE))
            .await;

        let Err(UseCaseError::Detailed(refusal)) = received else {
            panic!("expected the received charge to be refused");
        };
        assert_eq!(refusal.code, "title_has_settlements");
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.events().is_empty());

        let usecase = usecase(movements.clone(), vec![product.clone()]).undoing_charges();
        usecase
            .handle(&actor, undo_of(&charge, UNDONE))
            .await
            .unwrap();
        let again = usecase.handle(&actor, undo_of(&charge, UNDONE)).await;

        assert!(matches!(
            again,
            Err(UseCaseError::Refused {
                code: "movement_not_reversible",
                ..
            })
        ));
        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn a_charge_is_undone_only_after_finance_applies_it() {
        for (unapplied, message) in [
            (
                UnappliedCharge::Waiting,
                "O financeiro ainda está lançando a conta a receber desta cobrança. Tente de novo em alguns minutos.",
            ),
            (
                UnappliedCharge::GaveUp,
                "O financeiro não conseguiu lançar a conta a receber desta cobrança. Fale com o suporte: depois que a conta for lançada, estorne de novo.",
            ),
        ] {
            let product = soybean(Uuid::now_v7());
            let (charge, movements) = charged(&product, Uuid::now_v7());
            let check = Arc::new(
                FakeUndoCheck::default()
                    .with_account(Uuid::now_v7(), 0)
                    .with_unapplied(product.company_id(), charge.id(), unapplied),
            );
            let usecase = checking(movements.clone(), &product, check.clone()).undoing_charges();
            let actor = owner(product.company_id());

            let refused = usecase.handle(&actor, undo_of(&charge, UNDONE)).await;

            let Err(UseCaseError::Conflict {
                code,
                message: said,
            }) = refused
            else {
                panic!("expected the unapplied charge to be refused");
            };
            assert_eq!(
                (code, said.as_str()),
                ("grain_debt_charge_pending", message)
            );
            assert_eq!(movements.stored().len(), 1);
            assert!(movements.actions().is_empty());
            assert!(movements.events().is_empty());
            assert!(check.asked().is_empty());

            check.apply_charges();
            usecase
                .handle(&actor, undo_of(&charge, UNDONE))
                .await
                .unwrap();

            assert_eq!(movements.stored().len(), 2);
            assert_eq!(movements.held(), [check.accounts().clone()]);
        }
    }

    #[tokio::test]
    async fn only_a_charge_waits_for_finance_to_apply_it() {
        let product = soybean(Uuid::now_v7());
        let (company_id, buyer) = (product.company_id(), Uuid::now_v7());
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );
        let check = FakeUndoCheck::default().with_unapplied(
            company_id,
            sale.id(),
            UnappliedCharge::Waiting,
        );

        checking(movements.clone(), &product, Arc::new(check))
            .undoing_charges()
            .handle(
                &member(company_id, &["movement:create"]),
                request(sale.id()),
            )
            .await
            .unwrap();

        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn a_closed_harvest_does_not_stop_the_undo_of_a_charge() {
        let product = soybean(Uuid::now_v7());
        let (charge, movements) = charged(&product, Uuid::now_v7());
        let closings = Arc::new(FakeHarvestClosingDirectory::default());

        ReverseMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            closings.clone(),
            Arc::new(FakeUndoCheck::default()),
        )
        .undoing_charges()
        .handle(&owner(product.company_id()), undo_of(&charge, UNDONE))
        .await
        .unwrap();

        assert!(closings.asked().is_empty());
        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn requires_movement_create() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase(Arc::new(FakeMovementRepository::default()), vec![])
                .handle(
                    &member(company_id, &["movement:read"]),
                    request(Uuid::now_v7())
                )
                .await,
            Err(UseCaseError::Forbidden("movement:create"))
        ));
    }

    #[tokio::test]
    async fn a_movement_of_a_product_removed_since_is_still_reversed() {
        let company_id = Uuid::now_v7();
        let mut removed = diesel(company_id);
        let purchase_id = Uuid::now_v7();
        let purchased = input_entry(&removed, purchase_id, 1_000, 600);
        removed.remove();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&removed))
                .with_movement(purchased.clone())
                .with_balance((company_id, removed.id(), None, None), 1_000, 600),
        );

        let reversed = usecase(movements.clone(), vec![removed.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(purchased.id()),
            )
            .await
            .unwrap()
            .data;

        assert!(reversed.reversed_by_id().is_some());
        assert_eq!(
            movements.balance((company_id, removed.id(), None, None)),
            (0, 0)
        );
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.category, "fuel");
    }

    // ADR 0032 (manual movement reversal, spec AC-1..AC-17).

    fn manual(
        product: &Product,
        kind: MovementKind,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
        cost: i64,
        used_in: Option<Uuid>,
    ) -> Movement {
        Movement::new(MovementDraft {
            kind,
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Contagem".to_string()),
            used_in_harvest_id: used_in,
            lines: vec![MovementLine::new(
                product.company_id(),
                product.id(),
                owner_id,
                harvest_id,
                quantity,
                LineCost::Known(cost),
            )],
            ..draft_of(&entry(product, None, None, 10, 0))
        })
        .unwrap()
    }

    fn reversal_of(movements: &FakeMovementRepository, original: &Movement) -> Movement {
        movements
            .stored()
            .into_iter()
            .find(|stored| stored.origin() == MovementOrigin::Reversal(original.id()))
            .unwrap()
    }

    /// The #82 case, with invented numbers: a manual increase of 48.315,62 kg on a
    /// partner whose balance is now 21.902,96 kg.
    struct Increase {
        movements: Arc<FakeMovementRepository>,
        product: Product,
        increase: Movement,
        key: (Uuid, Uuid, Option<Uuid>, Option<Uuid>),
    }

    fn partner_increase() -> Increase {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let partner = Some(Uuid::now_v7());
        let harvest = Some(Uuid::now_v7());
        let increase = manual(
            &product,
            MovementKind::Adjustment,
            partner,
            harvest,
            48_315_620,
            0,
            None,
        );
        let key = (company_id, product.id(), partner, harvest);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(increase.clone())
                .with_balance(key, 21_902_960, 0),
        );
        Increase {
            movements,
            product,
            increase,
            key,
        }
    }

    #[tokio::test]
    async fn ac1_a_manual_exit_comes_back_at_its_cost_with_no_harvest_of_use_of_its_own() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let harvest = Uuid::now_v7();
        let exit = manual(
            &product,
            MovementKind::Exit,
            None,
            None,
            -10_000,
            -261_543,
            Some(harvest),
        );
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(exit.clone())
                .with_balance(own, 30_000, 900_000),
        );

        let reversed = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(exit.id()),
            )
            .await
            .unwrap();

        assert_eq!(movements.balance(own), (40_000, 1_161_543));
        let reversal = reversal_of(&movements, &exit);
        assert_eq!(reversed.data.reversed_by_id(), Some(reversal.id()));
        assert_eq!(reversal.kind(), MovementKind::Reversal);
        assert_eq!(reversal.used_in_harvest_id(), None);
        assert_eq!(reversal.lines()[0].quantity(), 10_000);
        assert_eq!(reversal.lines()[0].cost(), LineCost::Known(261_543));
        assert!(reversed.negative_balances.is_empty());
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.reverses_id, Some(exit.id()));
    }

    #[tokio::test]
    async fn ac4_a_grain_loss_comes_back_to_its_line_harvest_never_to_sem_safra() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest = Some(Uuid::now_v7());
        let loss = manual(&product, MovementKind::Loss, None, harvest, -600, 0, None);
        let in_harvest = (company_id, product.id(), None, harvest);
        let sem_safra = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(loss.clone())
                .with_balance(in_harvest, 400, 0)
                .with_balance(sem_safra, 50, 0),
        );

        usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                request(loss.id()),
            )
            .await
            .unwrap();

        assert_eq!(movements.balance(in_harvest), (1_000, 0));
        assert_eq!(movements.balance(sem_safra), (50, 0));
        assert_eq!(
            reversal_of(&movements, &loss).lines()[0].harvest_id(),
            harvest
        );
    }

    #[tokio::test]
    async fn ac5_an_unconfirmed_reversal_taking_a_partner_below_zero_writes_nothing_and_shows_the_balance()
     {
        let world = partner_increase();

        let result = usecase(world.movements.clone(), vec![world.product.clone()])
            .handle(
                &member(
                    world.product.company_id(),
                    &["movement:create", "stock_balance:read"],
                ),
                request(world.increase.id()),
            )
            .await;

        match result {
            Err(UseCaseError::StockShortfall {
                code, shortfall, ..
            }) => {
                assert_eq!(code, "negative_balance_unconfirmed");
                assert_eq!(
                    (shortfall.current, shortfall.resulting),
                    (21_902_960, -26_412_660)
                );
                assert_eq!(shortfall.owner_id, world.key.2);
                assert_eq!(shortfall.harvest_id, world.key.3);
            }
            other => panic!("expected the unconfirmed balance, got {:?}", other.err()),
        }
        assert_eq!(world.movements.balance(world.key), (21_902_960, 0));
        assert_eq!(world.movements.stored().len(), 1);
        assert!(world.movements.actions().is_empty());
        assert!(world.movements.events().is_empty());
    }

    #[tokio::test]
    async fn ac6_the_confirmed_reversal_of_the_increase_takes_the_partner_below_zero() {
        let world = partner_increase();

        let reversed = usecase(world.movements.clone(), vec![world.product.clone()])
            .handle(
                &member(world.product.company_id(), &["movement:create"]),
                ReverseMovementRequest {
                    id: world.increase.id(),
                    scope: None,
                    reason: Some("  Desfaz o ajuste lançado no parceiro errado  ".to_string()),
                    confirm_negative_balance: true,
                },
            )
            .await
            .unwrap();

        assert_eq!(world.movements.balance(world.key), (-26_412_660, 0));
        assert_eq!(reversed.negative_balances.len(), 1);
        assert_eq!(reversed.negative_balances[0].quantity, -26_412_660);
        let reversal = reversal_of(&world.movements, &world.increase);
        assert_eq!(
            reversal.reason(),
            Some("Desfaz o ajuste lançado no parceiro errado")
        );
        let action = &world.movements.actions()[0];
        assert_eq!(action.action, "inventory.movement.reverse");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["negative_balance_confirmed"], true);
        assert_eq!(
            after["reason"],
            "Desfaz o ajuste lançado no parceiro errado"
        );
        assert_eq!(action.personal_fields, ["/reason"]);
    }

    #[tokio::test]
    async fn d6_an_integration_key_or_an_assistant_cannot_confirm_a_negative_reversal() {
        let actors: [fn(Uuid) -> Actor; 2] = [
            |company_id| integration(company_id, &["movement:create"]),
            |company_id| {
                member(company_id, &["movement:create"]).with_assistant_connection(Uuid::now_v7())
            },
        ];
        for actor in actors {
            let world = partner_increase();

            let result = usecase(world.movements.clone(), vec![world.product.clone()])
                .handle(
                    &actor(world.product.company_id()),
                    ReverseMovementRequest {
                        id: world.increase.id(),
                        scope: None,
                        reason: None,
                        confirm_negative_balance: true,
                    },
                )
                .await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::StockShortfall {
                        code: "negative_balance_unconfirmed",
                        ..
                    })
                ),
                "{:?}",
                result.err()
            );
            assert_eq!(world.movements.balance(world.key), (21_902_960, 0));
        }
    }

    #[tokio::test]
    async fn an_assistant_or_a_key_never_takes_the_companys_grain_below_zero_undoing_an_increase() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let increase = manual(
            &product,
            MovementKind::Adjustment,
            None,
            None,
            10_000,
            0,
            None,
        );
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&product))
                .with_movement(increase.clone())
                .with_balance(own, 4_000, 0),
        );
        let usecase = usecase(movements.clone(), vec![product]);
        let request = || ReverseMovementRequest {
            id: increase.id(),
            scope: None,
            reason: None,
            confirm_negative_balance: true,
        };

        for refused in [
            integration(company_id, &["movement:create"]),
            member(company_id, &["movement:create"]).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase.handle(&refused, request()).await.err(),
                Some(UseCaseError::StockShortfall {
                    code: "insufficient_stock",
                    ..
                })
            ));
        }
        assert_eq!(movements.balance(own), (4_000, 0));

        let person = member(company_id, &["movement:create"]);
        assert!(usecase.handle(&person, request()).await.is_ok());
        assert_eq!(movements.balance(own), (-6_000, 0));
    }

    #[tokio::test]
    async fn undoing_a_purchase_whose_grain_left_asks_a_person_and_refuses_everyone_else() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let joao = Some(Uuid::now_v7());
        let line = |owner_id, quantity| {
            MovementLine::new(
                company_id,
                product.id(),
                owner_id,
                None,
                quantity,
                LineCost::Known(0),
            )
        };
        let purchase = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line(joao, -100), line(None, 100)],
        })
        .unwrap();
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&product))
                .with_movement(purchase.clone())
                .with_balance(own, 20, 0),
        );
        let usecase = usecase(movements.clone(), vec![product.clone()]);
        let request = |confirm_negative_balance| ReverseMovementRequest {
            id: purchase.id(),
            scope: None,
            reason: Some("Compra em dobro".to_string()),
            confirm_negative_balance,
        };
        let person = member(company_id, &["movement:create"]);

        for refused in [
            integration(company_id, &["movement:create"]),
            member(company_id, &["movement:create"]).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase.handle(&refused, request(true)).await.err(),
                Some(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == "insufficient_stock"
            ));
        }
        let elsewhere = member(Uuid::now_v7(), &["movement:create"]);
        assert!(matches!(
            usecase.handle(&elsewhere, request(true)).await.err(),
            Some(UseCaseError::NotFound("movement"))
        ));
        match usecase.handle(&person, request(false)).await.err() {
            Some(UseCaseError::StockShortfall {
                code, shortfall, ..
            }) => {
                assert_eq!(code, "negative_balance_unconfirmed");
                assert_eq!(shortfall.owner_id, None);
                assert_eq!((shortfall.current, shortfall.resulting), (20, -80));
            }
            other => panic!("expected the unconfirmed balance, got {other:?}"),
        }
        assert_eq!(movements.balance(own), (20, 0));
        assert!(movements.actions().is_empty());

        let undone = usecase.handle(&person, request(true)).await.unwrap();

        assert_eq!(movements.balance(own), (-80, 0));
        assert_eq!(
            movements.balance((company_id, product.id(), joao, None)),
            (100, 0)
        );
        assert_eq!(undone.negative_balances.len(), 1);
        let after = movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balance_confirmed"], true);
    }

    #[tokio::test]
    async fn ac7_the_companys_diesel_never_goes_below_zero_even_confirmed() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let increase = manual(
            &product,
            MovementKind::Adjustment,
            None,
            None,
            10_000,
            3_000,
            None,
        );
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(increase.clone())
                .with_balance(own, 4_000, 1_200),
        );

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create", "stock_balance:read"]),
                ReverseMovementRequest {
                    id: increase.id(),
                    scope: None,
                    reason: None,
                    confirm_negative_balance: true,
                },
            )
            .await;

        match result {
            Err(UseCaseError::StockShortfall {
                code,
                message,
                shortfall,
                ..
            }) => {
                assert_eq!(code, "insufficient_stock");
                assert_eq!(message, "Saldo insuficiente no estoque da companhia.");
                assert_eq!((shortfall.current, shortfall.resulting), (4_000, -6_000));
            }
            other => panic!("expected insufficient stock, got {:?}", other.err()),
        }
        assert_eq!(movements.balance(own), (4_000, 1_200));
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn ac8_a_reason_over_200_characters_is_refused_and_nothing_is_written() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let exit = manual(&product, MovementKind::Exit, None, None, -10, -3, None);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(exit.clone()));

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest {
                    id: exit.id(),
                    scope: None,
                    reason: Some("a".repeat(201)),
                    confirm_negative_balance: false,
                },
            )
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "reason");
                assert_eq!(message, "O motivo deve ter no máximo 200 caracteres.");
            }
            other => panic!("expected the reason refused, got {:?}", other.err()),
        }
        assert_eq!(movements.stored().len(), 1);
    }

    #[tokio::test]
    async fn ac9_ac10_an_already_reversed_movement_and_a_reversal_say_why() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let exit = manual(&product, MovementKind::Exit, None, None, -10, -3, None);
        let reversal = Movement::reversal(&exit, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(exit.clone())
                .with_movement(reversal.clone()),
        );
        let usecase = usecase(movements.clone(), vec![product]);

        for (id, reason, message) in [
            (
                exit.id(),
                "already_reversed",
                "Este movimento já foi estornado.",
            ),
            (
                reversal.id(),
                "is_reversal",
                "Um estorno não pode ser estornado.",
            ),
        ] {
            match usecase
                .handle(&member(company_id, &["movement:create"]), request(id))
                .await
            {
                Err(UseCaseError::Refused {
                    code,
                    message: shown,
                    reason: Some(why),
                    harvest_id: None,
                }) => {
                    assert_eq!(code, "movement_not_reversible");
                    assert_eq!(why, reason);
                    assert_eq!(shown, message);
                }
                other => panic!("expected not reversible, got {:?}", other.err()),
            }
        }
        assert_eq!(movements.stored().len(), 2);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn ac12_a_closed_harvest_of_use_or_line_harvest_refuses_a_manual_reversal() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let closed = crate::application::usecases::fixtures::soybean_harvest(company_id);
        let other = Some(Uuid::now_v7());
        for (line_harvest, used_in) in [(other, Some(closed.id())), (Some(closed.id()), None)] {
            let exit = manual(
                &product,
                MovementKind::Exit,
                None,
                line_harvest,
                -600,
                0,
                used_in,
            );
            let movements = Arc::new(FakeMovementRepository::default().with_movement(exit.clone()));
            let usecase = ReverseMovementUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![product.clone()])),
                Arc::new(FakeHarvestRepository::with(vec![closed.clone()])),
                Arc::new(FakePartnerDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default().closed(company_id, closed.id())),
                Arc::new(FakeUndoCheck::default()),
            );

            match usecase
                .handle(
                    &member(company_id, &["movement:create"]),
                    request(exit.id()),
                )
                .await
            {
                Err(UseCaseError::Refused {
                    code,
                    message,
                    harvest_id,
                    ..
                }) => {
                    assert_eq!(code, "harvest_closing_in_force");
                    assert_eq!(harvest_id, Some(closed.id()));
                    assert_eq!(
                        message,
                        "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de estornar este movimento."
                    );
                }
                other => panic!("expected the closing refusal, got {:?}", other.err()),
            }
            assert_eq!(movements.stored().len(), 1);
            assert!(movements.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_manual_exit_that_covers_a_ticket_is_not_reversed() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let exit = manual(&product, MovementKind::Exit, None, None, -600, 0, None);
        let ticket_id = Uuid::now_v7();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(exit.clone())
                .covering(company_id, exit.id(), ticket_id, "1234"),
        );

        let refused = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                request(exit.id()),
            )
            .await;

        match refused {
            Err(UseCaseError::Detailed(refusal)) => {
                assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
                assert_eq!(refusal.code, "exit_covers_ticket");
                assert_eq!(
                    refusal.message,
                    "Esta saída cobre o ticket 1234. Desfaça o “Não lançar” do ticket antes."
                );
                assert_eq!(
                    refusal.details,
                    [
                        PathMessage::new("ticket_id", ticket_id.to_string()),
                        PathMessage::new("scale_code", "1234"),
                    ]
                );
            }
            other => panic!("expected the covered ticket, got {:?}", other.err()),
        }
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn ac12_a_reopened_or_unrelated_closing_lets_the_reversal_through() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest = Some(Uuid::now_v7());
        let exit = manual(&product, MovementKind::Exit, None, harvest, -600, 0, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(exit.clone())
                .with_balance((company_id, product.id(), None, harvest), 0, 0),
        );
        let closings = FakeHarvestClosingDirectory::default().closed(company_id, Uuid::now_v7());

        with_closings(movements.clone(), vec![product], closings)
            .handle(
                &member(company_id, &["movement:create"]),
                request(exit.id()),
            )
            .await
            .unwrap();

        assert_eq!(movements.stored().len(), 2);
    }

    #[tokio::test]
    async fn ac14_a_sale_reversal_never_asks_for_the_closings_and_ignores_the_flag() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 100, 0),
        );
        let closings = Arc::new(FakeHarvestClosingDirectory::default());
        let usecase = ReverseMovementUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![product])),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            closings.clone(),
            Arc::new(FakeUndoCheck::default()),
        );

        let result = usecase
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest {
                    id: sale.id(),
                    scope: None,
                    reason: None,
                    confirm_negative_balance: true,
                },
            )
            .await;

        assert!(
            matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "insufficient_stock",
                    ..
                }))
            ),
            "{:?}",
            result.err()
        );
        assert!(closings.asked().is_empty());
        assert_eq!(movements.stored().len(), 1);
    }

    fn purchased(product: &Product, purchase_id: Uuid, harvest_id: Option<Uuid>) -> Movement {
        let company_id = product.company_id();
        let line = |owner_id, quantity| {
            MovementLine::new(
                company_id,
                product.id(),
                owner_id,
                harvest_id,
                quantity,
                LineCost::Known(0),
            )
        };
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(purchase_id),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line(Some(Uuid::now_v7()), -600), line(None, 600)],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn undoing_a_grain_purchase_needs_a_reason() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let registered = purchased(&product, Uuid::now_v7(), None);
        let typed = Movement::new(MovementDraft {
            origin: MovementOrigin::Manual,
            ..draft_of(&registered)
        })
        .unwrap();

        for purchase in [registered, typed] {
            let movements = Arc::new(
                FakeMovementRepository::default()
                    .with_movement(purchase.clone())
                    .with_balance((company_id, product.id(), None, None), 600, 0),
            );
            let usecase = usecase(movements.clone(), vec![product.clone()]);
            let actor = member(company_id, &["movement:create"]);

            for reason in [None, Some("   ".to_string())] {
                let refused = usecase
                    .handle(
                        &actor,
                        ReverseMovementRequest {
                            reason,
                            ..request(purchase.id())
                        },
                    )
                    .await;
                match refused {
                    Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                        assert_eq!(field, "reason");
                        assert_eq!(message, "Informe o motivo do estorno.");
                    }
                    other => panic!("expected the reason asked, got {:?}", other.err()),
                }
            }
            assert_eq!(movements.stored().len(), 1);
            assert!(movements.actions().is_empty());

            usecase
                .handle(&actor, with_a_reason(purchase.id()))
                .await
                .unwrap();
            assert_eq!(
                reversal_of(&movements, &purchase).reason(),
                Some("Compra em dobro")
            );
        }
    }

    #[tokio::test]
    async fn a_closed_harvest_refuses_the_undo_of_its_purchase_whoever_asks() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest = crate::application::usecases::fixtures::soybean_harvest(company_id);
        let movement = purchased(&product, Uuid::now_v7(), Some(harvest.id()));
        let own = (company_id, product.id(), None, Some(harvest.id()));
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(movement.clone())
                .with_balance(own, 600, 0),
        );
        let closing = |harvest_id| {
            ReverseMovementUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![product.clone()])),
                Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
                Arc::new(FakePartnerDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default().closed(company_id, harvest_id)),
                Arc::new(FakeUndoCheck::default()),
            )
        };
        let grants = ["movement:create"];

        for actor in [
            owner(company_id),
            member(company_id, &grants),
            integration(company_id, &grants),
            member(company_id, &grants).with_assistant_connection(Uuid::now_v7()),
        ] {
            match closing(harvest.id())
                .handle(&actor, with_a_reason(movement.id()))
                .await
            {
                Err(UseCaseError::Refused {
                    code,
                    message,
                    harvest_id,
                    ..
                }) => {
                    assert_eq!(code, "harvest_closing_in_force");
                    assert_eq!(harvest_id, Some(harvest.id()));
                    assert_eq!(
                        message,
                        "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de estornar esta compra."
                    );
                }
                other => panic!("expected the closing refusal, got {:?}", other.err()),
            }
        }
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());

        closing(Uuid::now_v7())
            .handle(&member(company_id, &grants), with_a_reason(movement.id()))
            .await
            .unwrap();
        assert_eq!(movements.balance(own).0, 0);
    }

    #[tokio::test]
    async fn an_operation_that_still_has_money_is_not_undone_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let movement = purchased(&product, Uuid::now_v7(), None);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(movement.clone()));
        let account = Uuid::now_v7();

        let refused = checking(
            movements.clone(),
            &product,
            Arc::new(FakeUndoCheck::paid(account)),
        )
        .handle(
            &member(company_id, &["movement:create"]),
            with_a_reason(movement.id()),
        )
        .await;

        match refused {
            Err(UseCaseError::Detailed(refusal)) => {
                assert_eq!(refusal.code, "title_has_settlements");
                assert_eq!(
                    refusal.details,
                    [PathMessage::new("title_id", account.to_string())]
                );
            }
            other => panic!("expected the refusal, got {:?}", other.err()),
        }
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn asks_for_a_purchase_by_its_own_id_and_holds_its_account() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let input = diesel(company_id);
        let (purchase_id, input_purchase_id) = (Uuid::now_v7(), Uuid::now_v7());
        let account = Uuid::now_v7();
        let entries = [
            input_entry(&input, input_purchase_id, 40, 0),
            input_entry(&input, input_purchase_id, 60, 0),
        ];
        let purchase = purchased(&product, purchase_id, None);

        for (product, originals, asked) in [
            (
                &product,
                vec![purchase.clone()],
                UndoneOperations {
                    purchase_ids: vec![purchase_id],
                    movement_ids: vec![purchase.id()],
                    ..UndoneOperations::default()
                },
            ),
            (
                &input,
                entries.to_vec(),
                UndoneOperations {
                    input_purchase: Some(UndoneInputPurchase {
                        id: input_purchase_id,
                        receipt_ids: Vec::new(),
                        whole: true,
                        reason: Some("Compra em dobro".to_string()),
                    }),
                    movement_ids: entries.iter().map(Movement::id).collect(),
                    ..UndoneOperations::default()
                },
            ),
        ] {
            let mut movements = FakeMovementRepository::default().with_balance(
                (company_id, product.id(), None, None),
                1_000,
                0,
            );
            for original in &originals {
                movements = movements.with_movement(original.clone());
            }
            let movements = Arc::new(movements);
            let undo_check = Arc::new(FakeUndoCheck::default().with_account(account, 2));

            checking(movements.clone(), product, undo_check.clone())
                .handle(
                    &member(company_id, &["movement:create"]),
                    with_a_reason(originals[0].id()),
                )
                .await
                .unwrap();

            assert_eq!(undo_check.asked(), [asked]);
            assert_eq!(movements.held(), [UndoAccounts::from([(account, 2)])]);
        }
    }

    #[tokio::test]
    async fn only_the_owner_reverses_a_grain_debt_offset() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let partner = Uuid::now_v7();
        let line = |harvest_id, quantity, cost| {
            MovementLine::new(
                company_id,
                product.id(),
                Some(partner),
                harvest_id,
                quantity,
                cost,
            )
        };
        let offset = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Correction),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                line(None, -60_000, LineCost::Average),
                line(Some(Uuid::now_v7()), 60_000, LineCost::FromOrigin),
            ],
        })
        .unwrap();
        let movements = Arc::new(FakeMovementRepository::default().with_movement(offset.clone()));

        let refused = usecase(movements, vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest {
                    id: offset.id(),
                    scope: None,
                    reason: None,
                    confirm_negative_balance: false,
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("owner"))));
    }
}
