use async_trait::async_trait;
use chrono::Utc;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::idempotency::CLAIMED;
use uuid::Uuid;

use crate::enterprise::entities::input_delivery::InputUndo;
use crate::enterprise::entities::offset::{Offset, OffsetRecord};

use super::contract_repository::{highest_sequence, people_of};
use super::employee_payment_repository::{registered_salary_month, salary_history, stored_lines};
use super::partner_contract_repository::highest_sequence as highest_partner_sequence;
use super::purchase_repository::purchases_of;
use super::service_contract_repository::{highest_service_sequence, waiver_amounts};
use super::{FakeFinance, State};
use crate::application::repositories::traits::paid_by_other_repository::{
    LABEL_GONE, LABEL_NAME_KEY,
};
use crate::application::repositories::traits::service_contract_repository::{
    CONTRACT_VERSION, LINKS_CHANGED, NUMBER_KEY, NUMBER_SEQUENCE, ServiceChanges,
    WAIVER_LEVELING_CHANGED,
};
use crate::application::repositories::traits::shareholder_repository::{
    FarmChoice, LIVE_MARK_KEY, ShareholderChanges, TITLE_HAS_SHAREHOLDER_MARK,
};
use crate::application::repositories::traits::sharing_repository::OFFER_TARGET_GONE;
use crate::application::repositories::traits::unit_of_work::{
    ACCOUNT_NAME_IN_USE, AdvanceCarryChange, CARD_ACCOUNT_CHANGED, CARD_ACCOUNT_GONE, CARD_GONE,
    Changes, HARVEST_CLOSED, InputRestChange, PRODUCER_GRAIN_CHANGED, PURCHASE_REQUEST_HAS_EXPENSE,
    RepeatingLinesGuard, SALARY_MONTH_CHANGED, SalaryMonthGuard, Stored, TITLE_HAS_OFFSET_HISTORY,
    UnitOfWork, launches_salary,
};
use crate::application::usecases::employee_payment::salary_settled::{
    SettledPayable, settled_event, settled_payables,
};
use crate::application::usecases::period_lock::refusal_of;
use crate::enterprise::entities::employee_payment::EmployeePaymentOrigin;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::partner_credit::{CreditMoveTarget, PartnerCreditMove};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

type MonthPlan = (
    Vec<MonthlyWithholding>,
    Vec<Stored<Title>>,
    Vec<(Offset, Vec<Settlement>)>,
);

fn plan_months(state: &State, changes: &Changes) -> Result<MonthPlan, RepositoryError> {
    let mut months: Vec<MonthlyWithholding> = Vec::new();
    let mut titles: Vec<Stored<Title>> = Vec::new();
    let mut exits = Vec::new();
    for change in &changes.monthly_withholdings {
        let wanted = change.month;
        let month = state
            .monthly_withholdings
            .iter()
            .chain(months.iter())
            .find(|stored| {
                stored.company_id() == wanted.company_id()
                    && stored.tax_id() == wanted.tax_id()
                    && stored.month() == wanted.month()
            })
            .copied();
        let month = match month {
            Some(month) => month,
            None => {
                months.push(wanted);
                wanted
            }
        };
        let origin = TitleOrigin::MonthlyWithholding(month.id());
        let planned = titles.iter().position(|stored| {
            let title = stored.entity();
            title.origin() == origin && !title.is_removed() && !title.is_reversed()
        });
        let current = match planned {
            Some(index) => Some(titles.remove(index)),
            None => state
                .titles
                .iter()
                .find(|title| {
                    title.origin() == origin && !title.is_removed() && !title.is_reversed()
                })
                .cloned()
                .map(|title| Stored::Changed(title.reloaded())),
        };
        match current {
            Some(Stored::Changed(mut title)) => {
                match &change.exit {
                    Some(exit) if exit.guide_id != title.id() => return Err(conflict("titles")),
                    Some(exit) => {
                        let reversed = reversed_on(state, &exits, title.id());
                        let taken = title
                            .leave_guide(&exit.offset, reversed)
                            .map_err(|_| conflict("titles"))?;
                        exits.push((exit.offset.clone(), taken));
                    }
                    None => title.adjust(change.delta).map_err(|_| conflict("titles"))?,
                }
                titles.push(Stored::Changed(title));
            }
            Some(Stored::New(mut title)) => {
                title.adjust(change.delta).map_err(|_| conflict("titles"))?;
                titles.push(Stored::New(title));
            }
            None if change.delta == 0 => {}
            None => {
                let (Some(payable), true) = (&change.payable, change.delta > 0) else {
                    return Err(conflict("titles"));
                };
                let title = Title::new(TitleDraft {
                    company_id: month.company_id(),
                    kind: TitleKind::Payable,
                    partner_id: Some(month.payee_id()),
                    description: &payable.description,
                    category_id: payable.category_id,
                    origin,
                    installments: vec![InstallmentDraft {
                        due_on: month.due_on(),
                        amount: change.delta,
                    }],
                })
                .map_err(|_| conflict("titles"))?;
                titles.push(Stored::New(title));
            }
        }
    }
    Ok((months, titles, exits))
}

/// What reversals took from the title, the ones of `exits` too, not stored yet.
fn reversed_on(state: &State, exits: &[(Offset, Vec<Settlement>)], title_id: Uuid) -> i64 {
    let stored = state.settlements.iter().filter(|settlement| {
        settlement.deleted_at().is_none()
            && state
                .offsets
                .iter()
                .any(|offset| offset.is_reversal() && Some(offset.id()) == settlement.offset_id())
    });
    stored
        .chain(exits.iter().flat_map(|(_, taken)| taken))
        .filter(|settlement| settlement.title_id() == title_id)
        .map(Settlement::amount)
        .sum()
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(format!("finance.{table}"))
}

macro_rules! check_versions {
    ($stored:expr, $changes:expr, $table:literal) => {
        for change in $changes {
            if let Stored::Changed(entity) = change {
                let current = $stored.iter().find(|stored| stored.id() == entity.id());
                if current.is_none_or(|current| current.version() != entity.version()) {
                    return Err(conflict($table));
                }
            }
        }
    };
}

macro_rules! apply_versioned {
    ($stored:expr, $changes:expr) => {
        for change in $changes {
            match change {
                Stored::New(entity) => $stored.push(entity),
                Stored::Changed(entity) => {
                    if let Some(slot) = $stored.iter_mut().find(|stored| stored.id() == entity.id())
                    {
                        *slot = entity.next_version();
                    }
                }
            }
        }
    };
}

macro_rules! apply_plain {
    ($stored:expr, $changes:expr) => {
        for change in $changes {
            match change {
                Stored::New(entity) => $stored.push(entity),
                Stored::Changed(entity) => {
                    if let Some(slot) = $stored.iter_mut().find(|stored| stored.id() == entity.id())
                    {
                        *slot = entity;
                    }
                }
            }
        }
    };
}

fn check_partner_contracts(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for change in &changes.partner_contracts {
        let contract = change.entity();
        if !contract.is_removed()
            && state.partner_contracts.iter().any(|stored| {
                stored.id() != contract.id()
                    && stored.company_id() == contract.company_id()
                    && !stored.is_removed()
                    && stored.number().as_str().to_lowercase()
                        == contract.number().as_str().to_lowercase()
            })
        {
            return Err(conflict("partner_contracts_number_key"));
        }
        if let Stored::New(contract) = change {
            let shareholder = state.settings.iter().any(|settings| {
                settings.company_id() == contract.company_id()
                    && settings.shareholder_ids().contains(&contract.seller_id())
            });
            if !shareholder {
                return Err(conflict("partner_contracts_seller"));
            }
        }
        if changes.suggested_partner_numbers.contains(&contract.id()) {
            let year = contract.registered_year();
            let highest =
                highest_partner_sequence(&state.partner_contracts, contract.company_id(), year);
            if ContractNumber::following(highest, year) != *contract.number() {
                return Err(conflict("partner_contracts_number_sequence"));
            }
        }
        if contract.is_removed()
            && state.partner_contract_attachments.iter().any(|attachment| {
                attachment.partner_contract_id() == contract.id()
                    && !attachment.is_removed()
                    && !changes
                        .removed_partner_attachments
                        .iter()
                        .any(|removed| removed.id() == attachment.id())
            })
        {
            return Err(conflict("partner_contract_attachments"));
        }
        if contract.is_removed()
            && state
                .withdrawals
                .iter()
                .any(|linked| linked.partner_contract_id() == Some(contract.id()))
        {
            return Err(conflict("partner_contracts_loads"));
        }
    }
    Ok(())
}

