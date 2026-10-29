use std::str::FromStr;

use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::{Discount, TicketChanges};
use crate::enterprise::value_objects::discount_values::DiscountWeight;
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::action;
use crate::infra::database::ticket_repository::PgTicketRepository;

const DISCOUNT_GRAMS_VERSION: i64 = 20261017190000;

struct OldTicket {
    external_id: &'static str,
    tare: i32,
    gross: i32,
    discount_kg: i32,
    status: &'static str,
    movement: bool,
    removed: bool,
}

async fn migrate_before_grams(pool: &PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!()
        .run_to(DISCOUNT_GRAMS_VERSION - 1, pool)
        .await
        .unwrap();
}

async fn old_ticket(pool: &PgPool, company_id: Uuid, scale_id: Uuid, old: OldTicket) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.tickets
           (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
            gross_weight_kg, discount_weight_kg, first_weighing_at, second_weighing_at,
            tractor_plate, trailer_plates, third_party, sent_fingerprint, version, created_at,
            deleted_at)
         VALUES ($1, $2, $3, $4, $4, 'inbound', $5, $6, $7, '2026-03-03T11:41:00Z',
                 '2026-03-03T12:12:00Z', 'ABC1D23', '{DEF2G34}', false, 'fingerprint', 2,
                 '2026-03-03T12:13:00Z', $8::timestamptz)",
    )
    .bind(id)
    .bind(company_id)
    .bind(scale_id)
    .bind(old.external_id)
    .bind(old.tare)
    .bind(old.gross)
    .bind(old.discount_kg)
    .bind(old.removed.then_some("2026-03-04T10:00:00Z"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO weighing.ticket_stock
           (ticket_id, stock_status, stock_movement_id, stock_rejection, harvest_id, alerted_at)
         VALUES ($1, $2, $3, NULL, NULL, NULL)",
    )
    .bind(id)
    .bind(old.status)
    .bind(old.movement.then(Uuid::now_v7))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn old_discount(pool: &PgPool, ticket_id: Uuid, alias_id: Uuid, position: i16, kg: i32) {
    sqlx::query(
        "INSERT INTO weighing.ticket_discounts
           (ticket_id, alias_id, position, name, measured_value, discount_percentage, weight_kg)
         VALUES ($1, $2, $3, 'Umidade', 18, 2.5, $4)",
    )
    .bind(ticket_id)
    .bind(alias_id)
    .bind(position)
    .bind(kg)
    .execute(pool)
    .await
    .unwrap();
}

async fn rows(pool: &PgPool, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_discount_weights_become_grams_and_nothing_else_changes(pool: PgPool) {
    migrate_before_grams(&pool).await;
    let company_id = Uuid::now_v7();
    let scale_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
         VALUES ($1, $2, 'Matriz', $3, now())",
    )
    .bind(scale_id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let mut aliases = Vec::new();
    for code in ["1", "2"] {
        let alias_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, name, normalized_name, created_at)
             VALUES ($1, $2, $3, $4, 'Umidade', 'umidade', now())",
        )
        .bind(alias_id)
        .bind(company_id)
        .bind(scale_id)
        .bind(code)
        .execute(&pool)
        .await
        .unwrap();
        aliases.push(alias_id);
    }
    let posted = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "250",
            tare: 15_000,
            gross: 49_300,
            discount_kg: 857,
            status: "posted",
            movement: true,
            removed: false,
        },
    )
    .await;
    old_discount(&pool, posted, aliases[0], 0, 857).await;
    old_discount(&pool, posted, aliases[1], 1, 0).await;
    let without_discounts = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "251",
            tare: 10_000,
            gross: 10_000,
            discount_kg: 0,
            status: "skipped",
            movement: false,
            removed: false,
        },
    )
    .await;
    let removed = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "252",
            tare: 14_000,
            gross: 30_000,
            discount_kg: 100,
            status: "awaiting_links",
            movement: false,
            removed: true,
        },
    )
    .await;
    old_discount(&pool, removed, aliases[0], 0, 100).await;
    let largest = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "253",
            tare: 1,
            gross: i32::MAX,
            discount_kg: i32::MAX - 1,
            status: "skipped",
            movement: false,
            removed: false,
        },
    )
    .await;
    old_discount(&pool, largest, aliases[0], 0, i32::MAX - 1).await;
    let reverted = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "254",
            tare: 15_000,
            gross: 33_000,
            discount_kg: 540,
            status: "reverted",
            movement: false,
            removed: false,
        },
    )
    .await;
    old_discount(&pool, reverted, aliases[0], 0, 540).await;
    let tickets_before = rows(
        &pool,
        "SELECT (to_jsonb(t) - 'final_weight_kg')::text FROM weighing.tickets t ORDER BY id",
    )
    .await;
    let discounts_before = rows(
        &pool,
        "SELECT to_jsonb(d)::text FROM weighing.ticket_discounts d ORDER BY ticket_id, position",
    )
    .await;
    let stock_before = rows(
        &pool,
        "SELECT to_jsonb(k)::text FROM weighing.ticket_stock k ORDER BY ticket_id",
    )
    .await;

    sqlx::migrate!()
        .run_to(DROP_DISCOUNT_WEIGHT_KG_VERSION - 1, &pool)
        .await
        .unwrap();

    let tickets_after = rows(
        &pool,
        "SELECT (to_jsonb(t) - 'discount_weight_grams' - 'final_weight_grams' - 'final_weight_kg' - 'last_sent_fingerprint')::text
         FROM weighing.tickets t ORDER BY id",
    )
    .await;
    let discounts_after = rows(
        &pool,
        "SELECT (to_jsonb(d) - 'weight_grams')::text
         FROM weighing.ticket_discounts d ORDER BY ticket_id, position",
    )
    .await;
    let stock_after = rows(
        &pool,
        "SELECT (to_jsonb(k) - 'stock_weight_grams')::text
         FROM weighing.ticket_stock k ORDER BY ticket_id",
    )
    .await;
    assert_eq!(tickets_before.len(), 5);
    assert_eq!(tickets_after, tickets_before);
    assert_eq!(discounts_before.len(), 5);
    assert_eq!(discounts_after, discounts_before);
    assert_eq!(stock_after, stock_before);
    let grams: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT id, discount_weight_grams, final_weight_grams FROM weighing.tickets
         ORDER BY external_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        grams,
        [
            (posted, 857_000, 33_443_000),
            (without_discounts, 0, 0),
            (removed, 100_000, 15_900_000),
            (largest, 2_147_483_646_000, 0),
            (reverted, 540_000, 17_460_000),
        ]
    );
    let discount_grams: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT d.ticket_id, d.weight_grams FROM weighing.ticket_discounts d
         JOIN weighing.tickets t ON t.id = d.ticket_id
         ORDER BY t.external_id, d.position",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        discount_grams,
        [
            (posted, 857_000),
            (posted, 0),
            (removed, 100_000),
            (largest, 2_147_483_646_000),
            (reverted, 540_000),
        ]
    );
    let stock_weights: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_stock WHERE stock_weight_grams IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_weights, 0);

    crate::migrate(&pool).await.unwrap();
    let repository = PgTicketRepository::new(pool.clone());
    let ticket = repository
        .find_by_id(company_id, posted)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ticket.discounts()[0].weight_grams(), 857_000);
    assert_eq!(ticket.discount_weight_kg().to_string(), "857");
    assert_eq!(ticket.final_weight_kg().to_string(), "33443");
    assert_eq!(ticket.stock().status(), StockStatus::Posted);
    assert_eq!(ticket.stock().weight_grams(), None);
    assert_eq!(ticket.sent_fingerprint(), "fingerprint");
}

