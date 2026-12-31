use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::contract_print::{find_contract_for_print, search_contracts_for_print};
use super::dashboard_queries::{
    ContractOpenQuantities, find_contract_open_quantities, find_receiving_capacity_totals,
};
use super::export::export_company;
use super::repositories;
use super::testing::migrate;
use crate::application::queries::contract_print::{ContractPrintKind, ContractPrintPricing};
use crate::application::repositories::traits::contract_repository::{
    AggregateFigure, ContractFilter,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::{
    RegisterBoardPriceRequest, RegisterBoardPriceUseCase,
};
use crate::application::usecases::contract::register::{
    RegisterContractRequest, RegisterContractUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, moment, sacks};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::application::usecases::sale::price_waiting::{
    PriceWaitingLoadsRequest, PriceWaitingLoadsUseCase,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::value_left::ValueLeft;

/// Puts a contract by value (#149) in the table by hand.
async fn store_by_value(pool: &PgPool, contract: &Contract) {
    sqlx::query(
        "UPDATE finance.contracts
         SET quantity = NULL, agreed_value = $2, pricing = $3, price_per_sack = $4, premium = $5
         WHERE id = $1",
    )
    .bind(contract.id())
    .bind(contract.agreed_value())
    .bind(contract.pricing().as_str())
    .bind(contract.pricing().price_per_sack())
    .bind(contract.premium())
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_contract_by_value_breaks_no_read(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let real = repositories(&pool);
    let page = PageRequest::new(Some(1), Some(20)).unwrap();
    let contract = |kind, pricing| {
        kit.contract(
            kind,
            1_000,
            pricing,
            PaymentModality::OnDelivery,
            None,
            None,
        )
    };
    let with = contract(ContractKind::Sale, Pricing::Fixed(12_000));
    let plain = [
        contract(ContractKind::Sale, Pricing::Fixed(12_000)),
        contract(ContractKind::Purchase, Pricing::ToBeFixed),
        contract(ContractKind::Sale, Pricing::Fixed(12_000)),
    ];
    for contract in std::iter::once(&with).chain(&plain) {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            contract.id(),
        ));
        changes.contracts.push(Stored::New(contract.clone()));
        assert!(real.unit_of_work.commit(changes).await.unwrap());
    }
    let [fixed, purchase, board] = plain;
    let by_value = [
        fixed.by_value(10_000_000),
        purchase.by_value(20_000_000),
        board.by_value(30_000_000).at_board_price(150),
    ];
    for contract in &by_value {
        store_by_value(&pool, contract).await;
    }
    kit.store.seed(|state| {
        state.contracts = std::iter::once(&with).chain(&by_value).cloned().collect();
    });

    for contract in &by_value {
        let read = real
            .contracts
            .find(kit.company_id, contract.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(read.quantity(), None);
        assert_eq!(read.agreed_value(), contract.agreed_value());
        assert_eq!(read.pricing(), contract.pricing());
        assert_eq!(read.premium(), contract.premium());
    }

    let sales_left = ValueLeft {
        contracts: 2,
        value: 40_000_000,
    };
    let purchases_left = ValueLeft {
        contracts: 1,
        value: 20_000_000,
    };
    for contracts in [&real.contracts, &kit.repositories.contracts] {
        for (complete, expected) in [(None, 4), (Some(false), 4), (Some(true), 0)] {
            let filter = ContractFilter {
                complete,
                ..ContractFilter::default()
            };
            let listed = contracts
                .list(kit.company_id, &filter, &page)
                .await
                .unwrap();
            assert_eq!(listed.total, expected, "{complete:?}");
        }
        let groups = contracts
            .aggregate(kit.company_id, &ContractFilter::default())
            .await
            .unwrap();
        let whole = AggregateFigure {
            quantity: sacks(1_000),
            unpriced_quantity: 0,
            value: Some(12_000_000),
        };
        let nothing = AggregateFigure {
            quantity: 0,
            unpriced_quantity: 0,
            value: Some(0),
        };
        assert_eq!(groups.len(), 2);
        for group in groups {
            let (expected, left) = match group.kind {
                ContractKind::Sale => (whole, sales_left),
                ContractKind::Purchase => (nothing, purchases_left),
            };
            assert_eq!((group.contracted, group.to_move), (expected, expected));
            assert_eq!(group.by_value, left);
        }
    }

    for repositories in [&real, &kit.repositories] {
        let position = HarvestPositionUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                HarvestPositionRequest {
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .await
            .unwrap();
        assert_eq!(position.products.len(), 1);
        assert_eq!(position.products[0].position.to_deliver, sacks(1_000));
        assert_eq!(position.products[0].position.to_receive, 0);
        assert_eq!(
            position.products[0].position.to_deliver_by_value,
            sales_left
        );
        assert_eq!(
            position.products[0].position.to_receive_by_value,
            purchases_left
        );

        let capacity = ReceivingCapacityUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), ReceivingCapacityRequest)
            .await
            .unwrap();
        assert_eq!(capacity.data.contracts_to_deliver, 52_000_000);
    }

    let mut conn = pool.acquire().await.unwrap();
    let open = find_contract_open_quantities(&mut conn, kit.company_id, &[kit.harvest.id])
        .await
        .unwrap();
    let ContractOpenQuantities {
        to_deliver,
        to_receive,
        to_deliver_by_value,
        to_receive_by_value,
    } = open[&kit.harvest.id][&kit.soybean.id];
    assert_eq!((to_deliver, to_receive), (sacks(1_000), 0));
    assert_eq!(
        (to_deliver_by_value, to_receive_by_value),
        (sales_left, purchases_left)
    );
    let capacity =
        find_receiving_capacity_totals(&mut conn, kit.company_id, None, &[], chrono::Utc::now())
            .await
            .unwrap();
    assert_eq!(capacity.total, Some(52_000_000));
    drop(conn);

    let found = |contract: &Contract| find_contract_for_print(&pool, kit.company_id, contract.id());
    assert!(found(&with).await.unwrap().is_some());
    for (contract, pricing) in by_value.iter().zip([
        ContractPrintPricing::Fixed {
            price_per_sack: 12_000,
        },
        ContractPrintPricing::BoardPrice,
        ContractPrintPricing::BoardPrice,
    ]) {
        let print = found(contract).await.unwrap().unwrap();
        assert_eq!(print.quantity_grams, None);
        assert_eq!(print.pricing, pricing);
        assert_eq!(print.total_value, contract.agreed_value());
    }
    let picks = search_contracts_for_print(
        &pool,
        kit.company_id,
        ContractPrintKind::Sale,
        None,
        &[],
        &page,
    )
    .await
    .unwrap();
    let mut offered: Vec<(Uuid, Option<i64>, Option<i64>)> = picks
        .items
        .iter()
        .map(|pick| (pick.id, pick.quantity_grams, pick.agreed_value))
        .collect();
    offered.sort();
    let mut sales = vec![
        (with.id(), Some(sacks(1_000)), None),
        (by_value[0].id(), None, Some(10_000_000)),
        (by_value[2].id(), None, Some(30_000_000)),
    ];
    sales.sort();
    assert_eq!((offered, picks.total), (sales, 3));

    let files = export_company(&pool, kit.company_id).await.unwrap();
    let csv = files
        .iter()
        .find(|entry| entry.path() == "financeiro/contratos.csv")
        .unwrap();
    let text = String::from_utf8(csv.bytes().to_vec()).unwrap();
    let terms_of = |contract: &Contract| -> Vec<String> {
        text.lines()
            .find(|line| line.contains(&contract.id().to_string()))
            .unwrap()
            .split(';')
            .skip(6)
            .take(4)
            .map(str::to_string)
            .collect()
    };
    assert_ne!(terms_of(&with)[0], "");
    let [fixed, purchase, board] = &by_value;
    assert_eq!(terms_of(fixed), ["", "Preço fixo", "120,00", ""]);
    assert_eq!(terms_of(purchase), ["", "A fixar", "", "1,00"]);
    assert_eq!(terms_of(board), ["", "Lousa do dia", "", "1,50"]);
    for (contract, by) in [
        (&with, "Quantidade de sacas;;"),
        (fixed, "Valor em reais;100000,00;Preço fixo"),
        (purchase, "Valor em reais;200000,00;Lousa do dia"),
        (board, "Valor em reais;300000,00;Lousa do dia"),
    ] {
        let line = text
            .lines()
            .find(|line| line.contains(&contract.id().to_string()))
            .unwrap();
        assert!(
            line.trim_end().ends_with(&format!("{by};;;;;;;;")),
            "{line}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_contract_by_value_is_written_and_its_delivered_value_is_summed(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let real = repositories(&pool);
    let registered = RegisterContractUseCase::new(real.clone(), kit.ports.clone())
        .opening_by_value()
        .handle(
            &kit.owner(),
            RegisterContractRequest {
                retry: None,
                kind: "purchase".to_string(),
                number: None,
                partner_id: kit.producer,
                product_id: kit.soybean.id,
                harvest_id: Some(kit.harvest.id),
                quantity: None,
                agreed_value: Some(10_000_000),
                pricing: "fixed".to_string(),
                price_per_sack: Some(11_800),
                premium: None,
                payment_modality: "on_delivery".to_string(),
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
                quality_items: None,
                brokerage: None,
                barter_purchase_ids: None,
                additional_buyer_ids: None,
            },
        )
        .await
        .unwrap()
        .data
        .contract;
    let find = || async {
        real.contracts
            .find(kit.company_id, registered.id())
            .await
            .unwrap()
            .unwrap()
    };
    let read = find().await;
    assert_eq!(read.quantity(), None);
    assert_eq!(read.agreed_value(), Some(10_000_000));
    assert_eq!(read.pricing(), Pricing::Fixed(11_800));

    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: 100_001,
        purchased_on: date("2026-03-10"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    purchase.price_by_contract(read.id(), 11_800, None).unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "purchase",
        purchase.id(),
    ));
    changes.purchases.push(Stored::New(purchase.clone()));
    let mut by_sacks = read.clone();
    by_sacks.set_quantity(sacks(500)).unwrap();
    changes.contracts.push(Stored::Changed(by_sacks));
    assert!(real.unit_of_work.commit(changes).await.unwrap());

    let read = find().await;
    assert_eq!(read.quantity(), Some(sacks(500)));
    assert_eq!(read.agreed_value(), None);
    let totals = real
        .contracts
        .totals(kit.company_id, &[read.id()])
        .await
        .unwrap();
    assert_eq!(Some(totals[&read.id()].delivered_value), purchase.value());
}

/// Three loads of 100,004 g at R$ 118,00: each is worth R$ 196,67, and their sum in one rounding
/// would be a cent more. The last one is reversed with its account kept, and counts in no contract.
#[sqlx::test(migrations = false)]
async fn a_reversed_load_counts_in_no_contract_by_value_or_by_quantity(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let real = repositories(&pool);
    let contract = |kind| {
        kit.contract(
            kind,
            1_000,
            Pricing::Fixed(11_800),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    };
    let sale_by_value = contract(ContractKind::Sale).by_value(39_334);
    let sale_short = contract(ContractKind::Sale).by_value(39_335);
    let purchase_by_value = contract(ContractKind::Purchase).by_value(39_334);
    let purchase_short = contract(ContractKind::Purchase).by_value(39_335);
    let sale_by_quantity = contract(ContractKind::Sale);
    let purchase_by_quantity = contract(ContractKind::Purchase);
    let contracts = [
        sale_by_value,
        sale_short,
        purchase_by_value,
        purchase_short,
        sale_by_quantity,
        purchase_by_quantity,
    ];
    let changes = |id| {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            id,
        ))
    };
    let mut sales = Vec::new();
    let mut purchases = Vec::new();
    for contract in &contracts {
        let mut registered = changes(contract.id());
        registered.contracts.push(Stored::New(contract.clone()));
        assert!(real.unit_of_work.commit(registered).await.unwrap());
        for load in 1..=3 {
            let mut saved = changes(contract.id());
            let mut reversed = changes(contract.id());
            if contract.kind() == ContractKind::Sale {
                let mut sale = Sale::new(SaleDraft {
                    company_id: kit.company_id,
                    movement_id: Uuid::now_v7(),
                    movement_kind: MovementKind::Exit,
                    ticket_id: None,
                    buyer_id: Some(kit.buyer),
                    product_id: kit.soybean.id,
                    quantity: 100_004,
                    occurred_at: moment("2026-03-10T15:00:00Z"),
                    harvest_id: Some(kit.harvest.id),
                })
                .unwrap();
                sale.price_by_fixed_contract(contract.id(), 11_800, None)
                    .unwrap();
                saved.sales.push(Stored::New(sale.clone()));
                assert!(real.unit_of_work.commit(saved).await.unwrap());
                if load == 3 {
                    sale = real
                        .sales
                        .find(kit.company_id, sale.id())
                        .await
                        .unwrap()
                        .unwrap();
                    sale.undo(true);
                    reversed.sales.push(Stored::Changed(sale.clone()));
                    assert!(real.unit_of_work.commit(reversed).await.unwrap());
                }
                sales.push(sale);
            } else {
                let mut purchase = Purchase::new(PurchaseDraft {
                    company_id: kit.company_id,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    quantity: 100_004,
                    purchased_on: date("2026-03-10"),
                    purchased_at: None,
                    harvest_id: Some(kit.harvest.id),
                })
                .unwrap();
                purchase
                    .price_by_contract(contract.id(), 11_800, None)
                    .unwrap();
                saved.purchases.push(Stored::New(purchase.clone()));
                assert!(real.unit_of_work.commit(saved).await.unwrap());
                if load == 3 {
                    purchase = real
                        .purchases
                        .find(kit.company_id, purchase.id())
                        .await
                        .unwrap()
                        .unwrap();
                    purchase.undo(true, None);
                    reversed.purchases.push(Stored::Changed(purchase.clone()));
                    assert!(real.unit_of_work.commit(reversed).await.unwrap());
                }
                purchases.push(purchase);
            }
        }
    }
    kit.store.seed(|state| {
        state.contracts = contracts.to_vec();
        state.sales = sales;
        state.purchases = purchases;
    });
    let ids: Vec<Uuid> = contracts.iter().map(Contract::id).collect();
    let [
        sale_by_value,
        _,
        purchase_by_value,
        _,
        sale_by_quantity,
        purchase_by_quantity,
    ] = &contracts;

    let totals = real.contracts.totals(kit.company_id, &ids).await.unwrap();
    let fake = kit
        .repositories
        .contracts
        .totals(kit.company_id, &ids)
        .await
        .unwrap();
    assert_eq!(totals, fake);
    for contract in [sale_by_value, purchase_by_value] {
        let totals = totals[&contract.id()];
        assert_eq!(totals.delivered, 200_008);
        assert_eq!(totals.priced_quantity, 200_008);
        assert_eq!(totals.delivered_value, 39_334);
    }
    for contract in [sale_by_quantity, purchase_by_quantity] {
        assert_eq!(totals[&contract.id()].delivered, 200_008);
    }

    let page = PageRequest::new(Some(1), Some(20)).unwrap();
    for contracts in [&real.contracts, &kit.repositories.contracts] {
        let complete = contracts
            .list(
                kit.company_id,
                &ContractFilter {
                    complete: Some(true),
                    ..ContractFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let mut listed: Vec<Uuid> = complete.items.iter().map(Contract::id).collect();
        listed.sort();
        let mut expected = [sale_by_value.id(), purchase_by_value.id()];
        expected.sort();
        assert_eq!(listed, expected);
    }

    let a_cent = ValueLeft {
        contracts: 1,
        value: 1,
    };
    for repositories in [&real, &kit.repositories] {
        let groups = repositories
            .contracts
            .aggregate(kit.company_id, &ContractFilter::default())
            .await
            .unwrap();
        assert_eq!(groups.len(), 2);
        for group in groups {
            assert_eq!(group.by_value, a_cent);
            assert_eq!(group.to_move.quantity, sacks(1_000) - 200_008);
        }
        let capacity = ReceivingCapacityUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), ReceivingCapacityRequest)
            .await
            .unwrap();
        assert_eq!(capacity.data.contracts_to_deliver, 11_760_666);
    }
    let mut conn = pool.acquire().await.unwrap();
    let open = find_contract_open_quantities(&mut conn, kit.company_id, &[kit.harvest.id])
        .await
        .unwrap()[&kit.harvest.id][&kit.soybean.id];
    assert_eq!(open.to_deliver_by_value, a_cent);
    assert_eq!(open.to_receive_by_value, a_cent);
    let capacity =
        find_receiving_capacity_totals(&mut conn, kit.company_id, None, &[], chrono::Utc::now())
            .await
            .unwrap();
    assert_eq!(capacity.total, Some(11_760_666));
}

#[sqlx::test(migrations = false)]
async fn a_lousa_prices_the_loads_waiting_in_a_contract_at_the_lousa(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let real = repositories(&pool);
    let contract = |pricing| {
        kit.contract(
            ContractKind::Sale,
            1_000,
            pricing,
            PaymentModality::OnDelivery,
            None,
            None,
        )
    };
    let mut at_the_lousa = contract(Pricing::Fixed(11_800))
        .by_value(10_000_000)
        .at_board_price(200);
    at_the_lousa.close();
    let to_be_fixed = contract(Pricing::ToBeFixed);
    let load = |contract: &Contract| {
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.allocate_to_be_fixed(contract.id(), None).unwrap();
        kit.store_sale(&sale);
        sale
    };
    let waiting = load(&at_the_lousa);
    let other = load(&to_be_fixed);
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "contract",
        at_the_lousa.id(),
    ));
    changes.contracts.push(Stored::New(at_the_lousa.clone()));
    changes.contracts.push(Stored::New(to_be_fixed.clone()));
    changes.sales.push(Stored::New(waiting.clone()));
    changes.sales.push(Stored::New(other.clone()));
    assert!(real.unit_of_work.commit(changes).await.unwrap());
    kit.store
        .seed(|state| state.contracts = vec![at_the_lousa.clone(), to_be_fixed.clone()]);
    for sales in [&real.sales, &kit.repositories.sales] {
        let found = sales
            .awaiting_contract_lousa(kit.company_id, kit.soybean.id)
            .await
            .unwrap();
        let ids: Vec<Uuid> = found.iter().map(Sale::id).collect();
        assert_eq!(ids, [waiting.id()]);
        for (company_id, product_id) in [
            (Uuid::now_v7(), kit.soybean.id),
            (kit.company_id, Uuid::now_v7()),
        ] {
            let none = sales
                .awaiting_contract_lousa(company_id, product_id)
                .await
                .unwrap();
            assert!(none.is_empty());
        }
    }

    RegisterBoardPriceUseCase::new(real.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterBoardPriceRequest {
                product_id: kit.soybean.id,
                effective_at: Some(moment("2026-03-09T11:00:00Z")),
                price_per_sack: 12_000,
            },
        )
        .await
        .unwrap();

    let find = |id| real.sales.find(kit.company_id, id);
    let priced = find(waiting.id()).await.unwrap().unwrap();
    assert_eq!(priced.items()[0].price_per_sack(), Some(12_200));
    assert_eq!(priced.value(), Some(1_220_000));
    assert_eq!(priced.contract_id(), Some(at_the_lousa.id()));
    let untouched = find(other.id()).await.unwrap().unwrap();
    assert_eq!(untouched.value(), None);
    let totals = real
        .contracts
        .totals(kit.company_id, &[at_the_lousa.id()])
        .await
        .unwrap();
    assert_eq!(totals[&at_the_lousa.id()].delivered_value, 1_220_000);

    let mut too_early = kit.sale(kit.buyer, 100, "2026-03-08T15:00:00Z");
    let mut late = kit.sale(kit.buyer, 100, "2026-03-11T15:00:00Z");
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "sale",
        late.id(),
    ));
    for sale in [&mut too_early, &mut late] {
        sale.allocate_to_be_fixed(at_the_lousa.id(), None).unwrap();
        changes.sales.push(Stored::New(sale.clone()));
    }
    assert!(real.unit_of_work.commit(changes).await.unwrap());
    let ids = |sales: Vec<Sale>| sales.iter().map(Sale::id).collect::<Vec<_>>();
    let found = real.sales.late_for_contract_lousa(None, 100).await.unwrap();
    assert_eq!(ids(found), [late.id()]);
    let after = Some((late.occurred_at(), late.id()));
    let none = real
        .sales
        .late_for_contract_lousa(after, 100)
        .await
        .unwrap();
    assert!(none.is_empty());

    let pass = PriceWaitingLoadsUseCase::new(real.clone(), kit.ports.clone())
        .handle(&Actor::system(None, Uuid::nil()), PriceWaitingLoadsRequest)
        .await
        .unwrap();
    assert_eq!(pass.data, 1);
    let priced = find(late.id()).await.unwrap().unwrap();
    assert_eq!(priced.value(), Some(1_220_000));
}
