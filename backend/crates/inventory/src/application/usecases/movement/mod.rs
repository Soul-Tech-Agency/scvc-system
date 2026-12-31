pub mod accept_entry_reversal;
pub mod at_grain_merchants;
pub mod changes;
pub mod get;
pub mod list;
pub mod old_exits;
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
use shared_kernel::events::{
    ActionPerformed, BalanceChange, EventEnvelope, MovementRegistered, ORIGIN_GRAIN_DEBT,
};
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, PeriodScope, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::undo_check::UndoneOperations;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    ClosedMonth, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels, rule, unique};
use crate::enterprise::entities::movement::{BalanceKey, Movement, MovementLine};
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const PRODUCT_NOT_FOUND: &str = "product_not_found";
pub const PRODUCT_UNIT_NOT_KILOGRAM: &str = "product_unit_not_kilogram";
pub const OWNER_NOT_FOUND: &str = "owner_not_found";
pub const HARVEST_NOT_FOUND: &str = "harvest_not_found";
pub const MOVEMENT_NOT_FOUND: &str = "movement_not_found";
pub const INSUFFICIENT_STOCK: &str = "insufficient_stock";
pub const NEGATIVE_BALANCE_UNCONFIRMED: &str = "negative_balance_unconfirmed";
pub const INVALID: &str = "invalid";
pub const APPLICATION_REQUIRED: &str = "application_required";
pub const PERIOD_CLOSED: &str = "period_closed";
pub const HARVEST_CLOSING_IN_FORCE: &str = "harvest_closing_in_force";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Registered(Vec<Movement>),
    Rejected(&'static str),
    AlreadyReversed(Uuid),
    Duplicate,
}

/// ADR 0032 D3.4, EST-P6: a withdrawal typed by hand, and the undoing of what was typed, are refused
/// while a harvest they touch has a closing in force. Read just before the write; the race with a
/// closing committed in the same instant is accepted (D8).
async fn refuse_a_closed_harvest(
    closings: &dyn HarvestClosingDirectory,
    harvests: &dyn HarvestRepository,
    company_id: Uuid,
    movement: &Movement,
    action: &str,
) -> Result<(), UseCaseError> {
    let touched = movement.touched_harvests();
    if touched.is_empty() {
        return Ok(());
    }
    let closed = closings.in_force(company_id, &touched).await?;
    let Some(harvest_id) = touched.into_iter().find(|id| closed.contains(id)) else {
        return Ok(());
    };
    Err(closed_harvest(harvests, company_id, harvest_id, action).await?)
}

async fn closed_harvest(
    harvests: &dyn HarvestRepository,
    company_id: Uuid,
    harvest_id: Uuid,
    action: &str,
) -> Result<UseCaseError, UseCaseError> {
    let name = harvests
        .find_any(company_id, harvest_id)
        .await?
        .map_or_else(
            || harvest_id.to_string(),
            |harvest| harvest.name().to_string(),
        );
    Ok(UseCaseError::Refused {
        code: HARVEST_CLOSING_IN_FORCE,
        message: format!(
            "A {} está fechada. Reabra o fechamento da safra antes de {action}.",
            harvest_text(&name)
        ),
        reason: None,
        harvest_id: Some(harvest_id),
    })
}

/// The balance the grain of a ticket's entry is in: `moves` are the harvest corrections in force
/// that moved it, the last first.
fn place_of(entry: &Movement, moves: &[Movement]) -> BalanceKey {
    moves
        .first()
        .and_then(|last| last.lines().iter().find(|line| line.quantity() > 0))
        .unwrap_or(entry.first_line())
        .balance_key()
}

/// The purchase of a transfer goes by its own id: finance finds only the sales and the withdrawals
/// by the movement. An input purchase is added by `reverse`, the only one that undoes it.
fn undone_operations(originals: &[Movement]) -> UndoneOperations {
    UndoneOperations {
        purchase_ids: originals
            .iter()
            .filter_map(|original| match original.origin() {
                MovementOrigin::Purchase(id) => Some(id),
                _ => None,
            })
            .collect(),
        movement_ids: originals.iter().map(Movement::id).collect(),
        ..UndoneOperations::default()
    }
}