#[sqlx::test(migrations = false)]
async fn an_old_ticket_is_corrected_below_its_old_discounts_without_the_old_columns(pool: PgPool) {
    migrate_before_grams(&pool).await;
    let company_id = Uuid::now_v7();
    let scale_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
         VALUES ($1, $2, 'Matriz', $3, now())",
    )
    .bind(scale_id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let alias_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.discount_aliases
           (id, company_id, scale_id, external_id, name, normalized_name, created_at)
         VALUES ($1, $2, $3, '1', 'Umidade', 'umidade', now())",
    )
    .bind(alias_id)
    .bind(company_id)
    .bind(scale_id)
    .execute(&pool)
    .await
    .unwrap();
    let reverted = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "254",
            tare: 15_000,
            gross: 33_000,
            discount_kg: 540,
            status: "reverted",
            movement: false,
            removed: false,
        },
    )
    .await;
    old_discount(&pool, reverted, alias_id, 0, 540).await;
    crate::migrate(&pool).await.unwrap();
    let repository = PgTicketRepository::new(pool.clone());
    let mut ticket = repository
        .find_by_id(company_id, reverted)
        .await
        .unwrap()
        .unwrap();

    ticket
        .correct(
            Uuid::now_v7(),
            Reason::new("Peso digitado errado").unwrap(),
            TicketChanges {
                gross_weight_kg: Some(15_500),
                discounts: Some(Vec::new()),
                ..TicketChanges::default()
            },
        )
        .unwrap();
    repository
        .save(&ticket, &action(ticket.id()), &[])
        .await
        .unwrap();

    let stored: (i64, i64, i64) = sqlx::query_as(
        "SELECT discount_weight_grams, final_weight_grams,
                (SELECT count(*) FROM weighing.ticket_discounts WHERE ticket_id = $1)
         FROM weighing.tickets WHERE id = $1",
    )
    .bind(reverted)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (0, 500_000, 0));
}

