use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::{
    Actor, Detailed, DetailedStatus, DomainError, ErrorOverContract, UseCaseError,
};
use uuid::Uuid;

use super::lousa::{in_effect, price_load};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::barter::offset_sale;
use crate::application::usecases::brokerage::{
    Book, bill_months, load_of, move_deliveries, settle_books,
};
use crate::application::usecases::commercial::{
    FixationPool, GeneratedTitle, allocation_commission_origins, allocation_title_origins,
    describe, generated, sale_contract_fit, sale_title_origins,
};
use crate::application::usecases::not_charged::origin_guard::settled_refusal;
use crate::application::usecases::period_lock::{due_months, refuse_closed};
use crate::application::usecases::reversal::{asked_by, number_reissue, reverse_title};
use crate::application::usecases::{Ports, Repositories, product_name, system_category};
use crate::enterprise::entities::commission::Delivery;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::{RemainderPricing, Sale};
use crate::enterprise::entities::title::{InstallmentDraft, Title, title_has_settlements};
use crate::enterprise::value_objects::allocation::{Allocation, AllocationChange, AllocationLine};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const MAX_LINES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRequest {
    pub contract_id: Uuid,
    pub quantity: i64,
}

pub struct Target<'a> {
    pub lines: &'a [LineRequest],
    pub remainder: RemainderPricing,
    pub confirm_over_contract: bool,
    /// The remainder receivable's typed due date; without it, the one of the receivable it replaces
    /// or, with none, the company's term for buyers.
    pub due_on: Option<NaiveDate>,
    pub paths: bool,
    pub change: AllocationChange,
}

pub struct Reallocated {
    pub sale: Sale,
    pub changes: Changes,
    pub books: Vec<Book>,
    pub contracts: Vec<Contract>,
    pub created_title_ids: Vec<Uuid>,
    pub reversed_title_ids: Vec<Uuid>,
    /// When the remainder's new receivable is due.
    pub remainder_due_on: Option<NaiveDate>,
    /// The fixations' receivables the ended allocations' items were on.
    pub fixation_title_ids: Vec<Uuid>,
    /// One of them has a settlement or an offset other than a reversal.
    pub fixation_received: bool,
    pub over_contract: Vec<ErrorOverContract>,
}

struct Part {
    contract_id: Option<Uuid>,
    field: Option<String>,
}

const NO_PART: Part = Part {
    contract_id: None,
    field: None,
};

struct Lines {
    merged: Vec<AllocationLine>,
    first_index: HashMap<Uuid, usize>,
    paths: bool,
}

impl Lines {
    fn new(lines: &[LineRequest], paths: bool) -> Result<Self, UseCaseError> {
        let mut merged: Vec<AllocationLine> = Vec::new();
        let mut first_index = HashMap::new();
        for (index, line) in lines.iter().enumerate() {
            if line.quantity <= 0 {
                return Err(at(
                    paths.then(|| format!("allocations[{index}].quantity")),
                    DomainError::Invalid {
                        field: "allocations",
                        message: "Informe uma quantidade maior que zero.".to_string(),
                    },
                ));
            }
            if first_index.contains_key(&line.contract_id) {
                let message =
                    "Este contrato já está em outra linha. Junte as quantidades numa linha só.";
                if !paths {
                    return Err(DomainError::Invalid {
                        field: "allocations",
                        message: message.to_string(),
                    }
                    .into());
                }
                return Err(refusal("invalid", message)
                    .with_field(format!("allocations[{index}].contract_id"))
                    .with_contract(line.contract_id)
                    .into());
            }
            first_index.insert(line.contract_id, index);
            merged.push(AllocationLine {
                target_id: line.contract_id,
                quantity: line.quantity,
            });
        }
        Ok(Self {
            merged,
            first_index,
            paths,
        })
    }

    fn field(&self, contract_id: Uuid, name: &str) -> Option<String> {
        if !self.paths {
            return None;
        }
        self.first_index
            .get(&contract_id)
            .map(|index| format!("allocations[{index}].{name}"))
    }
}

fn refusal(code: &'static str, message: impl Into<String>) -> Detailed {
    Detailed::new(DetailedStatus::UnprocessableEntity, code, message)
}