pub(super) fn movement_json(movement: &Movement) -> serde_json::Value {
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

pub(super) fn negative_balances_json(negatives: &[NegativeBalance]) -> serde_json::Value {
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
    if let Some(price) = movement.price_per_sack() {
        after["price_per_sack"] = json!(price);
    }
    if movement.is_without_charge() {
        after["without_charge"] = json!(true);
    }
    if let Some(receipt_id) = movement.input_receipt_id() {
        after["input_receipt_id"] = json!(receipt_id);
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

pub(super) fn movement_registered(
    actor: &Actor,
    movement: &Movement,
    category: &str,
    reversed: Option<&Movement>,
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &movement_registered_payload(movement, category, reversed),
    )
}

/// EST-18: what left a partner beyond his balance is grain he has to buy, so the event says how
/// much of the exit was his. `negatives` are those of the write, read under the balance's lock.
fn movement_registered_with_coverage(
    actor: &Actor,
    movement: &Movement,
    category: &str,
    negatives: &[NegativeBalance],
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &MovementRegistered {
            covered_quantity: covered_quantity(movement, negatives),
            ..movement_registered_payload(movement, category, None)
        },
    )
}

fn covered_quantity(movement: &Movement, negatives: &[NegativeBalance]) -> Option<i64> {
    let line = movement.first_line();
    if movement.kind() != MovementKind::Exit || line.owner_id().is_none() {
        return None;
    }
    let below_zero = NegativeBalance::of(negatives, movement.id())
        .first()
        .map_or(0, |negative| negative.quantity);
    Some((below_zero - line.quantity()).max(0))
}

pub(super) fn movement_registered_payload(
    movement: &Movement,
    category: &str,
    reversed: Option<&Movement>,
) -> MovementRegistered {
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

    MovementRegistered {
        reverses_transfer_purpose: reversed.and_then(Movement::transfer_purpose),
        origin: matches!(movement.origin(), MovementOrigin::GrainDebtAction(_))
            .then(|| ORIGIN_GRAIN_DEBT.to_string()),
        price_per_sack: movement.price_per_sack(),
        residue_of_ticket_id,
        actor_user_id: movement.reversed_by_user(),
        covered_quantity: None,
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
    }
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

pub(super) fn balance_overflow(line: usize) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: if line == 0 {
            "lines.0.quantity"
        } else {
            "lines.1.quantity"
        },
        message: "O saldo passaria do limite que o estoque comporta.".to_string(),
    })
}

pub(super) fn registered(
    registration: Registration,
) -> Result<(Vec<Movement>, Vec<NegativeBalance>), UseCaseError> {
    match registration {
        Registration::Registered(movements, negatives) => Ok((movements, negatives)),
        Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
            Err(insufficient_stock())
        }
        Registration::Overflow(_, line) => Err(balance_overflow(line)),
        Registration::Unavailable(entity) => Err(UseCaseError::NotFound(entity)),
        Registration::PeriodClosed(closed) => Err(period_closed(closed, None)),
        Registration::AlreadyProcessed => Err(unexpected(
            "a movement without an inbox entry was reported as already processed",
        )),
    }
}

/// `other_company`: the name of the company whose month is closed, when it isn't the actor's.
pub(crate) fn period_closed(closed: ClosedMonth, other_company: Option<&str>) -> UseCaseError {
    let month = closed.month.format("%m/%Y");
    let (message, scope) = if let Some(name) = other_company {
        (
            format!(
                "O mês {month} está fechado na empresa {name}. Lançamentos entre empresas precisam do mês aberto nas duas."
            ),
            PeriodScope::Intercompany,
        )
    } else {
        (
            format!(
                "O mês {month} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."
            ),
            PeriodScope::Month,
        )
    };
    UseCaseError::PeriodClosed {
        message,
        scope,
        month: closed.month,
        account_id: None,
    }
}

fn single(movements: Vec<Movement>) -> Result<Movement, UseCaseError> {
    movements
        .into_iter()
        .next()
        .ok_or_else(|| unexpected("the repository registered no movement"))
}

pub(super) fn brasilia_date(moment: DateTime<Utc>) -> NaiveDate {
    moment.with_timezone(&Sao_Paulo).date_naive()
}

fn not_after_now(moment: DateTime<Utc>) -> DateTime<Utc> {
    moment.min(Utc::now())
}

async fn movement_labels(
    products: &dyn ProductRepository,
    harvests: &dyn HarvestRepository,
    partners: &dyn PartnerDirectory,
    companies: Option<&dyn CompanyDirectory>,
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
    let mut labels = load_labels(products, harvests, Some(partners), company_id, ids).await?;
    let others = unique(
        movements
            .iter()
            .flat_map(Movement::lines)
            .map(MovementLine::company_id)
            .filter(|id| *id != company_id)
            .collect(),
    );
    if let Some(companies) = companies
        && !others.is_empty()
    {
        labels.companies = companies.names(&others).await?;
    }
    Ok(labels)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::value_objects::TransferPurpose;

    use super::*;
    use crate::application::usecases::fixtures::{decode, diesel, entry, member, soybean};
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;

    #[test]
    fn the_grain_debt_origin_is_the_stored_origin_text() {
        assert_eq!(
            MovementOrigin::GrainDebtAction(Uuid::now_v7())
                .kind()
                .as_str(),
            ORIGIN_GRAIN_DEBT
        );
    }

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
    fn the_undo_of_a_waiver_says_what_it_undoes_and_who_did_it() {
        let product = soybean(Uuid::now_v7());
        let company_id = product.company_id();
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
        let waiver = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::DebtWaived),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line(None, -600), line(Some(Uuid::now_v7()), 600)],
        })
        .unwrap();
        let user = Uuid::now_v7();
        let reversal = Movement::reversal(&waiver, Utc::now())
            .unwrap()
            .reversing_as(Some(user));

        let event = movement_registered_payload(&reversal, "grain", Some(&waiver));

        assert_eq!(
            event.reverses_transfer_purpose,
            Some(TransferPurpose::DebtWaived)
        );
        assert_eq!(event.actor_user_id, Some(user));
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
        assert_eq!(event.covered_quantity, None);
    }
}
