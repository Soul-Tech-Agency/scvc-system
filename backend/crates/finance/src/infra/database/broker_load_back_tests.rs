use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::usecases::broker_load_back_tests::{DAYS, Scene, cases};
use crate::enterprise::value_objects::commission_rate::CommissionRate::PerSack;
use crate::enterprise::value_objects::contract_kind::ContractKind;

#[sqlx::test(migrations = false)]
async fn a_load_launched_again_after_the_choice_costs_what_it_did(pool: PgPool) {
    migrate(&pool).await;
    for (kind, rate, next_rate) in cases() {
        for keeps in [6_000, 5_000] {
            let scene = Scene::new(Some(pg_repositories(&pool)), kind, rate, keeps).await;
            scene.replace(next_rate, keeps, Some(10_000 - keeps)).await;

            for (load, day) in scene.loads.iter().zip(DAYS) {
                scene.undo(*load).await;
                scene.launch(load.ticket, day, 500).await;

                let owed = scene.owed().await;
                assert_eq!(owed, (keeps, 10_000 - keeps), "{kind:?} {rate:?} {day}");
            }
        }
    }
}

/// What he forgave of the second load goes with it when it comes back: the first one, undone, asks
/// back the R$ 40,00 he got for it.
#[sqlx::test(migrations = false)]
async fn what_he_forgave_goes_with_the_load_that_comes_back(pool: PgPool) {
    migrate(&pool).await;
    let marked = async || -> Vec<i64> {
        sqlx::query_scalar("SELECT amount FROM finance.settlement_commissions ORDER BY amount")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    let scene = Scene::forgiven(Some(pg_repositories(&pool))).await;
    assert_eq!(marked().await, [1_000, 4_000]);
    scene.undo(scene.loads[1]).await;
    assert!(scene.debits().await.is_empty());

    scene.launch(scene.loads[1].ticket, DAYS[1], 500).await;
    assert_eq!(marked().await, [1_000, 4_000, 4_000]);
    scene.undo(scene.loads[0]).await;

    assert_eq!(scene.debits().await, [4_000]);
}

#[sqlx::test(migrations = false)]
async fn a_load_undone_before_its_broker_left_comes_back_as_a_late_one(pool: PgPool) {
    migrate(&pool).await;
    for (kind, rate, next_rate) in cases() {
        let scene = Scene::new(Some(pg_repositories(&pool)), kind, rate, 3_000).await;
        scene.undo(scene.loads[1]).await;
        scene.replace(next_rate, 3_000, Some(2_000)).await;

        scene.launch(scene.loads[1].ticket, DAYS[1], 500).await;

        assert_eq!(scene.owed().await, (3_000, 7_000), "{kind:?} {rate:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_purchase_an_old_version_undid_takes_no_late_one(pool: PgPool) {
    migrate(&pool).await;
    let repositories = Some(pg_repositories(&pool));
    let scene = Scene::new(repositories, ContractKind::Purchase, PerSack(10), 6_000).await;
    scene.undone_by_an_old_version().await;
    scene.replace(PerSack(15), 6_000, Some(4_000)).await;

    scene.launch(Uuid::now_v7(), DAYS[1], 1_000).await;

    assert_eq!(scene.owed().await, (6_000, 14_000));
}
