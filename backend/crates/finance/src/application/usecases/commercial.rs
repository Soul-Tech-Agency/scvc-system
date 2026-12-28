use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::card::used::{CardUse, UsedCard};
use super::reversal::reverse_title;
use super::{Repositories, barter, invalid, rule};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::purchase::{Purchase, SpotPrice};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::{end_of, format_date, start_of};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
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

pub fn sale_title_origin(sale: &Sale) -> TitleOrigin {
    sale.whole_allocation_id()
        .map_or(TitleOrigin::Sale(sale.id()), TitleOrigin::SaleAllocation)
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
            due_on: contract.due_date(fixation.fixed_on()),
            amount: value,
        }],
    })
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

/// Reverses, on each fixation's receivable, the value of the sale's items it covered: a partial
/// reversal, and the receivable stays for the fixation's other sales. Writes nothing and answers
/// the first title without that much open.
pub fn release_fixation_items(
    sale: &Sale,
    titles: &HashMap<Uuid, Title>,
    cause: ReversalCause,
    changes: &mut Changes,
) -> Result<(), Uuid> {
    let mut values: BTreeMap<Uuid, i64> = BTreeMap::new();
    for item in sale.fixation_items() {
        if let (Some(fixation_id), Some(value)) = (item.fixation_id(), item.value()) {
            *values.entry(fixation_id).or_default() += value;
        }
    }
    let mut released: Vec<(&Title, i64)> = Vec::new();
    for (fixation_id, value) in values {
        let Some(title) = titles.get(&fixation_id).filter(|_| value > 0) else {
            continue;
        };
        let value = if title.has_settlements() {
            value
        } else {
            value.min(title.amount())
        };
        if value > title.open_amount() {
            return Err(title.id());
        }
        released.push((title, value));
    }
    released.sort_by_key(|(title, _)| title.id());
    let cause = cause.because(ReversalReason::FixationReleased);
    let mut reversed = Changes::default();
    for (title, value) in released {
        reverse_title(title.clone(), cause, sale.id(), Some(value), &mut reversed)
            .map_err(|_| title.id())?;
    }
    changes.periods.append(&mut reversed.periods);
    changes.offsets.append(&mut reversed.offsets);
    changes.settlements.append(&mut reversed.settlements);
    changes.titles.append(&mut reversed.titles);
    Ok(())
}

pub async fn fixation_titles(
    repositories: &Repositories,
    company_id: Uuid,
    sale: &Sale,
) -> Result<HashMap<Uuid, Title>, UseCaseError> {
    let origins: Vec<TitleOrigin> = sale
        .fixation_items()
        .filter_map(|item| item.fixation_id())
        .map(TitleOrigin::Fixation)
        .collect();
    if origins.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(repositories
        .titles
        .by_origins(company_id, &origins)
        .await?
        .into_iter()
        .filter_map(|title| match title.origin() {
            TitleOrigin::Fixation(id) => Some((id, title)),
            _ => None,
        })
        .collect())
}

/// Undoes a sale whose exit was reversed: its open receivable is reversed, never removed, and a
/// settled or partly settled one stays as it is, with the sale reverted (ADR 0037 R2 9.4).
pub async fn undo_sale(
    repositories: &Repositories,
    actor: &Actor,
    mut sale: Sale,
    cause: ReversalCause,
    changes: &mut Changes,
) -> Result<Sale, UseCaseError> {
    let company_id = actor.company_id();
    if sale.is_priced_by_fixations() {
        let titles = fixation_titles(repositories, company_id, &sale).await?;
        let kept = release_fixation_items(&sale, &titles, cause, changes).is_err();
        sale.undo(kept);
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
        let kept = match title {
            Some(title) if title.has_settlements() => {
                if offset {
                    changes.titles.push(Stored::Changed(title));
                }
                true
            }
            Some(title) => {
                reverse_title(title, cause, sale.id(), None, changes)?;
                false
            }
            None => false,
        };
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
            match &mut slot.title {
                Some(title) => {
                    title.grow(value)?;
                    slot.changed = true;
                }
                None => {
                    slot.title = Some(fixation_title(
                        &slot.fixation,
                        &self.contract,
                        self.product_name.as_deref(),
                        self.category_id,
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
        None => repositories
            .board_prices
            .in_effect_at(
                company_id,
                product_id,
                purchase.purchased_at().unwrap_or(day_end),
            )
            .await?
            .ok_or_else(|| board_price_missing(product_name)),
        Some(id) => {
            let entry = repositories
                .board_prices
                .find(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("board_price"))?;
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

pub async fn price_purchase(
    repositories: &Repositories,
    purchase: &mut Purchase,
    product_name: Option<&str>,
    spot: Option<SpotRequest>,
    contract: Option<ContractRequest>,
) -> Result<Option<Contract>, UseCaseError> {
    let company_id = purchase.company_id();
    match (spot, contract) {
        (Some(_), Some(_)) => Err(super::invalid(
            "contract",
            "Escolha o preço da lousa ou um contrato, não os dois.",
        )),
        (None, None) => Ok(None),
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
        let titles: HashMap<Uuid, Title> = fixations
            .iter()
            .rev()
            .map(|fixation| {
                let title =
                    fixation_title(fixation, &contract, None, Uuid::now_v7(), 2_600_000).unwrap();
                (fixation.id(), title)
            })
            .collect();

        let mut changes = Changes::default();
        let cause = asked_by(&kit.owner(), ReversalReason::SaleCanceled);
        release_fixation_items(&sale, &titles, cause, &mut changes).unwrap();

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
}
