pub mod farm_debts;
pub mod farm_owners;
pub mod get_position;
pub mod list_farms;
pub mod list_positions;
pub mod register_bill_mark;
pub mod set_farm;
pub mod set_reference_price;
pub mod unmark_bill_mark;

#[cfg(test)]
mod farm_debts_tests;
#[cfg(test)]
pub(crate) mod fixtures;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::stock_directory::GrainBalance;
use crate::application::repositories::traits::shareholder_repository::{
    AdvanceLine, Lines, PaidBillLine, PartnerLines, PositionSnapshot, ReturnLine,
    TITLE_HAS_SHAREHOLDER_MARK, TitleLine,
};
use crate::application::repositories::traits::unit_of_work::{
    Changes, TITLE_HAS_CARD_HISTORY, TITLE_HAS_OFFSET_HISTORY,
};
use crate::application::usecases::{Ports, Repositories, rule};
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::shareholder_position::{
    checked_total, debt_grams, net, reference_value, to_cents,
};

pub const LINE_LIMIT: usize = 500;
pub const READ: &str = "shareholder_account:read";
pub const POST: &str = "shareholder_account:post";

pub const NOT_A_SHAREHOLDER: &str = "Só sócios cadastrados nas configurações têm conta corrente.";

pub fn title_has_mark() -> UseCaseError {
    rule("title_has_shareholder_mark", TITLE_HAS_MARK)
}

/// ADR 0042 D8.5: a title purged on its own. A live mark refuses it; each unmarked mark is
/// audited and named in `changes`, so the commit deletes exactly those with the title.
pub async fn audit_purged_marks(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let marks = repositories
        .shareholders
        .marks_of_title(actor.company_id(), title.id())
        .await?;
    if marks.iter().any(ShareholderBillMark::is_live) {
        return Err(title_has_mark());
    }
    for mark in marks {
        changes.purged_title_marks.push(mark.id());
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.shareholder_bill_mark.purge",
                "shareholder_bill_mark",
                mark.id(),
            )
            .before(mark_json(&mark, title.description()))
            .personal_fields(MARK_PERSONAL_FIELDS)
            .subject_ids([mark.partner_id()])
            .read_permission(READ),
        );
    }
    Ok(())
}

/// A purge's commit refused because a mark became live meanwhile answers the same 422.
pub fn purge_refusal(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(name) if name == TITLE_HAS_SHAREHOLDER_MARK => title_has_mark(),
        RepositoryError::Conflict(name) if name == TITLE_HAS_OFFSET_HISTORY => {
            crate::application::usecases::title::purge::title_has_offset_history()
        }
        RepositoryError::Conflict(name) if name == TITLE_HAS_CARD_HISTORY => {
            crate::application::usecases::title::purge::title_has_card_history()
        }
        other => other.into(),
    }
}

pub fn not_a_shareholder() -> UseCaseError {
    rule("not_a_shareholder", NOT_A_SHAREHOLDER)
}

pub fn require_read(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(READ)
}

pub fn require_mark(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.require(READ)?;
    actor.require(POST)?;
    actor.require("title:read")?;
    actor.caller().require_user()
}