fn check_sharing(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for change in &changes.sharing_links {
        if let Stored::New(link) = change
            && state.sharing_links.iter().any(|stored| {
                stored.low_company_id() == link.low_company_id()
                    && stored.high_company_id() == link.high_company_id()
                    && !stored.is_removed()
            })
        {
            return Err(RepositoryError::Conflict(
                "sharing_links_live_uq".to_string(),
            ));
        }
        if let Stored::Changed(link) = change
            && !state
                .sharing_links
                .iter()
                .any(|stored| stored.id() == link.id() && !stored.is_removed())
        {
            return Err(conflict("sharing_links"));
        }
    }
    for change in &changes.account_offers {
        let offer = change.entity();
        let link_live = state.sharing_links.iter().any(|link| {
            link.id() == offer.link_id()
                && !link.is_removed()
                && link.other_side(offer.account_company_id())
                    == Some(offer.offered_to_company_id())
        });
        match change {
            Stored::New(offer) => {
                let account_live = state.accounts.iter().any(|account| {
                    account.id() == offer.account_id()
                        && account.company_id() == offer.account_company_id()
                        && !account.is_removed()
                });
                if !link_live || !account_live {
                    return Err(RepositoryError::Conflict(OFFER_TARGET_GONE.to_string()));
                }
                if state.account_offers.iter().any(|stored| {
                    stored.account_id() == offer.account_id()
                        && stored.offered_to_company_id() == offer.offered_to_company_id()
                        && !stored.is_withdrawn()
                }) {
                    return Err(RepositoryError::Conflict(
                        "account_offers_live_uq".to_string(),
                    ));
                }
            }
            Stored::Changed(offer) => {
                if !state
                    .account_offers
                    .iter()
                    .any(|stored| stored.id() == offer.id() && !stored.is_withdrawn())
                {
                    return Err(conflict("account_offers"));
                }
            }
        }
    }
    Ok(())
}

fn check_intercompany(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    use crate::application::repositories::traits::unit_of_work::{
        OFFER_GONE, PAYMENT_GONE, PAYMENT_SETTLED,
    };
    for change in &changes.intercompany_payments {
        let Stored::Changed(payment) = change else {
            continue;
        };
        if !state
            .intercompany_payments
            .iter()
            .any(|stored| stored.id() == payment.id() && !stored.is_reversed())
        {
            return Err(RepositoryError::Conflict(PAYMENT_GONE.to_string()));
        }
        let debts: Vec<uuid::Uuid> = payment
            .expense()
            .map(|side| side.payable_title_id)
            .into_iter()
            .chain(payment.account().map(|side| side.receivable_title_id))
            .collect();
        if state.settlements.iter().any(|settlement| {
            debts.contains(&settlement.title_id()) && settlement.deleted_at().is_none()
        }) {
            return Err(RepositoryError::Conflict(PAYMENT_SETTLED.to_string()));
        }
    }
    for offer_use in &changes.offer_uses {
        let link_live = state
            .sharing_links
            .iter()
            .any(|link| link.id() == offer_use.link_id && !link.is_removed());
        let offer_live = state.account_offers.iter().any(|offer| {
            offer.id() == offer_use.offer_id
                && offer.link_id() == offer_use.link_id
                && offer.offered_to_company_id() == offer_use.offered_to_company_id
                && !offer.is_withdrawn()
        });
        if !link_live || !offer_live {
            return Err(RepositoryError::Conflict(OFFER_GONE.to_string()));
        }
    }
    Ok(())
}

fn service_conflict(name: &str) -> RepositoryError {
    RepositoryError::Conflict(name.to_string())
}

fn check_service(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    let service = &changes.service;
    for change in &service.contracts {
        let contract = change.entity();
        if let Stored::Changed(contract) = change {
            let current = state
                .service_contracts
                .iter()
                .find(|stored| stored.id() == contract.id());
            if current.is_none_or(|current| {
                current.version() != contract.version() || current.is_removed()
            }) {
                return Err(service_conflict(CONTRACT_VERSION));
            }
        }
        if !contract.is_removed()
            && state.service_contracts.iter().any(|stored| {
                stored.id() != contract.id()
                    && stored.company_id() == contract.company_id()
                    && !stored.is_removed()
                    && stored.number().as_str().to_lowercase()
                        == contract.number().as_str().to_lowercase()
            })
        {
            return Err(service_conflict(NUMBER_KEY));
        }
        if service.suggested_numbers.contains(&contract.id()) {
            let year = contract.registered_year();
            let highest =
                highest_service_sequence(&state.service_contracts, contract.company_id(), year);
            if ContractNumber::following(highest, year) != *contract.number() {
                return Err(service_conflict(NUMBER_SEQUENCE));
            }
        }
        if contract.is_removed()
            && (state
                .service_links
                .iter()
                .any(|link| link.service_contract_id() == contract.id())
                || state
                    .service_statements
                    .iter()
                    .any(|statement| statement.service_contract_id() == contract.id()))
        {
            return Err(service_conflict("finance.service_contracts_in_use"));
        }
        if contract.is_removed()
            && state.service_contract_attachments.iter().any(|attachment| {
                attachment.contract_id() == contract.id()
                    && !attachment.is_removed()
                    && !service
                        .removed_attachments
                        .iter()
                        .any(|removed| removed.id() == attachment.id())
            })
        {
            return Err(conflict("service_contract_attachments"));
        }
    }
    for touch in &service.touched {
        let current = state
            .service_contracts
            .iter()
            .find(|stored| stored.id() == touch.id && stored.company_id() == touch.company_id);
        if current.is_none_or(|current| {
            current.version() != touch.version
                || current.is_removed()
                || (touch.open_only && !current.is_open())
        }) {
            return Err(service_conflict(CONTRACT_VERSION));
        }
    }
    for link in &service.links {
        if state
            .service_links
            .iter()
            .any(|stored| stored.ticket_id() == link.ticket_id())
        {
            return Err(service_conflict("service_ticket_links_ticket_key"));
        }
    }
    for link in &service.unlinked {
        if !state
            .service_links
            .iter()
            .any(|stored| stored.id() == link.id() && stored.statement_id().is_none())
        {
            return Err(service_conflict(LINKS_CHANGED));
        }
    }
    for link in &service.measured {
        if !state
            .service_links
            .iter()
            .any(|stored| stored.id() == link.id())
        {
            return Err(service_conflict(LINKS_CHANGED));
        }
    }
    for guard in &service.waiver_guards {
        if waiver_amounts(state, guard.company_id, guard.service_contract_id) != guard.amounts {
            return Err(service_conflict(WAIVER_LEVELING_CHANGED));
        }
    }
    for change in &service.shortfall_charges {
        if let Stored::Changed(charge) = change
            && !state.shortfall_charges.iter().any(|stored| {
                stored.id() == charge.id()
                    && stored.company_id() == charge.company_id()
                    && stored.version() == charge.stored_version()
                    && stored.status() == ShortfallChargeStatus::Pending
            })
        {
            return Err(service_conflict(WAIVER_LEVELING_CHANGED));
        }
    }
    for change in &service.statements {
        match change {
            Stored::New(statement) => {
                for ticket_id in statement.ticket_ids() {
                    let free = state.service_links.iter().any(|link| {
                        link.company_id() == statement.company_id()
                            && link.service_contract_id() == statement.service_contract_id()
                            && link.ticket_id() == ticket_id
                            && link.statement_id().is_none()
                    });
                    if !free {
                        return Err(service_conflict(LINKS_CHANGED));
                    }
                }
            }
            Stored::Changed(statement) => {
                if !state
                    .service_statements
                    .iter()
                    .any(|stored| stored.id() == statement.id() && stored.is_confirmed())
                {
                    return Err(conflict("service_statements"));
                }
            }
        }
    }
    Ok(())
}

fn check_credit_moves(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for change in &changes.partner_credit_moves {
        let entry = change.entity();
        let live =
            |stored: &&PartnerCreditMove| stored.credit_id == entry.credit_id && stored.is_live();
        let mut moved = state.partner_credit_moves.iter().filter(live);
        let fits = match change {
            Stored::New(_) => {
                let taken: i64 = moved.map(|stored| stored.amount).sum();
                state.partner_credits.iter().any(|credit| {
                    credit.id == entry.credit_id && taken + entry.amount <= credit.amount
                })
            }
            Stored::Changed(_) => moved.any(|stored| stored.id == entry.id),
        };
        if !fits {
            return Err(conflict("partner_credits"));
        }
    }
    Ok(())
}

fn check_advance_moves(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for change in &changes.contract_advance_moves {
        let entry = change.entity();
        let mut moved = state
            .contract_advance_moves
            .iter()
            .filter(|stored| stored.advance_id == entry.advance_id && stored.is_live());
        let fits = match change {
            Stored::New(_) => {
                let taken: i64 = moved.map(|stored| stored.amount).sum();
                state.contract_advances.iter().any(|advance| {
                    advance.id == entry.advance_id
                        && advance.is_live()
                        && taken + entry.amount <= advance.amount
                })
            }
            Stored::Changed(_) => moved.any(|stored| stored.id == entry.id),
        };
        if !fits {
            return Err(conflict("contract_advances"));
        }
    }
    Ok(())
}

