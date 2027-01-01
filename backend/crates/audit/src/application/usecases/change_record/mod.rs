pub mod get;
pub mod list;
mod pay;
pub mod register;

use shared_kernel::{Actor, UseCaseError};

use crate::application::ports::pay_directory::PayDirectory;
use crate::enterprise::entities::change_record::ChangeRecord;

const ASSISTANT_HIDDEN_PREFIXES: &[&str] = &["partner_contract:"];
/// The actions about an employee's absence, which may hint at his health.
const ABSENCE_ACTIONS: &str = "staff.employee.absence_";
/// The actions whose `before` and `after` are a movement.
pub const MOVEMENT_ACTIONS: &str = "inventory.movement.";
const RECOMPUTE_COMPETENCE: &str = "finance.purchase_withholding.recompute_competence";
/// The values that only a person reads, as in the answer of the record itself, and how their
/// actions start: the grain merchant's ticket copied on a harvest record, and why the company took
/// its grain, who received it and who said so, why a purchase of farm inputs or its receipt was
/// undone, its rest closed or reopened, or more received than was bought, why a broker's debit was
/// declined, why the months of withheld taxes were corrected, and the farm whose sócio was chosen.
const FOR_PEOPLE_ONLY: &[(&str, &[&str])] = &[
    ("farming.harvest_record.", &["/ticket"]),
    (
        "finance.company_withdrawal.",
        &["/reason", "/recipient_id", "/answered_by"],
    ),
    (
        "finance.sale.cancel",
        &[
            "/company_withdrawal/reason",
            "/company_withdrawal/recipient_id",
            "/company_withdrawal/answered_by",
        ],
    ),
    ("finance.input_purchase.undo", &["/reason"]),
    ("finance.input_purchase.close_rest", &["/reason"]),
    ("finance.input_purchase.reopen_rest", &["/reason"]),
    ("finance.input_receipt.undo", &["/reason"]),
    ("finance.input_receipt.register", &["/excess_reason"]),
    ("finance.broker_debit.decline", &["/reason"]),
    (RECOMPUTE_COMPETENCE, &["/note"]),
    ("finance.settings.set_farm", &["/farm_name"]),
];

fn hidden_from_assistant(actor: &Actor, permission: &str) -> bool {
    actor.caller().assistant_connection_id().is_some()
        && ASSISTANT_HIDDEN_PREFIXES
            .iter()
            .any(|prefix| permission.starts_with(prefix))
}

fn hidden_from_a_key(actor: &Actor, action: &str) -> bool {
    actor.user_id().is_none() && action.starts_with(ABSENCE_ACTIONS)
}

fn is_a_person(actor: &Actor) -> bool {
    actor.user_id().is_some() && actor.caller().assistant_connection_id().is_none()
}

/// The records as the reader may see them; the stored ones never change.
async fn as_read_by(
    actor: &Actor,
    pay_directory: &dyn PayDirectory,
    records: Vec<ChangeRecord>,
) -> Result<Vec<ChangeRecord>, UseCaseError> {
    let records = pay::hide(actor, pay_directory, records).await?;
    Ok(records
        .into_iter()
        .map(|record| readable_by(actor, record))
        .collect())
}

fn readable_by(actor: &Actor, mut record: ChangeRecord) -> ChangeRecord {
    if record.read_permission().is_some_and(|permission| {
        !actor.has(permission)
            || hidden_from_assistant(actor, permission)
            || hidden_from_a_key(actor, record.action())
    }) {
        record.restrict();
    }
    let for_people = FOR_PEOPLE_ONLY
        .iter()
        .find(|(action, _)| record.action().starts_with(action));
    if let Some((_, paths)) = for_people.filter(|_| !is_a_person(actor)) {
        record.restrict_values(paths);
    }
    if record.action() == RECOMPUTE_COMPETENCE && !actor.has("title:read") {
        record.restrict_values(&["/guides"]);
    }
    if record.action().starts_with(MOVEMENT_ACTIONS) {
        record.restrict_other_companies_lines();
    }
    record
}