fn at(field: Option<String>, error: DomainError) -> UseCaseError {
    let Some(field) = field else {
        return error.into();
    };
    let (code, message) = match error {
        DomainError::Invalid { message, .. } => ("invalid", message),
        DomainError::Rule { code, message } => (code, message),
    };
    refusal(code, message).with_field(field).into()
}

fn settled(part: &Part, title_id: Option<Uuid>) -> UseCaseError {
    let DomainError::Rule { code, message } = title_has_settlements() else {
        return title_has_settlements().into();
    };
    Detailed {
        field: part.field.clone(),
        title_id,
        contract_id: part.contract_id,
        ..refusal(code, message)
    }
    .into()
}

pub fn grams_text(grams: i64) -> String {
    let whole = grams / 1_000;
    let fraction = grams % 1_000;
    let mut digits = whole.to_string();
    let mut grouped = String::new();
    while digits.len() > 3 {
        let tail = digits.split_off(digits.len() - 3);
        grouped = format!(".{tail}{grouped}");
    }
    let mut text = format!("{digits}{grouped}");
    if fraction > 0 {
        let decimals = format!("{fraction:03}");
        text.push(',');
        text.push_str(decimals.trim_end_matches('0'));
    }
    text
}

pub fn sacks_text(grams: i64) -> String {
    let hundredths = (i128::from(grams) * 100 + 30_000) / 60_000;
    let whole = hundredths / 100;
    let mut digits = whole.to_string();
    let mut grouped = String::new();
    while digits.len() > 3 {
        let tail = digits.split_off(digits.len() - 3);
        grouped = format!(".{tail}{grouped}");
    }
    format!("{digits}{grouped},{:02}", hundredths % 100)
}

pub fn over_contract_message(over: &[ErrorOverContract]) -> String {
    let part = |entry: &ErrorOverContract| {
        format!(
            "{} em {} kg ({} sc)",
            entry.number,
            grams_text(entry.excess),
            sacks_text(entry.excess)
        )
    };
    match over {
        [one] => format!(
            "Esta alocação passa a quantidade do contrato {}. Confirme para lançar assim.",
            part(one)
        ),
        many => format!(
            "Estas alocações passam a quantidade dos contratos {}. Confirme para lançar assim.",
            many.iter().map(part).collect::<Vec<_>>().join("; ")
        ),
    }
}

/// The excesses as the audit records them.
pub fn over_contract_json(over: &[ErrorOverContract]) -> Vec<Value> {
    over.iter()
        .map(|entry| {
            json!({
                "contract_id": entry.contract_id,
                "number": entry.number,
                "excess": entry.excess,
            })
        })
        .collect()
}

fn number_of(contract: &Contract) -> String {
    contract.number().map_or_else(
        || "sem número".to_string(),
        |number| number.as_str().to_string(),
    )
}

/// No rule says yet how a part of a load behaves on a contract by value: only the whole load goes.
fn part_by_value(contract: &Contract) -> DomainError {
    DomainError::Rule {
        code: "contract_by_value_part",
        message: format!(
            "O contrato {} é por valor e só recebe a carga inteira. Para dividir esta carga, use contratos por quantidade.",
            number_of(contract)
        ),
    }
}

fn sale_description(product: Option<&str>, sale: &Sale, contract: Option<&Contract>) -> String {
    let description = describe("Venda", product, sale.sold_on());
    match contract.and_then(Contract::number) {
        Some(number) => format!("{description} · contrato {}", number.as_str()),
        None => description,
    }
}

