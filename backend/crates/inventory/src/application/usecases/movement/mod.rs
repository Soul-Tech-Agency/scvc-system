pub mod get;
pub mod list;
pub mod post_field_application_stock;
pub mod post_ticket_stock;
pub mod register;
pub mod register_harvest_surplus;
pub mod register_input_purchase_entries;
pub mod register_purchase_transfer;
pub mod reverse;
pub mod reverse_field_application_stock;
pub mod reverse_ticket_stock;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, BalanceChange, EventEnvelope, MovementRegistered};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels, rule};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const PRODUCT_NOT_FOUND: &str = "product_not_found";
pub const PRODUCT_UNIT_NOT_KILOGRAM: &str = "product_unit_not_kilogram";
pub const OWNER_NOT_FOUND: &str = "owner_not_found";
pub const HARVEST_NOT_FOUND: &str = "harvest_not_found";
pub const MOVEMENT_NOT_FOUND: &str = "movement_not_found";
pub const INSUFFICIENT_STOCK: &str = "insufficient_stock";
pub const NEGATIVE_BALANCE_UNCONFIRMED: &str = "negative_balance_unconfirmed";
pub const INVALID: &str = "invalid";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Registered(Vec<Movement>),
    Rejected(&'static str),
    AlreadyReversed(Uuid),
    Duplicate,
}

fn movement_json(movement: &Movement) -> serde_json::Value {
    json!({
        "id": movement.id(),
        "company_id": movement.company_id(),
        "kind": movement.kind().as_str(),
        "origin": movement.origin().kind().as_str(),
        "origin_id": movement.origin().id(),
        "transfer_purpose": movement.transfer_purpose().map(|purpose| purpose.as_str()),
        "reason": movement.reason(),
        "counterparty_id": movement.counterparty_id(),
        "used_in_harvest_id": movement.used_in_harvest_id(),
        "occurred_at": movement.occurred_at(),
        "created_at": movement.created_at(),
        "lines": movement.lines().iter().map(|line| json!({
            "company_id": line.company_id(),
            "product_id": line.product_id(),
            "owner_id": line.owner_id(),
            "harvest_id": line.harvest_id(),
            "quantity": line.quantity(),
            "cost": line.cost().known(),
        })).collect::<Vec<_>>(),
    })
}

fn negative_balances_json(negatives: &[NegativeBalance]) -> serde_json::Value {
    serde_json::Value::Array(
        negatives
            .iter()
            .map(|negative| {
                json!({
                    "company_id": negative.company_id,
                    "product_id": negative.product_id,
                    "owner_id": negative.owner_id,
                    "harvest_id": negative.harvest_id,
                    "quantity": negative.quantity,
                })
            })
            .collect(),
    )
}

fn movement_action(
    actor: &Actor,
    usecase: &str,
    movement: &Movement,
    negatives: &[NegativeBalance],
) -> ActionPerformed {
    movement_batch_action(actor, usecase, movement, negatives, None)
}

/// ADR 0031 D6: a movement of an assistant batch also records the
/// confirmation it was applied under (`batch_id`).
fn movement_batch_action(
    actor: &Actor,
    usecase: &str,
    movement: &Movement,
    negatives: &[NegativeBalance],
    batch_id: Option<Uuid>,
) -> ActionPerformed {
    let mut after = movement_json(movement);
    if let Some(batch_id) = batch_id {
        after["batch_id"] = json!(batch_id);
    }
    let own = NegativeBalance::of(negatives, movement.id());
    if movement.negative_balance_confirmed() && !own.is_empty() {
        after["negative_balance_confirmed"] = json!(true);
    }
    after["negative_balances"] = negative_balances_json(&own);
    ActionPerformed::new(
        actor,
        &format!("inventory.movement.{usecase}"),
        "movement",
        movement.id(),
    )
    .after(after)
    .personal_fields(["/reason"])
    .subject_ids(movement.partner_ids())
}

