use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::contract_print::{find_contract_for_print, search_contracts_for_print};
use super::dashboard_queries::{
    ContractOpenQuantities, find_contract_open_quantities, find_receiving_capacity_totals,
};
use super::export::export_company;
use super::repositories;
use super::testing::migrate;
use crate::application::queries::contract_print::ContractPrintKind;
use crate::application::repositories::traits::contract_repository::{
    AggregateFigure, ContractFilter,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{Kit, sacks};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

/// Nothing in the code writes a contract by value (#149): the row is put in the table by hand, as a
/// later release will write it.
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
            let expected = match group.kind {
                ContractKind::Sale => whole,
                ContractKind::Purchase => nothing,
            };
            assert_eq!((group.contracted, group.to_move), (expected, expected));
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

        let capacity = ReceivingCapacityUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), ReceivingCapacityRequest)
            .await
            .unwrap();
        assert_eq!(capacity.data.contracts_to_deliver, 12_000_000);
    }

    let mut conn = pool.acquire().await.unwrap();
    let open = find_contract_open_quantities(&mut conn, kit.company_id, &[kit.harvest.id])
        .await
        .unwrap();
    let ContractOpenQuantities {
        to_deliver,
        to_receive,
    } = open[&kit.harvest.id][&kit.soybean.id];
    assert_eq!((to_deliver, to_receive), (sacks(1_000), 0));
    let capacity =
        find_receiving_capacity_totals(&mut conn, kit.company_id, None, &[], chrono::Utc::now())
            .await
            .unwrap();
    assert_eq!(capacity.total, Some(12_000_000));
    drop(conn);

    let found = |contract: &Contract| find_contract_for_print(&pool, kit.company_id, contract.id());
    assert!(found(&with).await.unwrap().is_some());
    for contract in &by_value {
        assert!(found(contract).await.unwrap().is_none());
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
    let ids: Vec<Uuid> = picks.items.iter().map(|pick| pick.id).collect();
    assert_eq!((ids, picks.total), (vec![with.id()], 1));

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
}