async fn old_world(pool: &PgPool) -> (Uuid, Uuid, [Uuid; 2]) {
    migrate_before_grams(pool).await;
    let company_id = Uuid::now_v7();
    let scale_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
         VALUES ($1, $2, 'Matriz', $3, now())",
    )
    .bind(scale_id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    let mut aliases = [Uuid::now_v7(), Uuid::now_v7()];
    for (code, alias_id) in ["1", "2"].into_iter().zip(aliases.iter_mut()) {
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, name, normalized_name, created_at)
             VALUES ($1, $2, $3, $4, 'Umidade', 'umidade', now())",
        )
        .bind(*alias_id)
        .bind(company_id)
        .bind(scale_id)
        .bind(code)
        .execute(pool)
        .await
        .unwrap();
    }
    (company_id, scale_id, aliases)
}

async fn old_posted_ticket_250(
    pool: &PgPool,
    company_id: Uuid,
    scale_id: Uuid,
    aliases: [Uuid; 2],
) -> Uuid {
    let ticket = old_ticket(
        pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "250",
            tare: 15_000,
            gross: 49_300,
            discount_kg: 957,
            status: "posted",
            movement: true,
            removed: false,
        },
    )
    .await;
    old_discount(pool, ticket, aliases[0], 0, 857).await;
    old_discount(pool, ticket, aliases[1], 1, 100).await;
    ticket
}

