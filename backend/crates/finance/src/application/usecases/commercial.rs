use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::{
    Actor, Detailed, DetailedStatus, DomainError, ErrorOverContract, UseCaseError,
};
use uuid::Uuid;

use super::brokerage::sale_commission_origins;
use super::card::used::{CardUse, UsedCard};
use super::contract_advance::undo_deduction::give_back_deductions;
use super::reversal::reverse_title;
use super::{Repositories, barter, invalid, rule};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::purchase::{LousaReference, Purchase, SpotPrice};
use crate::enterprise::entities::sale::{Sale, SaleItem};
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::{
    InstallmentDraft, Title, TitleDraft, title_has_settlements,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::{end_of, format_date, start_of};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub const CONTRACT_MISMATCH: &str =
    "O contrato não é deste parceiro e deste produto, ou não é do tipo desta operação.";
pub const CONTRACT_HARVEST_MISMATCH: &str =
    "A safra da compra ou da venda não é a safra do contrato.";

pub fn describe(prefix: &str, product_name: Option<&str>, date: NaiveDate) -> String {
    format!(
        "{prefix} de {} em {}",
        product_name.unwrap_or("grão"),
        format_date(date)
    )
}

pub struct GeneratedTitle<'a> {
    pub company_id: Uuid,
    pub kind: TitleKind,
    pub partner_id: Uuid,
    pub description: &'a str,
    pub category_id: Uuid,
    pub origin: TitleOrigin,
    pub installments: Vec<InstallmentDraft>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidFromInput {
    pub account_id: Uuid,
    /// The card it was paid with, as in a settlement; `installments` only on a credit card.
    pub card_id: Option<Uuid>,
    pub installments: Option<i16>,
    pub settled_on: NaiveDate,
}

/// A closed month of the company locks a payment of a purchase, of a freight (the carrier's of an
/// input purchase included) or of a Funrural guide, whatever account it leaves (FEC-13).
pub fn payment_month(title: &Title, settled_on: NaiveDate) -> Option<PeriodTouch> {
    matches!(
        title.origin(),
        TitleOrigin::Purchase(_)
            | TitleOrigin::InputPurchase(_)
            | TitleOrigin::Freight(_)
            | TitleOrigin::MonthlyWithholding(_)
    )
    .then(|| PeriodTouch::month(title.company_id(), settled_on))
}

/// Settles the whole title, and answers what the audit says of the card, `null` without one.
pub async fn settle_paid(
    repositories: &Repositories,
    title: &mut Title,
    paid_from: PaidFromInput,
    changes: &mut Changes,
) -> Result<serde_json::Value, UseCaseError> {
    let account = repositories
        .accounts
        .find(title.company_id(), paid_from.account_id)
        .await?
        .ok_or(UseCaseError::NotFound("account"))?;
    let card = UsedCard::find(
        repositories,
        title.company_id(),
        CardUse {
            card_id: paid_from.card_id,
            installments: paid_from.installments,
            account_id: account.id(),
            direction: title.kind().direction(),
            on: paid_from.settled_on,
        },
    )
    .await
    .map_err(of_paid_from)?;
    account.check_date(paid_from.settled_on, "paid_from.settled_on")?;
    let amount = title.amount();
    let settlement = Settlement::new(SettlementDraft {
        company_id: title.company_id(),
        title_id: title.id(),
        installment_number: 1,
        account_id: account.id(),
        amount,
        interest: 0,
        discount: 0,
        settled_on: paid_from.settled_on,
    })?;
    title.settle(1, amount)?;
    let transaction = Transaction::new(TransactionDraft {
        company_id: title.company_id(),
        account_id: account.id(),
        direction: title.kind().direction(),
        amount: settlement.net(),
        occurred_on: settlement.settled_on(),
        description: title.description(),
        origin: TransactionOrigin::Settlement(settlement.id()),
    })?;
    let entered = match card {
        Some(card) => card
            .enter(&transaction, changes)
            .map_err(|error| of_paid_from(error.into()))?,
        None => serde_json::Value::Null,
    };
    changes
        .periods
        .extend(payment_month(title, settlement.settled_on()));
    changes.transactions.push(Stored::New(transaction));
    changes.settlements.push(Stored::New(settlement));
    Ok(entered)
}

/// The `installments` of the card aren't the ones of the title.
fn of_paid_from(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Domain(DomainError::Invalid {
            field: "installments",
            message,
        }) => invalid("paid_from.installments", &message),
        other => other,
    }
}

pub fn generated(title: GeneratedTitle<'_>) -> Result<Title, DomainError> {
    Title::new(TitleDraft {
        company_id: title.company_id,
        kind: title.kind,
        partner_id: Some(title.partner_id),
        description: title.description,
        category_id: title.category_id,
        origin: title.origin,
        installments: title.installments,
    })
}

pub fn check_net_total(installments: &[InstallmentDraft], net: i64) -> Result<(), UseCaseError> {
    let total: i128 = installments
        .iter()
        .map(|installment| i128::from(installment.amount))
        .sum();
    if total != i128::from(net) {
        return Err(rule(
            "installments_total_mismatch",
            "O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).",
        ));
    }
    Ok(())
}

/// When the payable of a purchase priced on `priced_on` is due: by its contract or, without one, on
/// the date a person chose or by the company's term for producers (FIN-02).
pub async fn purchase_due(
    repositories: &Repositories,
    purchase: &Purchase,
    contract: Option<&Contract>,
    chosen: Option<NaiveDate>,
    priced_on: NaiveDate,
) -> Result<NaiveDate, UseCaseError> {
    if let Some(contract) = contract {
        return Ok(contract.due_date(purchase.purchased_on()));
    }
    if let Some(chosen) = chosen {
        return Ok(chosen);
    }
    let settings = repositories.settings.get(purchase.company_id()).await?;
    Ok(settings.purchase_due(purchase.purchased_on(), priced_on))
}

