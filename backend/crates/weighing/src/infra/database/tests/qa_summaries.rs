use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use super::{register, saved_scale, tickets};
use crate::application::ports::fakes::FakePorts;
use crate::application::repositories::TicketRepository;
use crate::application::usecases::support::{owner, restricted};
use crate::application::usecases::ticket::register::tests::request;
use crate::application::usecases::ticket::register::{ProductInput, RegisterTicketRequest};
use crate::application::usecases::ticket::summary::{
    DirectionTotals, SummarizeTicketsRequest, SummarizeTicketsUseCase,
};

async fn weighed(
    pool: &PgPool,
    company_id: Uuid,
    scale_id: Uuid,
    product: Option<&str>,
    direction: &str,
    second_weighing_at: DateTime<Utc>,
    gross_weight_kg: i32,
) -> Uuid {
    register(
        pool,
        company_id,
        RegisterTicketRequest {
            direction: direction.into(),
            gross_weight_kg,
            first_weighing_at: second_weighing_at - Duration::minutes(30),
            second_weighing_at,
            product: product.map(|code| ProductInput {
                external_id: code.into(),
                name: format!("PRODUTO {code}"),
            }),
            discounts: None,
            ..request(scale_id, &Uuid::now_v7().to_string())
        },
    )
    .await
    .id()
}