fn movement_registered(
    actor: &Actor,
    movement: &Movement,
    category: &str,
    reversed: Option<&Movement>,
) -> EventEnvelope {
    let source = reversed.map_or(movement.origin(), Movement::origin);
    let (source_ticket_id, input_purchase_id, purchase_id) = match source {
        MovementOrigin::Ticket(id) => (Some(id), None, None),
        MovementOrigin::InputPurchase(id) => (None, Some(id), None),
        MovementOrigin::Purchase(id) => (None, None, Some(id)),
        MovementOrigin::Manual
        | MovementOrigin::HarvestClosing(_)
        | MovementOrigin::FieldApplication(_)
        | MovementOrigin::Reversal(_)
        | MovementOrigin::GrainDebtAction(_)
        | MovementOrigin::TicketResidue(_) => (None, None, None),
    };
    let (grain_debt_action_id, residue_of_ticket_id) = match source {
        MovementOrigin::GrainDebtAction(id) => (Some(id), None),
        MovementOrigin::TicketResidue(id) => (None, Some(id)),
        _ => (None, None),
    };
    let reverses_id = match movement.origin() {
        MovementOrigin::Reversal(id) => Some(id),
        _ => None,
    };

    EventEnvelope::new(
        actor,
        &MovementRegistered {
            reverses_transfer_purpose: None,
            origin: None,
            price_per_sack: None,
            residue_of_ticket_id,
            actor_user_id: None,
            due_on: None,
            grain_debt_action_id,
            movement_id: movement.id(),
            company_id: movement.company_id(),
            product_id: movement.first_line().product_id(),
            category: category.to_string(),
            kind: movement.kind(),
            transfer_purpose: movement.transfer_purpose(),
            counterparty_id: movement.counterparty_id(),
            source_ticket_id,
            input_purchase_id,
            purchase_id,
            reverses_id,
            occurred_at: movement.occurred_at(),
            changes: movement
                .lines()
                .iter()
                .map(|line| BalanceChange {
                    company_id: line.company_id(),
                    product_id: line.product_id(),
                    owner_id: line.owner_id(),
                    harvest_id: line.harvest_id(),
                    delta: line.quantity(),
                })
                .collect(),
        },
    )
}

fn unavailable_code(entity: &str) -> &'static str {
    if entity == "harvest" {
        HARVEST_NOT_FOUND
    } else {
        PRODUCT_NOT_FOUND
    }
}

fn insufficient_stock() -> UseCaseError {
    rule(INSUFFICIENT_STOCK, "Saldo insuficiente.")
}

fn unexpected(message: &str) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(message.to_string().into()))
}

fn balance_overflow(line: usize) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: if line == 0 {
            "lines.0.quantity"
        } else {
            "lines.1.quantity"
        },
        message: "O saldo passaria do limite que o estoque comporta.".to_string(),
    })
}

fn registered(
    registration: Registration,
) -> Result<(Vec<Movement>, Vec<NegativeBalance>), UseCaseError> {
    match registration {
        Registration::Registered(movements, negatives) => Ok((movements, negatives)),
        Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
            Err(insufficient_stock())
        }
        Registration::Overflow(_, line) => Err(balance_overflow(line)),
        Registration::Unavailable(entity) => Err(UseCaseError::NotFound(entity)),
        Registration::AlreadyProcessed => Err(unexpected(
            "a movement without an inbox entry was reported as already processed",
        )),
    }
}

fn single(movements: Vec<Movement>) -> Result<Movement, UseCaseError> {
    movements
        .into_iter()
        .next()
        .ok_or_else(|| unexpected("the repository registered no movement"))
}

fn brasilia_date(moment: DateTime<Utc>) -> NaiveDate {
    moment.with_timezone(&Sao_Paulo).date_naive()
}

fn not_after_now(moment: DateTime<Utc>) -> DateTime<Utc> {
    moment.min(Utc::now())
}