/// The priced purchase's payable: the installments it names or a single one, due on `due_on`.
pub fn purchase_title(
    purchase: &Purchase,
    due_on: NaiveDate,
    product_name: Option<&str>,
    category_id: Uuid,
    installments: Option<Vec<InstallmentDraft>>,
) -> Result<Option<Title>, UseCaseError> {
    let Some(value) = purchase.net_value() else {
        return Ok(None);
    };
    let installments = match installments {
        Some(installments) => {
            check_net_total(&installments, value)?;
            installments
        }
        None if value <= 0 => return Ok(None),
        None => vec![InstallmentDraft {
            due_on,
            amount: value,
        }],
    };
    Ok(Some(generated(GeneratedTitle {
        company_id: purchase.company_id(),
        kind: TitleKind::Payable,
        partner_id: purchase.producer_id(),
        description: &describe("Compra", product_name, purchase.purchased_on()),
        category_id,
        origin: TitleOrigin::Purchase(purchase.id()),
        installments,
    })?))
}

pub fn sale_title_origin(sale: &Sale) -> TitleOrigin {
    sale.whole_allocation_id()
        .map_or(TitleOrigin::Sale(sale.id()), TitleOrigin::SaleAllocation)
}

pub fn allocation_title_origins(sale: &Sale, allocation_id: Uuid) -> Vec<TitleOrigin> {
    std::iter::once(TitleOrigin::SaleAllocation(allocation_id))
        .chain(
            sale.holds_legacy_money(allocation_id)
                .then_some(TitleOrigin::Sale(sale.id())),
        )
        .collect()
}

pub fn allocation_commission_origins(sale: &Sale, allocation_id: Uuid) -> Vec<CommissionOrigin> {
    std::iter::once(CommissionOrigin::SaleAllocation(allocation_id))
        .chain(
            sale.holds_legacy_money(allocation_id)
                .then_some(CommissionOrigin::Sale(sale.id())),
        )
        .collect()
}

/// Every origin a live receivable of the sale may be under.
pub fn sale_title_origins(sale: &Sale) -> Vec<TitleOrigin> {
    std::iter::once(TitleOrigin::Sale(sale.id()))
        .chain(
            sale.allocations()
                .active()
                .iter()
                .map(|allocation| TitleOrigin::SaleAllocation(allocation.id())),
        )
        .collect()
}

fn describe_sale(sale: &Sale, contract: Option<&Contract>, product_name: Option<&str>) -> String {
    let description = describe("Venda", product_name, sale.sold_on());
    match (
        sale.whole_allocation_id(),
        contract.and_then(Contract::number),
    ) {
        (Some(_), Some(number)) => format!("{description} · contrato {}", number.as_str()),
        _ => description,
    }
}

/// The priced sale's receivable, due on `due_on`.
pub fn sale_title_due_on(
    sale: &Sale,
    contract: Option<&Contract>,
    due_on: NaiveDate,
    product_name: Option<&str>,
    category_id: Uuid,
) -> Result<Option<Title>, DomainError> {
    if sale.status() != CommercialStatus::Priced || sale.is_priced_by_fixations() {
        return Ok(None);
    }
    let (Some(value), Some(buyer_id)) = (sale.value(), sale.buyer_id()) else {
        return Ok(None);
    };
    if value <= 0 {
        return Ok(None);
    }
    Ok(Some(generated(GeneratedTitle {
        company_id: sale.company_id(),
        kind: TitleKind::Receivable,
        partner_id: buyer_id,
        description: &describe_sale(sale, contract, product_name),
        category_id,
        origin: sale_title_origin(sale),
        installments: vec![InstallmentDraft {
            due_on,
            amount: value,
        }],
    })?))
}

pub fn withdrawal_title(
    withdrawal: &Withdrawal,
    product_name: Option<&str>,
    category_id: Uuid,
) -> Result<Option<Title>, DomainError> {
    let Some(charge) = withdrawal.charge() else {
        return Ok(None);
    };
    if charge.value() <= 0 {
        return Ok(None);
    }
    Ok(Some(generated(GeneratedTitle {
        company_id: withdrawal.company_id(),
        kind: TitleKind::Receivable,
        partner_id: withdrawal.producer_id(),
        description: &describe(
            "Taxa de secagem e limpeza",
            product_name,
            withdrawal.withdrawn_on(),
        ),
        category_id,
        origin: TitleOrigin::Withdrawal(withdrawal.id()),
        installments: vec![InstallmentDraft {
            due_on: withdrawal.withdrawn_on(),
            amount: charge.value(),
        }],
    })?))
}

pub fn fixation_title(
    fixation: &Fixation,
    contract: &Contract,
    product_name: Option<&str>,
    category_id: Uuid,
    due_on: NaiveDate,
    value: i64,
) -> Result<Title, DomainError> {
    generated(GeneratedTitle {
        company_id: fixation.company_id(),
        kind: TitleKind::Receivable,
        partner_id: contract.partner_id(),
        description: &describe("Fixação", product_name, fixation.fixed_on()),
        category_id,
        origin: TitleOrigin::Fixation(fixation.id()),
        installments: vec![InstallmentDraft {
            due_on,
            amount: value,
        }],
    })
}

/// A term counts from the later of the fixation and the delivery, so no bill starts overdue.
fn fixation_due(contract: &Contract, fixed_on: NaiveDate, delivered_on: NaiveDate) -> NaiveDate {
    contract.due_date(fixed_on.max(delivered_on))
}

/// Reverses the bill of an operation undone, and answers whether it is kept because it has money.
/// A kept bill is written as it is: its version makes an undo and the reversal of its last payment
/// at the same moment conflict, and the one that runs again sees the other (`retire_undone`).
pub fn undo_title(
    title: Option<Title>,
    cause: ReversalCause,
    changes: &mut Changes,
) -> Result<bool, DomainError> {
    match title {
        None => Ok(false),
        Some(title) if title.has_settlements() => {
            changes.titles.push(Stored::Changed(title));
            Ok(true)
        }
        Some(title) => {
            reverse_title(title, cause, None, None, changes)?;
            Ok(false)
        }
    }
}

