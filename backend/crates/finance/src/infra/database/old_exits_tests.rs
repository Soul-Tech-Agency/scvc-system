//! The two reads of the old exits (#175) against PostgreSQL, over the figures of the dashboard's tests.
use std::collections::HashMap;

use sqlx::PgPool;
use uuid::Uuid;

use super::dashboard_queries_tests::{prepare, seed};
use super::old_exits::{HarvestSales, find_closing_stocks, find_results_with_sales_moved};
use super::repositories;
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};

type Figures = HashMap<(Uuid, Uuid), (i64, Option<i64>)>;

/// "Vendido" and "Resultado bruto" of the two harvests, as the harvest position shows them.
async fn position(pool: &PgPool, kit: &Kit) -> Figures {
    let mut figures = Figures::new();
    for harvest_id in [kit.harvest.id, kit.old_harvest.id] {
        let report = HarvestPositionUseCase::new(repositories(pool), kit.ports.clone())
            .handle(
                &kit.owner(),
                HarvestPositionRequest {
                    harvest_id: Some(harvest_id),
                },
            )
            .await
            .unwrap();
        for product in &report.products {
            let position = &product.position;
            figures.insert(
                (harvest_id, product.product_id),
                (position.sold.quantity(), position.gross_result()),
            );
        }
    }
    figures
}

fn side(
    answer: &HashMap<(Uuid, Uuid), HarvestSales>,
    figures: fn(&HarvestSales) -> (i64, Option<i64>),
) -> Figures {
    answer
        .iter()
        .map(|(place, sales)| (*place, figures(sales)))
        .collect()
}

fn before(sales: &HarvestSales) -> (i64, Option<i64>) {
    (sales.sold_before, sales.gross_result_before)
}

fn after(sales: &HarvestSales) -> (i64, Option<i64>) {
    (sales.sold_after, sales.gross_result_after)
}

#[sqlx::test(migrations = false)]
async fn the_results_after_are_what_the_position_shows_once_the_sales_move(pool: PgPool) {
    let kit = prepare(&pool).await;
    let to_the_old_harvest_or_to_none: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT movement_id, CASE WHEN n % 2 = 0 THEN $3::uuid END
         FROM (SELECT movement_id, row_number() OVER (ORDER BY id) AS n
               FROM finance.sales WHERE company_id = $1 AND harvest_id = $2) s
         WHERE n % 3 > 0",
    )
    .bind(kit.company_id)
    .bind(kit.harvest.id)
    .bind(kit.old_harvest.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let position_before = position(&pool, &kit).await;

    let answer = find_results_with_sales_moved(
        &pool,
        kit.company_id,
        &[kit.harvest.id, kit.old_harvest.id, kit.harvest.id],
        &to_the_old_harvest_or_to_none,
    )
    .await
    .unwrap();

    let (movements, harvests): (Vec<Uuid>, Vec<Option<Uuid>>) =
        to_the_old_harvest_or_to_none.into_iter().unzip();
    sqlx::query(
        "UPDATE finance.sales s SET harvest_id = m.harvest_id
         FROM unnest($2::uuid[], $3::uuid[]) AS m (movement_id, harvest_id)
         WHERE s.company_id = $1 AND s.movement_id = m.movement_id",
    )
    .bind(kit.company_id)
    .bind(movements)
    .bind(harvests)
    .execute(&pool)
    .await
    .unwrap();
    let position_after = position(&pool, &kit).await;
    for (place, sales) in &position_before {
        assert_ne!(sales, &position_after[place]);
    }
    assert_eq!(side(&answer, before), position_before);
    assert_eq!(side(&answer, after), position_after);
}