async fn movement_labels(
    products: &dyn ProductRepository,
    harvests: &dyn HarvestRepository,
    partners: &dyn PartnerDirectory,
    company_id: Uuid,
    movements: &[Movement],
) -> Result<Labels, UseCaseError> {
    let mut ids = LabelIds {
        products: Vec::new(),
        harvests: Vec::new(),
        partners: Vec::new(),
    };
    for movement in movements {
        for line in movement
            .lines()
            .iter()
            .filter(|line| line.company_id() == company_id)
        {
            ids.products.push(line.product_id());
            ids.harvests.extend(line.harvest_id());
            ids.partners.extend(line.owner_id());
        }
        if movement.company_id() == company_id {
            ids.harvests.extend(movement.used_in_harvest_id());
            ids.partners.extend(movement.counterparty_id());
        }
    }
    load_labels(products, harvests, Some(partners), company_id, ids).await
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::application::usecases::fixtures::{decode, diesel, entry, member};

    #[test]
    fn the_business_date_is_in_brasilia_time() {
        let late_night = Utc.with_ymd_and_hms(2026, 5, 1, 1, 30, 0).unwrap();

        assert_eq!(
            brasilia_date(late_night),
            "2026-04-30".parse::<NaiveDate>().unwrap()
        );
    }

    #[test]
    fn a_future_time_becomes_now() {
        let future = Utc::now() + chrono::Duration::hours(1);

        assert!(not_after_now(future) <= Utc::now());
    }

    #[test]
    fn the_audited_movement_has_its_lines_with_their_costs() {
        let product = diesel(Uuid::now_v7());
        let movement = entry(&product, None, None, 2_000_000, 1_200_000);

        let json = movement_json(&movement);

        assert_eq!(json["kind"], "entry");
        assert_eq!(json["origin"], "manual");
        assert!(json["origin_id"].is_null());
        assert_eq!(json["lines"][0]["quantity"], 2_000_000);
        assert_eq!(json["lines"][0]["cost"], 1_200_000);
    }

    #[test]
    fn movement_registered_carries_the_ids_of_the_reversed_movement() {
        let product = diesel(Uuid::now_v7());
        let original = entry(&product, None, None, 10, 5);
        let reversal = Movement::reversal(&original, Utc::now()).unwrap();
        let actor = member(product.company_id(), &[]);

        let event: MovementRegistered = decode(&movement_registered(
            &actor,
            &reversal,
            "fuel",
            Some(&original),
        ));

        assert_eq!(event.reverses_id, Some(original.id()));
        assert_eq!(event.category, "fuel");
        assert_eq!(event.changes[0].delta, -10);
        assert_eq!(event.source_ticket_id, None);
    }

    fn origin_entry(
        product: &crate::enterprise::entities::product::Product,
        origin: MovementOrigin,
    ) -> Movement {
        use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
        use crate::enterprise::value_objects::movement::line_cost::LineCost;
        Movement::new(MovementDraft {
            company_id: product.company_id(),
            kind: shared_kernel::value_objects::MovementKind::Entry,
            origin,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                product.company_id(),
                product.id(),
                None,
                None,
                10,
                LineCost::Known(0),
            )],
        })
        .unwrap()
    }

    #[test]
    fn a_ticket_residue_entry_carries_its_ticket_as_residue_and_never_as_source_ticket() {
        let product = diesel(Uuid::now_v7());
        let ticket_id = Uuid::now_v7();
        let residue = origin_entry(&product, MovementOrigin::TicketResidue(ticket_id));
        let reversal = Movement::reversal(&residue, Utc::now()).unwrap();
        let actor = member(product.company_id(), &[]);

        let posted: MovementRegistered =
            decode(&movement_registered(&actor, &residue, "fuel", None));
        let reversed: MovementRegistered = decode(&movement_registered(
            &actor,
            &reversal,
            "fuel",
            Some(&residue),
        ));

        for event in [&posted, &reversed] {
            assert_eq!(event.residue_of_ticket_id, Some(ticket_id));
            assert_eq!(event.source_ticket_id, None);
            assert_eq!(event.grain_debt_action_id, None);
            assert_eq!(event.price_per_sack, None);
        }
        assert_eq!(reversed.reverses_id, Some(residue.id()));
    }

    #[test]
    fn a_grain_debt_movement_and_its_reversal_carry_the_action_id() {
        use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
        use crate::enterprise::value_objects::movement::line_cost::LineCost;
        let product = diesel(Uuid::now_v7());
        let company_id = product.company_id();
        let action_id = Uuid::now_v7();
        let movement = Movement::new(MovementDraft {
            company_id,
            kind: shared_kernel::value_objects::MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(action_id),
            transfer_purpose: Some(shared_kernel::value_objects::TransferPurpose::Sale),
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
                    -10,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(Uuid::now_v7()),
                    None,
                    10,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap();
        let reversal = Movement::reversal(&movement, Utc::now()).unwrap();
        let actor = member(company_id, &[]);

        let registered: MovementRegistered =
            decode(&movement_registered(&actor, &movement, "fuel", None));
        let reverted: MovementRegistered = decode(&movement_registered(
            &actor,
            &reversal,
            "fuel",
            Some(&movement),
        ));

        for event in [&registered, &reverted] {
            assert_eq!(event.grain_debt_action_id, Some(action_id));
            assert_eq!(event.residue_of_ticket_id, None);
            assert_eq!(event.source_ticket_id, None);
        }
        assert_eq!(
            registered.transfer_purpose,
            Some(shared_kernel::value_objects::TransferPurpose::Sale)
        );
    }
}