pub async fn title_of(
    repositories: &Repositories,
    company_id: Uuid,
    origin: TitleOrigin,
) -> Result<Option<Title>, UseCaseError> {
    Ok(repositories
        .titles
        .by_origins(company_id, &[origin])
        .await?
        .into_iter()
        .next())
}

/// Reverses, on each fixation's receivable, the value of the sale's items it covered: a partial
/// reversal, and the receivable stays for the fixation's other sales. Writes nothing and answers
/// the first title without that much open.
pub fn release_fixation_items<'a>(
    items: impl Iterator<Item = &'a SaleItem>,
    sale_id: Uuid,
    titles: &HashMap<Uuid, (Title, NaiveDate)>,
    cause: ReversalCause,
    changes: &mut Changes,
) -> Result<(), Uuid> {
    let mut values: BTreeMap<Uuid, i64> = BTreeMap::new();
    for item in items {
        if let (Some(fixation_id), Some(value)) = (item.fixation_id(), item.value()) {
            *values.entry(fixation_id).or_default() += value;
        }
    }
    let mut released: Vec<(&Title, i64, NaiveDate)> = Vec::new();
    for (fixation_id, value) in values {
        let Some((title, due_on)) = titles.get(&fixation_id).filter(|_| value > 0) else {
            continue;
        };
        let value = off_the_title(title, value);
        if value > title.open_amount() {
            return Err(title.id());
        }
        released.push((title, value, *due_on));
    }
    released.sort_by_key(|(title, ..)| title.id());
    let cause = cause.because(ReversalReason::FixationReleased);
    let mut reversed = Changes::default();
    for (title, value, due_on) in released {
        reverse_title(
            title.clone(),
            cause,
            Some(sale_id),
            Some((value, due_on)),
            &mut reversed,
        )
        .map_err(|_| title.id())?;
    }
    add_reversals(reversed, changes);
    Ok(())
}

pub async fn fixation_titles(
    repositories: &Repositories,
    company_id: Uuid,
    sale: &Sale,
) -> Result<HashMap<Uuid, (Title, NaiveDate)>, UseCaseError> {
    let origins: Vec<TitleOrigin> = sale
        .fixation_items()
        .filter_map(|item| item.fixation_id())
        .map(TitleOrigin::Fixation)
        .collect();
    if origins.is_empty() {
        return Ok(HashMap::new());
    }
    let mut dues: HashMap<Uuid, NaiveDate> = HashMap::new();
    if let Some(contract_id) = sale.contract_id()
        && let Some(contract) = repositories.contracts.find(company_id, contract_id).await?
    {
        dues = repositories
            .fixations
            .of_contract(company_id, contract_id)
            .await?
            .iter()
            .map(|fixation| {
                let due = fixation_due(&contract, fixation.fixed_on(), sale.sold_on());
                (fixation.id(), due)
            })
            .collect();
    }
    Ok(repositories
        .titles
        .by_origins(company_id, &origins)
        .await?
        .into_iter()
        .filter_map(|title| match title.origin() {
            TitleOrigin::Fixation(id) => {
                let due = dues.get(&id).copied().unwrap_or(sale.sold_on());
                Some((id, (title, due)))
            }
            _ => None,
        })
        .collect())
}

pub struct UndoneSale {
    pub sale: Sale,
    /// The commissions of the parts undone; a part kept keeps its commission.
    pub commissions: Vec<CommissionOrigin>,
}

/// Undoes a sale whose exit was reversed, part by part: an open receivable is reversed, never
/// removed, and a settled or partly settled one stays as it is, with the sale reverted (ADR 0037
/// R2 9.4). In a reverted sale only the parts kept still count in their contracts. A kept receivable
/// is written as it is, for the reason given in `undo_title`. What a contract's advance settled goes
/// back to it.
pub async fn undo_sale(
    repositories: &Repositories,
    actor: &Actor,
    mut sale: Sale,
    cause: ReversalCause,
    changes: &mut Changes,
) -> Result<UndoneSale, UseCaseError> {
    let company_id = actor.company_id();
    let titles = fixation_titles(repositories, company_id, &sale).await?;
    let mut receivables = repositories
        .titles
        .by_origins(company_id, &sale_title_origins(&sale))
        .await?;
    receivables.sort_by_key(Title::id);
    if !receivables.is_empty() {
        barter::undo_offsets(repositories, actor, &sale, &mut receivables, changes).await?;
    }
    let mut settled: Vec<TitleOrigin> = Vec::new();
    for mut title in receivables {
        give_back_deductions(repositories, actor, cause.created_by, &mut title, changes).await?;
        if title.has_settlements() {
            settled.push(title.origin());
            changes.titles.push(Stored::Changed(title));
        } else {
            reverse_title(title, cause, Some(sale.id()), None, changes)?;
        }
    }
    let mut standing = Vec::new();
    let mut commissions = Vec::new();
    for allocation in sale.allocations().active() {
        let paid = allocation_title_origins(&sale, allocation.id())
            .iter()
            .any(|origin| settled.contains(origin));
        let items = sale.allocation_items(allocation.id());
        let kept_by = if paid {
            None
        } else {
            release_fixation_items(items, sale.id(), &titles, cause, changes).err()
        };
        if paid || kept_by.is_some() {
            let kept = titles
                .values()
                .map(|(title, _)| title)
                .filter(|title| Some(title.id()) == kept_by);
            changes.titles.extend(kept.cloned().map(Stored::Changed));
            standing.push(allocation.id());
        } else {
            commissions.extend(allocation_commission_origins(&sale, allocation.id()));
        }
    }
    let remainder_kept = settled.contains(&TitleOrigin::Sale(sale.id()))
        || release_fixation_items(sale.remainder_items(), sale.id(), &titles, cause, changes)
            .is_err();
    let kept = remainder_kept || !standing.is_empty();
    if kept {
        sale.end_undone_shares(&standing, remainder_kept, actor.user_id())?;
    } else {
        commissions = sale_commission_origins(&sale);
    }
    sale.undo(kept);
    changes.sales.push(Stored::Changed(sale.clone()));
    Ok(UndoneSale { sale, commissions })
}