#[sqlx::test(migrations = false)]
async fn a_harvest_without_a_trade_sold_nothing_and_has_no_result(pool: PgPool) {
    let kit = prepare(&pool).await;
    let empty = Uuid::now_v7();
    let (movement_id, product_id, quantity): (Uuid, Uuid, i64) = sqlx::query_as(
        "SELECT movement_id, product_id, quantity FROM finance.sales
         WHERE company_id = $1 AND harvest_id = $2 AND status = 'priced' LIMIT 1",
    )
    .bind(kit.company_id)
    .bind(kit.harvest.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let answer = find_results_with_sales_moved(
        &pool,
        kit.company_id,
        &[empty],
        &[(movement_id, Some(empty))],
    )
    .await
    .unwrap();

    let expected: HashMap<(Uuid, Uuid), HarvestSales> = [kit.soybean.id, kit.corn.id]
        .into_iter()
        .map(|product| {
            let sales = HarvestSales {
                sold_before: 0,
                sold_after: if product == product_id { quantity } else { 0 },
                gross_result_before: None,
                gross_result_after: None,
            };
            ((empty, product), sales)
        })
        .collect();
    assert_eq!(answer, expected);
}

#[sqlx::test(migrations = false)]
async fn a_load_of_another_company_moves_nothing(pool: PgPool) {
    let kit = prepare(&pool).await;
    let other = Uuid::now_v7();
    seed(&pool, other, &kit, 120).await;
    let theirs: Vec<(Uuid, Option<Uuid>)> =
        sqlx::query_as("SELECT movement_id, $2::uuid FROM finance.sales WHERE company_id = $1")
            .bind(other)
            .bind(kit.old_harvest.id)
            .fetch_all(&pool)
            .await
            .unwrap();

    let answer = find_results_with_sales_moved(
        &pool,
        kit.company_id,
        &[kit.harvest.id, kit.old_harvest.id],
        &theirs,
    )
    .await
    .unwrap();

    assert_eq!(side(&answer, before), position(&pool, &kit).await);
    assert_eq!(side(&answer, after), side(&answer, before));
    let nobodys = find_results_with_sales_moved(&pool, Uuid::now_v7(), &[kit.harvest.id], &theirs)
        .await
        .unwrap();
    assert!(nobodys.is_empty());
}

/// A closing that lists only `product_id`.
async fn closing(
    pool: &PgPool,
    company_id: Uuid,
    harvest_id: Uuid,
    reopened: bool,
    (product_id, company_stock): (Uuid, i64),
) {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.harvest_closings
           (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at, reopened_by,
            reopen_reason)
         VALUES ($1, $2, $3, now(), $1, false, CASE WHEN $4 THEN now() END,
                 CASE WHEN $4 THEN $1 END, CASE WHEN $4 THEN 'Ajuste' END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(harvest_id)
    .bind(reopened)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.harvest_closing_products
           (closing_id, product_id, bought, bought_unpriced, sold, sold_unpriced, to_deliver,
            to_receive, company_stock, uncovered, carried_surplus_quantity,
            carried_surplus_value, surplus_quantity, surplus_value)
         VALUES ($1, $2, 0, 0, 0, 0, 0, 0, $3, 0, 0, 0, 0, 0)",
    )
    .bind(id)
    .bind(product_id)
    .bind(company_stock)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_stock_kept_is_of_the_closing_in_force_and_zero_for_a_product_it_doesnt_list(
    pool: PgPool,
) {
    let kit = prepare(&pool).await;
    let (corn, soybean) = (kit.corn.id, kit.soybean.id);
    let (closed, reopened) = (kit.old_harvest.id, kit.harvest.id);
    closing(&pool, kit.company_id, closed, true, (corn, 18_000_000)).await;
    closing(&pool, kit.company_id, closed, false, (corn, 15_000_000)).await;
    closing(&pool, kit.company_id, reopened, true, (corn, 9_000_000)).await;
    closing(&pool, Uuid::now_v7(), closed, false, (corn, 7_000_000)).await;

    let kept = find_closing_stocks(&pool, kit.company_id, &[closed, reopened])
        .await
        .unwrap();

    assert_eq!(
        kept,
        HashMap::from([((closed, corn), 15_000_000), ((closed, soybean), 0)])
    );
}
