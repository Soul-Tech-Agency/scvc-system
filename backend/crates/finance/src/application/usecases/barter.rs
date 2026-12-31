use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::paid_by_other::check_reversal;
use super::{Ports, Repositories, rule};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::settlement::settlement_json;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::offset::{Offset, OffsetDraft};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::money::cents;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarterPurchase {
    pub purchase: InputPurchase,
    pub payable_open_amount: i64,
    /// What was left of its bill when it was undone after a payment: nobody owes it.
    pub no_longer_owed_amount: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarterView {
    pub purchases: Vec<BarterPurchase>,
    pub value: i64,
    pub quantity: i64,
    pub offset_value: i64,
    pub remaining_value: i64,
    pub remaining_quantity: i64,
}

fn counted(purchase: &InputPurchase) -> bool {
    purchase.status() != InputPurchaseStatus::Canceled
}

fn value_of<'a>(
    purchases: impl IntoIterator<Item = &'a InputPurchase>,
) -> Result<i64, DomainError> {
    cents(
        purchases
            .into_iter()
            .filter(|purchase| counted(purchase))
            .map(|purchase| i128::from(purchase.total()))
            .sum(),
    )
}

async fn purchases_of(
    repositories: &Repositories,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<InputPurchase>, UseCaseError> {
    Ok(repositories
        .input_purchases
        .find_many(company_id, ids)
        .await?)
}

struct Payables {
    owed: Vec<Title>,
    /// The bills nobody owes any more: no grain pays them, and they show nothing open.
    undone: Vec<Title>,
}

impl Payables {
    fn open_of(&self, purchase_id: Uuid) -> i64 {
        bill_of(&self.owed, purchase_id).map_or(0, Title::open_amount)
    }
}

fn bill_of(titles: &[Title], purchase_id: Uuid) -> Option<&Title> {
    titles
        .iter()
        .find(|title| title.origin() == TitleOrigin::InputPurchase(purchase_id))
}

async fn payables_of(
    repositories: &Repositories,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Payables, UseCaseError> {
    let origins: Vec<TitleOrigin> = ids
        .iter()
        .copied()
        .map(TitleOrigin::InputPurchase)
        .collect();
    let mut payables = repositories.titles.by_origins(company_id, &origins).await?;
    let owed_ids: Vec<Uuid> = payables.iter().map(Title::id).collect();
    let undone = repositories
        .titles
        .undone_bills(company_id, &owed_ids)
        .await?;
    payables.retain(|title| !title.is_removed());
    payables.sort_by_key(Title::id);
    let (undone, owed) = payables
        .into_iter()
        .partition(|title| undone.contains(&title.id()));
    Ok(Payables { owed, undone })
}

/// What the grain of the contract pays: the purchases whole and, of an undone one nobody owes any
/// more, only what grain already paid; nothing of one whose bill was closed by its reversal.
async fn traded_value(
    repositories: &Repositories,
    contract: &Contract,
    purchases: &[InputPurchase],
    Payables { owed, undone }: &Payables,
) -> Result<i64, UseCaseError> {
    let left_zero = repositories.titles.undone_left_zero();
    let standing = value_of(purchases.iter().filter(|purchase| {
        !(left_zero && purchase.is_undone()) || bill_of(owed, purchase.id()).is_some()
    }))?;
    if undone.is_empty() {
        return Ok(standing);
    }
    let company_id = contract.company_id();
    let mut in_grain = 0;
    for offset in repositories
        .settlements
        .offsets_of_contract(company_id, contract.id())
        .await?
    {
        in_grain += repositories
            .settlements
            .of_offset(company_id, offset.id())
            .await?
            .iter()
            .filter(|paid| undone.iter().any(|title| title.id() == paid.title_id()))
            .map(|paid| i128::from(paid.amount()))
            .sum::<i128>();
    }
    Ok(cents(i128::from(standing) + in_grain)?)
}

pub async fn check_barter(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<(), UseCaseError> {
    let ids = contract.barter_purchase_ids();
    if ids.is_empty() {
        return Ok(());
    }
    let company_id = contract.company_id();
    let purchases = purchases_of(repositories, company_id, ids).await?;
    if purchases.len() != ids.len() || !purchases.iter().all(counted) {
        return Err(UseCaseError::NotFound("input_purchase"));
    }
    if purchases
        .iter()
        .any(|purchase| purchase.supplier_id() != contract.partner_id())
    {
        return Err(rule(
            "barter_supplier_not_buyer",
            "A troca só paga insumos comprados do próprio comprador do contrato.",
        ));
    }
    let linked = repositories
        .input_purchases
        .barter_contracts(company_id, ids)
        .await?;
    if linked
        .values()
        .any(|contract_id| *contract_id != contract.id())
    {
        return Err(rule(
            "barter_purchase_linked",
            "Esta compra de insumos já está em outro contrato de troca.",
        ));
    }
    contract.check_barter_quantity(value_of(&purchases)?)?;
    Ok(())
}

pub async fn barter_value(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<i64, UseCaseError> {
    let (company_id, ids) = (contract.company_id(), contract.barter_purchase_ids());
    let purchases = purchases_of(repositories, company_id, ids).await?;
    if !repositories.titles.undone_left_zero() {
        return Ok(value_of(&purchases)?);
    }
    let payables = payables_of(repositories, company_id, ids).await?;
    traded_value(repositories, contract, &purchases, &payables).await
}

pub async fn barter_views(
    repositories: &Repositories,
    contracts: &[Contract],
) -> Result<HashMap<Uuid, BarterView>, UseCaseError> {
    let mut views = HashMap::new();
    for contract in contracts {
        let ids = contract.barter_purchase_ids();
        if ids.is_empty() {
            continue;
        }
        let company_id = contract.company_id();
        let purchases = purchases_of(repositories, company_id, ids).await?;
        let payables = payables_of(repositories, company_id, ids).await?;
        let offset_value: i64 = repositories
            .settlements
            .offsets_of_contract(company_id, contract.id())
            .await?
            .iter()
            .map(Offset::amount)
            .sum();
        let value = traded_value(repositories, contract, &purchases, &payables).await?;
        let remaining_value = (value - offset_value).max(0);
        views.insert(
            contract.id(),
            BarterView {
                purchases: purchases
                    .into_iter()
                    .map(|purchase| BarterPurchase {
                        payable_open_amount: payables.open_of(purchase.id()),
                        no_longer_owed_amount: bill_of(&payables.undone, purchase.id())
                            .map(Title::open_amount),
                        purchase,
                    })
                    .collect(),
                value,
                quantity: contract.barter_quantity(value)?,
                offset_value,
                remaining_value,
                remaining_quantity: contract.barter_quantity(remaining_value)?,
            },
        );
    }
    Ok(views)
}

fn offset_json(offset: &Offset) -> serde_json::Value {
    json!({
        "id": offset.id(),
        "company_id": offset.company_id(),
        "contract_id": offset.contract_id(),
        "sale_id": offset.sale_id(),
        "amount": offset.amount(),
        "settled_on": offset.settled_on(),
        "created_at": offset.created_at(),
        "deleted_at": offset.deleted_at(),
    })
}

pub async fn offset_sale(
    repositories: &Repositories,
    actor: &Actor,
    contract: &Contract,
    sale: &Sale,
    receivable: &mut Title,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let ids = contract.barter_purchase_ids();
    if ids.is_empty() {
        return Ok(());
    }
    let company_id = actor.company_id();
    let offset_value: i64 = repositories
        .settlements
        .offsets_of_contract(company_id, contract.id())
        .await?
        .iter()
        .map(Offset::amount)
        .sum();
    let left = barter_value(repositories, contract).await? - offset_value;
    let mut payables = payables_of(repositories, company_id, ids).await?.owed;
    let Some(planned) = Offset::plan(
        OffsetDraft {
            company_id,
            contract_id: contract.id(),
            sale_id: sale.id(),
            settled_on: sale.sold_on(),
        },
        left,
        receivable,
        &mut payables,
    )?
    else {
        return Ok(());
    };
    let paid: Vec<Uuid> = planned
        .settlements
        .iter()
        .map(Settlement::title_id)
        .collect();
    let payables: Vec<Title> = payables
        .into_iter()
        .filter(|title| paid.contains(&title.id()))
        .collect();
    changes.actions.push(
        ActionPerformed::new(
            actor,
            "finance.offset.register",
            "offset",
            planned.offset.id(),
        )
        .after(json!({
            "offset": offset_json(&planned.offset),
            "settlements": planned.settlements.iter().map(settlement_json).collect::<Vec<_>>(),
            "title_ids": std::iter::once(receivable.id())
                .chain(payables.iter().map(Title::id))
                .collect::<Vec<_>>(),
        }))
        .subject_ids([contract.partner_id()]),
    );
    changes
        .titles
        .extend(payables.into_iter().map(Stored::Changed));
    changes
        .periods
        .push(PeriodTouch::month(company_id, planned.offset.settled_on()));
    changes.offsets.push(Stored::New(planned.offset));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    Ok(())
}

/// The title already read for these changes, or a first read of it.
async fn title_in<'a>(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
    titles: &'a mut BTreeMap<Uuid, Title>,
) -> Result<&'a mut Title, UseCaseError> {
    match titles.entry(id) {
        Entry::Occupied(title) => Ok(title.into_mut()),
        Entry::Vacant(place) => {
            let title = repositories
                .titles
                .find_any(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("title"))?;
            Ok(place.insert(title))
        }
    }
}

/// The reason kept when the barter comes back with its sale, with nobody asked for one.
const SALE_UNDONE: &str = "A venda foi desfeita e a compensação da troca voltou junto.";

async fn reverse(
    repositories: &Repositories,
    ports: Option<&Ports>,
    actor: &Actor,
    mut offset: Offset,
    reason: &str,
    titles: &mut BTreeMap<Uuid, Title>,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let company_id = actor.company_id();
    let before = offset_json(&offset);
    let settlements = repositories
        .settlements
        .of_offset(company_id, offset.id())
        .await?;
    let mut removed = Vec::with_capacity(settlements.len());
    let mut partner_ids = Vec::new();
    for mut settlement in settlements {
        let title = title_in(repositories, company_id, settlement.title_id(), titles).await?;
        if let Some(ports) = ports {
            check_reversal(repositories, ports, actor, title, &settlement).await?;
        }
        title.unsettle(settlement.installment_number(), settlement.amount())?;
        partner_ids.extend(title.partner_id());
        settlement.remove(reason);
        removed.push(settlement);
    }
    offset.remove();
    partner_ids.sort();
    partner_ids.dedup();
    changes.actions.push(
        ActionPerformed::new(actor, "finance.offset.remove", "offset", offset.id())
            .before(before)
            .after(json!({
                "offset": offset_json(&offset),
                "settlements": removed.iter().map(settlement_json).collect::<Vec<_>>(),
                "reversal_reason": reason,
            }))
            .personal_fields(["/reversal_reason"])
            .read_permission("title:read")
            .subject_ids(partner_ids),
    );
    changes.offsets.push(Stored::Changed(offset));
    changes
        .settlements
        .extend(removed.into_iter().map(Stored::Changed));
    Ok(())
}

pub async fn reverse_offset(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    offset_id: Uuid,
    reason: &str,
    changes: &mut Changes,
) -> Result<Vec<Title>, UseCaseError> {
    let offset = repositories
        .settlements
        .offset(actor.company_id(), offset_id)
        .await?
        .ok_or(UseCaseError::NotFound("settlement"))?;
    if let Some(contract_id) = offset.contract_id() {
        let contract = repositories
            .contracts
            .find(actor.company_id(), contract_id)
            .await?;
        changes.touched_contracts.extend(contract);
    }
    changes
        .periods
        .push(PeriodTouch::month(actor.company_id(), offset.settled_on()));
    let mut titles = BTreeMap::new();
    reverse(
        repositories,
        Some(ports),
        actor,
        offset,
        reason,
        &mut titles,
        changes,
    )
    .await?;
    Ok(titles.into_values().collect())
}

/// Whether an offset paid an installment that was then marked to be paid back. The titles it reads
/// stay in `titles`, the same ones the reversal writes, so their version catches a mark made since.
async fn paid_a_marked_installment(
    repositories: &Repositories,
    company_id: Uuid,
    offsets: &[Offset],
    titles: &mut BTreeMap<Uuid, Title>,
) -> Result<bool, UseCaseError> {
    for offset in offsets {
        for settlement in repositories
            .settlements
            .of_offset(company_id, offset.id())
            .await?
        {
            let title = title_in(repositories, company_id, settlement.title_id(), titles).await?;
            if title
                .owed_after(settlement.installment_number(), settlement.created_at())
                .is_some()
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The barter of a sale whose exit was reversed. When it paid an installment now owed to a
/// person it stays, and the sale is kept as reverted, like one already paid in money.
pub async fn undo_offsets(
    repositories: &Repositories,
    actor: &Actor,
    sale: &Sale,
    receivables: &mut [Title],
    changes: &mut Changes,
) -> Result<bool, UseCaseError> {
    let offsets = repositories
        .settlements
        .offsets_of_sale(actor.company_id(), sale.id())
        .await?;
    let mut titles: BTreeMap<Uuid, Title> = receivables
        .iter()
        .map(|title| (title.id(), title.clone()))
        .collect();
    if offsets.is_empty()
        || paid_a_marked_installment(repositories, actor.company_id(), &offsets, &mut titles)
            .await?
    {
        return Ok(false);
    }
    let mut contract_ids: Vec<Uuid> = offsets.iter().filter_map(Offset::contract_id).collect();
    contract_ids.sort();
    contract_ids.dedup();
    for contract_id in contract_ids {
        if changes
            .touched_contracts
            .iter()
            .any(|touched| touched.id() == contract_id)
        {
            continue;
        }
        let contract = repositories
            .contracts
            .find(actor.company_id(), contract_id)
            .await?;
        changes.touched_contracts.extend(contract);
    }
    for offset in offsets {
        reverse(
            repositories,
            None,
            actor,
            offset,
            SALE_UNDONE,
            &mut titles,
            changes,
        )
        .await?;
    }
    for receivable in receivables.iter_mut() {
        if let Some(title) = titles.remove(&receivable.id()) {
            *receivable = title;
        }
    }
    changes
        .titles
        .extend(titles.into_values().map(Stored::Changed));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
    use crate::application::usecases::contract::list::{
        ListContractsRequest, ListContractsUseCase,
    };
    use crate::application::usecases::contract::register::{
        RegisterContractRequest, RegisterContractUseCase,
    };
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[test]
    fn the_barter_value_sums_without_overflow() {
        let kit = Kit::new();
        let huge = inputs(&kit, kit.buyer, i64::MAX);

        assert!(matches!(
            value_of(std::slice::from_ref(&huge)),
            Ok(i64::MAX)
        ));
        assert!(matches!(
            value_of(&[huge.clone(), huge]),
            Err(DomainError::Invalid { .. })
        ));
    }

    fn inputs(kit: &Kit, supplier_id: Uuid, total: i64) -> InputPurchase {
        inputs_of(kit, kit.company_id, supplier_id, total, "2026-04-30")
    }

    fn inputs_of(
        kit: &Kit,
        company_id: Uuid,
        supplier_id: Uuid,
        total: i64,
        due_on: &str,
    ) -> InputPurchase {
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id,
            supplier_id,
            invoice_number: Some("1234"),
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, total).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id,
            kind: TitleKind::Payable,
            partner_id: Some(supplier_id),
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date(due_on),
                amount: total,
            }],
        })
        .unwrap();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable);
        });
        purchase
    }

    fn contract(kit: &Kit) -> Contract {
        kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::Term,
            Some(30),
            None,
        )
    }

    fn barter(id: Uuid, ids: Vec<Uuid>) -> UpdateContractRequest {
        UpdateContractRequest {
            id,
            number: None,
            notes: None,
            delivery_from: None,
            delivery_until: None,
            payment_term_days: None,
            payment_due_on: None,
            quantity: None,
            agreed_value: None,
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            quality_items: None,
            brokerage: None,
            barter_purchase_ids: Some(ids),
            additional_buyer_ids: None,
        }
    }

    async fn with_barter(kit: &Kit) -> (Contract, InputPurchase) {
        let contract = contract(kit);
        let purchase = inputs(kit, kit.buyer, 12_000_000);
        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), barter(contract.id(), vec![purchase.id()]))
            .await
            .unwrap();
        (contract, purchase)
    }

    async fn deliver(kit: &Kit, contract: &Contract, count: i64, at: &str) -> Sale {
        let sale = kit.sale(kit.buyer, count, at);
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    fn title_of(kit: &Kit, origin: TitleOrigin) -> Title {
        kit.store
            .state()
            .titles
            .iter()
            .find(|title| title.origin() == origin)
            .cloned()
            .unwrap()
    }

    fn receivable_of(kit: &Kit, sale_id: Uuid) -> Title {
        let sale = kit
            .store
            .state()
            .sales
            .iter()
            .find(|sale| sale.id() == sale_id)
            .cloned()
            .unwrap();
        title_of(
            kit,
            crate::application::usecases::commercial::sale_title_origin(&sale),
        )
    }

    async fn view_of(kit: &Kit, contract: &Contract) -> BarterView {
        GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetContractRequest { id: contract.id() })
            .await
            .unwrap()
            .data
            .barter
            .unwrap()
    }

    fn code_of<T>(result: Result<T, UseCaseError>) -> &'static str {
        match result.err() {
            Some(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Some(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            Some(UseCaseError::NotFound(what)) => what,
            Some(UseCaseError::Forbidden(_)) => "forbidden",
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_closed_month_refuses_the_offset_and_writes_nothing() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;
        let sale = kit.sale(kit.buyer, 600, "2026-03-20T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        let refused = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
        assert!(kit.store.state().offsets.is_empty());
    }

    #[tokio::test]
    async fn a_barter_of_120_thousand_at_120_a_sack_is_1000_of_the_1500_sacks() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;

        let view = view_of(&kit, &contract).await;

        assert_eq!(view.value, 12_000_000);
        assert_eq!(view.quantity, sacks(1_000));
        assert_eq!(view.remaining_quantity, sacks(1_000));
        assert_eq!(view.purchases[0].purchase.id(), purchase.id());
        assert_eq!(view.purchases[0].payable_open_amount, 12_000_000);
        assert_eq!(
            kit.store.state().contracts[0].barter_purchase_ids(),
            [purchase.id()]
        );
    }

    #[tokio::test]
    async fn a_contract_to_be_fixed_takes_no_barter() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let purchase = inputs(&kit, kit.buyer, 12_000_000);

        let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), barter(contract.id(), vec![purchase.id()]))
            .await;

        assert_eq!(code_of(result), "pricing");
    }

    #[tokio::test]
    async fn the_barter_pays_only_the_buyers_inputs_not_in_another_contract() {
        let kit = Kit::new();
        let (_, linked) = with_barter(&kit).await;
        let other = contract(&kit);
        let from_supplier = inputs(&kit, kit.supplier, 1_000);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), barter(other.id(), vec![from_supplier.id()]))
                    .await
            ),
            "barter_supplier_not_buyer"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), barter(other.id(), vec![linked.id()]))
                    .await
            ),
            "barter_purchase_linked"
        );
    }

    #[tokio::test]
    async fn a_barter_above_the_contract_quantity_is_refused() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let purchase = inputs(&kit, kit.buyer, 18_012_000);

        let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), barter(contract.id(), vec![purchase.id()]))
            .await;

        assert!(matches!(
            result.err(),
            Some(UseCaseError::Domain(DomainError::Invalid { field: "barter", message }))
                if message == "A troca passa da quantidade do contrato."
        ));
    }

    #[tokio::test]
    async fn the_quantity_never_goes_below_the_barter() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;

        let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    quantity: Some(sacks(999)),
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                    ..barter(contract.id(), Vec::new())
                },
            )
            .await;

        assert_eq!(code_of(result), "contract_quantity_below_used");
    }

    #[tokio::test]
    async fn the_barter_changes_only_before_the_first_delivery() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;
        deliver(&kit, &contract, 100, "2026-03-20T15:00:00Z").await;

        let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), barter(contract.id(), Vec::new()))
            .await;

        assert_eq!(code_of(result), "contract_in_use");
    }

    #[tokio::test]
    async fn the_barter_needs_the_contract_permission_and_the_companys_inputs() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = contract(&kit);
        let foreign = inputs(&other, kit.buyer, 1_000);
        let own = inputs(&kit, kit.buyer, 1_000);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.member(&["contract:read"]),
                        barter(contract.id(), vec![own.id()])
                    )
                    .await
            ),
            "forbidden"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), barter(contract.id(), vec![foreign.id()]))
                    .await
            ),
            "input_purchase"
        );
        assert!(
            kit.store.state().contracts[0]
                .barter_purchase_ids()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn each_delivery_pays_down_the_inputs_and_the_rest_is_due_in_money() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 50_000);
        let (contract, purchase) = with_barter(&kit).await;

        let first = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        let receivable = receivable_of(&kit, first.id());
        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        assert_eq!(receivable.amount(), 7_200_000);
        assert_eq!(receivable.open_amount(), 0);
        assert_eq!(payable.open_amount(), 4_800_000);
        {
            let state = kit.store.state();
            assert!(state.transactions.is_empty());
            assert_eq!(state.offsets.len(), 1);
            assert_eq!(state.offsets[0].settled_on(), first.sold_on());
            assert!(state.settlements.iter().all(|settlement| {
                settlement.account_id().is_none()
                    && settlement.offset_id() == Some(state.offsets[0].id())
            }));
            assert_eq!(state.accounts[0].id(), account.id());
            assert_eq!(state.accounts[0], account);
        }
        assert!(
            kit.store
                .action_names()
                .contains(&"finance.offset.register".to_string())
        );
        assert_eq!(
            view_of(&kit, &contract).await.remaining_quantity,
            sacks(400)
        );

        let second = deliver(&kit, &contract, 700, "2026-04-02T15:00:00Z").await;

        let receivable = receivable_of(&kit, second.id());
        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        assert_eq!(receivable.amount(), 8_400_000);
        assert_eq!(receivable.open_amount(), 3_600_000);
        assert_eq!(receivable.installments()[0].due_on(), date("2026-05-02"));
        assert_eq!(payable.open_amount(), 0);
        let view = view_of(&kit, &contract).await;
        assert_eq!(view.offset_value, 12_000_000);
        assert_eq!(view.remaining_quantity, 0);

        let third = deliver(&kit, &contract, 100, "2026-04-03T15:00:00Z").await;
        assert_eq!(receivable_of(&kit, third.id()).open_amount(), 1_200_000);
        assert!(kit.store.state().transactions.is_empty());
    }

    #[tokio::test]
    async fn the_estorno_of_either_side_reverses_the_whole_offset() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        let payable_id = title_of(&kit, TitleOrigin::InputPurchase(purchase.id())).id();
        let payable_side = kit
            .store
            .state()
            .settlements
            .iter()
            .find(|settlement| settlement.title_id() == payable_id)
            .cloned()
            .unwrap();

        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:delete"]),
                RemoveSettlementRequest {
                    id: payable_side.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(receivable_of(&kit, sale.id()).open_amount(), 7_200_000);
        assert_eq!(
            title_of(&kit, TitleOrigin::InputPurchase(purchase.id())).open_amount(),
            12_000_000
        );
        {
            let state = kit.store.state();
            assert!(state.settlements.iter().all(Settlement::is_removed));
            assert!(state.offsets.iter().all(Offset::is_removed));
            assert!(state.transactions.is_empty());
            assert_eq!(
                state.actions.last().unwrap().action,
                "finance.offset.remove"
            );
        }
        assert_eq!(
            view_of(&kit, &contract).await.remaining_quantity,
            sacks(1_000)
        );
    }

    #[tokio::test]
    async fn a_barter_before_a_reimbursement_mark_is_reversed_by_neither_side() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        let mut payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        payable.reimburse(1, kit.buyer, date("2026-03-20")).unwrap();
        kit.store_title(&payable);
        let sides = offset_sides(&kit);
        assert_eq!(sides.len(), 2);

        for side in sides {
            let refused = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: side.id(),
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await;
            assert_eq!(code_of(refused), "installment_marked_for_reimbursement");
        }
        assert!(!kit.store.state().offsets[0].is_removed());
    }

    #[tokio::test]
    async fn a_payment_on_the_inputs_leaves_less_to_offset() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        kit.pay(&payable, 11_000_000);

        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        assert_eq!(receivable_of(&kit, sale.id()).open_amount(), 6_200_000);
        assert_eq!(
            title_of(&kit, TitleOrigin::InputPurchase(purchase.id())).open_amount(),
            0
        );
    }

    fn registration(kit: &Kit, kind: &str, ids: Vec<Uuid>) -> RegisterContractRequest {
        RegisterContractRequest {
            retry: None,
            kind: kind.to_string(),
            number: None,
            partner_id: kit.buyer,
            product_id: kit.soybean.id,
            harvest_id: Some(kit.harvest.id),
            quantity: Some(sacks(1_500)),
            agreed_value: None,
            pricing: "fixed".to_string(),
            price_per_sack: Some(12_000),
            premium: None,
            payment_modality: "term".to_string(),
            payment_term_days: Some(30),
            payment_due_on: None,
            delivery_from: date("2026-02-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
            quality_items: None,
            brokerage: None,
            barter_purchase_ids: Some(ids),
            additional_buyer_ids: None,
        }
    }

    fn offset_sides(kit: &Kit) -> Vec<Settlement> {
        kit.store
            .state()
            .settlements
            .iter()
            .filter(|settlement| settlement.offset_id().is_some() && !settlement.is_removed())
            .cloned()
            .collect()
    }

    #[tokio::test]
    async fn registering_the_contract_with_the_barter_shows_1000_sacks_in_troca_and_500_in_money() {
        let kit = Kit::new();
        let purchase = inputs(&kit, kit.buyer, 12_000_000);

        let view = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                registration(&kit, "sale", vec![purchase.id()]),
            )
            .await
            .unwrap()
            .data;

        let barter = view.barter.unwrap();
        assert_eq!(barter.value, 12_000_000);
        assert_eq!(barter.quantity, sacks(1_000));
        assert_eq!(view.contract.missing(barter.quantity), Some(sacks(500)));
        assert_eq!(barter.offset_value, 0);
        assert_eq!(barter.remaining_value, 12_000_000);
        assert_eq!(barter.purchases[0].payable_open_amount, 12_000_000);
        assert_eq!(
            kit.store.state().contracts[0].barter_purchase_ids(),
            [purchase.id()]
        );
    }

    #[tokio::test]
    async fn a_purchase_contract_takes_no_barter() {
        let kit = Kit::new();
        let purchase = inputs(&kit, kit.buyer, 12_000_000);

        let result = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                registration(&kit, "purchase", vec![purchase.id()]),
            )
            .await;

        assert!(matches!(
            result.err(),
            Some(UseCaseError::Domain(DomainError::Invalid { field: "barter", message }))
                if message == "A troca só vale para contrato de venda."
        ));
        assert!(kit.store.state().contracts.is_empty());
    }

    #[tokio::test]
    async fn the_barter_sacks_are_the_total_over_the_price_rounded_to_two_places() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let down = inputs(&kit, kit.buyer, 1_000_000);
        let up = inputs(&kit, kit.buyer, 1_000_070);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        usecase
            .handle(&kit.owner(), barter(contract.id(), vec![down.id()]))
            .await
            .unwrap();
        assert_eq!(view_of(&kit, &contract).await.quantity, 4_999_800);

        usecase
            .handle(&kit.owner(), barter(contract.id(), vec![up.id()]))
            .await
            .unwrap();
        assert_eq!(view_of(&kit, &contract).await.quantity, 5_000_400);
    }

    #[tokio::test]
    async fn the_offset_pays_the_payable_due_first() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let later = inputs_of(&kit, kit.company_id, kit.buyer, 6_000_000, "2026-05-30");
        let sooner = inputs_of(&kit, kit.company_id, kit.buyer, 6_000_000, "2026-04-30");
        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                barter(contract.id(), vec![later.id(), sooner.id()]),
            )
            .await
            .unwrap();

        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        let sooner_payable = title_of(&kit, TitleOrigin::InputPurchase(sooner.id()));
        let later_payable = title_of(&kit, TitleOrigin::InputPurchase(later.id()));
        let receivable = receivable_of(&kit, sale.id());
        assert_eq!(sooner_payable.open_amount(), 0);
        assert_eq!(later_payable.open_amount(), 4_800_000);
        let sides = offset_sides(&kit);
        assert_eq!(sides.len(), 3);
        let on = |id: Uuid| -> i64 {
            sides
                .iter()
                .filter(|side| side.title_id() == id)
                .map(Settlement::amount)
                .sum()
        };
        assert_eq!(on(receivable.id()), 7_200_000);
        assert_eq!(on(sooner_payable.id()) + on(later_payable.id()), 7_200_000);
        assert!(sides.iter().all(|side| side.interest() == 0
            && side.discount() == 0
            && side.settled_on() == sale.sold_on()));
    }

    #[tokio::test]
    async fn inputs_already_paid_in_money_leave_nothing_to_offset() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        kit.pay(
            &title_of(&kit, TitleOrigin::InputPurchase(purchase.id())),
            12_000_000,
        );

        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        assert_eq!(receivable_of(&kit, sale.id()).open_amount(), 7_200_000);
        assert!(kit.store.state().offsets.is_empty());
        assert!(
            !kit.store
                .action_names()
                .contains(&"finance.offset.register".to_string())
        );
    }

    #[tokio::test]
    async fn inputs_undone_after_a_payment_take_no_grain_only_with_the_switch_on() {
        for (undone_left_zero, open, received) in
            [(false, 7_000_000, 200_000), (true, 0, 7_200_000)]
        {
            let kit = Kit::new();
            let (contract, purchase) = with_barter(&kit).await;
            let origin = TitleOrigin::InputPurchase(purchase.id());
            kit.pay(&title_of(&kit, origin), 5_000_000);
            kit.store.seed(|state| {
                state.undone_left_zero = undone_left_zero;
                state.input_purchases[0].undo(true);
            });
            let view = view_of(&kit, &contract).await;
            assert_eq!(view.purchases[0].payable_open_amount, open);
            let (no_longer_owed, value) = if undone_left_zero {
                (Some(7_000_000), 0)
            } else {
                (None, 12_000_000)
            };
            assert_eq!(view.purchases[0].no_longer_owed_amount, no_longer_owed);
            assert_eq!((view.value, view.remaining_value), (value, value));

            let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

            assert_eq!(receivable_of(&kit, sale.id()).open_amount(), received);
            assert_eq!(kit.store.state().offsets.is_empty(), undone_left_zero);
        }
    }

    #[tokio::test]
    async fn undone_inputs_whose_payment_was_reversed_have_nothing_to_deliver_with_the_switch_on() {
        for (undone_left_zero, value) in [(false, 12_000_000), (true, 0)] {
            let kit = Kit::new();
            let (contract, purchase) = with_barter(&kit).await;
            let bill = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
            let paid = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: bill.id(),
                        version: None,
                        installment_number: 1,
                        account_id: kit.account("Caixa", 10_000_000).id(),
                        amount: 5_000_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-04-10"),
                    },
                )
                .await
                .unwrap()
                .data;
            kit.store.seed(|state| {
                state.undone_left_zero = undone_left_zero;
                state.input_purchases[0].undo(true);
            });
            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_correction(Some(false))
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: paid.id(),
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await
                .unwrap();

            let view = view_of(&kit, &contract).await;

            assert_eq!((view.value, view.remaining_value), (value, value));
            assert_eq!(view.purchases[0].payable_open_amount, 0);
            assert_eq!(view.purchases[0].no_longer_owed_amount, None);
        }
    }

    #[tokio::test]
    async fn inputs_undone_after_grain_paid_a_part_leave_the_others_whole_to_deliver() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let undone = inputs_of(&kit, kit.company_id, kit.buyer, 9_000_000, "2026-04-30");
        let standing = inputs_of(&kit, kit.company_id, kit.buyer, 6_000_000, "2026-05-30");
        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                barter(contract.id(), vec![undone.id(), standing.id()]),
            )
            .await
            .unwrap();
        deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        kit.store.seed(|state| {
            state.undone_left_zero = true;
            let purchase = state
                .input_purchases
                .iter_mut()
                .find(|purchase| purchase.id() == undone.id())
                .unwrap();
            purchase.undo(true);
        });

        let view = view_of(&kit, &contract).await;

        assert_eq!(
            (view.value, view.offset_value, view.remaining_value),
            (13_200_000, 7_200_000, 6_000_000)
        );
        assert_eq!(view.remaining_quantity, sacks(500));
        let left: Vec<_> = view
            .purchases
            .iter()
            .map(|item| (item.payable_open_amount, item.no_longer_owed_amount))
            .collect();
        assert!(left.contains(&(0, Some(1_800_000))));
        assert!(left.contains(&(6_000_000, None)));
    }

    #[tokio::test]
    async fn the_offset_is_audited_with_the_buyer_as_subject() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;

        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        let receivable = receivable_of(&kit, sale.id());
        let state = kit.store.state();
        let action = state
            .actions
            .iter()
            .find(|action| action.action == "finance.offset.register")
            .unwrap();
        assert_eq!(action.entity, "offset");
        assert_eq!(action.entity_id, state.offsets[0].id());
        assert_eq!(action.subject_ids, [kit.buyer]);
        assert!(action.personal_fields.is_empty());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["offset"]["amount"], 7_200_000);
        assert_eq!(after["offset"]["sale_id"], json!(sale.id()));
        assert_eq!(after["settlements"].as_array().unwrap().len(), 2);
        assert_eq!(after["title_ids"], json!([receivable.id(), payable.id()]));
    }

    #[tokio::test]
    async fn the_estorno_of_the_receivable_side_reverses_both_and_is_audited() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        let receivable_id = receivable_of(&kit, sale.id()).id();
        let side = offset_sides(&kit)
            .into_iter()
            .find(|side| side.title_id() == receivable_id)
            .unwrap();
        let version = kit.store.state().contracts[0].version();

        let response = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:delete"]),
                RemoveSettlementRequest {
                    id: side.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
        let removed = response.data;

        let offset = response.labels.offset(side.offset_id().unwrap()).unwrap();
        assert_eq!(offset.contract_id(), Some(contract.id()));
        assert_eq!(offset.sale_id(), Some(sale.id()));
        assert!(removed.is_removed());
        assert_eq!(removed.id(), side.id());
        assert_eq!(receivable_of(&kit, sale.id()).open_amount(), 7_200_000);
        assert_eq!(
            title_of(&kit, TitleOrigin::InputPurchase(purchase.id())).open_amount(),
            12_000_000
        );
        let state = kit.store.state();
        assert!(state.contracts[0].version() > version);
        let action = state.actions.last().unwrap();
        assert_eq!(action.action, "finance.offset.remove");
        assert_eq!(action.subject_ids, [kit.buyer]);
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        let after = action.after.as_ref().unwrap();
        assert!(!after["offset"]["deleted_at"].is_null());
        assert_eq!(after["reversal_reason"], "Lançada em duplicidade.");
        assert_eq!(action.personal_fields, ["/reversal_reason"]);
        assert_eq!(action.read_permission.as_deref(), Some("title:read"));
        assert!(
            state
                .settlements
                .iter()
                .filter(|settlement| settlement.offset_id() == side.offset_id())
                .all(|settlement| settlement.reversal_reason() == Some("Lançada em duplicidade."))
        );
    }

    #[tokio::test]
    async fn the_estorno_needs_its_permission() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;
        deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        let side = offset_sides(&kit).remove(0);

        let result = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:read"]),
                RemoveSettlementRequest {
                    id: side.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await;

        assert_eq!(code_of(result), "forbidden");
        assert_eq!(offset_sides(&kit).len(), 2);
    }

    #[tokio::test]
    async fn another_companys_offset_contract_and_inputs_are_not_found() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;
        deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;
        let side = offset_sides(&kit).remove(0);
        let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());
        let foreign = inputs_of(&kit, Uuid::now_v7(), kit.buyer, 1_000, "2026-04-30");
        let fresh = super::tests::contract(&kit);

        assert_eq!(
            code_of(
                RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &stranger,
                        RemoveSettlementRequest {
                            id: side.id(),
                            reason: "Lançada em duplicidade.".to_string()
                        }
                    )
                    .await
            ),
            "settlement"
        );
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        assert_eq!(
            code_of(
                usecase
                    .handle(&stranger, barter(contract.id(), Vec::new()))
                    .await
            ),
            "contract"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), barter(fresh.id(), vec![foreign.id()]))
                    .await
            ),
            "input_purchase"
        );
        assert_eq!(offset_sides(&kit).len(), 2);
    }

    #[tokio::test]
    async fn clearing_the_barter_before_a_delivery_frees_the_inputs() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        let other = super::tests::contract(&kit);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        usecase
            .handle(&kit.owner(), barter(contract.id(), Vec::new()))
            .await
            .unwrap();
        usecase
            .handle(&kit.owner(), barter(other.id(), vec![purchase.id()]))
            .await
            .unwrap();

        let view = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetContractRequest { id: contract.id() })
            .await
            .unwrap()
            .data;
        assert!(view.barter.is_none());
        assert_eq!(view_of(&kit, &other).await.value, 12_000_000);
    }

    #[tokio::test]
    async fn the_contract_list_counts_the_whole_quantity_of_a_barter_contract() {
        let kit = Kit::new();
        let (contract, _) = with_barter(&kit).await;
        let plain = super::tests::contract(&kit);
        deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        let views = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    page: None,
                    per_page: None,
                    kind: Some("sale".to_string()),
                    partner_id: None,
                    product_id: None,
                    harvest_id: Some(kit.harvest.id),
                    payment_modality: None,
                    status: None,
                    number: None,
                    broker_id: None,
                    signed: None,
                    complete: None,
                    advance_balance: None,
                },
            )
            .await
            .unwrap()
            .data;

        let of = |id: Uuid| views.iter().find(|view| view.contract.id() == id).unwrap();
        assert_eq!(of(contract.id()).contract.quantity(), Some(sacks(1_500)));
        assert_eq!(
            of(contract.id())
                .barter
                .as_ref()
                .unwrap()
                .remaining_quantity,
            sacks(400)
        );
        assert!(of(plain.id()).barter.is_none());
    }
    #[tokio::test]
    async fn undoing_a_sale_split_over_two_barter_contracts_reverses_each_offset_and_touches_each_contract_once()
     {
        use crate::application::repositories::traits::unit_of_work::Changes;
        use crate::application::usecases::commercial::undo_sale;
        use crate::application::usecases::reversal::asked_by;
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };
        use crate::enterprise::value_objects::reversal_reason::ReversalReason;

        let kit = Kit::new();
        let (first, first_purchase) = with_barter(&kit).await;
        let (second, second_purchase) = with_barter(&kit).await;
        let sale = kit.sale(kit.buyer, 100, "2026-03-20T15:00:00Z");
        let split = SetSaleAllocationsUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            SetSaleAllocationsRequest {
                id: sale.id(),
                version: sale.version(),
                allocations: vec![
                    LineRequest {
                        contract_id: first.id(),
                        quantity: sacks(50),
                    },
                    LineRequest {
                        contract_id: second.id(),
                        quantity: sacks(50),
                    },
                ],
                remainder_price_per_sack: None,
                confirm_over_contract: false,
                confirm_end_allocations: false,
                correction: None,
            },
        )
        .await
        .unwrap()
        .data;
        let mut offered: Vec<Uuid> = kit
            .store
            .state()
            .offsets
            .iter()
            .filter_map(|offset| offset.contract_id())
            .collect();
        offered.sort();
        let mut expected = vec![first.id(), second.id()];
        expected.sort();
        assert_eq!(offered, expected);
        let mut changes = Changes::default();

        let undone = undo_sale(
            &kit.repositories,
            &kit.owner(),
            split,
            asked_by(&kit.owner(), ReversalReason::TicketReversed),
            &mut changes,
        )
        .await
        .unwrap();

        assert_eq!(
            undone.sale.status(),
            crate::enterprise::value_objects::commercial_status::CommercialStatus::Canceled
        );
        let mut touched: Vec<Uuid> = changes
            .touched_contracts
            .iter()
            .map(|contract| contract.id())
            .collect();
        touched.sort();
        assert_eq!(touched, expected);
        let (reversals, barters): (Vec<&Offset>, Vec<&Offset>) = changes
            .offsets
            .iter()
            .map(|stored| stored.entity())
            .partition(|offset| offset.is_reversal());
        assert_eq!((reversals.len(), barters.len()), (2, 2));
        assert!(barters.iter().all(|offset| offset.is_removed()));
        for purchase in [&first_purchase, &second_purchase] {
            let payable = changes
                .titles
                .iter()
                .map(|stored| stored.entity())
                .find(|title| title.origin() == TitleOrigin::InputPurchase(purchase.id()))
                .unwrap();
            assert_eq!(payable.open_amount(), 12_000_000);
        }
        let reversed = changes
            .titles
            .iter()
            .filter(|stored| stored.entity().is_reversed())
            .count();
        assert_eq!(reversed, 2);
        assert!(
            changes
                .titles
                .iter()
                .all(|stored| !stored.entity().is_removed())
        );
    }
}