pub async fn is_current_shareholder(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<bool, UseCaseError> {
    let settings = repositories.settings.get(company_id).await?;
    if !settings.shareholder_ids().contains(&partner_id) {
        return Ok(false);
    }
    ports.partners.exists(company_id, partner_id).await
}

pub fn price_json(price: &ShareholderReferencePrice) -> Value {
    json!({
        "id": price.id(),
        "partner_id": price.partner_id(),
        "product_id": price.product_id(),
        "price_per_sack": price.price_per_sack(),
        "created_by": price.created_by(),
        "created_at": price.created_at(),
    })
}

pub const PRICE_PERSONAL_FIELDS: [&str; 2] = ["/price_per_sack", "/partner_id"];
pub const MARK_PERSONAL_FIELDS: [&str; 3] = ["/partner_id", "/description", "/unmark_reason"];
pub const TITLE_HAS_MARK: &str = "Esta conta está marcada como paga em nome de um sócio. Desmarque antes de excluir definitivamente.";

pub fn mark_json(mark: &ShareholderBillMark, title_description: &str) -> Value {
    let unmarking = mark.unmarking();
    json!({
        "id": mark.id(),
        "title_id": mark.title_id(),
        "description": title_description,
        "partner_id": mark.partner_id(),
        "marked_by": mark.marked_by(),
        "marked_at": mark.marked_at(),
        "unmarked_by": unmarking.map(|unmarking| unmarking.by),
        "unmarked_at": unmarking.map(|unmarking| unmarking.at),
        "unmark_reason": unmarking.map(|unmarking| unmarking.reason.as_str()),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section<T> {
    pub total: i64,
    pub truncated: bool,
    pub items: Vec<T>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencePriceView {
    pub price_per_sack: i64,
    pub set_by_name: Option<String>,
    pub set_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainDebt {
    pub product_id: Uuid,
    pub product_name: Option<String>,
    pub harvest_id: Option<Uuid>,
    pub harvest_name: Option<String>,
    pub quantity_grams: i64,
    pub reference_price: Option<ReferencePriceView>,
    pub reference_value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidBill {
    pub line: PaidBillLine,
    pub paid_amount: i64,
    pub payee_name: Option<String>,
    pub marked_by_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub company_owes: i64,
    pub shareholder_owes: i64,
    pub grain_value: i64,
    pub net: i64,
    pub grain_value_missing: bool,
}

struct ValuedDebt {
    balance: GrainBalance,
    quantity_grams: i64,
    price: Option<ShareholderReferencePrice>,
    value: Option<i64>,
}

fn valued_debts(
    snapshot: &PositionSnapshot,
    partner_id: Uuid,
    balances: &[GrainBalance],
) -> Result<Vec<ValuedDebt>, UseCaseError> {
    balances
        .iter()
        .filter(|balance| balance.owner_id == Some(partner_id) && balance.quantity < 0)
        .map(|balance| {
            let quantity_grams = debt_grams(balance.quantity)?;
            let price = snapshot.price_of(partner_id, balance.product_id).cloned();
            let value = price
                .as_ref()
                .map(|price| reference_value(quantity_grams, price.price_per_sack()))
                .transpose()?;
            Ok(ValuedDebt {
                balance: balance.clone(),
                quantity_grams,
                price,
                value,
            })
        })
        .collect()
}

fn totals_of(lines: &PartnerLines, debts: &[ValuedDebt]) -> Result<Totals, UseCaseError> {
    let grain_value = checked_total(debts.iter().filter_map(|debt| debt.value.map(i128::from)))?;
    let company_owes = checked_total([lines.open_payables.total, lines.returns_to_him.total])?;
    let shareholder_owes = checked_total([
        lines.paid_bills.total,
        lines.open_receivables.total,
        lines.advances.total,
        lines.returns_from_him.total,
        i128::from(grain_value),
    ])?;
    Ok(Totals {
        company_owes,
        shareholder_owes,
        grain_value,
        net: net(company_owes, shareholder_owes)?,
        grain_value_missing: debts.iter().any(|debt| debt.price.is_none()),
    })
}

pub fn totals(
    snapshot: &PositionSnapshot,
    partner_id: Uuid,
    balances: &[GrainBalance],
) -> Result<Totals, UseCaseError> {
    let debts = valued_debts(snapshot, partner_id, balances)?;
    totals_of(&snapshot.lines_of(partner_id), &debts)
}

fn section<T>(lines: Lines<T>) -> Result<Section<T>, UseCaseError> {
    let truncated = lines.truncated();
    Ok(Section {
        total: to_cents(lines.total)?,
        truncated,
        items: lines.items,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionPurchase {
    pub purchase_id: Uuid,
    pub occurred_on: chrono::NaiveDate,
    pub gross_value: i64,
    pub withheld: i64,
    pub net_value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionTitleLine {
    pub title_id: Uuid,
    pub description: String,
    pub origin: crate::enterprise::value_objects::title_origin::TitleOriginKind,
    pub category_name: Option<String>,
    pub next_due_on: Option<chrono::NaiveDate>,
    pub amount: i64,
    pub settled_amount: i64,
    pub encontro_amount: i64,
    pub reversed_amount: i64,
    pub open_amount: i64,
    pub purchase: Option<PositionPurchase>,
}

fn title_line(line: TitleLine) -> Result<PositionTitleLine, UseCaseError> {
    let purchase = line
        .purchase
        .map(|purchase| {
            Ok::<_, UseCaseError>(PositionPurchase {
                purchase_id: purchase.purchase_id,
                occurred_on: purchase.occurred_on,
                gross_value: to_cents(purchase.gross_value)?,
                withheld: to_cents(purchase.withheld)?,
                net_value: to_cents(purchase.gross_value - purchase.withheld)?,
            })
        })
        .transpose()?;
    Ok(PositionTitleLine {
        title_id: line.title_id,
        description: line.description,
        origin: line.origin,
        category_name: line.category_name,
        next_due_on: line.next_due_on,
        amount: to_cents(line.amount)?,
        settled_amount: to_cents(line.settled_amount)?,
        encontro_amount: to_cents(line.encontro_amount)?,
        reversed_amount: to_cents(line.reversed_amount)?,
        open_amount: to_cents(line.open_amount)?,
        purchase,
    })
}

/// What was advanced to the sócio on a purchase contract and is still to be deducted or returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionAdvance {
    pub contract_id: Option<Uuid>,
    pub contract_number: Option<String>,
    pub closed: bool,
    pub balance: i64,
}

fn advance_section(lines: Lines<AdvanceLine>) -> Result<Section<PositionAdvance>, UseCaseError> {
    let section = section(lines)?;
    Ok(Section {
        total: section.total,
        truncated: section.truncated,
        items: section
            .items
            .into_iter()
            .map(|line| {
                Ok(PositionAdvance {
                    contract_id: line.contract_id,
                    contract_number: line.contract_number,
                    closed: line.closed,
                    balance: to_cents(line.balance)?,
                })
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?,
    })
}

/// The money paid on a bill of an undone operation, to be returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionReturn {
    pub title_id: Uuid,
    pub description: String,
    pub last_settled_on: chrono::NaiveDate,
    pub amount: i64,
}

fn return_section(lines: Lines<ReturnLine>) -> Result<Section<PositionReturn>, UseCaseError> {
    let section = section(lines)?;
    Ok(Section {
        total: section.total,
        truncated: section.truncated,
        items: section
            .items
            .into_iter()
            .map(|line| {
                Ok(PositionReturn {
                    title_id: line.title_id,
                    description: line.description,
                    last_settled_on: line.last_settled_on,
                    amount: to_cents(line.amount)?,
                })
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?,
    })
}

fn title_section(lines: Lines<TitleLine>) -> Result<Section<PositionTitleLine>, UseCaseError> {
    let section = section(lines)?;
    Ok(Section {
        total: section.total,
        truncated: section.truncated,
        items: section
            .items
            .into_iter()
            .map(title_line)
            .collect::<Result<Vec<_>, _>>()?,
    })
}

fn last_when_missing<T: Ord>(value: Option<T>) -> (bool, Option<T>) {
    (value.is_none(), value)
}

type GrainOrder<'a> = (
    (bool, Option<&'a str>),
    Uuid,
    bool,
    (bool, Option<&'a str>),
    Option<Uuid>,
);

fn grain_order(debt: &GrainDebt) -> GrainOrder<'_> {
    (
        last_when_missing(debt.product_name.as_deref()),
        debt.product_id,
        debt.harvest_id.is_none(),
        last_when_missing(debt.harvest_name.as_deref()),
        debt.harvest_id,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionDetail {
    pub open_payables: Section<PositionTitleLine>,
    pub paid_bills: Section<PaidBill>,
    pub open_receivables: Section<PositionTitleLine>,
    pub advances: Section<PositionAdvance>,
    pub returns_to_him: Section<PositionReturn>,
    pub returns_from_him: Section<PositionReturn>,
    pub grain_debts: Section<GrainDebt>,
    pub totals: Totals,
}

pub struct Names {
    pub products: HashMap<Uuid, String>,
    pub harvests: HashMap<Uuid, String>,
    pub members: HashMap<Uuid, String>,
    pub partners: HashMap<Uuid, String>,
}

pub async fn load_names(
    ports: &Ports,
    company_id: Uuid,
    lines: &PartnerLines,
    snapshot: &PositionSnapshot,
    balances: &[GrainBalance],
) -> Result<Names, UseCaseError> {
    let mut product_ids: Vec<Uuid> = balances.iter().map(|balance| balance.product_id).collect();
    product_ids.sort();
    product_ids.dedup();
    let mut harvest_ids: Vec<Uuid> = balances
        .iter()
        .filter_map(|balance| balance.harvest_id)
        .collect();
    harvest_ids.sort();
    harvest_ids.dedup();
    let mut member_ids: Vec<Uuid> = lines
        .paid_bills
        .items
        .iter()
        .map(|bill| bill.marked_by)
        .chain(
            snapshot
                .prices
                .iter()
                .map(ShareholderReferencePrice::created_by),
        )
        .collect();
    member_ids.sort();
    member_ids.dedup();
    let mut payee_ids: Vec<Uuid> = lines
        .paid_bills
        .items
        .iter()
        .filter_map(|bill| bill.payee_id)
        .collect();
    payee_ids.sort();
    payee_ids.dedup();
    let products = if product_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .products
            .find(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product.name))
            .collect()
    };
    let harvests = if harvest_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .harvests
            .find(company_id, &harvest_ids)
            .await?
            .into_iter()
            .map(|harvest| (harvest.id, harvest.name))
            .collect()
    };
    let members = if member_ids.is_empty() {
        HashMap::new()
    } else {
        ports.members.names(company_id, &member_ids).await?
    };
    let partners = if payee_ids.is_empty() {
        HashMap::new()
    } else {
        ports.partners.names(company_id, &payee_ids).await?
    };
    Ok(Names {
        products,
        harvests,
        members,
        partners,
    })
}

pub fn detail(
    snapshot: &PositionSnapshot,
    partner_id: Uuid,
    balances: &[GrainBalance],
    names: &Names,
) -> Result<PositionDetail, UseCaseError> {
    let lines = snapshot.lines_of(partner_id);
    let debts = valued_debts(snapshot, partner_id, balances)?;
    let totals = totals_of(&lines, &debts)?;
    let mut grain: Vec<GrainDebt> = debts
        .into_iter()
        .map(|debt| GrainDebt {
            product_id: debt.balance.product_id,
            product_name: names.products.get(&debt.balance.product_id).cloned(),
            harvest_id: debt.balance.harvest_id,
            harvest_name: debt
                .balance
                .harvest_id
                .and_then(|id| names.harvests.get(&id).cloned()),
            quantity_grams: debt.quantity_grams,
            reference_price: debt.price.as_ref().map(|price| ReferencePriceView {
                price_per_sack: price.price_per_sack(),
                set_by_name: names.members.get(&price.created_by()).cloned(),
                set_at: price.created_at(),
            }),
            reference_value: debt.value,
        })
        .collect();
    grain.sort_by(|one, other| grain_order(one).cmp(&grain_order(other)));
    let grain_truncated = grain.len() > LINE_LIMIT;
    grain.truncate(LINE_LIMIT);
    let bills = section(lines.paid_bills)?;
    let paid_bills = Section {
        total: bills.total,
        truncated: bills.truncated,
        items: bills
            .items
            .into_iter()
            .map(|line| {
                Ok(PaidBill {
                    paid_amount: to_cents(line.paid_amount)?,
                    payee_name: line
                        .payee_id
                        .and_then(|id| names.partners.get(&id).cloned()),
                    marked_by_name: names.members.get(&line.marked_by).cloned(),
                    line,
                })
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?,
    };
    Ok(PositionDetail {
        open_payables: title_section(lines.open_payables)?,
        paid_bills,
        open_receivables: title_section(lines.open_receivables)?,
        advances: advance_section(lines.advances)?,
        returns_to_him: return_section(lines.returns_to_him)?,
        returns_from_him: return_section(lines.returns_from_him)?,
        grain_debts: Section {
            total: totals.grain_value,
            truncated: grain_truncated,
            items: grain,
        },
        totals,
    })
}