/// Adds the reversals of `from`: their offsets, settlements, titles, and months.
pub fn add_reversals(mut from: Changes, changes: &mut Changes) {
    changes.periods.append(&mut from.periods);
    changes.offsets.append(&mut from.offsets);
    changes.settlements.append(&mut from.settlements);
    changes.titles.append(&mut from.titles);
}

/// What was reversed of each title: a reversal is no money received.
pub async fn reversed_amounts(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<HashMap<Uuid, i64>, UseCaseError> {
    let mut reversed: HashMap<Uuid, i64> = HashMap::new();
    for share in repositories
        .settlements
        .not_charged_shares(company_id, title_ids)
        .await?
    {
        *reversed.entry(share.title_id).or_default() += share.reversed;
    }
    Ok(reversed)
}

/// What leaves a fixation's receivable with `value` of its items: all of it at most, when nothing
/// is settled on it.
fn off_the_title(title: &Title, value: i64) -> i64 {
    if title.has_settlements() {
        value
    } else {
        value.min(title.amount())
    }
}

struct Slot {
    fixation: Fixation,
    free: i64,
    title: Option<Title>,
    received: bool,
    added: Vec<(NaiveDate, i64)>,
    released: i64,
    is_new: bool,
    changed: bool,
}

impl Slot {
    fn new(fixation: Fixation, free: i64, title: Option<Title>, received: bool) -> Self {
        Self {
            fixation,
            free,
            title,
            received,
            added: Vec::new(),
            released: 0,
            is_new: false,
            changed: false,
        }
    }

    fn added(&self) -> i64 {
        self.added.iter().map(|(_, value)| value).sum()
    }

    fn blocks(&self) -> bool {
        let taken_off = self.released - self.added();
        match &self.title {
            Some(title) if taken_off > 0 => off_the_title(title, taken_off) > title.open_amount(),
            _ => false,
        }
    }
}

pub struct FixationPool {
    contract: Contract,
    product_name: Option<String>,
    category_id: Uuid,
    slots: Vec<Slot>,
    released_by: Option<(Uuid, NaiveDate, ReversalCause)>,
    reversals: Changes,
    due: Vec<PeriodTouch>,
}

impl FixationPool {
    pub async fn load(
        repositories: &Repositories,
        contract: &Contract,
        product_name: Option<String>,
        category_id: Uuid,
        extra: Option<Fixation>,
    ) -> Result<Self, UseCaseError> {
        let company_id = contract.company_id();
        let mut fixations = repositories
            .fixations
            .of_contract(company_id, contract.id())
            .await?;
        if let Some(extra) = extra {
            fixations.push(extra);
        }
        fixations
            .sort_by_key(|fixation| (fixation.fixed_on(), fixation.created_at(), fixation.id()));
        let ids: Vec<Uuid> = fixations.iter().map(Fixation::id).collect();
        let used = if ids.is_empty() {
            HashMap::new()
        } else {
            repositories.fixations.used(company_id, &ids).await?
        };
        let origins: Vec<TitleOrigin> = ids.iter().copied().map(TitleOrigin::Fixation).collect();
        let mut titles: HashMap<Uuid, Title> = if origins.is_empty() {
            HashMap::new()
        } else {
            repositories
                .titles
                .by_origins(company_id, &origins)
                .await?
                .into_iter()
                .filter_map(|title| match title.origin() {
                    TitleOrigin::Fixation(id) => Some((id, title)),
                    _ => None,
                })
                .collect()
        };
        let title_ids: Vec<Uuid> = titles.values().map(Title::id).collect();
        let reversed = reversed_amounts(repositories, company_id, &title_ids).await?;
        Ok(Self {
            contract: contract.clone(),
            product_name,
            category_id,
            slots: fixations
                .into_iter()
                .map(|fixation| {
                    let free = fixation.quantity() - used.get(&fixation.id()).copied().unwrap_or(0);
                    let title = titles.remove(&fixation.id());
                    let received = title.as_ref().is_some_and(|title| {
                        title.settled() > reversed.get(&title.id()).copied().unwrap_or(0)
                    });
                    Slot::new(fixation, free, title, received)
                })
                .collect(),
            released_by: None,
            reversals: Changes::default(),
            due: Vec::new(),
        })
    }

    pub fn single(
        contract: &Contract,
        product_name: Option<String>,
        category_id: Uuid,
        fixation: Fixation,
    ) -> Self {
        Self {
            contract: contract.clone(),
            product_name,
            category_id,
            slots: vec![Slot::new(
                fixation.clone(),
                fixation.quantity(),
                None,
                false,
            )],
            released_by: None,
            reversals: Changes::default(),
            due: Vec::new(),
        }
    }

    pub fn allocate(&mut self, sale: &mut Sale) -> Result<(), DomainError> {
        for slot in &mut self.slots {
            if slot.free <= 0 {
                continue;
            }
            let Some(item) = sale.price_from_fixation(
                self.contract.id(),
                slot.fixation.id(),
                slot.fixation.price_per_sack(),
                slot.free,
            )?
            else {
                continue;
            };
            slot.free -= item.quantity();
            let value = item.value().unwrap_or(0).max(0);
            let due_on = fixation_due(&self.contract, slot.fixation.fixed_on(), sale.sold_on());
            slot.added.push((due_on, value));
        }
        Ok(())
    }

    /// Takes a sale's items back from their fixations; [`finish`](Self::finish) reverses what that
    /// takes off each receivable.
    pub fn release<'a>(
        &mut self,
        items: impl Iterator<Item = &'a SaleItem>,
        sale: &Sale,
        cause: ReversalCause,
    ) {
        let cause = cause.because(ReversalReason::FixationReleased);
        self.released_by = Some((sale.id(), sale.sold_on(), cause));
        for item in items {
            let (Some(fixation_id), Some(value)) = (item.fixation_id(), item.value()) else {
                continue;
            };
            if let Some(slot) = self
                .slots
                .iter_mut()
                .find(|slot| slot.fixation.id() == fixation_id)
            {
                slot.free += item.quantity();
                slot.released += value;
            }
        }
    }

    /// The receivables the released items were on, each with whether it has money received; empty
    /// after [`finish`](Self::finish).
    pub fn released_titles(&self) -> impl Iterator<Item = (Uuid, bool)> {
        self.slots
            .iter()
            .filter(|slot| slot.released > 0)
            .filter_map(|slot| slot.title.as_ref().map(|title| (title.id(), slot.received)))
    }

    pub fn blocking_title(&self) -> Option<Uuid> {
        self.slots
            .iter()
            .filter(|slot| slot.blocks())
            .filter_map(|slot| slot.title.as_ref().map(Title::id))
            .min()
    }

    pub fn finish(&mut self) -> Result<(), UseCaseError> {
        if self.blocking_title().is_some() {
            return Err(title_has_settlements().into());
        }
        for slot in &mut self.slots {
            let net = slot.added() - slot.released;
            let mut back = std::mem::take(&mut slot.released);
            let mut added = std::mem::take(&mut slot.added);
            for (_, value) in added.iter_mut().rev() {
                let take = (*value).min(back);
                *value -= take;
                back -= take;
            }
            if net > 0 {
                for (due_on, value) in added.into_iter().filter(|(_, value)| *value > 0) {
                    self.due
                        .push(PeriodTouch::month(self.contract.company_id(), due_on));
                    match &mut slot.title {
                        Some(title) => {
                            title.grow_due(due_on, value, 0)?;
                            slot.changed |= !slot.is_new;
                        }
                        None => {
                            slot.title = Some(fixation_title(
                                &slot.fixation,
                                &self.contract,
                                self.product_name.as_deref(),
                                self.category_id,
                                due_on,
                                value,
                            )?);
                            slot.is_new = true;
                        }
                    }
                }
            } else if net < 0
                && let Some((sale_id, sold_on, cause)) = self.released_by
                && let Some(title) = slot.title.take()
            {
                let amount = off_the_title(&title, -net);
                let due_on = fixation_due(&self.contract, slot.fixation.fixed_on(), sold_on);
                let part = Some((amount, due_on));
                reverse_title(title, cause, Some(sale_id), part, &mut self.reversals)?;
            }
        }
        Ok(())
    }

    /// The months where [`finish`](Self::finish) made something due. What the receivables already
    /// had isn't here: an older installment of a closed month never stops a new load.
    pub fn due_months(&self) -> &[PeriodTouch] {
        &self.due
    }

    pub fn title_of(&self, fixation_id: Uuid) -> Option<&Title> {
        self.slots
            .iter()
            .find(|slot| slot.fixation.id() == fixation_id)
            .and_then(|slot| slot.title.as_ref())
    }

    pub fn write(self, changes: &mut Changes) {
        add_reversals(self.reversals, changes);
        for slot in self.slots {
            match (slot.title, slot.is_new, slot.changed) {
                (Some(title), true, _) => changes.titles.push(Stored::New(title)),
                (Some(title), false, true) => changes.titles.push(Stored::Changed(title)),
                _ => {}
            }
        }
    }
}