async fn grams_of(pool: &PgPool, ticket: Uuid) -> (Vec<i64>, i64, i64, Option<i64>) {
    let discounts: Vec<i64> = sqlx::query_scalar(
        "SELECT weight_grams FROM weighing.ticket_discounts WHERE ticket_id = $1
         ORDER BY position",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .unwrap();
    let (discount, final_weight): (i64, i64) = sqlx::query_as(
        "SELECT discount_weight_grams, final_weight_grams FROM weighing.tickets WHERE id = $1",
    )
    .bind(ticket)
    .fetch_one(pool)
    .await
    .unwrap();
    let stock: Option<i64> = sqlx::query_scalar(
        "SELECT stock_weight_grams FROM weighing.ticket_stock WHERE ticket_id = $1",
    )
    .bind(ticket)
    .fetch_one(pool)
    .await
    .unwrap();
    (discounts, discount, final_weight, stock)
}

async fn kilograms_of(pool: &PgPool, ticket: Uuid) -> (Vec<i32>, i32, i32) {
    let discounts: Vec<i32> = sqlx::query_scalar(
        "SELECT weight_kg FROM weighing.ticket_discounts WHERE ticket_id = $1 ORDER BY position",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .unwrap();
    let (discount, final_weight): (i32, i32) = sqlx::query_as(
        "SELECT discount_weight_kg, final_weight_kg FROM weighing.tickets WHERE id = $1",
    )
    .bind(ticket)
    .fetch_one(pool)
    .await
    .unwrap();
    (discounts, discount, final_weight)
}

async fn grams_columns(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing'
           AND column_name IN ('weight_grams', 'discount_weight_grams', 'final_weight_grams',
                               'stock_weight_grams')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_ticket_saved_after_the_migration_keeps_every_discount_weight_in_grams(pool: PgPool) {
    let (company_id, scale_id, aliases) = old_world(&pool).await;
    let posted = old_posted_ticket_250(&pool, company_id, scale_id, aliases).await;
    crate::migrate(&pool).await.unwrap();
    let before = grams_of(&pool, posted).await;
    let repository = PgTicketRepository::new(pool.clone());

    for _ in 0..2 {
        let ticket = repository
            .find_by_id(company_id, posted)
            .await
            .unwrap()
            .unwrap();
        repository
            .save(&ticket, &action(ticket.id()), &[])
            .await
            .unwrap();
    }

    assert_eq!(before, (vec![857_000, 100_000], 957_000, 33_343_000, None));
    assert_eq!(grams_of(&pool, posted).await, before);
    let ticket = repository
        .find_by_id(company_id, posted)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ticket.discount_weight_kg().to_string(), "957");
    assert_eq!(ticket.final_weight_kg().to_string(), "33343");
    assert_eq!(ticket.stock().status(), StockStatus::Posted);
    assert_eq!(ticket.stock().weight_grams(), None);
}

#[sqlx::test(migrations = false)]
async fn the_down_file_gives_back_the_whole_kilograms_of_a_ticket_saved_after_the_migration(
    pool: PgPool,
) {
    let (company_id, scale_id, aliases) = old_world(&pool).await;
    let posted = old_posted_ticket_250(&pool, company_id, scale_id, aliases).await;
    let before = kilograms_of(&pool, posted).await;
    crate::migrate(&pool).await.unwrap();
    let repository = PgTicketRepository::new(pool.clone());
    let ticket = repository
        .find_by_id(company_id, posted)
        .await
        .unwrap()
        .unwrap();
    repository
        .save(&ticket, &action(ticket.id()), &[])
        .await
        .unwrap();

    sqlx::migrate!()
        .undo(&pool, DISCOUNT_GRAMS_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(before, (vec![857, 100], 957, 33_343));
    assert_eq!(kilograms_of(&pool, posted).await, before);
    assert_eq!(grams_columns(&pool).await, 0);
    crate::migrate(&pool).await.unwrap();
    assert_eq!(
        grams_of(&pool, posted).await,
        (vec![857_000, 100_000], 957_000, 33_343_000, None)
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_a_discount_with_a_fraction_and_changes_nothing(pool: PgPool) {
    let (company_id, scale_id, aliases) = old_world(&pool).await;
    let reverted = old_ticket(
        &pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "254",
            tare: 15_000,
            gross: 33_000,
            discount_kg: 540,
            status: "reverted",
            movement: false,
            removed: false,
        },
    )
    .await;
    old_discount(&pool, reverted, aliases[0], 0, 540).await;
    crate::migrate(&pool).await.unwrap();
    let repository = PgTicketRepository::new(pool.clone());
    let mut ticket = repository
        .find_by_id(company_id, reverted)
        .await
        .unwrap()
        .unwrap();
    let weight =
        DiscountWeight::from_kg(Decimal::from_str("540.5").unwrap(), "discounts.0.weight_kg")
            .unwrap();
    ticket
        .correct(
            Uuid::now_v7(),
            Reason::new("Desconto com casas decimais").unwrap(),
            TicketChanges {
                discounts: Some(vec![
                    Discount::new(Some("Umidade"), aliases[0], None, None, weight).unwrap(),
                ]),
                ..TicketChanges::default()
            },
        )
        .unwrap();
    repository
        .save(&ticket, &action(ticket.id()), &[])
        .await
        .unwrap();
    let before = grams_of(&pool, reverted).await;

    let refused = sqlx::migrate!()
        .undo(&pool, DISCOUNT_GRAMS_VERSION - 1)
        .await;

    assert_eq!(before, (vec![540_500], 540_500, 17_459_500, None));
    assert!(refused.is_err());
    assert_eq!(grams_columns(&pool).await, 4);
    assert_eq!(grams_of(&pool, reverted).await, before);
    let applied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing._sqlx_migrations WHERE version = $1 AND success",
    )
    .bind(DISCOUNT_GRAMS_VERSION)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(applied, 1);
}

const SCALE_RESEND_VERSION: i64 = 20261025120000;

async fn user_id_nullable(pool: &PgPool) -> (bool, i64) {
    sqlx::query_as(
        "SELECT (SELECT is_nullable = 'YES' FROM information_schema.columns
                 WHERE table_schema = 'weighing' AND table_name = 'ticket_corrections'
                   AND column_name = 'user_id'),
                (SELECT count(*) FROM information_schema.columns
                 WHERE table_schema = 'weighing' AND table_name = 'tickets'
                   AND column_name = 'last_sent_fingerprint')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_a_correction_by_the_scale_and_reverts_once_there_is_none(
    pool: PgPool,
) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let mut resend = pg.request();
    resend.scale_code = "48299".to_string();
    pg.import(resend).await;
    let corrections = "SELECT (ticket_id, user_id, reason, fields)::text
                       FROM weighing.ticket_corrections ORDER BY corrected_at";
    let before = rows(&pool, corrections).await;
    assert_eq!(before.len(), 1);

    let refused = sqlx::migrate!().undo(&pool, SCALE_RESEND_VERSION - 1).await;

    assert!(refused.is_err());
    assert_eq!(rows(&pool, corrections).await, before);
    assert_eq!(user_id_nullable(&pool).await, (true, 1));
    let scale_code: String =
        sqlx::query_scalar("SELECT scale_code FROM weighing.tickets WHERE id = $1")
            .bind(ticket.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(scale_code, "48299");

    sqlx::query("DELETE FROM weighing.ticket_corrections")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::migrate!()
        .undo(&pool, SCALE_RESEND_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(user_id_nullable(&pool).await, (false, 0));
    crate::migrate(&pool).await.unwrap();
    assert_eq!(user_id_nullable(&pool).await, (true, 1));
}

const DROP_FINAL_WEIGHT_KG_VERSION: i64 = 20261026120000;

async fn final_weight_kg_columns(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing' AND table_name = 'tickets'
           AND column_name = 'final_weight_kg'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_legacy_final_weight_kg_column_is_dropped_and_the_down_file_recreates_it(pool: PgPool) {
    let (company_id, scale_id, aliases) = old_world(&pool).await;
    let posted = old_posted_ticket_250(&pool, company_id, scale_id, aliases).await;
    let before = kilograms_of(&pool, posted).await;
    crate::migrate(&pool).await.unwrap();
    assert_eq!(final_weight_kg_columns(&pool).await, 0);
    assert_eq!(
        grams_of(&pool, posted).await,
        (vec![857_000, 100_000], 957_000, 33_343_000, None)
    );

    sqlx::migrate!()
        .undo(&pool, DROP_FINAL_WEIGHT_KG_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(final_weight_kg_columns(&pool).await, 1);
    assert_eq!(kilograms_of(&pool, posted).await, before);
}

const SCALE_EVENTS_VERSION: i64 = 20261027120000;

#[sqlx::test(migrations = false)]
async fn the_scale_events_are_additive_and_the_down_file_leaves_every_ticket_as_it_was(
    pool: PgPool,
) {
    use crate::application::usecases::ticket::register::RegisterTicketRequest;
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let mut resend = pg.request();
    resend.scale_code = "48299".to_string();
    pg.import(resend).await;
    let tickets = "SELECT (to_jsonb(t) - 'discount_weight_kg' - 'last_presence_observed_at' - 'scale_removal_notified_at')::text FROM weighing.tickets t ORDER BY id";
    let corrections = "SELECT (c.*)::text FROM weighing.ticket_corrections c ORDER BY corrected_at";
    let before = (rows(&pool, tickets).await, rows(&pool, corrections).await);
    pg.import(RegisterTicketRequest {
        event_id: Some("e-1".to_string()),
        scale_code: "48299".to_string(),
        ..pg.request()
    })
    .await;
    assert_eq!(
        (rows(&pool, tickets).await, rows(&pool, corrections).await),
        before
    );

    sqlx::migrate!()
        .undo(&pool, SCALE_EVENTS_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(
        (rows(&pool, tickets).await, rows(&pool, corrections).await),
        before
    );
    crate::migrate(&pool).await.unwrap();
    assert_eq!(pg.stored(ticket.id()).await.scale_code(), "48299");
}

const DROP_DISCOUNT_WEIGHT_KG_VERSION: i64 = 20261027130000;

async fn discount_kg_columns(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing'
           AND ((table_name = 'ticket_discounts' AND column_name = 'weight_kg')
             OR (table_name = 'tickets' AND column_name = 'discount_weight_kg'))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn discount_kg_of(pool: &PgPool, ticket: Uuid) -> (Vec<Option<i32>>, Option<i32>) {
    let discounts: Vec<Option<i32>> = sqlx::query_scalar(
        "SELECT weight_kg FROM weighing.ticket_discounts WHERE ticket_id = $1 ORDER BY position",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .unwrap();
    let discount: Option<i32> =
        sqlx::query_scalar("SELECT discount_weight_kg FROM weighing.tickets WHERE id = $1")
            .bind(ticket)
            .fetch_one(pool)
            .await
            .unwrap();
    (discounts, discount)
}

async fn before_the_kg_drop(pool: &PgPool) -> (Uuid, Uuid) {
    let (company_id, scale_id, aliases) = old_world(pool).await;
    let posted = old_posted_ticket_250(pool, company_id, scale_id, aliases).await;
    let fraction = old_ticket(
        pool,
        company_id,
        scale_id,
        OldTicket {
            external_id: "254",
            tare: 15_000,
            gross: 33_000,
            discount_kg: 540,
            status: "reverted",
            movement: false,
            removed: false,
        },
    )
    .await;
    old_discount(pool, fraction, aliases[0], 0, 540).await;
    sqlx::migrate!()
        .run_to(DROP_DISCOUNT_WEIGHT_KG_VERSION - 1, pool)
        .await
        .unwrap();
    for sql in [
        "UPDATE weighing.ticket_discounts SET weight_kg = NULL, weight_grams = 540500
         WHERE ticket_id = $1",
        "UPDATE weighing.tickets SET discount_weight_kg = NULL, discount_weight_grams = 540500
         WHERE id = $1",
    ] {
        sqlx::query(sql).bind(fraction).execute(pool).await.unwrap();
    }
    (posted, fraction)
}

async fn drop_applied(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM weighing._sqlx_migrations WHERE version = $1 AND success",
    )
    .bind(DROP_DISCOUNT_WEIGHT_KG_VERSION)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn the_kg_drop_refuses(pool: &PgPool, mismatch: &'static str) {
    let (posted, _) = before_the_kg_drop(pool).await;
    sqlx::query(mismatch)
        .bind(posted)
        .execute(pool)
        .await
        .unwrap();
    let kg = discount_kg_of(pool, posted).await;
    let grams = grams_of(pool, posted).await;

    let refused = crate::migrate(pool).await;

    assert!(refused.is_err());
    assert_eq!(discount_kg_columns(pool).await, 2);
    assert_eq!(discount_kg_of(pool, posted).await, kg);
    assert_eq!(grams_of(pool, posted).await, grams);
    assert_eq!(drop_applied(pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_kg_drop_stops_and_drops_nothing_when_a_ticket_kg_is_not_its_grams(pool: PgPool) {
    the_kg_drop_refuses(
        &pool,
        "UPDATE weighing.tickets SET discount_weight_kg = 958 WHERE id = $1",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_kg_drop_stops_and_drops_nothing_when_a_discount_kg_is_not_its_grams(pool: PgPool) {
    the_kg_drop_refuses(
        &pool,
        "UPDATE weighing.ticket_discounts SET weight_kg = 856 WHERE ticket_id = $1 AND position = 0",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_kg_columns_are_dropped_when_every_value_matches_and_the_down_file_restores_them(
    pool: PgPool,
) {
    let (posted, fraction) = before_the_kg_drop(&pool).await;
    let posted_kg = discount_kg_of(&pool, posted).await;
    let grams = (
        grams_of(&pool, posted).await,
        grams_of(&pool, fraction).await,
    );
    assert_eq!(posted_kg, (vec![Some(857), Some(100)], Some(957)));
    assert_eq!(discount_kg_of(&pool, fraction).await, (vec![None], None));

    crate::migrate(&pool).await.unwrap();

    assert_eq!(discount_kg_columns(&pool).await, 0);
    assert_eq!(drop_applied(&pool).await, 1);
    assert_eq!(
        (
            grams_of(&pool, posted).await,
            grams_of(&pool, fraction).await
        ),
        grams
    );

    sqlx::migrate!()
        .undo(&pool, DROP_DISCOUNT_WEIGHT_KG_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(discount_kg_columns(&pool).await, 2);
    assert_eq!(discount_kg_of(&pool, posted).await, posted_kg);
    assert_eq!(discount_kg_of(&pool, fraction).await, (vec![None], None));
    assert_eq!(
        (
            grams_of(&pool, posted).await,
            grams_of(&pool, fraction).await
        ),
        grams
    );
    crate::migrate(&pool).await.unwrap();
    assert_eq!(discount_kg_columns(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn tickets_written_after_the_grams_keep_their_weights_through_the_kg_drop_and_its_revert(
    pool: PgPool,
) {
    use crate::application::usecases::ticket::register::{
        ImportedDiscountRequest, RegisterTicketRequest,
    };
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let whole = pg.import(pg.request()).await;
    let fraction = pg
        .import(RegisterTicketRequest {
            external_id: "9002".to_string(),
            discounts: vec![
                ImportedDiscountRequest {
                    external_id: "1".to_string(),
                    name: "Umidade".to_string(),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::from_str("540.5").unwrap(),
                },
                ImportedDiscountRequest {
                    external_id: "2".to_string(),
                    name: "Impureza".to_string(),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::from(100),
                },
            ],
            ..pg.request()
        })
        .await;
    let grams = (
        grams_of(&pool, whole.id()).await,
        grams_of(&pool, fraction.id()).await,
    );
    assert_eq!(grams.0.0, vec![540_000]);
    assert_eq!(grams.1.0, vec![540_500, 100_000]);

    sqlx::migrate!()
        .undo(&pool, DROP_DISCOUNT_WEIGHT_KG_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(
        discount_kg_of(&pool, whole.id()).await,
        (vec![Some(540)], Some(540))
    );
    assert_eq!(
        discount_kg_of(&pool, fraction.id()).await,
        (vec![None, Some(100)], None)
    );
    crate::migrate(&pool).await.unwrap();
    assert_eq!(discount_kg_columns(&pool).await, 0);
    assert_eq!(
        (
            grams_of(&pool, whole.id()).await,
            grams_of(&pool, fraction.id()).await
        ),
        grams
    );
    assert_eq!(pg.stored(fraction.id()).await, fraction);
}

const SCALE_REMOVALS_VERSION: i64 = 20261029150000;

async fn removal_objects(pool: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM information_schema.tables
            WHERE table_schema = 'weighing' AND table_name = 'ticket_scale_removals'),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'tickets'
              AND column_name IN ('last_presence_observed_at', 'scale_removal_notified_at'))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn episode(
    pool: &PgPool,
    ticket: Uuid,
    detected_at: &str,
    kept: Option<(&str, Option<Uuid>)>,
    returned_at: Option<&str>,
) -> Result<(), (String, String)> {
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, detected_at, kept_at, kept_by_user_id, returned_at, created_at)
         VALUES ($1, $2, $3::timestamptz, $4::timestamptz, $5, $6::timestamptz, now())",
    )
    .bind(Uuid::now_v7())
    .bind(ticket)
    .bind(detected_at)
    .bind(kept.map(|(at, _)| at))
    .bind(kept.and_then(|(_, user)| user))
    .bind(returned_at)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| {
        let database = error.as_database_error().unwrap();
        (
            database.code().unwrap().to_string(),
            database.constraint().unwrap_or_default().to_string(),
        )
    })
}

fn refused(code: &str, constraint: &str) -> Result<(), (String, String)> {
    Err((code.to_string(), constraint.to_string()))
}

async fn ticket_for_removals(pool: PgPool) -> (crate::infra::database::testing::PgWorld, Uuid) {
    let pg = crate::infra::database::testing::PgWorld::new(pool).await;
    let ticket = pg.import(pg.request()).await;
    (pg, ticket.id())
}

#[sqlx::test(migrations = false)]
async fn the_scale_removals_go_up_down_and_up_again_and_leave_every_ticket_untouched(pool: PgPool) {
    let (pg, ticket) = ticket_for_removals(pool.clone()).await;
    assert_eq!(removal_objects(&pool).await, (1, 2));
    let tickets = "SELECT (to_jsonb(t) - 'last_presence_observed_at' - 'scale_removal_notified_at')::text FROM weighing.tickets t ORDER BY id";
    let before = rows(&pool, tickets).await;
    episode(&pool, ticket, "2026-10-29T17:00:00Z", None, None)
        .await
        .unwrap();

    sqlx::migrate!()
        .undo(&pool, SCALE_REMOVALS_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(removal_objects(&pool).await, (0, 0));
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();
    assert_eq!(removal_objects(&pool).await, (1, 2));
    assert_eq!(rows(&pool, tickets).await, before);
    assert_eq!(pg.stored(ticket).await.scale_removals().len(), 0);
}

#[sqlx::test(migrations = false)]
async fn the_new_ticket_columns_start_null_for_tickets_that_already_existed(pool: PgPool) {
    let pg = crate::infra::database::testing::PgWorld::new(pool.clone()).await;
    let first = pg.import(pg.request()).await;
    let mut other = pg.request();
    other.external_id = "9002".to_string();
    let second = pg.import(other).await;
    sqlx::migrate!()
        .undo(&pool, SCALE_REMOVALS_VERSION - 1)
        .await
        .unwrap();

    crate::migrate(&pool).await.unwrap();

    let unset: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.tickets
         WHERE last_presence_observed_at IS NULL AND scale_removal_notified_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unset, 2);
    assert_eq!(pg.stored(first.id()).await, first);
    assert_eq!(pg.stored(second.id()).await, second);
}

#[sqlx::test(migrations = false)]
async fn kept_at_and_kept_by_user_id_are_set_together_or_not_at_all(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;

    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            Some(("2026-10-29T17:05:00Z", None)),
            None
        )
        .await,
        refused("23514", "ticket_scale_removals_kept_check")
    );
    let reverse = sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, detected_at, kept_by_user_id, created_at)
         VALUES ($1, $2, '2026-10-29T17:00:00Z', $3, now())",
    )
    .bind(Uuid::now_v7())
    .bind(ticket)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        reverse.as_database_error().unwrap().constraint(),
        Some("ticket_scale_removals_kept_check")
    );
}

#[sqlx::test(migrations = false)]
async fn an_episode_cannot_be_returned_or_kept_before_it_was_detected(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;

    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            None,
            Some("2026-10-29T16:59:59Z")
        )
        .await,
        refused("23514", "ticket_scale_removals_returned_check")
    );
    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            Some(("2026-10-29T16:59:59Z", Some(Uuid::now_v7()))),
            None
        )
        .await,
        refused("23514", "ticket_scale_removals_kept_after_detected_check")
    );
}

#[sqlx::test(migrations = false)]
async fn keeping_after_the_return_is_accepted_by_design(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;

    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            Some(("2026-10-29T18:00:00Z", Some(Uuid::now_v7()))),
            Some("2026-10-29T17:30:00Z")
        )
        .await,
        Ok(())
    );
}

#[sqlx::test(migrations = false)]
async fn a_ticket_has_at_most_one_episode_not_returned(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    episode(&pool, ticket, "2026-10-29T17:00:00Z", None, None)
        .await
        .unwrap();

    assert_eq!(
        episode(&pool, ticket, "2026-10-29T18:00:00Z", None, None).await,
        refused("23505", "ticket_scale_removals_open_key")
    );
}

#[sqlx::test(migrations = false)]
async fn a_new_episode_opens_after_the_previous_one_is_returned(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    episode(
        &pool,
        ticket,
        "2026-10-29T17:00:00Z",
        None,
        Some("2026-10-29T17:30:00Z"),
    )
    .await
    .unwrap();

    assert_eq!(
        episode(&pool, ticket, "2026-10-29T18:00:00Z", None, None).await,
        Ok(())
    );
}

#[sqlx::test(migrations = false)]
async fn an_episode_is_unique_by_ticket_and_moment(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    episode(
        &pool,
        ticket,
        "2026-10-29T17:00:00Z",
        None,
        Some("2026-10-29T17:30:00Z"),
    )
    .await
    .unwrap();

    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            None,
            Some("2026-10-29T17:45:00Z")
        )
        .await,
        refused("23505", "ticket_scale_removals_detected_key")
    );
}

#[sqlx::test(migrations = false)]
async fn purging_a_ticket_deletes_its_episodes(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    episode(&pool, ticket, "2026-10-29T17:00:00Z", None, None)
        .await
        .unwrap();

    sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
        .bind(ticket)
        .execute(&pool)
        .await
        .unwrap();

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_scale_removals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn an_episode_of_a_ticket_that_does_not_exist_is_refused(pool: PgPool) {
    let (_pg, _ticket) = ticket_for_removals(pool.clone()).await;

    assert_eq!(
        episode(&pool, Uuid::now_v7(), "2026-10-29T17:00:00Z", None, None).await,
        refused("23503", "ticket_scale_removals_ticket_id_fkey")
    );
}

#[sqlx::test(migrations = false)]
async fn the_user_who_kept_may_be_absent_from_auth(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;

    assert_eq!(
        episode(
            &pool,
            ticket,
            "2026-10-29T17:00:00Z",
            Some(("2026-10-29T17:05:00Z", Some(Uuid::now_v7()))),
            None
        )
        .await,
        Ok(())
    );
}

#[sqlx::test(migrations = false)]
async fn the_partial_index_for_the_list_filter_exists_and_serves_the_not_kept_alert(pool: PgPool) {
    let (_pg, _ticket) = ticket_for_removals(pool.clone()).await;

    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes
         WHERE schemaname = 'weighing' AND indexname = 'ticket_scale_removals_unkept_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(definition.contains("returned_at IS NULL"));
    assert!(definition.contains("kept_at IS NULL"));
}