fn check_company_withdrawals(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for change in &changes.company_withdrawals {
        let row = change.entity();
        let mut stored = state.company_withdrawals.iter();
        match change {
            Stored::New(_) => {
                if stored.any(|other| {
                    (other.company_id, other.movement_id) == (row.company_id, row.movement_id)
                }) {
                    return Err(RepositoryError::Conflict(
                        "company_withdrawals_movement_key".to_string(),
                    ));
                }
            }
            Stored::Changed(_) => {
                if !stored.any(|other| (other.id, other.version) == (row.id, row.version)) {
                    return Err(conflict("company_withdrawals"));
                }
            }
        }
    }
    Ok(())
}

fn check_advances(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    if let Some(entry) = &changes.linked_entry
        && !state.transactions.iter().any(|stored| {
            stored.id() == entry.id() && !stored.is_removed() && stored.version() == entry.version()
        })
    {
        return Err(conflict("transactions"));
    }
    for change in &changes.contract_advances {
        let advance = change.entity();
        let fits = match change {
            Stored::New(_) => !state
                .contract_advances
                .iter()
                .any(|stored| stored.is_live() && stored.transaction_id == advance.transaction_id),
            Stored::Changed(_) => {
                state
                    .contract_advances
                    .iter()
                    .any(|stored| stored.id == advance.id && stored.is_live())
                    && !state
                        .contract_advance_moves
                        .iter()
                        .any(|entry| entry.advance_id == advance.id && entry.is_live())
            }
        };
        if !fits {
            return Err(conflict("contract_advances"));
        }
    }
    Ok(())
}

fn check_purged_marks(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for title in &changes.purged_titles {
        let marks: Vec<_> = state
            .shareholder_marks
            .iter()
            .filter(|mark| mark.title_id() == title.id() && mark.company_id() == title.company_id())
            .collect();
        if marks.iter().any(|mark| mark.is_live()) {
            return Err(RepositoryError::Conflict(
                TITLE_HAS_SHAREHOLDER_MARK.to_string(),
            ));
        }
        if marks
            .iter()
            .any(|mark| !changes.purged_title_marks.contains(&mark.id()))
        {
            return Err(RepositoryError::Conflict(
                "finance.shareholder_bill_marks".to_string(),
            ));
        }
        if super::settlement_repository::has_offset_history(state, title.company_id(), title.id()) {
            return Err(RepositoryError::Conflict(
                TITLE_HAS_OFFSET_HISTORY.to_string(),
            ));
        }
    }
    Ok(())
}

fn check_shareholder(state: &State, changes: &ShareholderChanges) -> Result<(), RepositoryError> {
    for change in &changes.farm_choices {
        let stored = state
            .shareholder_farms
            .iter()
            .find(|(company_id, choice)| {
                (*company_id, choice.farm_company_id) == (change.company_id, change.farm_company_id)
            })
            .map(|(_, choice)| choice.partner_id);
        if stored != change.seen {
            return Err(RepositoryError::Conflict(
                "finance.shareholder_farms".to_string(),
            ));
        }
    }
    for change in &changes.bill_marks {
        match change {
            Stored::New(mark) => {
                if !state.titles.iter().any(|title| {
                    title.id() == mark.title_id() && title.company_id() == mark.company_id()
                }) {
                    return Err(RepositoryError::Conflict(
                        "shareholder_bill_marks_title_fkey".to_string(),
                    ));
                }
                if state
                    .shareholder_marks
                    .iter()
                    .any(|stored| stored.title_id() == mark.title_id() && stored.is_live())
                {
                    return Err(RepositoryError::Conflict(LIVE_MARK_KEY.to_string()));
                }
            }
            Stored::Changed(mark) => {
                if !state.shareholder_marks.iter().any(|stored| {
                    stored.id() == mark.id()
                        && stored.company_id() == mark.company_id()
                        && stored.is_live()
                }) {
                    return Err(RepositoryError::Conflict(
                        "finance.shareholder_bill_marks".to_string(),
                    ));
                }
            }
        }
    }
    Ok(())
}

fn apply_service(state: &mut State, service: ServiceChanges, actions: &mut Vec<ActionPerformed>) {
    let ServiceChanges {
        contracts,
        suggested_numbers: _,
        seeded_categories,
        touched,
        links,
        unlinked,
        measured,
        waiver_guards: _,
        shortfall_charges,
        shortfall_reductions,
        statements,
        removed_attachments,
    } = service;
    for seeded in seeded_categories {
        let company_id = seeded.category.company_id();
        let first_contract = !state
            .service_contracts
            .iter()
            .any(|contract| contract.company_id() == company_id);
        let missing = !state.categories.iter().any(|category| {
            category.company_id() == company_id
                && !category.is_removed()
                && category.name() == seeded.category.name()
        });
        if first_contract && missing {
            state.categories.push(seeded.category);
            actions.push(seeded.action);
        }
    }
    apply_versioned!(state.service_contracts, contracts);
    for touch in touched {
        if let Some(slot) = state
            .service_contracts
            .iter_mut()
            .find(|stored| stored.id() == touch.id)
        {
            *slot = slot.clone().next_version();
        }
    }
    state.service_links.extend(links);
    state
        .service_links
        .retain(|stored| !unlinked.iter().any(|gone| gone.id() == stored.id()));
    for link in measured {
        if let Some(slot) = state
            .service_links
            .iter_mut()
            .find(|stored| stored.id() == link.id())
        {
            *slot = link;
        }
    }
    for change in shortfall_charges {
        match change {
            Stored::New(charge) => state.shortfall_charges.push(charge.persisted()),
            Stored::Changed(charge) => {
                if let Some(slot) = state
                    .shortfall_charges
                    .iter_mut()
                    .find(|stored| stored.id() == charge.id())
                {
                    *slot = charge.persisted();
                }
            }
        }
    }
    state.shortfall_reductions.extend(shortfall_reductions);
    for change in statements {
        match change {
            Stored::New(statement) => {
                let tickets = statement.ticket_ids();
                for link in state.service_links.iter_mut().filter(|link| {
                    link.service_contract_id() == statement.service_contract_id()
                        && tickets.contains(&link.ticket_id())
                }) {
                    link.bill(statement.id());
                }
                state.service_statements.push(statement);
            }
            Stored::Changed(statement) => {
                for link in state
                    .service_links
                    .iter_mut()
                    .filter(|link| link.statement_id() == Some(statement.id()))
                {
                    link.free();
                }
                if let Some(slot) = state
                    .service_statements
                    .iter_mut()
                    .find(|stored| stored.id() == statement.id())
                {
                    *slot = statement;
                }
            }
        }
    }
    for removed in removed_attachments {
        if let Some(stored) = state
            .service_contract_attachments
            .iter_mut()
            .find(|stored| stored.id() == removed.id())
        {
            *stored = removed;
        }
    }
}

fn closed_period(state: &State, changes: &Changes) -> Option<ClosedPeriod> {
    for change in &changes.accounts {
        if let Stored::Changed(account) = change
            && let Some(stored) = state
                .accounts
                .iter()
                .find(|stored| stored.id() == account.id())
            && (stored.opening_balance() != account.opening_balance()
                || stored.opening_on() != account.opening_on())
            && let Some(close) = state
                .period_closes
                .iter()
                .filter(|close| close.account_id == account.id())
                .max_by_key(|close| close.month)
        {
            return Some(ClosedPeriod::Account {
                account_id: account.id(),
                month: close.month,
            });
        }
    }
    let mut touches: Vec<PeriodTouch> = changes.periods.clone();
    for change in &changes.transactions {
        let transaction = change.entity();
        touches.push(PeriodTouch::account(
            transaction.company_id(),
            transaction.account_id(),
            transaction.occurred_on(),
        ));
        if let Stored::Changed(_) = change
            && let Some(stored) = state.transactions.iter().find(|stored| {
                stored.id() == transaction.id() && stored.company_id() == transaction.company_id()
            })
        {
            touches.push(PeriodTouch::account(
                stored.company_id(),
                stored.account_id(),
                stored.occurred_on(),
            ));
        }
    }
    touches.sort_by_key(|touch| (touch.month, touch.account_id));
    for touch in &touches {
        if let Some(account_id) = touch.closable_account()
            && state.period_closes.iter().any(|close| {
                close.company_id == touch.company_id
                    && close.account_id == account_id
                    && close.month >= touch.month
            })
        {
            return Some(ClosedPeriod::Account {
                account_id,
                month: touch.month,
            });
        }
    }
    if let Some(month) = touches
        .iter()
        .filter(|touch| touch.is_month_key())
        .filter(|touch| {
            touch.account_id.is_none_or(|account_id| {
                state.accounts.iter().any(|account| {
                    account.id() == account_id
                        && account.company_id() == touch.company_id
                        && (account.is_removed() || account.restored_at().is_some())
                })
            })
        })
        .filter(|touch| {
            state
                .month_closes
                .contains(&(touch.company_id, touch.month))
        })
        .map(|touch| touch.month)
        .min()
    {
        return Some(ClosedPeriod::Month { month });
    }
    touches
        .iter()
        .filter(|touch| touch.from_month)
        .flat_map(|touch| {
            state
                .month_closes
                .iter()
                .filter(move |(company_id, month)| {
                    *company_id == touch.company_id && *month >= touch.month
                })
                .map(|(_, month)| *month)
        })
        .max()
        .map(|month| ClosedPeriod::Month { month })
}

