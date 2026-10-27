use std::collections::{BTreeMap, HashMap};

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Repositories, rule};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::settlement::settlement_json;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::offset::{Offset, OffsetDraft};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarterPurchase {
    pub purchase: InputPurchase,
    pub payable_open_amount: i64,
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

fn value_of(purchases: &[InputPurchase]) -> i64 {
    purchases
        .iter()
        .filter(|purchase| counted(purchase))
        .map(InputPurchase::total)
        .sum()
}

async fn purchases_of(
    repositories: &Repositories,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<InputPurchase>, UseCaseError> {
    let mut purchases = Vec::with_capacity(ids.len());
    for id in ids {
        purchases.extend(repositories.input_purchases.find(company_id, *id).await?);
    }
    Ok(purchases)
}

async fn payables_of(
    repositories: &Repositories,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Title>, UseCaseError> {
    let origins: Vec<TitleOrigin> = ids
        .iter()
        .copied()
        .map(TitleOrigin::InputPurchase)
        .collect();
    let mut payables = repositories.titles.by_origins(company_id, &origins).await?;
    payables.retain(|title| !title.is_removed());
    payables.sort_by_key(Title::id);
    Ok(payables)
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
    contract.check_barter_quantity(value_of(&purchases))?;
    Ok(())
}

pub async fn barter_value(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<i64, UseCaseError> {
    let purchases = purchases_of(
        repositories,
        contract.company_id(),
        contract.barter_purchase_ids(),
    )
    .await?;
    Ok(value_of(&purchases))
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
        let value = value_of(&purchases);
        let remaining_value = (value - offset_value).max(0);
        views.insert(
            contract.id(),
            BarterView {
                purchases: purchases
                    .into_iter()
                    .map(|purchase| BarterPurchase {
                        payable_open_amount: payables
                            .iter()
                            .find(|title| {
                                title.origin() == TitleOrigin::InputPurchase(purchase.id())
                            })
                            .map_or(0, Title::open_amount),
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
    let mut payables = payables_of(repositories, company_id, ids).await?;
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
    changes.offsets.push(Stored::New(planned.offset));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    Ok(())
}

async fn reverse(
    repositories: &Repositories,
    actor: &Actor,
    mut offset: Offset,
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
        let title = match titles.get_mut(&settlement.title_id()) {
            Some(title) => title,
            None => {
                let title = repositories
                    .titles
                    .find_any(company_id, settlement.title_id())
                    .await?
                    .ok_or(UseCaseError::NotFound("title"))?;
                titles.entry(title.id()).or_insert(title)
            }
        };
        title.unsettle(settlement.installment_number(), settlement.amount())?;
        partner_ids.push(title.partner_id());
        settlement.remove();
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
            }))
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
    actor: &Actor,
    offset_id: Uuid,
    changes: &mut Changes,
) -> Result<Vec<Title>, UseCaseError> {
    let offset = repositories
        .settlements
        .offset(actor.company_id(), offset_id)
        .await?
        .ok_or(UseCaseError::NotFound("settlement"))?;
    let contract = repositories
        .contracts
        .find(actor.company_id(), offset.contract_id())
        .await?;
    changes.touched_contracts.extend(contract);
    let mut titles = BTreeMap::new();
    reverse(repositories, actor, offset, &mut titles, changes).await?;
    Ok(titles.into_values().collect())
}

pub async fn undo_offsets(
    repositories: &Repositories,
    actor: &Actor,
    sale: &Sale,
    receivable: &mut Title,
    changes: &mut Changes,
) -> Result<bool, UseCaseError> {
    let offsets = repositories
        .settlements
        .offsets_of_sale(actor.company_id(), sale.id())
        .await?;
    if offsets.is_empty() {
        return Ok(false);
    }
    let contract_id = offsets[0].contract_id();
    if !changes
        .touched_contracts
        .iter()
        .any(|touched| touched.id() == contract_id)
    {
        let contract = repositories
            .contracts
            .find(actor.company_id(), contract_id)
            .await?;
        changes.touched_contracts.extend(contract);
    }
    let mut titles = BTreeMap::from([(receivable.id(), receivable.clone())]);
    for offset in offsets {
        reverse(repositories, actor, offset, &mut titles, changes).await?;
    }
    if let Some(title) = titles.remove(&receivable.id()) {
        *receivable = title;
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
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn inputs(kit: &Kit, supplier_id: Uuid, total: i64) -> InputPurchase {
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id,
            invoice_number: Some("1234"),
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, total).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: supplier_id,
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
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
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            quality_items: None,
            brokerage: None,
            barter_purchase_ids: Some(ids),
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

        let receivable = title_of(&kit, TitleOrigin::Sale(first.id()));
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

        let receivable = title_of(&kit, TitleOrigin::Sale(second.id()));
        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        assert_eq!(receivable.amount(), 8_400_000);
        assert_eq!(receivable.open_amount(), 3_600_000);
        assert_eq!(receivable.installments()[0].due_on(), date("2026-05-02"));
        assert_eq!(payable.open_amount(), 0);
        let view = view_of(&kit, &contract).await;
        assert_eq!(view.offset_value, 12_000_000);
        assert_eq!(view.remaining_quantity, 0);

        let third = deliver(&kit, &contract, 100, "2026-04-03T15:00:00Z").await;
        assert_eq!(
            title_of(&kit, TitleOrigin::Sale(third.id())).open_amount(),
            1_200_000
        );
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

        RemoveSettlementUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["settlement:delete"]),
                RemoveSettlementRequest {
                    id: payable_side.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            title_of(&kit, TitleOrigin::Sale(sale.id())).open_amount(),
            7_200_000
        );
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
    async fn a_payment_on_the_inputs_leaves_less_to_offset() {
        let kit = Kit::new();
        let (contract, purchase) = with_barter(&kit).await;
        let payable = title_of(&kit, TitleOrigin::InputPurchase(purchase.id()));
        kit.pay(&payable, 11_000_000);

        let sale = deliver(&kit, &contract, 600, "2026-03-20T15:00:00Z").await;

        assert_eq!(
            title_of(&kit, TitleOrigin::Sale(sale.id())).open_amount(),
            6_200_000
        );
        assert_eq!(
            title_of(&kit, TitleOrigin::InputPurchase(purchase.id())).open_amount(),
            0
        );
    }
}