/// The refusal of a member without `contract:read`: which contracts, as the sale's answer shows
/// them, and never by how much, which would tell what each one still lacks.
fn over_contract_without_excess(over: &[ErrorOverContract]) -> String {
    match over {
        [one] => format!(
            "Esta alocação passa a quantidade do contrato {}. Confirme para lançar assim.",
            one.number
        ),
        many => format!(
            "Estas alocações passam a quantidade dos contratos {}. Confirme para lançar assim.",
            many.iter()
                .map(|entry| entry.number.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ),
    }
}

pub async fn reallocate(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    stored: &Sale,
    mut sale: Sale,
    target: Target<'_>,
) -> Result<Option<Reallocated>, UseCaseError> {
    let company_id = actor.company_id();
    let lines = Lines::new(target.lines, target.paths)?;
    let mut ids: Vec<Uuid> = lines
        .merged
        .iter()
        .map(|line| line.target_id)
        .chain(stored.allocated_contract_ids())
        .collect();
    ids.sort();
    ids.dedup();
    let contracts: BTreeMap<Uuid, Contract> = if ids.is_empty() {
        BTreeMap::new()
    } else {
        repositories
            .contracts
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|contract| (contract.id(), contract))
            .collect()
    };
    for line in &lines.merged {
        let contract = contracts
            .get(&line.target_id)
            .filter(|contract| contract.deleted_at().is_none())
            .ok_or(UseCaseError::NotFound("contract"))?;
        let kept = stored
            .allocation_of(line.target_id)
            .is_some_and(|allocation| allocation.quantity() == line.quantity);
        sale_contract_fit(&sale, contract, !kept)
            .map_err(|error| at(lines.field(line.target_id, "contract_id"), error))?;
        if contract.quantity().is_none() && line.quantity != sale.quantity() {
            return Err(at(
                lines.field(line.target_id, "quantity"),
                part_by_value(contract),
            ));
        }
    }
    let prices: HashMap<Uuid, Option<i64>> = lines
        .merged
        .iter()
        .filter_map(|line| contracts.get(&line.target_id))
        .map(|contract| (contract.id(), contract.pricing().price_per_sack()))
        .collect();
    let buyer_changed = stored.buyer_id() != sale.buyer_id();
    let renew = if buyer_changed {
        with_receivable(repositories, stored).await?
    } else {
        Vec::new()
    };
    let diff = sale.reallocate(
        &lines.merged,
        &prices,
        target.remainder,
        AllocationChange {
            renew,
            ..target.change
        },
    )?;
    if sale == *stored {
        return Ok(None);
    }
    let month = PeriodTouch::month(company_id, stored.sold_on());
    refuse_closed(repositories, &[month]).await?;
    let cause = asked_by(
        actor,
        if buyer_changed {
            ReversalReason::BuyerChanged
        } else {
            ReversalReason::AllocationEnded
        },
    );
    for allocation in &diff.created {
        if let Some(contract) = contracts
            .get(&allocation.target_id())
            .filter(|contract| contract.pricing() == Pricing::BoardPrice)
            && let Some(lousa) = in_effect(repositories, &sale).await?
        {
            price_load(&mut sale, contract, &lousa, actor.user_id())?;
        }
    }

    let over_contract = check_over_contract(
        repositories,
        actor,
        stored,
        &diff.created,
        &contracts,
        &lines,
        target.confirm_over_contract,
    )
    .await?;

    let whole_before = stored.whole_allocation().map(Allocation::id);
    let remainder_changed = !stored.remainder_items().eq(sale.remainder_items());
    let part_of = |allocation: &Allocation| Part {
        contract_id: Some(allocation.target_id()),
        field: lines
            .field(allocation.target_id(), "quantity")
            .or_else(|| lines.paths.then(|| "allocations".to_string())),
    };
    let remainder_part = || Part {
        contract_id: None,
        field: lines.paths.then(|| "remainder_price_per_sack".to_string()),
    };

    let mut dropped: Vec<(TitleOrigin, Part)> = Vec::new();
    let mut ended_origins: Vec<(CommissionOrigin, Part)> = Vec::new();
    for allocation in &diff.ended {
        for origin in allocation_title_origins(stored, allocation.id()) {
            dropped.push((origin, part_of(allocation)));
        }
        for origin in allocation_commission_origins(stored, allocation.id()) {
            ended_origins.push((origin, part_of(allocation)));
        }
    }
    if whole_before.is_none() && (remainder_changed || buyer_changed) {
        dropped.push((TitleOrigin::Sale(stored.id()), remainder_part()));
    }

    let mut changes = Changes::default();
    changes.periods.push(month);
    changes
        .touched_contracts
        .extend(contracts.values().cloned());
    let mut reversed_title_ids = Vec::new();
    let mut kept_due_on = None;
    let mut due = Vec::new();
    if !dropped.is_empty() {
        let origins: Vec<TitleOrigin> = dropped.iter().map(|(origin, _)| *origin).collect();
        let mut titles = repositories.titles.by_origins(company_id, &origins).await?;
        titles.sort_by_key(Title::id);
        if let Some(title) = titles.iter().find(|title| title.has_settlements()) {
            let part = dropped
                .iter()
                .find(|(origin, _)| *origin == title.origin())
                .map_or(&NO_PART, |(_, part)| part);
            return Err(settled_refusal(
                repositories,
                company_id,
                &[title.id()],
                settled(part, Some(title.id())),
            )
            .await);
        }
        kept_due_on = replaced_due_on(&sale, &dropped, &titles);
        due.extend(titles.iter().flat_map(due_months));
        for title in titles {
            reversed_title_ids.push(title.id());
            let reason = if title.origin() == TitleOrigin::Sale(stored.id())
                && whole_before.is_none()
                && !buyer_changed
            {
                cause.because(ReversalReason::RemainderRepriced)
            } else {
                cause
            };
            reverse_title(title, reason, Some(stored.id()), None, &mut changes)?;
        }
    }

    let name = product_name(ports, company_id, sale.product_id()).await?;
    let category = system_category(repositories, actor, SystemCategory::GrainSale).await?;
    let mut pools: BTreeMap<Uuid, FixationPool> = BTreeMap::new();
    for allocation in &diff.ended {
        if stored
            .allocation_items(allocation.id())
            .all(|item| item.fixation_id().is_none())
        {
            continue;
        }
        let pool = pool_of(
            &mut pools,
            repositories,
            &contracts,
            allocation.target_id(),
            &name,
            category.id(),
        )
        .await?;
        pool.release(stored.allocation_items(allocation.id()), stored, cause);
    }
    for allocation in &diff.created {
        if !contracts
            .get(&allocation.target_id())
            .is_some_and(|contract| contract.pricing().is_to_be_fixed())
        {
            continue;
        }
        let pool = pool_of(
            &mut pools,
            repositories,
            &contracts,
            allocation.target_id(),
            &name,
            category.id(),
        )
        .await?;
        pool.allocate(&mut sale)?;
    }
    let mut fixation_title_ids = Vec::new();
    let mut fixation_received = false;
    for (contract_id, pool) in &mut pools {
        for (title_id, received) in pool.released_titles() {
            fixation_title_ids.push(title_id);
            fixation_received |= received;
        }
        if let Some(title_id) = pool.blocking_title() {
            let part = Part {
                contract_id: Some(*contract_id),
                field: lines
                    .field(*contract_id, "quantity")
                    .or_else(|| lines.paths.then(|| "allocations".to_string())),
            };
            return Err(settled_refusal(
                repositories,
                company_id,
                &[title_id],
                settled(&part, Some(title_id)),
            )
            .await);
        }
        pool.finish()?;
        due.extend_from_slice(pool.due_months());
    }

    let earned: Vec<(Contract, Delivery)> = diff
        .created
        .iter()
        .filter_map(|allocation| {
            contracts.get(&allocation.target_id()).map(|contract| {
                (
                    contract.clone(),
                    Delivery {
                        origin: CommissionOrigin::SaleAllocation(allocation.id()),
                        date: sale.sold_on(),
                        quantity: allocation.quantity(),
                        gross: sale.allocation_value(allocation.id()),
                        alternate: None,
                        withheld: 0,
                        load: load_of(&sale),
                    },
                )
            })
        })
        .collect();
    let origins: Vec<CommissionOrigin> = ended_origins.iter().map(|(origin, _)| *origin).collect();
    let mut books =
        move_deliveries(repositories, company_id, &origins, Some(cause), &earned).await?;
    for (origin, part) in &ended_origins {
        if let Some(book) = books.iter().find(|book| book.overpaid_on(*origin)) {
            let payable: Vec<Uuid> = book.payable().map(Title::id).into_iter().collect();
            return Err(settled_refusal(
                repositories,
                company_id,
                &payable,
                settled(part, book.payable().map(Title::id)),
            )
            .await);
        }
    }
    settle_books(&mut books, repositories, ports, actor).await?;
    changes.periods.extend(bill_months(&books));

    let mut created_title_ids = Vec::new();
    let mut remainder_due_on = None;
    if let Some(buyer_id) = sale.buyer_id() {
        for allocation in &diff.created {
            let Some(contract) = contracts.get(&allocation.target_id()) else {
                continue;
            };
            if contract.pricing().is_to_be_fixed() {
                continue;
            }
            let Some(value) = sale
                .allocation_value(allocation.id())
                .filter(|value| *value > 0)
            else {
                continue;
            };
            let mut title = generated(GeneratedTitle {
                company_id,
                kind: TitleKind::Receivable,
                partner_id: buyer_id,
                description: &sale_description(name.as_deref(), &sale, Some(contract)),
                category_id: category.id(),
                origin: TitleOrigin::SaleAllocation(allocation.id()),
                installments: vec![InstallmentDraft {
                    due_on: contract.due_date(sale.sold_on()),
                    amount: value,
                }],
            })?;
            offset_sale(
                repositories,
                actor,
                contract,
                &sale,
                &mut title,
                &mut changes,
            )
            .await?;
            created_title_ids.push(title.id());
            due.extend(due_months(&title));
            changes.titles.push(Stored::New(title));
        }
        if (remainder_changed || buyer_changed)
            && let Some(value) = sale.remainder_value().filter(|value| *value > 0)
        {
            let due_on = match target.due_on.or(kept_due_on) {
                Some(due_on) => due_on,
                None => repositories
                    .settings
                    .get(company_id)
                    .await?
                    .sale_due(sale.sold_on(), today()),
            };
            let mut title = generated(GeneratedTitle {
                company_id,
                kind: TitleKind::Receivable,
                partner_id: buyer_id,
                description: &sale_description(name.as_deref(), &sale, None),
                category_id: category.id(),
                origin: TitleOrigin::Sale(sale.id()),
                installments: vec![InstallmentDraft {
                    due_on,
                    amount: value,
                }],
            })?;
            number_reissue(repositories, &mut title).await?;
            created_title_ids.push(title.id());
            due.extend(due_months(&title));
            remainder_due_on = Some(due_on);
            changes.titles.push(Stored::New(title));
        }
    }
    refuse_closed(repositories, &due).await?;
    changes.periods.extend(due);
    for pool in pools.into_values() {
        pool.write(&mut changes);
    }
    changes.sales.push(Stored::Changed(sale.clone()));
    Ok(Some(Reallocated {
        sale,
        changes,
        books,
        contracts: contracts.into_values().collect(),
        created_title_ids,
        reversed_title_ids,
        remainder_due_on,
        fixation_title_ids,
        fixation_received,
        over_contract,
    }))
}