pub async fn choose_board_price(
    repositories: &Repositories,
    purchase: &Purchase,
    product_name: Option<&str>,
    requested: Option<Uuid>,
) -> Result<BoardPrice, UseCaseError> {
    let (company_id, product_id) = (purchase.company_id(), purchase.product_id());
    let day_start = start_of(purchase.purchased_on());
    let day_end = end_of(purchase.purchased_on());
    match requested {
        None => latest_board_price(repositories, purchase)
            .await?
            .ok_or_else(|| board_price_missing(product_name)),
        Some(id) => {
            let entry = repositories
                .board_prices
                .find(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("board_price"))?;
            let last = latest_board_price(repositories, purchase).await?;
            if last.is_some_and(|last| last.id() == entry.id()) {
                return Ok(entry);
            }
            if let Some(moment) = purchase.purchased_at() {
                return repositories
                    .board_prices
                    .in_effect_at(company_id, product_id, moment)
                    .await?
                    .filter(|current| current.id() == entry.id())
                    .ok_or_else(|| {
                        rule(
                            "board_price_not_in_effect",
                            "Essa lousa não estava em vigor nesse horário para este produto.",
                        )
                    });
            }
            let at_start = repositories
                .board_prices
                .in_effect_at(company_id, product_id, day_start)
                .await?;
            let in_effect = entry.product_id() == product_id
                && entry.effective_at() <= day_end
                && (entry.effective_at() >= day_start
                    || at_start.is_some_and(|current| current.id() == entry.id()));
            if !in_effect {
                return Err(rule(
                    "board_price_not_in_effect",
                    "Essa lousa não estava em vigor nessa data para este produto.",
                ));
            }
            Ok(entry)
        }
    }
}

/// CVR-05: the default is the last lousa, also for a purchase of an earlier date.
async fn latest_board_price(
    repositories: &Repositories,
    purchase: &Purchase,
) -> Result<Option<BoardPrice>, UseCaseError> {
    Ok(repositories
        .board_prices
        .in_effect_at(
            purchase.company_id(),
            purchase.product_id(),
            shared_kernel::now(),
        )
        .await?)
}

/// The lousa a typed price is compared with; none is not a refusal.
async fn reference_of(
    repositories: &Repositories,
    purchase: &Purchase,
    product_name: Option<&str>,
    requested: Option<Uuid>,
) -> Result<Option<LousaReference>, UseCaseError> {
    let entry = match requested {
        None => latest_board_price(repositories, purchase).await?,
        Some(_) => Some(choose_board_price(repositories, purchase, product_name, requested).await?),
    };
    Ok(entry.map(|entry| LousaReference {
        board_price_id: entry.id(),
        board_price: entry.price_per_sack(),
    }))
}

/// Off until the user answers CVR-04 (who starts with "Negociar preço").
pub(crate) const NEGOTIATION_ENFORCED: bool = false;