async fn status(pool: &PgPool, ticket_id: Uuid, status: &str, rejection: Option<&str>) {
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

fn brasilia(day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, hour, minute, second)
        .unwrap()
        + Duration::hours(3)
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_today_is_the_brasilia_day_even_after_21h_when_utc_is_already_tomorrow(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let corn = Uuid::now_v7();
    let ports = FakePorts::new();
    ports.add_named_product(company, corn, "Milho");
    weighed(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        brasilia(23, 0, 0, 0),
        48_000,
    )
    .await;
    weighed(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        brasilia(23, 22, 0, 0),
        40_000,
    )
    .await;
    weighed(
        &pool,
        company,
        scale,
        Some("12"),
        "outbound",
        brasilia(23, 23, 59, 59),
        25_000,
    )
    .await;
    weighed(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        brasilia(22, 23, 59, 59),
        30_000,
    )
    .await;
    weighed(
        &pool,
        company,
        scale,
        Some("12"),
        "inbound",
        brasilia(24, 0, 0, 0),
        30_000,
    )
    .await;
    sqlx::query("UPDATE weighing.product_aliases SET product_id = $2 WHERE scale_id = $1")
        .bind(scale)
        .bind(corn)
        .execute(&pool)
        .await
        .unwrap();
    let usecase = SummarizeTicketsUseCase::new(tickets(&pool), ports);

    let late_evening = usecase
        .handle(
            &owner(company),
            SummarizeTicketsRequest {
                now: brasilia(23, 23, 30, 0),
            },
        )
        .await
        .unwrap()
        .data;
    let early_morning = usecase
        .handle(
            &restricted(company, &["ticket:read"]),
            SummarizeTicketsRequest {
                now: brasilia(24, 0, 0, 0),
            },
        )
        .await
        .unwrap()
        .data;

    let totals = |count, net_weight_kg| DirectionTotals {
        count,
        net_weight_kg,
    };
    assert_eq!(late_evening.date.to_string(), "2026-11-23");
    assert_eq!(late_evening.as_of.to_rfc3339(), "2026-11-23T23:30:00-03:00");
    assert_eq!(late_evening.inbound, totals(2, 33_000 + 25_000));
    assert_eq!(late_evening.outbound, totals(1, 10_000));
    assert_eq!(late_evening.by_product.len(), 1);
    assert_eq!(late_evening.by_product[0].product_id, Some(corn));
    assert_eq!(
        late_evening.by_product[0].product_name.as_deref(),
        Some("Milho")
    );
    assert_eq!(early_morning.date.to_string(), "2026-11-24");
    assert_eq!(early_morning.inbound, totals(1, 15_000));
    assert_eq!(early_morning.outbound, totals(0, 0));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_needs_attention_skips_removed_and_other_statuses_and_ignores_the_day(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let mut ids = Vec::new();
    for _ in 0..7 {
        ids.push(
            weighed(
                &pool,
                company,
                scale,
                Some("12"),
                "inbound",
                brasilia(1, 12, 0, 0),
                48_000,
            )
            .await,
        );
    }
    status(&pool, ids[0], "rejected", Some("product_not_found")).await;
    status(&pool, ids[1], "rejected", Some("owner_not_found")).await;
    status(&pool, ids[2], "rejected", Some("product_not_found")).await;
    status(&pool, ids[3], "posted", None).await;
    status(&pool, ids[4], "requested", None).await;
    status(&pool, ids[5], "reverted", None).await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(ids[2])
        .execute(&pool)
        .await
        .unwrap();

    let totals = tickets(&pool)
        .totals(company, brasilia(23, 0, 0, 0), brasilia(24, 0, 0, 0))
        .await
        .unwrap();

    assert!(totals.groups.is_empty());
    assert_eq!(totals.awaiting_links, 1);
    assert_eq!(totals.rejected, 2);
}

async fn plan(
    pool: &PgPool,
    sql: &str,
    company: Uuid,
    window: Option<(DateTime<Utc>, DateTime<Utc>)>,
) -> (String, f64) {
    let explain = format!("EXPLAIN (ANALYZE, FORMAT JSON) {sql}");
    let query = sqlx::query_scalar::<_, Value>(sqlx::AssertSqlSafe(explain)).bind(company);
    let query = match window {
        Some((from, to)) => query.bind(from).bind(to),
        None => query,
    };
    let value = query.fetch_one(pool).await.unwrap();
    let time = value[0]["Execution Time"].as_f64().unwrap();
    (value.to_string(), time)
}

fn nodes(plan: &str, node_type: &str, key: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(plan).unwrap();
    let mut found = Vec::new();
    let mut stack = vec![value[0]["Plan"].clone()];
    while let Some(node) = stack.pop() {
        if node["Node Type"] == node_type {
            found.push(node[key].as_str().unwrap_or("").to_string());
        }
        if let Some(children) = node["Plans"].as_array() {
            stack.extend(children.iter().cloned());
        }
    }
    found
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_summary_reads_use_the_indexes_on_200k_tickets(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await.id();
    let other_scale = saved_scale(&pool, other).await.id();
    let today = Utc.with_ymd_and_hms(2026, 11, 23, 3, 0, 0).unwrap();
    for (company_id, scale_id, count) in [(company, scale, 150_000), (other, other_scale, 50_000)] {
        sqlx::query(
            "INSERT INTO weighing.tickets (id, company_id, scale_id, external_id, scale_code, direction, \
             tare_weight_kg, gross_weight_kg, discount_weight_kg, first_weighing_at, second_weighing_at, \
             trailer_plates, third_party, sent_fingerprint, created_at) \
             SELECT gen_random_uuid(), $1, $2, 'g' || i, 'g' || i, \
                    CASE WHEN i % 3 = 0 THEN 'outbound' ELSE 'inbound' END, \
                    15000, 48000, 0, $3 - (i * interval '3 minutes') - interval '1 hour', \
                    $3 - (i * interval '3 minutes') + interval '20 hours', '{}', false, 'x', now() \
             FROM generate_series(1, $4) AS i",
        )
        .bind(company_id)
        .bind(scale_id)
        .bind(today)
        .bind(count)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO weighing.ticket_stock (ticket_id, company_id, stock_status, stock_movement_id, stock_rejection) \
         SELECT t.id, t.company_id, s.status, \
                CASE WHEN s.status = 'posted' THEN gen_random_uuid() END, \
                CASE WHEN s.status = 'rejected' THEN 'product_not_found' END \
         FROM (SELECT id, company_id, row_number() OVER (ORDER BY id) AS n FROM weighing.tickets) t \
         CROSS JOIN LATERAL (SELECT CASE WHEN t.n % 1000 = 0 THEN 'rejected' \
                                         WHEN t.n % 400 = 0 THEN 'awaiting_links' \
                                         ELSE 'posted' END AS status) s",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("ANALYZE weighing.tickets, weighing.ticket_stock, weighing.ticket_products, weighing.product_aliases")
        .execute(&pool)
        .await
        .unwrap();

    let today_groups = "SELECT t.direction, t.third_party, pa.product_id, \
       count(*)::BIGINT AS count, coalesce(sum(t.net_weight_kg), 0)::BIGINT AS net_weight_kg \
FROM weighing.tickets t \
LEFT JOIN weighing.ticket_products tp ON tp.company_id = t.company_id AND tp.ticket_id = t.id \
LEFT JOIN weighing.product_aliases pa ON pa.company_id = tp.company_id AND pa.id = tp.alias_id \
WHERE t.company_id = $1 AND t.deleted_at IS NULL \
  AND t.second_weighing_at >= $2 AND t.second_weighing_at < $3 \
GROUP BY t.direction, t.third_party, pa.product_id";
    let needs_attention = "SELECT s.stock_status, count(*)::BIGINT AS count \
FROM weighing.ticket_stock s \
JOIN weighing.tickets t ON t.company_id = s.company_id AND t.id = s.ticket_id \
WHERE s.company_id = $1 AND (s.stock_status = 'awaiting_links' OR s.stock_status = 'rejected') \
  AND t.deleted_at IS NULL \
GROUP BY s.stock_status";

    let (groups_plan, groups_ms) = plan(
        &pool,
        today_groups,
        company,
        Some((today, today + Duration::days(1))),
    )
    .await;
    let (attention_plan, attention_ms) = plan(&pool, needs_attention, company, None).await;
    eprintln!("qa plan timings: today {groups_ms:.2} ms, needs attention {attention_ms:.2} ms");

    let big = |relations: Vec<String>| {
        relations
            .into_iter()
            .filter(|r| r == "tickets" || r == "ticket_stock")
            .collect::<Vec<_>>()
    };
    assert!(
        big(nodes(&groups_plan, "Seq Scan", "Relation Name")).is_empty(),
        "{groups_plan}"
    );
    assert!(
        groups_plan.contains("tickets_company_second_weighing_idx"),
        "{groups_plan}"
    );
    assert!(
        big(nodes(&attention_plan, "Seq Scan", "Relation Name")).is_empty(),
        "{attention_plan}"
    );
    let bitmaps = nodes(&attention_plan, "Bitmap Index Scan", "Index Name");
    assert!(
        bitmaps.iter().any(|i| i == "ticket_stock_awaiting_idx"),
        "{attention_plan}"
    );
    assert!(
        bitmaps.iter().any(|i| i == "ticket_stock_rejected_idx"),
        "{attention_plan}"
    );

    let totals = tickets(&pool)
        .totals(company, today, today + Duration::days(1))
        .await
        .unwrap();
    let today_count: i64 = totals.groups.iter().map(|g| g.count).sum();
    assert_eq!(today_count, 400);
    let rejected: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_stock WHERE company_id = $1 AND stock_status = 'rejected'",
    )
    .bind(company)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(totals.rejected, rejected);
}