/// The due date the remainder's new receivable keeps: the one of its own reversed receivable or,
/// without it, the only one among the contracts that left the sale. A contract that still has a part
/// of the sale keeps its date for itself.
fn replaced_due_on(
    sale: &Sale,
    dropped: &[(TitleOrigin, Part)],
    titles: &[Title],
) -> Option<NaiveDate> {
    let mut left = BTreeSet::new();
    for title in titles {
        let contract_id = dropped
            .iter()
            .find(|(origin, _)| *origin == title.origin())
            .and_then(|(_, part)| part.contract_id);
        match contract_id {
            None => return title.next_due_on(),
            Some(contract_id) if sale.allocation_of(contract_id).is_none() => {
                left.extend(title.next_due_on());
            }
            Some(_) => {}
        }
    }
    left.pop_first().filter(|_| left.is_empty())
}

/// The sale's allocations with a live receivable of their own: under a new buyer each ends and is
/// created again, so that its new receivable has its own origin (ADR 0037 R2 9.3).
async fn with_receivable(
    repositories: &Repositories,
    stored: &Sale,
) -> Result<Vec<Uuid>, UseCaseError> {
    let live: Vec<TitleOrigin> = repositories
        .titles
        .by_origins(stored.company_id(), &sale_title_origins(stored))
        .await?
        .iter()
        .map(Title::origin)
        .collect();
    Ok(stored
        .allocations()
        .active()
        .iter()
        .map(Allocation::id)
        .filter(|id| {
            allocation_title_origins(stored, *id)
                .iter()
                .any(|origin| live.contains(origin))
        })
        .collect())
}

