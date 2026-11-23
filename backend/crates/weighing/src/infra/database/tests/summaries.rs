use chrono::{DateTime, Duration, TimeZone, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::{register, saved_scale, tickets};
use crate::application::repositories::{TicketFilter, TicketGroup, TicketRepository};
use crate::application::usecases::ticket::register::tests::request;
use crate::application::usecases::ticket::register::{ProductInput, RegisterTicketRequest};
use crate::enterprise::value_objects::{Direction, StockStatus};
use shared_kernel::PageRequest;

fn utc(day: u32, hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, hour, 0, 0).unwrap()
}

async fn ticket(
    pool: &PgPool,
    company_id: Uuid,
    scale_id: Uuid,
    product: Option<&str>,
    direction: &str,
    second_weighing_at: DateTime<Utc>,
    third_party: bool,
) -> Uuid {
    register(
        pool,
        company_id,
        RegisterTicketRequest {
            direction: direction.into(),
            first_weighing_at: second_weighing_at - Duration::hours(1),
            second_weighing_at,
            product: product.map(|code| ProductInput {
                external_id: code.into(),
                name: format!("PRODUTO {code}"),
            }),
            third_party: Some(third_party),
            ..request(scale_id, &Uuid::now_v7().to_string())
        },
    )
    .await
    .id()
}

async fn set_status(pool: &PgPool, ticket_id: Uuid, status: &str, rejection: Option<&str>) {
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = $2, stock_rejection = $3, \
         stock_movement_id = CASE WHEN $2 IN ('posted', 'reversal_requested') THEN gen_random_uuid() END \
         WHERE ticket_id = $1",
    )
    .bind(ticket_id)
    .bind(status)
    .bind(rejection)
    .execute(pool)
    .await
    .unwrap();
}

async fn link_product(pool: &PgPool, scale_id: Uuid, external_id: &str, product_id: Uuid) {
    sqlx::query(
        "UPDATE weighing.product_aliases SET product_id = $3 WHERE scale_id = $1 AND external_id = $2",
    )
    .bind(scale_id)
    .bind(external_id)
    .bind(product_id)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_totals_group_the_day_by_direction_avulsa_and_linked_product(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let corn = Uuid::now_v7();
    let (from, to) = (utc(23, 3), utc(24, 3));
    ticket(&pool, company, scale, Some("12"), "inbound", from, false).await;
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "outbound",
        to - Duration::seconds(1),
        false,
    )
    .await;
    ticket(
        &pool,
        company,
        scale,
        Some("13"),
        "inbound",
        utc(23, 12),
        false,
    )
    .await;
    ticket(&pool, company, scale, None, "inbound", utc(23, 12), false).await;
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(23, 12),
        true,
    )
    .await;
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        from - Duration::seconds(1),
        false,
    )
    .await;
    ticket(&pool, company, scale, Some("12"), "inbound", to, false).await;
    let gone = ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(23, 12),
        false,
    )
    .await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let other = Uuid::now_v7();
    let other_scale = saved_scale(&pool, other).await.id();
    ticket(
        &pool,
        other,
        other_scale,
        Some("12"),
        "inbound",
        utc(23, 12),
        false,
    )
    .await;
    link_product(&pool, scale, "12", corn).await;

    let mut totals = tickets(&pool).totals(company, from, to).await.unwrap();
    totals
        .groups
        .sort_by_key(|g| (g.direction.as_str(), g.third_party, g.product_id));

    let group = |direction, third_party, product_id, count, net_weight_kg| TicketGroup {
        direction,
        third_party,
        product_id,
        count,
        net_weight_kg,
    };
    let mut expected = vec![
        group(Direction::Inbound, false, Some(corn), 1, 33_000),
        group(Direction::Inbound, false, None, 2, 66_000),
        group(Direction::Inbound, true, Some(corn), 1, 33_000),
        group(Direction::Outbound, false, Some(corn), 1, 33_000),
    ];
    expected.sort_by_key(|g| (g.direction.as_str(), g.third_party, g.product_id));
    assert_eq!(totals.groups, expected);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_totals_count_awaiting_and_rejected_tickets_of_any_day(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(1, 12),
        false,
    )
    .await;
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(23, 12),
        false,
    )
    .await;
    let rejected = ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(2, 12),
        false,
    )
    .await;
    let posted = ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(2, 12),
        false,
    )
    .await;
    let gone = ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(2, 12),
        false,
    )
    .await;
    ticket(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        utc(2, 12),
        true,
    )
    .await;
    set_status(&pool, rejected, "rejected", Some("product_not_found")).await;
    set_status(&pool, posted, "posted", None).await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let other = Uuid::now_v7();
    let other_scale = saved_scale(&pool, other).await.id();
    let foreign = ticket(
        &pool,
        other,
        other_scale,
        Some("12"),
        "inbound",
        utc(2, 12),
        false,
    )
    .await;
    set_status(&pool, foreign, "rejected", Some("product_not_found")).await;

    let totals = tickets(&pool)
        .totals(company, utc(23, 3), utc(24, 3))
        .await
        .unwrap();

    assert_eq!(totals.awaiting_links, 2);
    assert_eq!(totals.rejected, 1);

    let page = PageRequest::new(None, None).unwrap();
    let listed = tickets(&pool)
        .list(
            company,
            &TicketFilter {
                stock_status: vec![StockStatus::AwaitingLinks, StockStatus::Rejected],
                ..TicketFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    assert_eq!(listed.total, 3);
    assert!(listed.items.iter().all(|t| matches!(
        t.stock().status,
        StockStatus::AwaitingLinks | StockStatus::Rejected
    )));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_rejected_index_exists_and_is_partial(pool: PgPool) {
    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname = 'weighing' AND indexname = 'ticket_stock_rejected_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(definition.contains("(company_id, ticket_id)"));
    assert!(definition.contains("WHERE (stock_status = 'rejected'::text)"));
}
