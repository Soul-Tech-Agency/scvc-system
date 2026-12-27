use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::contract_print::{find_contract_for_print, search_contracts_for_print};
use super::export::export_company;
use super::repositories;
use super::testing::migrate;
use crate::application::queries::contract_print::ContractPrintKind;
use crate::application::repositories::traits::contract_repository::{
    AggregateFigure, ContractFilter,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{Kit, sacks};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

/// The column is `NOT NULL` in every database (#149): only this test's own one is loosened, to read
/// the row a later release may write.
#[sqlx::test(migrations = false)]
async fn a_contract_without_a_quantity_breaks_no_read(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let real = repositories(&pool);
    let page = PageRequest::new(Some(1), Some(20)).unwrap();
    let sale = || {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    };
    let (with, without) = (sale(), sale().without_quantity());
    sqlx::query("ALTER TABLE finance.contracts ALTER COLUMN quantity DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    for contract in [&with, &without] {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            contract.id(),
        ));
        changes.contracts.push(Stored::New(contract.clone()));
        assert!(real.unit_of_work.commit(changes).await.unwrap());
    }
    kit.store
        .seed(|state| state.contracts = vec![with.clone(), without.clone()]);

    let read = real
        .contracts
        .find(kit.company_id, without.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read.quantity(), None);

    for contracts in [&real.contracts, &kit.repositories.contracts] {
        for (complete, expected) in [(None, 2), (Some(false), 2), (Some(true), 0)] {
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
        assert_eq!(groups.len(), 1);
        assert_eq!((groups[0].contracted, groups[0].to_move), (whole, whole));
    }

    let found = |contract: &Contract| find_contract_for_print(&pool, kit.company_id, contract.id());
    assert!(found(&with).await.unwrap().is_some());
    assert!(found(&without).await.unwrap().is_none());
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
    let quantity_of = |contract: &Contract| {
        text.lines()
            .find(|line| line.contains(&contract.id().to_string()))
            .and_then(|line| line.split(';').nth(6))
            .unwrap()
            .to_string()
    };
    assert_ne!(quantity_of(&with), "");
    assert_eq!(quantity_of(&without), "");
}