async fn pool_of<'a>(
    pools: &'a mut BTreeMap<Uuid, FixationPool>,
    repositories: &Repositories,
    contracts: &BTreeMap<Uuid, Contract>,
    contract_id: Uuid,
    name: &Option<String>,
    category_id: Uuid,
) -> Result<&'a mut FixationPool, UseCaseError> {
    match pools.entry(contract_id) {
        Entry::Occupied(found) => Ok(found.into_mut()),
        Entry::Vacant(slot) => {
            let contract = contracts
                .get(&contract_id)
                .ok_or(UseCaseError::NotFound("contract"))?;
            let pool =
                FixationPool::load(repositories, contract, name.clone(), category_id, None).await?;
            Ok(slot.insert(pool))
        }
    }
}

async fn check_over_contract(
    repositories: &Repositories,
    actor: &Actor,
    stored: &Sale,
    created: &[Allocation],
    contracts: &BTreeMap<Uuid, Contract>,
    lines: &Lines,
    confirm: bool,
) -> Result<Vec<ErrorOverContract>, UseCaseError> {
    if created.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = created.iter().map(Allocation::target_id).collect();
    let totals = repositories
        .contracts
        .totals(actor.company_id(), &ids)
        .await?;
    let mut over = Vec::new();
    for allocation in created {
        let Some(contract) = contracts.get(&allocation.target_id()) else {
            continue;
        };
        let Some(agreed) = contract.quantity() else {
            continue;
        };
        let delivered = totals
            .get(&contract.id())
            .map_or(0, |totals| totals.delivered);
        let own = stored
            .allocation_of(contract.id())
            .map_or(0, Allocation::quantity);
        if own == allocation.quantity() {
            continue;
        }
        let after = delivered - own + allocation.quantity();
        if after > agreed {
            over.push(ErrorOverContract {
                contract_id: contract.id(),
                number: number_of(contract),
                excess: after - agreed,
            });
        }
    }
    if over.is_empty() || confirm {
        return Ok(over);
    }
    let field = lines.field(over[0].contract_id, "quantity");
    if !actor.has("contract:read") {
        return Err(Detailed {
            field,
            contract_id: Some(over[0].contract_id),
            ..refusal(
                "allocation_over_contract",
                over_contract_without_excess(&over),
            )
        }
        .into());
    }
    Err(Detailed {
        field,
        ..refusal("allocation_over_contract", over_contract_message(&over))
    }
    .with_over_contract(over)
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_read_in_kilograms_with_the_thousands_point_and_sacks_with_two_places() {
        assert_eq!(grams_text(1_219_800), "1.219,8");
        assert_eq!(grams_text(57_780_600), "57.780,6");
        assert_eq!(grams_text(60_000), "60");
        assert_eq!(grams_text(1_234), "1,234");
        assert_eq!(sacks_text(57_780_600), "963,01");
        assert_eq!(sacks_text(1_219_800), "20,33");
        assert_eq!(sacks_text(60_000_000), "1.000,00");
    }

    #[test]
    fn one_contract_over_its_quantity_is_named_alone_and_several_together() {
        let one = ErrorOverContract {
            contract_id: Uuid::now_v7(),
            number: "031/2026".to_string(),
            excess: 8_160_000,
        };
        let two = ErrorOverContract {
            contract_id: Uuid::now_v7(),
            number: "032/2026".to_string(),
            excess: 60_000,
        };

        assert_eq!(
            over_contract_message(std::slice::from_ref(&one)),
            "Esta alocação passa a quantidade do contrato 031/2026 em 8.160 kg (136,00 sc). Confirme para lançar assim."
        );
        assert_eq!(
            over_contract_message(&[one, two]),
            "Estas alocações passam a quantidade dos contratos 031/2026 em 8.160 kg (136,00 sc); 032/2026 em 60 kg (1,00 sc). Confirme para lançar assim."
        );
    }
}
