use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::card::used::{CardUse, UsedCard};
use super::{Repositories, barter, invalid, rule};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::purchase::{LousaReference, Purchase, SpotPrice};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::{end_of, format_date, start_of};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::pricing::Pricing;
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

pub fn purchase_title(
    purchase: &Purchase,
    contract: Option<&Contract>,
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
            due_on: contract.map_or(purchase.purchased_on(), |contract| {
                contract.due_date(purchase.purchased_on())
            }),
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

pub fn sale_title(
    sale: &Sale,
    contract: Option<&Contract>,
    product_name: Option<&str>,
    category_id: Uuid,
) -> Result<Option<Title>, DomainError> {
    let due_on = contract.map_or(sale.sold_on(), |contract| contract.due_date(sale.sold_on()));
    sale_title_due_on(sale, due_on, product_name, category_id)
}

/// The priced sale's receivable, due on `due_on`.
pub fn sale_title_due_on(
    sale: &Sale,
    due_on: chrono::NaiveDate,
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
        description: &describe("Venda", product_name, sale.sold_on()),
        category_id,
        origin: TitleOrigin::Sale(sale.id()),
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

pub fn undo_title(title: Option<Title>, changes: &mut Changes) -> bool {
    match title {
        None => false,
        Some(title) if title.has_settlements() => true,
        Some(mut title) => {
            title.remove();
            changes.titles.push(Stored::Changed(title));
            false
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

/// The fixation receivables a sale's items release, or the id of the first title that refuses
/// (a settled one it would remove, or one it can't shrink).
pub fn release_fixation_items(
    sale: &Sale,
    titles: &HashMap<Uuid, (Title, NaiveDate)>,
) -> Result<Vec<Stored<Title>>, Uuid> {
    let mut values: BTreeMap<Uuid, i64> = BTreeMap::new();
    for item in sale.fixation_items() {
        if let (Some(fixation_id), Some(value)) = (item.fixation_id(), item.value()) {
            *values.entry(fixation_id).or_default() += value;
        }
    }
    let mut released: Vec<Title> = Vec::new();
    for (fixation_id, value) in values {
        let Some((title, due_on)) = titles.get(&fixation_id) else {
            continue;
        };
        let mut title = title.clone();
        if value >= title.amount() {
            if title.has_settlements() {
                return Err(title.id());
            }
            title.remove();
        } else if title.release(*due_on, value).is_err() {
            return Err(title.id());
        }
        released.push(title);
    }
    released.sort_by_key(Title::id);
    Ok(released.into_iter().map(Stored::Changed).collect())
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

pub async fn undo_sale(
    repositories: &Repositories,
    actor: &Actor,
    mut sale: Sale,
    changes: &mut Changes,
) -> Result<Sale, UseCaseError> {
    let company_id = actor.company_id();
    if sale.is_priced_by_fixations() {
        let titles = fixation_titles(repositories, company_id, &sale).await?;
        match release_fixation_items(&sale, &titles) {
            Ok(released) => {
                changes.titles.extend(released);
                sale.undo(false);
            }
            Err(_) => sale.undo(true),
        }
    } else {
        let mut title = repositories
            .titles
            .by_origins(company_id, &sale_title_origins(&sale))
            .await?
            .into_iter()
            .next();
        let mut offset = false;
        if let Some(title) = title.as_mut() {
            offset = barter::undo_offsets(repositories, actor, &sale, title, changes).await?;
        }
        if offset && let Some(title) = title.as_ref().filter(|title| title.has_settlements()) {
            changes.titles.push(Stored::Changed(title.clone()));
        }
        let kept = undo_title(title, changes);
        sale.undo(kept);
    }
    changes.sales.push(Stored::Changed(sale.clone()));
    Ok(sale)
}

struct Slot {
    fixation: Fixation,
    free: i64,
    title: Option<Title>,
    is_new: bool,
    changed: bool,
}

pub struct FixationPool {
    contract: Contract,
    product_name: Option<String>,
    category_id: Uuid,
    slots: Vec<Slot>,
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
        Ok(Self {
            contract: contract.clone(),
            product_name,
            category_id,
            slots: fixations
                .into_iter()
                .map(|fixation| Slot {
                    free: fixation.quantity() - used.get(&fixation.id()).copied().unwrap_or(0),
                    title: titles.remove(&fixation.id()),
                    is_new: false,
                    changed: false,
                    fixation,
                })
                .collect(),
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
            slots: vec![Slot {
                free: fixation.quantity(),
                title: None,
                is_new: false,
                changed: false,
                fixation,
            }],
        }
    }

    pub fn allocate(&mut self, sale: &mut Sale) -> Result<(), DomainError> {
        for slot in &mut self.slots {
            if slot.free <= 0 {
                continue;
            }
            let Some(item) = sale.take_from_fixation(
                slot.fixation.id(),
                slot.fixation.price_per_sack(),
                slot.free,
            )?
            else {
                continue;
            };
            slot.free -= item.quantity();
            let value = item.value().unwrap_or(0);
            if value <= 0 {
                continue;
            }
            let due_on = fixation_due(&self.contract, slot.fixation.fixed_on(), sale.sold_on());
            match &mut slot.title {
                Some(title) => {
                    title.grow_due(due_on, value)?;
                    slot.changed = true;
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
        Ok(())
    }

    pub fn title_of(&self, fixation_id: Uuid) -> Option<&Title> {
        self.slots
            .iter()
            .find(|slot| slot.fixation.id() == fixation_id)
            .and_then(|slot| slot.title.as_ref())
    }

    pub fn write(self, changes: &mut Changes) {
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

pub fn check_negotiation(
    actor: &Actor,
    purchase: &Purchase,
    typed: Option<i64>,
) -> Result<(), UseCaseError> {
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

/// COR V7: a purchase above its contract is accepted at the contract's price once confirmed. The
/// excess, in grams, or the question to confirm; a member without `contract:read` is not told by
/// how much. A contract by value has no quantity and asks nothing.
pub async fn check_over_purchase_contract(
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
    let number = contract
        .number()
        .map(|number| format!(" {}", number.as_str()))
        .unwrap_or_default();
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
                    if typed.is_some() {
                        return Err(super::invalid(
                            "price_per_sack",
                            "Um contrato de preço fixo não aceita outro preço.",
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

pub fn check_sale_contract(sale: &Sale, contract: &Contract) -> Result<(), UseCaseError> {
    if contract.kind() != ContractKind::Sale
        || !sale
            .buyer_id()
            .is_some_and(|buyer| contract.is_buyer(buyer))
        || contract.product_id() != sale.product_id()
    {
        return Err(rule("contract_mismatch", CONTRACT_MISMATCH));
    }
    contract.check_open()?;
    if sale.harvest_id() != Some(contract.harvest_id()) {
        return Err(rule("contract_harvest_mismatch", CONTRACT_HARVEST_MISMATCH));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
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
                let due_on = sale.sold_on();
                let title =
                    fixation_title(fixation, &contract, None, Uuid::now_v7(), due_on, 2_600_000)
                        .unwrap();
                (fixation.id(), (title, due_on))
            })
            .collect();

        let released = release_fixation_items(&sale, &titles).unwrap();

        let ids: Vec<Uuid> = released.iter().map(|stored| stored.entity().id()).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids.len(), 3);
        assert_eq!(ids, sorted);
    }
}