fn check_cards(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    let refused = |code: &str| Err(RepositoryError::Conflict(code.to_string()));
    for card in changes.cards.iter().map(Stored::entity) {
        if card.is_removed() {
            continue;
        }
        if !state.accounts.iter().any(|account| {
            account.id() == card.bank_account_id()
                && account.company_id() == card.company_id()
                && account.kind() == AccountKind::Bank
                && !account.is_removed()
        }) {
            return refused(CARD_ACCOUNT_GONE);
        }
        if state.accounts.iter().any(|account| {
            account.company_id() == card.company_id()
                && account.name() == card.name()
                && !account.is_removed()
        }) {
            return refused(ACCOUNT_NAME_IN_USE);
        }
    }
    for mark in &changes.card_marks {
        let Some(card_id) = mark.card_id else {
            continue;
        };
        match state.cards.iter().find(|card| {
            card.id() == card_id && card.company_id() == mark.company_id && !card.is_removed()
        }) {
            None => return refused(CARD_GONE),
            Some(card) if card.bank_account_id() != mark.account_id => {
                return refused(CARD_ACCOUNT_CHANGED);
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn check_labels(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for label in changes.paid_by_other.labels.iter().map(Stored::entity) {
        if !label.is_removed()
            && state.person_card_labels.iter().any(|stored| {
                stored.id() != label.id()
                    && stored.company_id() == label.company_id()
                    && stored.name() == label.name()
                    && !stored.is_removed()
            })
        {
            return Err(RepositoryError::Conflict(LABEL_NAME_KEY.to_string()));
        }
    }
    for used in &changes.paid_by_other.used {
        if !state.person_card_labels.iter().any(|label| {
            label.id() == used.label_id
                && label.company_id() == used.company_id
                && !label.is_removed()
        }) {
            return Err(RepositoryError::Conflict(LABEL_GONE.to_string()));
        }
    }
    Ok(())
}

fn check_periods(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    let Some(closed) = closed_period(state, changes) else {
        return Ok(());
    };
    let name = match closed {
        ClosedPeriod::Account { account_id, .. } => state
            .accounts
            .iter()
            .find(|account| {
                account.id() == account_id && changes.companies().contains(&account.company_id())
            })
            .map(|account| account.name().to_string()),
        ClosedPeriod::Month { .. } => None,
    };
    Err(refusal_of(closed, name.as_deref(), false))
}

fn check_purchase_requests(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    for (company_id, request_id) in changes.named_purchase_requests() {
        let titled = state.titles.iter().any(|title| {
            title.company_id() == company_id
                && title.purchase_request_id() == Some(request_id)
                && !title.is_removed()
        });
        if titled
            || state
                .input_purchases
                .iter()
                .any(|purchase| purchase.is_live_expense_of(company_id, request_id))
        {
            return Err(RepositoryError::Conflict(
                PURCHASE_REQUEST_HAS_EXPENSE.to_string(),
            ));
        }
    }
    Ok(())
}

fn check_harvests_bought(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    let closed = changes
        .harvests_bought()
        .into_iter()
        .any(|(company_id, harvest_id)| {
            state.harvest_closings.iter().any(|closing| {
                closing.company_id() == company_id
                    && closing.harvest_id() == harvest_id
                    && closing.reopened_at().is_none()
            })
        });
    if closed {
        return Err(RepositoryError::Conflict(HARVEST_CLOSED.to_string()));
    }
    Ok(())
}

fn check_grain_bought(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    if let Some((grain, read)) = &changes.grain_bought
        && purchases_of(&state.purchases, grain).count() as i64 != *read
    {
        return Err(RepositoryError::Conflict(
            PRODUCER_GRAIN_CHANGED.to_string(),
        ));
    }
    Ok(())
}

fn check(state: &State, changes: &Changes) -> Result<(), RepositoryError> {
    check_purchase_requests(state, changes)?;
    check_harvests_bought(state, changes)?;
    check_grain_bought(state, changes)?;
    check_intercompany(state, changes)?;
    check_sharing(state, changes)?;
    check_cards(state, changes)?;
    check_versions!(state.accounts, &changes.accounts, "accounts");
    if !changes.closed_months_confirmed
        && changes.accounts.iter().any(|change| {
            matches!(change, Stored::Changed(account) if account.is_removed()
                && state.period_closes.iter().any(|close| close.account_id == account.id()))
        })
    {
        return Err(conflict("accounts"));
    }
    check_versions!(state.cards, &changes.cards, "cards");
    check_versions!(
        state.person_card_labels,
        &changes.paid_by_other.labels,
        "card_labels"
    );
    check_labels(state, changes)?;
    check_versions!(state.titles, &changes.titles, "titles");
    check_versions!(state.transactions, &changes.transactions, "transactions");
    for change in &changes.transactions {
        if let Stored::Changed(transaction) = change
            && state
                .transactions
                .iter()
                .any(|stored| stored.id() == transaction.id() && stored.is_removed())
        {
            return Err(conflict("transactions"));
        }
        let transaction = change.entity();
        if transaction.is_removed()
            && state
                .accounts
                .iter()
                .any(|account| account.id() == transaction.account_id() && account.is_removed())
        {
            return Err(conflict("accounts"));
        }
    }
    for change in &changes.offsets {
        if let Stored::Changed(offset) = change
            && !state.offsets.iter().any(|stored| {
                stored.id() == offset.id()
                    && stored.company_id() == offset.company_id()
                    && stored.deleted_at().is_none()
            })
        {
            return Err(conflict("offsets"));
        }
    }
    check_versions!(state.contracts, &changes.contracts, "contracts");
    for change in &changes.contracts {
        let contract = change.entity();
        if contract.closed_at().is_none()
            && state
                .contracts
                .iter()
                .any(|stored| stored.id() == contract.id() && stored.closed_at().is_some())
        {
            return Err(conflict("contracts"));
        }
    }
    check_versions!(
        state.partner_contracts,
        &changes.partner_contracts,
        "partner_contracts"
    );
    check_partner_contracts(state, changes)?;
    check_service(state, changes)?;
    check_versions!(state.purchases, &changes.purchases, "purchases");
    check_versions!(state.sales, &changes.sales, "sales");
    if let Some(guard) = &changes.unsettled_titles
        && state.settlements.iter().any(|settlement| {
            settlement.company_id() == guard.company_id
                && guard.title_ids.contains(&settlement.title_id())
                && settlement.deleted_at().is_none()
                && !state.offsets.iter().any(|offset| {
                    offset.is_reversal() && Some(offset.id()) == settlement.offset_id()
                })
        })
    {
        return Err(conflict("titles"));
    }
    check_versions!(state.withdrawals, &changes.withdrawals, "withdrawals");
    check_versions!(
        state.input_purchases,
        &changes.input_purchases,
        "input_purchases"
    );
    for undone in &changes.undone_receipts {
        let live = state
            .input_deliveries
            .get(&undone.input_purchase_id)
            .is_some_and(|deliveries| {
                deliveries
                    .receipts
                    .iter()
                    .any(|receipt| receipt.id == undone.id && receipt.undone.is_none())
            });
        if !live {
            return Err(conflict("input_receipts"));
        }
    }
    check_versions!(
        state.employee_payments,
        &changes.employee_payments,
        "employee_payments"
    );
    check_versions!(state.freights, &changes.freights, "freights");
    check_versions!(
        state.harvest_closings,
        &changes.harvest_closings,
        "harvest_closings"
    );
    for change in &changes.harvest_closings {
        if let Stored::New(closing) = change
            && state.harvest_closings.iter().any(|stored| {
                stored.company_id() == closing.company_id()
                    && stored.harvest_id() == closing.harvest_id()
                    && stored.reopened_at().is_none()
            })
        {
            return Err(conflict("harvest_closings_in_force_key"));
        }
    }
    for touched in &changes.touched_contracts {
        let current = state
            .contracts
            .iter()
            .find(|stored| stored.id() == touched.id());
        if current.is_none_or(|current| current.version() != touched.version()) {
            return Err(conflict("contracts"));
        }
    }
    for change in &changes.accounts {
        let account = change.entity();
        if !account.is_removed()
            && state.accounts.iter().any(|stored| {
                stored.id() != account.id()
                    && stored.company_id() == account.company_id()
                    && !stored.is_removed()
                    && stored.name() == account.name()
            })
        {
            return Err(conflict("accounts_name_key"));
        }
    }
    for change in &changes.categories {
        let category = change.entity();
        if !category.is_removed()
            && state.categories.iter().any(|stored| {
                stored.id() != category.id()
                    && stored.company_id() == category.company_id()
                    && !stored.is_removed()
                    && stored.name() == category.name()
            })
        {
            return Err(conflict("categories_name_key"));
        }
    }
    for change in &changes.contracts {
        let contract = change.entity();
        let Some(number) = contract.number() else {
            continue;
        };
        if !contract.is_removed()
            && state.contracts.iter().any(|stored| {
                stored.id() != contract.id()
                    && stored.company_id() == contract.company_id()
                    && stored.kind() == contract.kind()
                    && !stored.is_removed()
                    && stored
                        .number()
                        .is_some_and(|stored| stored.same_as(number.as_str()))
            })
        {
            return Err(conflict("contracts_number_key"));
        }
        if changes.suggested_numbers.contains(&contract.id()) {
            let year = contract.registered_year();
            let highest = highest_sequence(
                &state.contracts,
                contract.company_id(),
                contract.kind(),
                year,
            );
            if ContractNumber::following(highest, year) != *number {
                return Err(conflict("contracts_number_sequence"));
            }
        }
    }
    for change in &changes.contracts {
        let contract = change.entity();
        if state.contracts.iter().any(|stored| {
            stored.id() != contract.id()
                && stored
                    .barter_purchase_ids()
                    .iter()
                    .any(|id| contract.barter_purchase_ids().contains(id))
        }) {
            return Err(conflict("barter_purchases_pkey"));
        }
    }
    for change in &changes.links {
        let link = change.entity();
        if state.links.iter().any(|stored| {
            stored.id() != link.id()
                && stored.sale_contract_id() == link.sale_contract_id()
                && stored.purchase_contract_id() == link.purchase_contract_id()
        }) {
            return Err(conflict("contract_links_pair_key"));
        }
    }
    for change in &changes.titles {
        let title = change.entity();
        if title.origin().id().is_some()
            && !matches!(title.origin(), TitleOrigin::MonthlyWithholding(_))
            && !title.is_removed()
            && !title.is_reversed()
            && state.titles.iter().any(|stored| {
                stored.id() != title.id()
                    && !stored.is_removed()
                    && !stored.is_reversed()
                    && stored.origin() == title.origin()
                    && !changes.titles.iter().any(|other| {
                        other.entity().id() == stored.id()
                            && (other.entity().is_removed() || other.entity().is_reversed())
                    })
            })
        {
            return Err(conflict("titles_origin_live_key"));
        }
    }
    for change in &changes.purchases {
        let removed = change.entity().withholdings().iter().any(|withholding| {
            state
                .withholding_taxes
                .iter()
                .any(|tax| tax.id() == withholding.tax_id() && tax.is_removed())
        });
        if removed {
            return Err(conflict("withholding_taxes"));
        }
    }
    for read in &changes.withholding_taxes_read {
        if !state.withholding_taxes.iter().any(|stored| stored == read) {
            return Err(conflict("withholding_taxes"));
        }
    }
    for change in &changes.withholding_taxes {
        let tax = change.entity();
        if tax.is_removed()
            && state.purchases.iter().any(|purchase| {
                purchase
                    .withholdings()
                    .iter()
                    .any(|withholding| withholding.tax_id() == tax.id())
            })
        {
            return Err(conflict("purchase_withholdings"));
        }
        if !tax.is_removed()
            && state.withholding_taxes.iter().any(|stored| {
                stored.id() != tax.id()
                    && stored.company_id() == tax.company_id()
                    && !stored.is_removed()
                    && stored.name() == tax.name()
            })
        {
            return Err(conflict("withholding_taxes_name_key"));
        }
    }
    for change in &changes.brokerages {
        let brokerage = change.entity();
        if brokerage.is_current()
            && state.brokerages.iter().any(|stored| {
                stored.id() != brokerage.id()
                    && stored.contract_id() == brokerage.contract_id()
                    && stored.is_current()
                    && !changes.brokerages.iter().any(|other| {
                        other.entity().id() == stored.id() && !other.entity().is_current()
                    })
            })
        {
            return Err(conflict("brokerages_current_key"));
        }
    }
    for deleted in &changes.deleted_commissions {
        if state.commissions.iter().any(|stored| {
            stored.id() == deleted.id() && stored.status() == CommissionStatus::Reversed
        }) {
            return Err(conflict("commissions_reversed_one_way"));
        }
    }
    for event in &changes.broker_debit_events {
        if state
            .broker_debit_events
            .iter()
            .any(|stored| (stored.proposal_id, stored.seq) == (event.proposal_id, event.seq))
        {
            return Err(conflict("broker_debit_events_seq_key"));
        }
    }
    for change in &changes.commissions {
        let commission = change.entity();
        let known = state
            .commission_reversals
            .iter()
            .chain(&changes.commission_reversals)
            .any(|reversal| reversal.commission_id() == commission.id());
        if (commission.status() == CommissionStatus::Reversed) != known {
            return Err(conflict("commissions_reversed_has_reversal"));
        }
        if commission.origin().id().is_some()
            && commission.status().is_active()
            && state.commissions.iter().any(|stored| {
                stored.id() != commission.id()
                    && stored.origin() == commission.origin()
                    && stored.status().is_active()
                    && !changes.commissions.iter().any(|other| {
                        other.entity().id() == stored.id() && !other.entity().status().is_active()
                    })
            })
        {
            return Err(conflict("commissions_origin_active_key"));
        }
    }
    for board_price in &changes.board_prices {
        if state.board_prices.iter().any(|stored| {
            stored.company_id() == board_price.company_id()
                && stored.product_id() == board_price.product_id()
                && stored.effective_at() == board_price.effective_at()
        }) {
            return Err(conflict("board_prices_effective_key"));
        }
    }
    Ok(())
}

fn check_salary_month(
    state: &mut State,
    guard: &SalaryMonthGuard,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    let changed = || RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string());
    if state.salary_month_conflicts > 0 {
        state.salary_month_conflicts -= 1;
        return Err(changed());
    }
    let registered = registered_salary_month(
        &state.employee_payments,
        guard.company_id,
        guard.employee_id,
        guard.reference_month,
    );
    let seen = SalaryMonthGuard::new(
        guard.company_id,
        guard.employee_id,
        guard.reference_month,
        &registered,
    );
    if seen != *guard {
        return Err(changed());
    }
    let paid = |payment_id: uuid::Uuid| {
        let origin = TitleOrigin::EmployeePayment(payment_id);
        state.titles.iter().any(|title| {
            title.origin() == origin
                && state.settlements.iter().any(|settlement| {
                    settlement.title_id() == title.id() && !settlement.is_removed()
                })
        })
    };
    let refused = (launches_salary(changes) && !seen.scheduled.is_empty())
        || changes.employee_payments.iter().any(|change| {
            matches!(change, Stored::Changed(payment) if payment.is_canceled() && paid(payment.id()))
        });
    if refused {
        return Err(changed());
    }
    Ok(())
}

fn check_advance_carry(state: &State, carry: &AdvanceCarryChange) -> Result<(), RepositoryError> {
    let registered = salary_history(
        &state.employee_payments,
        carry.company_id,
        carry.employee_id,
    )
    .registered;
    let payments: Vec<(uuid::Uuid, i64)> = registered
        .iter()
        .map(|payment| (payment.id(), payment.version()))
        .collect();
    let mut titles: Vec<(uuid::Uuid, i64)> = state
        .titles
        .iter()
        .filter(|title| {
            !title.is_removed()
                && !title.is_reversed()
                && registered.iter().any(|payment| {
                    payment.is_scheduled_salary()
                        && title.origin() == TitleOrigin::EmployeePayment(payment.id())
                })
        })
        .map(|title| (title.id(), title.version()))
        .collect();
    titles.sort();
    if payments != carry.payments || titles != carry.titles {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    Ok(())
}

fn check_repeating_lines(
    state: &State,
    guard: &RepeatingLinesGuard,
) -> Result<(), RepositoryError> {
    let stored = stored_lines(state, guard.company_id, guard.employee_id);
    let same_launches = guard.change.as_ref().is_none_or(|change| {
        let mut launched: Vec<uuid::Uuid> = state
            .employee_payments
            .iter()
            .filter(|payment| {
                payment.company_id() == guard.company_id
                    && payment.employee_id() == guard.employee_id
                    && payment.reference_month() >= change.first_month
                    && payment.is_scheduled_salary()
                    && !payment.is_canceled()
            })
            .map(|payment| payment.id())
            .collect();
        launched.sort();
        launched == change.launched
    });
    if stored.map(RepeatingSalaryLines::version) != guard.version || !same_launches {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    Ok(())
}

fn settled_salary_events(
    state: &State,
    changes: &Changes,
    settled: &[SettledPayable],
) -> Vec<EventEnvelope> {
    settled
        .iter()
        .filter_map(|payable| {
            let payment = state.employee_payments.iter().find(|payment| {
                payment.company_id() == payable.company_id
                    && payment.id() == payable.employee_payment_id
                    && payment.status() == EmployeePaymentStatus::Registered
            })?;
            let EmployeePaymentOrigin::ScheduledSalary(launch_id) = payment.origin() else {
                return None;
            };
            let settled_on = payable
                .settled_on
                .or_else(|| {
                    state
                        .settlements
                        .iter()
                        .filter(|settlement| {
                            settlement.title_id() == payable.title_id && !settlement.is_removed()
                        })
                        .map(|settlement| settlement.settled_on())
                        .max()
                })
                .unwrap_or_else(|| Utc::now().date_naive());
            Some(settled_event(changes, payable, launch_id, settled_on))
        })
        .collect()
}

#[async_trait]
impl UnitOfWork for FakeFinance {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if let Some((attempt, _)) = &changes.idempotency
            && super::write_idempotency_repository::stored(&state.write_idempotency, attempt)
                .is_some()
        {
            return Err(RepositoryError::Conflict(CLAIMED.to_string()));
        }
        if let Some(inbox) = &changes.inbox
            && state
                .inbox
                .contains(&(inbox.event_id, inbox.subscriber.to_string()))
        {
            return Ok(false);
        }
        changes.check_salary_month_disjoint()?;
        check_periods(&state, &changes)?;
        if changes
            .service
            .contracts
            .iter()
            .any(|change| matches!(change, Stored::New(_)))
        {
            let raced = std::mem::take(&mut state.service_contract_race);
            state.service_contracts.extend(raced);
        }
        if changes.grain_bought.is_some() {
            let raced = state.purchase_race.pop();
            state.purchases.extend(raced);
        }
        if let Some(guard) = &changes.repeating_lines {
            check_repeating_lines(&state, guard)?;
        }
        if let Some(carry) = &changes.advance_carry {
            check_advance_carry(&state, carry)?;
        }
        if let Some(guard) = &changes.salary_month {
            check_salary_month(&mut state, guard, &changes)?;
        }
        check(&state, &changes)?;
        check_shareholder(&state, &changes.shareholder)?;
        check_purged_marks(&state, &changes)?;
        check_credit_moves(&state, &changes)?;
        check_advances(&state, &changes)?;
        check_advance_moves(&state, &changes)?;
        check_company_withdrawals(&state, &changes)?;
        let (new_months, month_titles, guide_exits) = plan_months(&state, &changes)?;
        let writes = !changes.sharing_links.is_empty()
            || !changes.account_offers.is_empty()
            || !changes.intercompany_payments.is_empty()
            || !changes.intercompany_refunds.is_empty()
            || !changes.intercompany_settlements.is_empty()
            || !changes.withholding_taxes.is_empty()
            || !changes.producer_withholdings.is_empty()
            || !changes.cleared_producer_withholdings.is_empty()
            || !changes.monthly_withholdings.is_empty()
            || !changes.month_due_dates.is_empty()
            || !changes.quality_standards.is_empty()
            || !changes.contract_qualities.is_empty()
            || !changes.accounts.is_empty()
            || !changes.purged_accounts.is_empty()
            || !changes.cards.is_empty()
            || !changes.card_marks.is_empty()
            || !changes.paid_by_other.labels.is_empty()
            || !changes.transactions.is_empty()
            || !changes.categories.is_empty()
            || !changes.titles.is_empty()
            || !changes.purged_titles.is_empty()
            || !changes.settlements.is_empty()
            || !changes.offsets.is_empty()
            || !changes.board_prices.is_empty()
            || !changes.deleted_board_prices.is_empty()
            || changes.settings.is_some()
            || !changes.contracts.is_empty()
            || !changes.removed_partner_attachments.is_empty()
            || !changes.fixations.is_empty()
            || !changes.deleted_fixations.is_empty()
            || !changes.links.is_empty()
            || !changes.deleted_links.is_empty()
            || !changes.purchases.is_empty()
            || !changes.sales.is_empty()
            || !changes.company_withdrawals.is_empty()
            || !changes.withdrawals.is_empty()
            || !changes.input_purchases.is_empty()
            || !changes.undone_receipts.is_empty()
            || !changes.new_receipts.is_empty()
            || !changes.input_rest.is_empty()
            || !changes.employee_payments.is_empty()
            || !changes.freights.is_empty()
            || !changes.brokerages.is_empty()
            || !changes.deleted_brokerages.is_empty()
            || !changes.commissions.is_empty()
            || !changes.deleted_commissions.is_empty()
            || !changes.harvest_closings.is_empty()
            || !changes.partner_contracts.is_empty()
            || !changes.service.is_empty()
            || !changes.shareholder.reference_prices.is_empty()
            || !changes.shareholder.bill_marks.is_empty()
            || !changes.shareholder.farm_choices.is_empty()
            || !changes.events.is_empty();
        assert!(
            !writes || !changes.actions.is_empty(),
            "a commit that writes data must carry its ActionPerformed"
        );

        let settled = settled_payables(&changes);
        let derived = (!settled.is_empty()).then(|| changes.clone());

        let Changes {
            idempotency,
            periods: _,
            sharing_links,
            account_offers,
            offer_uses: _,
            intercompany_payments,
            intercompany_refunds,
            held_payments: _,
            intercompany_settlements,
            accounts,
            purged_accounts,
            closed_months_confirmed: _,
            cards,
            card_marks,
            credit: _,
            paid_by_other,
            transactions,
            statement_match: _,
            categories,
            titles,
            purged_titles,
            purged_title_links: _,
            purged_title_marks,
            settlements,
            refund_proofs: _,
            partner_credits,
            partner_credit_moves,
            contract_advances,
            contract_advance_moves,
            linked_entry,
            offsets,
            board_prices,
            deleted_board_prices,
            settings,
            contracts,
            tolerances,
            reopenings,
            contract_marks,
            tolerance_percents,
            suggested_numbers: _,
            touched_contracts,
            removed_partner_attachments,
            fixations,
            deleted_fixations,
            links,
            deleted_links,
            purchases,
            grain_bought: _,
            sales,
            company_withdrawals,
            unsettled_titles: _,
            withdrawals,
            input_purchases,
            undone_receipts,
            new_receipts,
            input_rest,
            employee_payments,
            freights,
            withholding_taxes,
            withholding_taxes_read: _,
            withholding_notices,
            producer_withholdings,
            cleared_producer_withholdings,
            monthly_withholdings: _,
            month_due_dates,
            recalculated_tax: _,
            brokerages,
            deleted_brokerages,
            commissions,
            deleted_commissions,
            commission_reversals,
            broker_debit_proposals,
            broker_debit_events,
            commission_marks,
            quality_standards,
            contract_qualities,
            harvest_closings,
            partner_contracts,
            suggested_partner_numbers: _,
            service,
            shareholder,
            forgotten_encontros,
            mut actions,
            events,
            inbox,
            salary_month: _,
            repeating_lines,
            advance_carry,
        } = changes;
        if let Some(change) = repeating_lines.and_then(|guard| guard.change) {
            let lines = change.lines.next_version();
            state.repeating_salary_lines.retain(|set| {
                (set.company_id(), set.employee_id()) != (lines.company_id(), lines.employee_id())
            });
            state.repeating_salary_lines.push(lines);
        }
        state.write_idempotency.extend(idempotency);

        state
            .shareholder_prices
            .extend(shareholder.reference_prices);
        for change in shareholder.farm_choices {
            state.shareholder_farms.retain(|(company_id, choice)| {
                (*company_id, choice.farm_company_id) != (change.company_id, change.farm_company_id)
            });
            if let Some(partner_id) = change.partner_id {
                state.shareholder_farms.push((
                    change.company_id,
                    FarmChoice {
                        farm_company_id: change.farm_company_id,
                        partner_id,
                        linked_by: change.linked_by,
                        linked_at: change.linked_at,
                    },
                ));
            }
        }
        for change in shareholder.bill_marks {
            match change {
                Stored::New(mark) => state.shareholder_marks.push(mark),
                Stored::Changed(mark) => {
                    if let Some(stored) = state
                        .shareholder_marks
                        .iter_mut()
                        .find(|stored| stored.id() == mark.id())
                    {
                        *stored = mark;
                    }
                }
            }
        }

        for change in &withholding_taxes {
            let tax = change.entity();
            if tax.is_removed() {
                state
                    .producer_withholdings
                    .retain(|setting| setting.tax_id() != tax.id());
            }
        }
        apply_plain!(state.withholding_taxes, withholding_taxes);
        state.withholding_notices.extend(withholding_notices);
        for setting in cleared_producer_withholdings
            .into_iter()
            .chain(producer_withholdings.iter().copied())
        {
            state.producer_withholdings.retain(|stored| {
                (stored.company_id(), stored.producer_id(), stored.tax_id())
                    != (
                        setting.company_id(),
                        setting.producer_id(),
                        setting.tax_id(),
                    )
            });
        }
        state.producer_withholdings.extend(producer_withholdings);
        state.monthly_withholdings.extend(new_months);
        for month in month_due_dates {
            if let Some(stored) = state.monthly_withholdings.iter_mut().find(|stored| {
                stored.id() == month.id() && stored.company_id() == month.company_id()
            }) {
                *stored = month;
            }
        }

        for change in sharing_links {
            let link = *change.entity();
            if let Some(removal) = link.removal() {
                for offer in state
                    .account_offers
                    .iter_mut()
                    .filter(|offer| offer.link_id() == link.id())
                {
                    offer.withdraw(removal.removed_by, removal.removed_at);
                }
            }
            state
                .sharing_links
                .retain(|stored| stored.id() != link.id());
            state.sharing_links.push(link);
        }
        for change in intercompany_payments {
            let payment = change.entity().clone();
            state
                .intercompany_payments
                .retain(|stored| stored.id() != payment.id());
            state.intercompany_payments.push(payment);
        }
        for change in intercompany_refunds {
            let refund = change.entity().clone();
            state
                .intercompany_refunds
                .retain(|stored| stored.id != refund.id);
            state.intercompany_refunds.push(refund);
        }
        for change in intercompany_settlements {
            let pair = change.entity().clone();
            state
                .intercompany_settlements
                .retain(|stored| stored.id != pair.id);
            state.intercompany_settlements.push(pair);
        }
        for change in account_offers {
            let offer = *change.entity();
            state
                .account_offers
                .retain(|stored| stored.id() != offer.id());
            state.account_offers.push(offer);
        }
        state.account_offers.retain(|offer| {
            !purged_accounts.iter().any(|purged| {
                purged.id() == offer.account_id()
                    && purged.company_id() == offer.account_company_id()
            })
        });
        apply_versioned!(state.accounts, accounts);
        state.accounts.retain(|stored| {
            !purged_accounts
                .iter()
                .any(|purged| purged.id() == stored.id())
        });
        apply_versioned!(state.cards, cards);
        for mark in card_marks {
            state
                .card_marks
                .retain(|stored| stored.transaction_id != mark.transaction_id);
            if mark.card_id.is_some() {
                state.card_marks.push(mark);
            }
        }
        apply_versioned!(state.person_card_labels, paid_by_other.labels);
        state.label_uses.extend(paid_by_other.used);
        apply_versioned!(state.transactions, transactions);
        apply_plain!(state.categories, categories);
        apply_versioned!(state.titles, titles);
        apply_versioned!(state.titles, month_titles);
        state.titles.retain(|stored| {
            !purged_titles
                .iter()
                .any(|purged| purged.id() == stored.id())
        });
        state
            .shareholder_marks
            .retain(|mark| !purged_title_marks.contains(&mark.id()));
        apply_plain!(state.offsets, offsets);
        apply_plain!(state.settlements, settlements);
        for (offset, taken) in guide_exits {
            state.offsets.push(offset);
            state.settlements.extend(taken);
        }
        state.partner_credits.extend(partner_credits);
        for change in partner_credit_moves {
            match change {
                Stored::New(entry) => state.partner_credit_moves.push(entry),
                Stored::Changed(entry) => {
                    if let Some(stored) = state
                        .partner_credit_moves
                        .iter_mut()
                        .find(|stored| stored.id == entry.id)
                    {
                        *stored = entry;
                    }
                }
            }
        }
        if let Some(entry) = linked_entry {
            for stored in &mut state.transactions {
                if stored.id() == entry.id() {
                    *stored = entry.clone().next_version();
                }
            }
        }
        for change in contract_advances {
            match change {
                Stored::New(advance) => state.contract_advances.push(advance),
                Stored::Changed(advance) => {
                    if let Some(stored) = state
                        .contract_advances
                        .iter_mut()
                        .find(|stored| stored.id == advance.id)
                    {
                        *stored = advance;
                    }
                }
            }
        }
        for change in contract_advance_moves {
            match change {
                Stored::New(entry) => state.contract_advance_moves.push(entry),
                Stored::Changed(entry) => {
                    if let Some(stored) = state
                        .contract_advance_moves
                        .iter_mut()
                        .find(|stored| stored.id == entry.id)
                    {
                        *stored = entry;
                    }
                }
            }
        }
        state.commission_marks.extend(commission_marks);
        state.board_prices.extend(board_prices);
        state.board_prices.retain(|stored| {
            !deleted_board_prices
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        if let Some(change) = settings {
            let company_id = change.after.company_id();
            let mut current = state
                .settings
                .iter()
                .find(|stored| stored.company_id() == company_id)
                .cloned()
                .unwrap_or_else(|| Settings::defaults(company_id));
            if change.before.withdrawal_markup_per_sack()
                != change.after.withdrawal_markup_per_sack()
            {
                current
                    .set_withdrawal_markup(change.after.withdrawal_markup_per_sack())
                    .unwrap();
            }
            if change.before.drying_cleaning_fee_per_sack()
                != change.after.drying_cleaning_fee_per_sack()
                && let Some(fee) = change.after.drying_cleaning_fee_per_sack()
            {
                current.set_drying_cleaning_fee(fee).unwrap();
            }
            if change.before.shareholder_ids() != change.after.shareholder_ids() {
                current.set_shareholders(change.after.shareholder_ids().to_vec());
            }
            if change.before.buyer_payment_business_days()
                != change.after.buyer_payment_business_days()
            {
                current
                    .set_buyer_payment_days(change.after.buyer_payment_business_days())
                    .unwrap();
            }
            if change.before.producer_payment_business_days()
                != change.after.producer_payment_business_days()
            {
                current
                    .set_producer_payment_days(change.after.producer_payment_business_days())
                    .unwrap();
            }
            if change.before.shortfall_charge_term_business_days()
                != change.after.shortfall_charge_term_business_days()
            {
                current
                    .set_shortfall_charge_term(change.after.shortfall_charge_term_business_days())
                    .unwrap();
            }
            if change.before.shareholder_withdrawals_fee_free()
                != change.after.shareholder_withdrawals_fee_free()
            {
                current.set_shareholder_withdrawals_fee_free(
                    change.after.shareholder_withdrawals_fee_free(),
                );
            }
            state
                .settings
                .retain(|stored| stored.company_id() != company_id);
            state.settings.push(current);
        }
        for change in contracts
            .iter()
            .filter(|change| !change.entity().is_removed())
        {
            if let Some(marks) = state.contract_marks.get_mut(&change.entity().id()) {
                marks.removal = None;
                marks.removal_seen = false;
            }
        }
        let people: Vec<(Uuid, Vec<Uuid>)> = state
            .contracts
            .iter()
            .map(|contract| (contract.id(), people_of(&state, contract)))
            .collect();
        apply_versioned!(state.contracts, contracts);
        for change in tolerance_percents {
            match change.hundredths {
                Some(value) => state.tolerance_percents.insert(change.contract_id, value),
                None => state.tolerance_percents.remove(&change.contract_id),
            };
        }
        for change in contract_marks {
            use crate::application::repositories::traits::contract_repository::RemovalNote;
            use crate::application::repositories::traits::unit_of_work::ContractMark;
            let marks = state.contract_marks.entry(change.contract_id).or_default();
            match change.mark {
                ContractMark::Removed { by, reason } => {
                    marks.removal = Some(RemovalNote {
                        by,
                        reason: Some(reason),
                    });
                }
                ContractMark::RemovalSeen => marks.removal_seen = true,
                ContractMark::OverSeen(grams) => marks.over_seen = grams,
                ContractMark::OutsideSeen(grams) => marks.outside_seen = grams,
            }
        }
        for reopening in reopenings {
            let changed = Stored::Changed(reopening.contract);
            apply_versioned!(state.contracts, [changed]);
        }
        for tolerance in tolerances {
            match tolerance.tolerated {
                Some(tolerated) => state.tolerances.insert(tolerance.contract_id, tolerated),
                None => state.tolerances.remove(&tolerance.contract_id),
            };
        }
        for touched in touched_contracts {
            if let Some(slot) = state
                .contracts
                .iter_mut()
                .find(|stored| stored.id() == touched.id())
            {
                *slot = slot.clone().next_version();
            }
        }
        for standard in quality_standards {
            state.quality_standards.retain(|stored| {
                (stored.company_id(), stored.product_id())
                    != (standard.company_id(), standard.product_id())
            });
            if !standard.is_removed() {
                state.quality_standards.push(standard);
            }
        }
        for quality in contract_qualities {
            state
                .contract_qualities
                .retain(|stored| stored.contract_id() != quality.contract_id());
            if !quality.items().is_empty() {
                state.contract_qualities.push(quality);
            }
        }
        state.fixations.extend(fixations);
        state.fixations.retain(|stored| {
            !deleted_fixations
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        apply_plain!(state.links, links);
        state.links.retain(|stored| {
            !deleted_links
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        apply_versioned!(state.purchases, purchases);
        apply_versioned!(state.sales, sales);
        let allocated: Vec<(uuid::Uuid, uuid::Uuid)> = state
            .sales
            .iter()
            .flat_map(|sale| {
                sale.allocations()
                    .active()
                    .iter()
                    .map(move |allocation| (allocation.id(), sale.id()))
            })
            .collect();
        state.allocation_sales.extend(allocated);
        for change in company_withdrawals {
            match change {
                Stored::New(row) => state.company_withdrawals.push(row),
                Stored::Changed(row) => {
                    if let Some(stored) = state
                        .company_withdrawals
                        .iter_mut()
                        .find(|stored| stored.id == row.id)
                    {
                        *stored = row;
                        stored.version += 1;
                    }
                }
            }
        }
        apply_versioned!(state.withdrawals, withdrawals);
        apply_versioned!(state.input_purchases, input_purchases);
        for new in new_receipts {
            let receipts = &mut state
                .input_deliveries
                .entry(new.input_purchase_id)
                .or_default()
                .receipts;
            receipts.push(new.receipt);
            receipts.sort_by_key(|receipt| (receipt.received_on, receipt.created_at, receipt.id));
        }
        for change in input_rest {
            match change {
                InputRestChange::Closed {
                    input_purchase_id,
                    closings,
                    ..
                } => state
                    .input_deliveries
                    .entry(input_purchase_id)
                    .or_default()
                    .closings
                    .extend(closings),
                InputRestChange::Reopened {
                    input_purchase_id,
                    closing_id,
                    reopened,
                    ..
                } => {
                    if let Some(closing) = state
                        .input_deliveries
                        .get_mut(&input_purchase_id)
                        .and_then(|deliveries| {
                            deliveries
                                .closings
                                .iter_mut()
                                .find(|closing| closing.id == closing_id)
                        })
                    {
                        closing.reopened = Some(reopened);
                    }
                }
            }
        }
        for undone in undone_receipts {
            if let Some(receipt) = state
                .input_deliveries
                .get_mut(&undone.input_purchase_id)
                .and_then(|deliveries| {
                    deliveries
                        .receipts
                        .iter_mut()
                        .find(|receipt| receipt.id == undone.id)
                })
            {
                receipt.undone = Some(InputUndo {
                    at: Utc::now(),
                    by: None,
                    reason: Some(undone.reason.to_string()),
                });
            }
        }
        apply_versioned!(state.employee_payments, employee_payments);
        for (salary_id, parts) in advance_carry.into_iter().flat_map(|carry| carry.parts) {
            for payment in &mut state.employee_payments {
                let part = parts.iter().find(|(id, _)| *id == payment.id());
                payment.replace_part(salary_id, part.map(|(_, amount)| *amount));
            }
        }
        apply_versioned!(state.freights, freights);
        apply_versioned!(state.harvest_closings, harvest_closings);
        apply_versioned!(state.partner_contracts, partner_contracts);
        apply_plain!(state.brokerages, brokerages);
        state.brokerages.retain(|stored| {
            !deleted_brokerages
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        for (id, before) in people {
            let stored = state.contracts.iter().find(|contract| contract.id() == id);
            let now = stored.map_or_else(Vec::new, |contract| people_of(&state, contract));
            let gone = before.into_iter().filter(|partner| !now.contains(partner));
            state
                .former_partners
                .extend(gone.map(|partner| (id, partner)));
        }
        apply_plain!(state.commissions, commissions);
        state.commissions.retain(|stored| {
            !deleted_commissions
                .iter()
                .any(|deleted| deleted.id() == stored.id())
        });
        state.commission_reversals.extend(commission_reversals);
        state.broker_debit_proposals.extend(broker_debit_proposals);
        state.broker_debit_events.extend(broker_debit_events);
        for removed in removed_partner_attachments {
            if let Some(stored) = state
                .partner_contract_attachments
                .iter_mut()
                .find(|stored| stored.id() == removed.id())
            {
                *stored = removed;
            }
        }
        apply_service(&mut state, service, &mut actions);
        let settled_events = match &derived {
            Some(derived) => settled_salary_events(&state, derived, &settled),
            None => Vec::new(),
        };
        if let Some((company_id, partner_id)) = forgotten_encontros {
            let credited: Vec<Option<Uuid>> = state
                .partner_credits
                .iter()
                .filter(|credit| credit.company_id == company_id && credit.partner_id == partner_id)
                .map(|credit| credit.settlement_id)
                .collect();
            let theirs: Vec<Uuid> = state
                .partner_credits
                .iter()
                .filter(|credit| credit.company_id == company_id && credit.partner_id == partner_id)
                .map(|credit| credit.id)
                .collect();
            let mut uses: Vec<Uuid> = Vec::new();
            for entry in &mut state.partner_credit_moves {
                if theirs.contains(&entry.credit_id)
                    && let Some(undone) = &mut entry.undone
                {
                    undone.reason =
                        Some(crate::enterprise::entities::offset::FORGOTTEN_REASON.to_string());
                    if let CreditMoveTarget::Use { offset_id } = entry.target {
                        uses.push(offset_id);
                    }
                }
            }
            let contracts: Vec<Uuid> = state
                .contracts
                .iter()
                .filter(|contract| {
                    contract.company_id() == company_id
                        && people_of(&state, contract).contains(&partner_id)
                })
                .map(|contract| contract.id())
                .collect();
            for row in state
                .company_withdrawals
                .iter_mut()
                .filter(|row| row.company_id == company_id)
            {
                if let Some(answer) = &mut row.answer
                    && answer.recipient_id == Some(partner_id)
                {
                    answer.reason =
                        crate::enterprise::entities::offset::FORGOTTEN_REASON.to_string();
                    row.version += 1;
                }
            }
            for advance in &mut state.contract_advances {
                if contracts.contains(&advance.contract_id) {
                    advance.notes = None;
                    if let Some(reversed) = &mut advance.reversed {
                        reversed.reason =
                            crate::enterprise::entities::offset::FORGOTTEN_REASON.to_string();
                    }
                }
            }
            let mut bought: Vec<Uuid> = Vec::new();
            for purchase in &mut state.input_purchases {
                if purchase.company_id() == company_id && purchase.supplier_id() == partner_id {
                    purchase.forget_undo_reason();
                    bought.push(purchase.id());
                }
            }
            for id in bought {
                if let Some(deliveries) = state.input_deliveries.get_mut(&id) {
                    deliveries.forget_reasons();
                }
            }
            state
                .former_partners
                .retain(|(id, former)| *former != partner_id || !contracts.contains(id));
            for id in contracts {
                if let Some(reason) = state
                    .contract_marks
                    .get_mut(&id)
                    .and_then(|marks| marks.removal.as_mut()?.reason.as_mut())
                {
                    *reason = crate::enterprise::entities::offset::FORGOTTEN_REASON.to_string();
                }
            }
            for settlement in &mut state.settlements {
                if credited.contains(&Some(settlement.id()))
                    || settlement.offset_id().is_some_and(|id| uses.contains(&id))
                {
                    settlement.forget_reversal_reason();
                }
            }
            let theirs: Vec<Uuid> = state
                .settlements
                .iter()
                .filter(|settlement| settlement.company_id() == company_id)
                .filter(|settlement| {
                    state.titles.iter().any(|title| {
                        title.id() == settlement.title_id()
                            && title.partner_id() == Some(partner_id)
                    })
                })
                .filter_map(|settlement| settlement.offset_id())
                .collect();
            for offset in state.offsets.iter_mut().filter(|offset| {
                theirs.contains(&offset.id())
                    && offset.purpose()
                        == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::Encontro
            }) {
                let forgotten =
                    || crate::enterprise::entities::offset::FORGOTTEN_REASON.to_string();
                let replaced = Offset::restore(OffsetRecord {
                    id: offset.id(),
                    company_id: offset.company_id(),
                    purpose: offset.purpose(),
                    contract_id: offset.contract_id(),
                    sale_id: offset.sale_id(),
                    amount: offset.amount(),
                    settled_on: offset.settled_on(),
                    created_at: offset.created_at(),
                    deleted_at: offset.deleted_at(),
                    reason: Some(forgotten()),
                    created_by: offset.created_by(),
                    reversed_by: offset.reversed_by(),
                    reversal_reason: offset.reversal_reason().map(|_| forgotten()),
                    intercompany_settlement_id: offset.intercompany_settlement_id(),
                    reason_code: offset.reason_code(),
                    purchase_id: offset.purchase_id(),
                });
                if let Ok(replaced) = replaced {
                    *offset = replaced;
                }
            }
        }
        state.actions.extend(actions);
        state.events.extend(events);
        state.events.extend(settled_events);
        if let Some(inbox) = inbox {
            state
                .inbox
                .insert((inbox.event_id, inbox.subscriber.to_string()));
        }
        state.commits += 1;
        Ok(true)
    }
}