/// The price typed for the sacks above a fixed-price contract counts when it isn't the contract's.
pub fn check_negotiation(
    actor: &Actor,
    purchase: &Purchase,
    contract: Option<&Contract>,
    typed: Option<i64>,
) -> Result<(), UseCaseError> {
    let typed = typed.filter(|price| {
        contract.is_none_or(|contract| contract.pricing() != Pricing::Fixed(*price))
    });
    let differs = purchase
        .spot_price()
        .map_or(typed.is_some(), |spot| spot.premium() != 0);
    if NEGOTIATION_ENFORCED && differs {
        actor.require("price:negotiate")?;
    }
    Ok(())
}

pub fn board_price_missing(product_name: Option<&str>) -> UseCaseError {
    rule(
        "board_price_missing",
        &format!(
            "Não há lousa de {} em vigor nesse momento.",
            product_name.unwrap_or("grão")
        ),
    )
}

pub struct SpotRequest {
    pub board_price_id: Option<Uuid>,
    pub premium: Option<i64>,
}

pub struct ContractRequest {
    pub contract_id: Uuid,
    pub board_price_id: Option<Uuid>,
}

fn grouped(whole: i64) -> String {
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

/// "8.160 kg (136,00 sc)"
fn excess_text(grams: i64) -> String {
    let fraction = format!("{:03}", grams % 1_000);
    let fraction = fraction.trim_end_matches('0');
    let comma = if fraction.is_empty() { "" } else { "," };
    let hundredths = (grams * 100 + 30_000) / 60_000;
    format!(
        "{}{comma}{fraction} kg ({},{:02} sc)",
        grouped(grams / 1_000),
        grouped(hundredths / 100),
        hundredths % 100
    )
}

/// The contract's number, to follow "contrato"; empty while it has none.
fn numbered(contract: &Contract) -> String {
    contract
        .number()
        .map(|number| format!(" {}", number.as_str()))
        .unwrap_or_default()
}

/// Another purchase moved the sacks above the contract after the person saw them. Only a caller
/// with `contract:read` is told the new figure.
fn over_contract_changed(actor: &Actor, contract: &Contract, above: i64) -> UseCaseError {
    let number = numbered(contract);
    let mut message = format!(
        "O que passa do contrato{number} mudou. Confira com quem vê o contrato e confirme de novo."
    );
    let mut now = Vec::new();
    if actor.has("contract:read") {
        message = format!(
            "O que passa do contrato{number} mudou: agora são {}. Confira o total e confirme de novo.",
            excess_text(above)
        );
        now.push(ErrorOverContract {
            contract_id: contract.id(),
            number: contract
                .number()
                .map_or("sem número", |number| number.as_str())
                .to_string(),
            excess: above,
        });
    }
    Detailed::new(DetailedStatus::Conflict, "over_contract_changed", message)
        .with_field("over_contract_quantity")
        .with_over_contract(now)
        .into()
}

/// What a purchase passes of its contract, in grams, once confirmed. Above a fixed price, those
/// sacks take the price a person typed (CVR-08); without one, or with the contract's, nothing
/// changes. Two prices need the grams above it the person saw (`seen`), so that a purchase saved
/// in between never moves more sacks to the typed price unseen.
pub async fn price_over_contract(
    repositories: &Repositories,
    actor: &Actor,
    purchase: &mut Purchase,
    contract: Option<&Contract>,
    typed: Option<i64>,
    confirmed: bool,
    seen: Option<i64>,
) -> Result<Option<i64>, UseCaseError> {
    let Some(contract) = contract else {
        return Ok(None);
    };
    let excess = check_over_purchase_contract(
        repositories,
        actor,
        contract,
        purchase.quantity(),
        confirmed,
    )
    .await?;
    if let (Pricing::Fixed(price), Some(typed)) = (contract.pricing(), typed)
        && typed != price
    {
        let Some(excess) = excess else {
            return Err(super::invalid(
                "price_per_sack",
                "O preço desta compra é o do contrato. Só as sacas acima da quantidade dele \
                 aceitam outro preço.",
            ));
        };
        let above = excess.min(purchase.quantity());
        let Some(seen) = seen else {
            return Err(super::invalid(
                "over_contract_quantity",
                "Confirme quantas sacas passam do contrato: só elas ficam com o preço digitado.",
            ));
        };
        if seen != above {
            return Err(over_contract_changed(actor, contract, above));
        }
        purchase.price_over_contract(price, above, typed)?;
    }
    Ok(excess)
}

/// COR V7: a purchase above its contract is accepted at the contract's price once confirmed. The
/// excess, in grams, or the question to confirm; a member without `contract:read` is not told by
/// how much. A contract by value has no quantity and asks nothing.
async fn check_over_purchase_contract(
    repositories: &Repositories,
    actor: &Actor,
    contract: &Contract,
    quantity: i64,
    confirmed: bool,
) -> Result<Option<i64>, UseCaseError> {
    let Some(agreed) = contract.quantity() else {
        return Ok(None);
    };
    let delivered = repositories
        .contracts
        .totals(actor.company_id(), &[contract.id()])
        .await?
        .get(&contract.id())
        .map_or(0, |totals| totals.delivered);
    let excess = delivered.saturating_add(quantity).saturating_sub(agreed);
    if excess <= 0 {
        return Ok(None);
    }
    if confirmed {
        return Ok(Some(excess));
    }
    let number = numbered(contract);
    let by = if actor.has("contract:read") {
        format!(" em {}", excess_text(excess))
    } else {
        String::new()
    };
    Err(rule(
        "allocation_over_contract",
        &format!(
            "Esta compra passa a quantidade do contrato{number}{by}. Confirme para lançar assim."
        ),
    ))
}

/// The origins of the bills of a sale contract: its loads', or its fixations'.
pub async fn sale_bill_origins(
    repositories: &Repositories,
    company_id: Uuid,
    contract_id: Uuid,
) -> Result<Vec<TitleOrigin>, UseCaseError> {
    let mut origins = Vec::new();
    for sale in repositories
        .sales
        .of_contract(company_id, contract_id)
        .await?
    {
        if sale.contract_id() == Some(contract_id) {
            origins.push(TitleOrigin::Sale(sale.id()));
        }
        origins.extend(
            sale.allocations()
                .active()
                .iter()
                .filter(|allocation| allocation.target_id() == contract_id)
                .map(|allocation| TitleOrigin::SaleAllocation(allocation.id())),
        );
    }
    origins.extend(
        repositories
            .fixations
            .of_contract(company_id, contract_id)
            .await?
            .iter()
            .map(|fixation| TitleOrigin::Fixation(fixation.id())),
    );
    Ok(origins)
}

pub async fn price_purchase(
    repositories: &Repositories,
    purchase: &mut Purchase,
    product_name: Option<&str>,
    spot: Option<SpotRequest>,
    contract: Option<ContractRequest>,
    typed: Option<i64>,
) -> Result<Option<Contract>, UseCaseError> {
    let company_id = purchase.company_id();
    if typed.is_some() && spot.is_none() && contract.is_none() {
        return Err(super::invalid(
            "price_per_sack",
            "Informe o preço junto com a lousa ou o contrato a fixar.",
        ));
    }
    match (spot, contract) {
        (Some(_), Some(_)) => Err(super::invalid(
            "contract",
            "Escolha o preço da lousa ou um contrato, não os dois.",
        )),
        (None, None) => Ok(None),
        (Some(spot), None) if typed.is_some() => {
            if spot.premium.is_some() {
                return Err(super::invalid(
                    "price_per_sack",
                    "Informe o preço ou o adicional, não os dois.",
                ));
            }
            let lousa =
                reference_of(repositories, purchase, product_name, spot.board_price_id).await?;
            purchase.price_typed(typed.unwrap_or_default(), lousa)?;
            Ok(None)
        }
        (Some(spot), None) => {
            let entry =
                choose_board_price(repositories, purchase, product_name, spot.board_price_id)
                    .await?;
            purchase.price_at_spot(SpotPrice::new(
                entry.id(),
                entry.price_per_sack(),
                spot.premium.unwrap_or(0),
            )?)?;
            Ok(None)
        }
        (None, Some(request)) => {
            let contract = repositories
                .contracts
                .find(company_id, request.contract_id)
                .await?
                .ok_or(UseCaseError::NotFound("contract"))?;
            if contract.kind() != ContractKind::Purchase
                || contract.partner_id() != purchase.producer_id()
                || contract.product_id() != purchase.product_id()
            {
                return Err(rule("contract_mismatch", CONTRACT_MISMATCH));
            }
            contract.check_open()?;
            if purchase.harvest_id() != Some(contract.harvest_id()) {
                return Err(rule("contract_harvest_mismatch", CONTRACT_HARVEST_MISMATCH));
            }
            match contract.pricing() {
                Pricing::Fixed(price) => {
                    if request.board_price_id.is_some() {
                        return Err(super::invalid(
                            "board_price_id",
                            "Um contrato de preço fixo não usa a lousa.",
                        ));
                    }
                    purchase.price_by_contract(contract.id(), price, None)?;
                }
                Pricing::ToBeFixed | Pricing::BoardPrice if typed.is_some() => {
                    let lousa =
                        reference_of(repositories, purchase, product_name, request.board_price_id)
                            .await?;
                    purchase.price_typed_by_contract(
                        contract.id(),
                        typed.unwrap_or_default(),
                        lousa,
                    )?;
                }
                Pricing::ToBeFixed | Pricing::BoardPrice => {
                    let entry = choose_board_price(
                        repositories,
                        purchase,
                        product_name,
                        request.board_price_id,
                    )
                    .await?;
                    let price = entry
                        .price_per_sack()
                        .checked_add(contract.premium().unwrap_or(0))
                        .ok_or_else(|| super::invalid("premium", "Preço grande demais."))?;
                    purchase.price_by_contract(contract.id(), price, Some(entry.id()))?;
                }
            }
            Ok(Some(contract))
        }
    }
}

pub fn sale_contract_fit(sale: &Sale, contract: &Contract, open: bool) -> Result<(), DomainError> {
    if contract.kind() != ContractKind::Sale
        || !sale
            .buyer_id()
            .is_some_and(|buyer| contract.is_buyer(buyer))
        || contract.product_id() != sale.product_id()
    {
        return Err(DomainError::Rule {
            code: "contract_mismatch",
            message: CONTRACT_MISMATCH.to_string(),
        });
    }
    if open {
        contract.check_open()?;
    }
    if sale.harvest_id() != Some(contract.harvest_id()) {
        return Err(DomainError::Rule {
            code: "contract_harvest_mismatch",
            message: CONTRACT_HARVEST_MISMATCH.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::reversal::asked_by;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;

    #[test]
    fn the_receivables_a_sale_releases_come_in_the_order_of_their_ids() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let mut sale = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        let fixations: Vec<Fixation> = (0..3)
            .map(|_| kit.fixation(&contract, 100, 13_000, "2026-03-10"))
            .collect();
        for fixation in &fixations {
            sale.take_from_fixation(fixation.id(), 13_000, sacks(100))
                .unwrap();
        }
        let titles: HashMap<Uuid, (Title, NaiveDate)> = fixations
            .iter()
            .rev()
            .map(|fixation| {
                let title = fixation_title(
                    fixation,
                    &contract,
                    None,
                    Uuid::now_v7(),
                    sale.sold_on(),
                    2_600_000,
                )
                .unwrap();
                (fixation.id(), (title, sale.sold_on()))
            })
            .collect();

        let changes = released(&kit, &sale, &titles).unwrap();

        let ids: Vec<Uuid> = changes
            .titles
            .iter()
            .map(|stored| stored.entity().id())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids.len(), 3);
        assert_eq!(ids, sorted);
    }

    struct Fed {
        kit: Kit,
        sale: Sale,
        fixation: Fixation,
        contract: Contract,
    }

    fn fed(sacks_count: i64) -> Fed {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let mut sale = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        sale.take_from_fixation(fixation.id(), 13_000, sacks(sacks_count))
            .unwrap();
        Fed {
            kit,
            sale,
            fixation,
            contract,
        }
    }

    fn stored_title_of(fed: &Fed, value: i64) -> (Title, HashMap<Uuid, (Title, NaiveDate)>) {
        let title = fixation_title(
            &fed.fixation,
            &fed.contract,
            None,
            Uuid::now_v7(),
            fed.contract.due_date(fed.fixation.fixed_on()),
            value,
        )
        .unwrap();
        fed.kit.store_title(&title);
        let due_on = fed.contract.due_date(fed.fixation.fixed_on());
        let titles = HashMap::from([(fed.fixation.id(), (title.clone(), due_on))]);
        (title, titles)
    }

    fn released(
        kit: &Kit,
        sale: &Sale,
        titles: &HashMap<Uuid, (Title, NaiveDate)>,
    ) -> Result<Changes, Uuid> {
        let mut changes = Changes::default();
        release_fixation_items(
            sale.fixation_items(),
            sale.id(),
            titles,
            asked_by(&kit.owner(), ReversalReason::SaleCanceled),
            &mut changes,
        )?;
        Ok(changes)
    }

    #[test]
    fn a_fixation_receivable_released_whole_is_reversed_and_stays() {
        let fed = fed(100);
        let (title, titles) = stored_title_of(&fed, 1_300_000);

        let changes = released(&fed.kit, &fed.sale, &titles).unwrap();

        assert_eq!(changes.titles.len(), 1);
        let after = changes.titles[0].entity();
        assert_eq!(after.id(), title.id());
        assert!(!after.is_removed());
        assert_eq!((after.amount(), after.open_amount()), (1_300_000, 0));
        assert_eq!(changes.offsets.len(), 1);
        assert_eq!(changes.offsets[0].entity().amount(), 1_300_000);
    }

    #[test]
    fn a_fixation_receivable_released_in_part_is_reversed_by_the_value_taken() {
        let fed = fed(100);
        let (_, titles) = stored_title_of(&fed, 2_600_000);

        let changes = released(&fed.kit, &fed.sale, &titles).unwrap();

        let after = changes.titles[0].entity();
        assert!(!after.is_removed());
        assert_eq!(
            (after.amount(), after.open_amount()),
            (2_600_000, 1_300_000)
        );
    }

    #[test]
    fn a_settled_fixation_receivable_released_whole_names_its_id() {
        let fed = fed(100);
        let (title, _) = stored_title_of(&fed, 1_300_000);
        let paid = fed.kit.pay(&title, 1_000);
        let due_on = fed.contract.due_date(fed.fixation.fixed_on());
        let titles = HashMap::from([(fed.fixation.id(), (paid, due_on))]);

        let blocking = released(&fed.kit, &fed.sale, &titles);

        assert_eq!(blocking.err(), Some(title.id()));
    }

    #[test]
    fn a_fixation_receivable_without_that_much_open_names_its_id() {
        let fed = fed(100);
        let (title, _) = stored_title_of(&fed, 2_000_000);
        let paid = fed.kit.pay(&title, 1_000_000);
        let due_on = fed.contract.due_date(fed.fixation.fixed_on());
        let titles = HashMap::from([(fed.fixation.id(), (paid, due_on))]);

        let blocking = released(&fed.kit, &fed.sale, &titles);

        assert_eq!(blocking.err(), Some(title.id()));
    }

    #[test]
    fn a_fixation_without_a_receivable_releases_nothing() {
        let fed = fed(100);

        let changes = released(&fed.kit, &fed.sale, &HashMap::new()).unwrap();

        assert!(changes.titles.is_empty());
        assert!(changes.offsets.is_empty());
    }

    #[test]
    fn two_items_of_one_fixation_release_their_values_together() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let mut sale = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        sale.take_from_fixation(fixation.id(), 13_000, sacks(30))
            .unwrap();
        sale.take_from_fixation(fixation.id(), 13_000, sacks(20))
            .unwrap();
        let title = fixation_title(
            &fixation,
            &contract,
            None,
            Uuid::now_v7(),
            contract.due_date(fixation.fixed_on()),
            1_300_000,
        )
        .unwrap();
        let titles = HashMap::from([(fixation.id(), (title, sale.sold_on()))]);

        let changes = released(&kit, &sale, &titles).unwrap();

        assert_eq!(changes.offsets.len(), 1);
        assert_eq!(changes.offsets[0].entity().amount(), 650_000);
        assert_eq!(changes.titles[0].entity().open_amount(), 650_000);
    }

    #[test]
    fn the_receivable_due_on_a_date_keeps_the_date_and_names_the_contract() {
        let kit = Kit::new();
        let contract = kit.numbered(
            kit.contract(
                ContractKind::Sale,
                1_000,
                Pricing::Fixed(12_000),
                PaymentModality::Term,
                Some(30),
                None,
            ),
            "007/2026",
        );
        let mut sale = kit.sale(kit.buyer, 10, "2026-03-05T15:00:00Z");
        sale.price_by_fixed_contract(contract.id(), 12_000, None)
            .unwrap();
        let due_on = chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();

        let title = sale_title_due_on(&sale, Some(&contract), due_on, Some("Soja"), Uuid::now_v7())
            .unwrap()
            .unwrap();

        assert_eq!(title.installments()[0].due_on(), due_on);
        assert_ne!(contract.due_date(sale.sold_on()), due_on);
        assert!(title.description().ends_with("· contrato 007/2026"));
        assert_eq!(title.amount(), sale.value().unwrap());
    }

    #[test]
    fn the_receivable_due_on_a_date_is_not_made_for_an_unpriced_sale() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 10, "2026-03-05T15:00:00Z");
        let due_on = chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();

        let title = sale_title_due_on(&sale, None, due_on, None, Uuid::now_v7()).unwrap();

        assert!(title.is_none());
    }
}
