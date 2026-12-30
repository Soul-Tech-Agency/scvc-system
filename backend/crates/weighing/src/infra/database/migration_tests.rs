use std::str::FromStr;

use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::ticket::register::RegisterTicketRequest;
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

    // The repository reads the columns of every later migration.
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
    // The later down files ran before the refused one; the repository reads
    // their columns.
    crate::migrate(&pool).await.unwrap();
    assert_eq!(pg.stored(ticket.id()).await.scale_code(), "48299");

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
    let tickets = "SELECT (to_jsonb(t) - 'discount_weight_kg' - 'last_presence_observed_at'
                           - 'removal_reason' - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let corrections = "SELECT (to_jsonb(c) - 'source' - 'changes' - 'scale_change_id')::text
                       FROM weighing.ticket_corrections c ORDER BY corrected_at";
    let before = (rows(&pool, tickets).await, rows(&pool, corrections).await);
    pg.import(RegisterTicketRequest {
        event_id: Some("e-1".to_string()),
        catch_up_id: None,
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
    // The revert also drops the newer posting history and the discount and heavy weight marks,
    // which come back as not recorded.
    for restore in [
        "UPDATE weighing.ticket_stock SET ever_posted = false WHERE ticket_id = $1",
        "UPDATE weighing.tickets SET warns_single_discount = true WHERE id = $1",
        "UPDATE weighing.tickets SET warns_heavy_weight = true WHERE id = $1",
        "UPDATE weighing.tickets SET warns_no_discount = true WHERE id = $1",
    ] {
        sqlx::query(restore)
            .bind(fraction.id())
            .execute(&pool)
            .await
            .unwrap();
    }
    assert_eq!(pg.stored(fraction.id()).await, fraction);
}

const NEGATIVE_BALANCE_VERSION: i64 = 20261104120000;

async fn repost_due_ids(pool: &PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT ticket_id FROM weighing.ticket_stock WHERE repost_due ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn negative_balance_columns(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing' AND table_name = 'ticket_stock'
           AND column_name IN ('negative_balance_grams', 'negative_balance_harvest_id', 'repost_due')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_rollout_flags_only_the_producer_exits_refused_for_lack_of_balance(pool: PgPool) {
    use crate::application::usecases::ticket::register::{
        ImportedParticipantRequest, RegisterTicketRequest,
    };
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let import = |external_id: &'static str, direction: &'static str, producer: &'static str| {
        let pg = &pg;
        async move {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            request.direction = direction.to_string();
            request.participants = vec![ImportedParticipantRequest {
                partner_type: "producer".to_string(),
                external_id: producer.to_string(),
                name: "Magno".to_string(),
            }];
            pg.import(request).await.id()
        }
    };
    let flagged = import("9001", "outbound", "15").await;
    let inbound = import("9002", "inbound", "15").await;
    let removed = import("9003", "outbound", "15").await;
    let avulsa = pg
        .import(RegisterTicketRequest {
            external_id: "9004".to_string(),
            direction: "outbound".to_string(),
            third_party: true,
            ..pg.request()
        })
        .await
        .id();
    let other_code = import("9005", "outbound", "15").await;
    let own_stock = import("9006", "outbound", "16").await;
    // Posted, its revert refused for lack of balance: it stays as it is.
    let posted = import("9007", "outbound", "15").await;
    pg.link().await;
    sqlx::migrate!()
        .undo(&pool, NEGATIVE_BALANCE_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(negative_balance_columns(&pool).await, 0);
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
           stock_rejection = CASE WHEN ticket_id = $2 THEN 'product_not_found'
                                  ELSE 'insufficient_stock' END
         WHERE ticket_id = ANY($1)",
    )
    .bind(vec![
        flagged, inbound, removed, avulsa, other_code, own_stock,
    ])
    .bind(other_code)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'posted', stock_movement_id = $2,
           stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(posted)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE weighing.participant_aliases SET own_stock = true
         WHERE scale_id = $1 AND partner_type = 'producer' AND external_id = '16'",
    )
    .bind(pg.world.scale.id())
    .execute(&pool)
    .await
    .unwrap();
    let before = rows(
        &pool,
        "SELECT row(ticket_id, stock_status, stock_movement_id, stock_rejection, harvest_id,
                    stock_weight_grams, alerted_at)::text
         FROM weighing.ticket_stock ORDER BY ticket_id",
    )
    .await;

    crate::migrate(&pool).await.unwrap();

    assert_eq!(negative_balance_columns(&pool).await, 3);
    assert_eq!(repost_due_ids(&pool).await, [flagged]);
    assert!(pg.stored(flagged).await.stock().repost_due());
    assert!(pg.stored(flagged).await.awaits_rollout_repost());
    let nulls: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_stock
         WHERE negative_balance_grams IS NULL AND negative_balance_harvest_id IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nulls, 7);
    assert_eq!(
        rows(
            &pool,
            "SELECT row(ticket_id, stock_status, stock_movement_id, stock_rejection, harvest_id,
                        stock_weight_grams, alerted_at)::text
             FROM weighing.ticket_stock ORDER BY ticket_id",
        )
        .await,
        before
    );
    let index: Option<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes
         WHERE schemaname = 'weighing' AND indexname = 'ticket_stock_repost_due_idx'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(index.unwrap().contains("WHERE repost_due"));

    sqlx::migrate!()
        .undo(&pool, NEGATIVE_BALANCE_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(negative_balance_columns(&pool).await, 0);
    crate::migrate(&pool).await.unwrap();
    assert_eq!(repost_due_ids(&pool).await, [flagged]);
}

const REFUSED_REPOST_VERSION: i64 = 20261115120000;

#[sqlx::test(migrations = false)]
async fn the_any_product_rollout_flags_again_only_the_producer_exits_refused_for_lack_of_balance(
    pool: PgPool,
) {
    use crate::application::usecases::ticket::register::{
        ImportedParticipantRequest, RegisterTicketRequest,
    };
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let import = |external_id: &'static str, direction: &'static str, producer: &'static str| {
        let pg = &pg;
        async move {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            request.direction = direction.to_string();
            request.participants = vec![ImportedParticipantRequest {
                partner_type: "producer".to_string(),
                external_id: producer.to_string(),
                name: "Magno".to_string(),
            }];
            pg.import(request).await.id()
        }
    };
    let refused = import("9101", "outbound", "15").await;
    let still_flagged = import("9102", "outbound", "15").await;
    let inbound = import("9103", "inbound", "15").await;
    let removed = import("9104", "outbound", "15").await;
    let avulsa = pg
        .import(RegisterTicketRequest {
            external_id: "9105".to_string(),
            direction: "outbound".to_string(),
            third_party: true,
            ..pg.request()
        })
        .await
        .id();
    let other_code = import("9106", "outbound", "15").await;
    let own_stock = import("9107", "outbound", "16").await;
    let posted = import("9108", "outbound", "15").await;
    pg.link().await;
    sqlx::migrate!()
        .undo(&pool, REFUSED_REPOST_VERSION - 1)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
           stock_rejection = CASE WHEN ticket_id = $2 THEN 'product_not_found'
                                  ELSE 'insufficient_stock' END,
           repost_due = ticket_id = $3
         WHERE ticket_id = ANY($1)",
    )
    .bind(vec![
        refused,
        still_flagged,
        inbound,
        removed,
        avulsa,
        other_code,
        own_stock,
    ])
    .bind(other_code)
    .bind(still_flagged)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'posted', stock_movement_id = $2,
           stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(posted)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE weighing.participant_aliases SET own_stock = true
         WHERE scale_id = $1 AND partner_type = 'producer' AND external_id = '16'",
    )
    .bind(pg.world.scale.id())
    .execute(&pool)
    .await
    .unwrap();
    let state = "SELECT row(ticket_id, stock_status, stock_movement_id, stock_rejection,
                   harvest_id, stock_weight_grams, alerted_at, negative_balance_grams,
                   negative_balance_harvest_id)::text
                 FROM weighing.ticket_stock ORDER BY ticket_id";
    let before = rows(&pool, state).await;
    let mut expected = vec![refused, still_flagged];
    expected.sort();

    crate::migrate(&pool).await.unwrap();

    assert_eq!(repost_due_ids(&pool).await, expected);
    assert!(pg.stored(refused).await.awaits_rollout_repost());
    assert_eq!(rows(&pool, state).await, before);

    sqlx::migrate!()
        .undo(&pool, REFUSED_REPOST_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(repost_due_ids(&pool).await, expected);
    assert_eq!(rows(&pool, state).await, before);
}

const SCALE_REMOVALS_VERSION: i64 = 20261203120000;

async fn removal_objects(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM information_schema.tables
            WHERE table_schema = 'weighing'
              AND table_name IN ('ticket_scale_removals', 'ticket_scale_removal_events')),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'tickets'
              AND column_name = 'last_presence_observed_at'),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'scales'
              AND column_name IN ('auto_resolve_since', 'auto_resolve_enabled_by_user_id',
                                  'presence_first_accepted_at'))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

struct Episode<'a> {
    status: &'a str,
    detected_at: &'a str,
    kept: Option<(&'a str, Option<Uuid>)>,
    returned_at: Option<&'a str>,
    reason: Option<(&'a str, Option<&'a str>)>,
    outcome: Option<&'a str>,
    resolved: Option<(&'a str, Option<Uuid>)>,
}

fn outcome_of(status: &str) -> &'static str {
    match status {
        "excluded" => "not_in_stock",
        "kept" => "kept",
        "returned" => "returned",
        _ => "pending",
    }
}

impl Default for Episode<'_> {
    fn default() -> Self {
        Self {
            status: "in_review",
            detected_at: "2026-10-29T17:00:00Z",
            kept: None,
            returned_at: None,
            reason: None,
            outcome: None,
            resolved: None,
        }
    }
}

fn database_error(error: sqlx::Error) -> (String, String) {
    let database = error.as_database_error().unwrap();
    (
        database.code().unwrap().to_string(),
        database.constraint().unwrap_or_default().to_string(),
    )
}

async fn episode(
    pool: &PgPool,
    ticket: Uuid,
    episode: Episode<'_>,
) -> Result<Uuid, (String, String)> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, kept_at, kept_by_user_id, returned_at, reason,
            reason_note, reason_set_at, outcome, resolved_at, resolved_by_user_id, created_at)
         VALUES ($1, $2, $3, $4::timestamptz, $5::timestamptz, $6, $7::timestamptz, $8, $9,
                 CASE WHEN $8::text IS NULL THEN NULL ELSE now() END, $10, $11::timestamptz, $12,
                 now())",
    )
    .bind(id)
    .bind(ticket)
    .bind(episode.status)
    .bind(episode.detected_at)
    .bind(episode.kept.map(|(at, _)| at))
    .bind(episode.kept.and_then(|(_, user)| user))
    .bind(episode.returned_at)
    .bind(episode.reason.map(|(code, _)| code))
    .bind(episode.reason.and_then(|(_, note)| note))
    .bind(episode.outcome.unwrap_or(outcome_of(episode.status)))
    .bind(episode.resolved.map(|(at, _)| at))
    .bind(episode.resolved.and_then(|(_, user)| user))
    .execute(pool)
    .await
    .map(|_| id)
    .map_err(database_error)
}

fn refused(code: &str, constraint: &str) -> Result<Uuid, (String, String)> {
    Err((code.to_string(), constraint.to_string()))
}

fn refusal(result: Result<Uuid, (String, String)>) -> Result<Uuid, (String, String)> {
    result.map(|_| Uuid::nil())
}

async fn ticket_for_removals(pool: PgPool) -> (crate::infra::database::testing::PgWorld, Uuid) {
    let pg = crate::infra::database::testing::PgWorld::new(pool).await;
    let ticket = pg.import(pg.request()).await;
    (pg, ticket.id())
}

#[sqlx::test(migrations = false)]
async fn the_scale_removals_go_up_down_and_up_again_and_leave_every_ticket_and_scale_untouched(
    pool: PgPool,
) {
    let (pg, ticket) = ticket_for_removals(pool.clone()).await;
    assert_eq!(removal_objects(&pool).await, (2, 1, 3));
    let tickets = "SELECT (to_jsonb(t) - 'last_presence_observed_at' - 'removal_reason'
                           - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let scales = "SELECT (to_jsonb(s) - 'auto_resolve_since' - 'auto_resolve_enabled_by_user_id'
                          - 'presence_first_accepted_at' - 'auto_cap_notified_at' - 'kind'
                          - 'open_tickets_reported_at')::text
                  FROM weighing.scales s ORDER BY id";
    let before = (rows(&pool, tickets).await, rows(&pool, scales).await);
    episode(&pool, ticket, Episode::default()).await.unwrap();

    sqlx::migrate!()
        .undo(&pool, SCALE_REMOVALS_VERSION - 1)
        .await
        .unwrap();

    assert_eq!(removal_objects(&pool).await, (0, 0, 0));
    assert_eq!(
        (rows(&pool, tickets).await, rows(&pool, scales).await),
        before
    );
    crate::migrate(&pool).await.unwrap();
    assert_eq!(removal_objects(&pool).await, (2, 1, 3));
    assert_eq!(
        (rows(&pool, tickets).await, rows(&pool, scales).await),
        before
    );
    let stored = pg.stored(ticket).await;
    assert!(stored.scale_removals().is_empty());
    assert!(stored.last_presence_observed_at().is_none());
}

#[sqlx::test(migrations = false)]
async fn a_ticket_has_at_most_one_episode_not_returned_and_one_per_moment(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    episode(&pool, ticket, Episode::default()).await.unwrap();

    assert_eq!(
        refusal(
            episode(
                &pool,
                ticket,
                Episode {
                    detected_at: "2026-10-29T18:00:00Z",
                    ..Episode::default()
                }
            )
            .await
        ),
        refused("23505", "ticket_scale_removals_open_key")
    );
    sqlx::query(
        "UPDATE weighing.ticket_scale_removals
         SET status = 'returned', outcome = 'returned', returned_at = detected_at",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        refusal(episode(&pool, ticket, Episode::default()).await),
        refused("23505", "ticket_scale_removals_detected_key")
    );
    assert!(
        episode(
            &pool,
            ticket,
            Episode {
                detected_at: "2026-10-29T18:00:00Z",
                ..Episode::default()
            }
        )
        .await
        .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn the_checks_refuse_an_episode_out_of_shape(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    let cases = [
        (
            Episode {
                status: "returned",
                ..Episode::default()
            },
            "ticket_scale_removals_returned_status_check",
        ),
        (
            Episode {
                status: "kept",
                ..Episode::default()
            },
            "ticket_scale_removals_kept_status_check",
        ),
        (
            Episode {
                status: "kept",
                kept: Some(("2026-10-29T17:05:00Z", None)),
                ..Episode::default()
            },
            "ticket_scale_removals_kept_check",
        ),
        (
            Episode {
                status: "returned",
                returned_at: Some("2026-10-29T16:59:59Z"),
                ..Episode::default()
            },
            "ticket_scale_removals_returned_check",
        ),
        (
            Episode {
                status: "kept",
                kept: Some(("2026-10-29T16:59:59Z", Some(Uuid::now_v7()))),
                ..Episode::default()
            },
            "ticket_scale_removals_kept_after_detected_check",
        ),
        (
            Episode {
                reason: Some(("lost", None)),
                ..Episode::default()
            },
            "ticket_scale_removals_reason_check",
        ),
        (
            Episode {
                reason: Some(("other", None)),
                ..Episode::default()
            },
            "ticket_scale_removals_reason_note_check",
        ),
        (
            Episode {
                reason: Some(("test", Some("texto"))),
                ..Episode::default()
            },
            "ticket_scale_removals_reason_note_check",
        ),
    ];

    let cases = cases.into_iter().chain([
        (
            Episode {
                outcome: Some("kept"),
                ..Episode::default()
            },
            "ticket_scale_removals_outcome_status_check",
        ),
        (
            Episode {
                status: "excluded",
                outcome: Some("pending"),
                ..Episode::default()
            },
            "ticket_scale_removals_outcome_status_check",
        ),
        (
            Episode {
                resolved: Some(("2026-10-29T17:05:00Z", None)),
                ..Episode::default()
            },
            "ticket_scale_removals_resolved_check",
        ),
    ]);
    let unknown = episode(
        &pool,
        ticket,
        Episode {
            status: "deleted",
            ..Episode::default()
        },
    )
    .await
    .unwrap_err();
    assert_eq!(unknown.0, "23514");
    for (case, constraint) in cases {
        assert_eq!(
            refusal(episode(&pool, ticket, case).await),
            refused("23514", constraint)
        );
    }
    assert!(
        episode(
            &pool,
            ticket,
            Episode {
                reason: Some(("other", Some("Pesagem de calibração"))),
                ..Episode::default()
            }
        )
        .await
        .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn an_event_needs_a_user_exactly_when_a_user_made_it_and_follows_its_episode(pool: PgPool) {
    let (_pg, ticket) = ticket_for_removals(pool.clone()).await;
    let episode_id = episode(&pool, ticket, Episode::default()).await.unwrap();
    let event = |kind: &'static str, actor: &'static str, user: Option<Uuid>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO weighing.ticket_scale_removal_events
                   (id, episode_id, at, kind, actor_kind, user_id)
                 VALUES ($1, $2, now(), $3, $4, $5)",
            )
            .bind(Uuid::now_v7())
            .bind(episode_id)
            .bind(kind)
            .bind(actor)
            .bind(user)
            .execute(&pool)
            .await
            .map(|_| ())
            .map_err(database_error)
        }
    };

    assert!(event("kept", "user", Some(Uuid::now_v7())).await.is_ok());
    assert!(event("detected", "integration", None).await.is_ok());
    for (kind, actor, user) in [
        ("kept", "user", None),
        ("detected", "system", Some(Uuid::now_v7())),
        ("erased", "system", None),
    ] {
        let error = event(kind, actor, user).await.unwrap_err();
        assert_eq!(error.0, "23514", "{kind} {actor}");
    }

    sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
        .bind(ticket)
        .execute(&pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.ticket_scale_removals)
              + (SELECT count(*) FROM weighing.ticket_scale_removal_events)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn automatic_mode_is_stored_with_who_turned_it_on_or_not_at_all(pool: PgPool) {
    let (pg, _ticket) = ticket_for_removals(pool.clone()).await;
    let set = |since: Option<&'static str>, by: Option<Uuid>| {
        let pool = pool.clone();
        let scale = pg.world.scale.id();
        async move {
            sqlx::query(
                "UPDATE weighing.scales
                 SET auto_resolve_since = $2::timestamptz, auto_resolve_enabled_by_user_id = $3
                 WHERE id = $1",
            )
            .bind(scale)
            .bind(since)
            .bind(by)
            .execute(&pool)
            .await
            .map(|_| ())
            .map_err(database_error)
        }
    };

    assert_eq!(
        set(Some("2026-12-03T12:00:00Z"), None).await,
        Err((
            "23514".to_string(),
            "scales_auto_resolve_enabled_by_check".to_string()
        ))
    );
    assert!(
        set(Some("2026-12-03T12:00:00Z"), Some(Uuid::now_v7()))
            .await
            .is_ok()
    );
    assert!(set(None, None).await.is_ok());
}

const AUTO_REVERSAL_VERSION: i64 = 20261213120000;

async fn auto_reversal_objects(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM information_schema.tables
            WHERE table_schema = 'weighing' AND table_name = 'scale_auto_reversal_summaries'),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'ticket_scale_removals'
              AND column_name IN ('links', 'links_checked_at', 'notified_at')),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'scales'
              AND column_name = 'auto_cap_notified_at')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_automatic_reversal_columns_are_additive_and_leave_every_episode_and_scale_as_it_was(
    pool: PgPool,
) {
    let (pg, ticket) = ticket_for_removals(pool.clone()).await;
    sqlx::migrate!()
        .undo(&pool, AUTO_REVERSAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(auto_reversal_objects(&pool).await, (0, 0, 0));
    episode(&pool, ticket, Episode::default()).await.unwrap();
    let episodes = "SELECT (to_jsonb(r) - 'links' - 'links_checked_at' - 'notified_at')::text
                    FROM weighing.ticket_scale_removals r ORDER BY id";
    let scales = "SELECT (to_jsonb(s) - 'auto_cap_notified_at' - 'kind'
                          - 'open_tickets_reported_at')::text
                  FROM weighing.scales s ORDER BY id";
    let tickets = "SELECT (to_jsonb(t) - 'removal_reason' - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let before = (
        rows(&pool, episodes).await,
        rows(&pool, scales).await,
        rows(&pool, tickets).await,
    );

    crate::migrate(&pool).await.unwrap();

    assert_eq!(auto_reversal_objects(&pool).await, (1, 3, 1));
    assert_eq!(
        (
            rows(&pool, episodes).await,
            rows(&pool, scales).await,
            rows(&pool, tickets).await,
        ),
        before
    );
    let added: (
        String,
        Option<chrono::DateTime<chrono::Utc>>,
        Option<chrono::DateTime<chrono::Utc>>,
    ) = sqlx::query_as(
        "SELECT links::text, links_checked_at, notified_at FROM weighing.ticket_scale_removals",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(added, ("[]".to_string(), None, None));
    let stored = pg.stored(ticket).await;
    assert!(stored.pending_scale_removal().unwrap().links().is_empty());

    sqlx::migrate!()
        .undo(&pool, AUTO_REVERSAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(auto_reversal_objects(&pool).await, (0, 0, 0));
    assert_eq!(
        (
            rows(&pool, episodes).await,
            rows(&pool, scales).await,
            rows(&pool, tickets).await,
        ),
        before
    );
}

const SCALE_CHANGES_VERSION: i64 = 20261214120000;

async fn scale_change_objects(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM information_schema.tables
            WHERE table_schema = 'weighing'
              AND table_name IN ('ticket_scale_changes', 'ticket_scale_redos')),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'ticket_corrections'
              AND column_name IN ('source', 'changes', 'scale_change_id')),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'ticket_stock'
              AND column_name IN ('posted_harvest_id', 'posted_harvest_known'))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_scale_changes_columns_are_additive_and_leave_every_ticket_and_correction_as_it_was(
    pool: PgPool,
) {
    let (pg, ticket) = ticket_for_removals(pool.clone()).await;
    sqlx::migrate!()
        .undo(&pool, SCALE_CHANGES_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(scale_change_objects(&pool).await, (0, 0, 0));
    let user = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO weighing.ticket_corrections (ticket_id, corrected_at, user_id, reason, fields)
         VALUES ($1, now(), $2, 'Placa digitada errada', ARRAY['tractor_plate']),
                ($1, now() + interval '1 second', NULL, 'Corrigido pela balança',
                 ARRAY['gross_weight_kg'])",
    )
    .bind(ticket)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    let corrections = "SELECT (to_jsonb(c) - 'source' - 'changes' - 'scale_change_id')::text
                       FROM weighing.ticket_corrections c ORDER BY corrected_at";
    let stock = "SELECT (to_jsonb(k) - 'posted_harvest_id' - 'posted_harvest_known'
                         - 'not_posted_at' - 'not_posted_by_user_id' - 'not_posted_reason'
                         - 'covered_by' - 'covered_by_id' - 'covered_quantity_grams'
                         - 'posted_anyway_for' - 'ever_posted' - 'stock_rejection_title_id' - 'without_harvest' - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text
                 FROM weighing.ticket_stock k ORDER BY ticket_id";
    let tickets = "SELECT (to_jsonb(t) - 'removal_reason' - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let before = (
        rows(&pool, corrections).await,
        rows(&pool, stock).await,
        rows(&pool, tickets).await,
    );

    crate::migrate(&pool).await.unwrap();

    assert_eq!(scale_change_objects(&pool).await, (2, 3, 2));
    assert_eq!(
        (
            rows(&pool, corrections).await,
            rows(&pool, stock).await,
            rows(&pool, tickets).await,
        ),
        before
    );
    let added: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM weighing.ticket_corrections
                 WHERE source IS NULL AND changes IS NULL AND scale_change_id IS NULL),
                (SELECT count(*) FROM weighing.ticket_stock
                 WHERE posted_harvest_id IS NULL AND NOT posted_harvest_known)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(added, (2, 1));
    let stored = pg.stored(ticket).await;
    let sources: Vec<_> = stored
        .corrections()
        .iter()
        .map(|correction| (correction.source(), correction.changes().is_none()))
        .collect();
    assert_eq!(
        sources,
        [
            (
                crate::enterprise::value_objects::correction_source::CorrectionSource::User,
                true
            ),
            (
                crate::enterprise::value_objects::correction_source::CorrectionSource::Scale,
                true
            ),
        ]
    );
    assert!(stored.is_corrected());
    assert_eq!(stored.stock().posted_harvest(), None);

    sqlx::migrate!()
        .undo(&pool, SCALE_CHANGES_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(scale_change_objects(&pool).await, (0, 0, 0));
    assert_eq!(
        (
            rows(&pool, corrections).await,
            rows(&pool, stock).await,
            rows(&pool, tickets).await,
        ),
        before
    );
}

#[sqlx::test(migrations = false)]
async fn the_checks_refuse_a_change_or_a_pair_out_of_shape(pool: PgPool) {
    let (pg, ticket) = ticket_for_removals(pool.clone()).await;
    let other = pg
        .import(RegisterTicketRequest {
            external_id: "9002".to_string(),
            ..pg.request()
        })
        .await
        .id();
    let change = |status: &'static str, changes: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO weighing.ticket_scale_changes
                   (id, ticket_id, fingerprint, changes, detected_at, status, created_at)
                 VALUES ($1, $2, 'fp', $3::jsonb, now(), $4, now())",
            )
            .bind(Uuid::now_v7())
            .bind(ticket)
            .bind(changes)
            .bind(status)
            .execute(&pool)
            .await
            .map(|_| ())
            .map_err(database_error)
        }
    };
    let field = r#"[{"field":"gross_weight_kg","before":"1","after":"2"}]"#;
    assert_eq!(
        change("open", "[]").await,
        Err((
            "23514".to_string(),
            "ticket_scale_changes_changes_check".to_string()
        ))
    );
    assert_eq!(
        change("applied", field).await,
        Err((
            "23514".to_string(),
            "ticket_scale_changes_applied_check".to_string()
        ))
    );
    assert_eq!(change("open", field).await, Ok(()));
    assert_eq!(
        change("in_review", field).await,
        Err((
            "23505".to_string(),
            "ticket_scale_changes_pending_key".to_string()
        ))
    );
    assert_eq!(change("superseded", field).await, Ok(()));

    let pair = |old: Uuid, new: Uuid, status: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO weighing.ticket_scale_redos
                   (id, old_ticket_id, new_ticket_id, status, suggested_at, resolved_at)
                 VALUES ($1, $2, $3, $4, now(),
                         CASE WHEN $4 = 'suggested' THEN NULL ELSE now() END)",
            )
            .bind(Uuid::now_v7())
            .bind(old)
            .bind(new)
            .bind(status)
            .execute(&pool)
            .await
            .map(|_| ())
            .map_err(database_error)
        }
    };
    assert_eq!(
        pair(ticket, ticket, "suggested").await,
        Err((
            "23514".to_string(),
            "ticket_scale_redos_other_check".to_string()
        ))
    );
    assert_eq!(pair(ticket, other, "confirmed").await, Ok(()));
    assert_eq!(
        pair(ticket, other, "suggested").await,
        Err((
            "23505".to_string(),
            "ticket_scale_redos_old_key".to_string()
        ))
    );
    assert_eq!(pair(ticket, other, "rejected").await, Ok(()));
}

const REMOVAL_REASON_VERSION: i64 = 20270115100100;

#[sqlx::test(migrations = false)]
async fn the_removal_reason_is_additive_and_a_ticket_removed_before_it_has_none(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let tickets = "SELECT (to_jsonb(t) - 'removal_reason' - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let before = rows(&pool, tickets).await;

    sqlx::migrate!()
        .undo(&pool, REMOVAL_REASON_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, tickets).await, before);
    let stored = pg.stored(ticket.id()).await;
    assert!(stored.is_removed());
    assert_eq!(stored.removal_reason(), None);
    assert_eq!(stored.removed_by_user_id(), None);
}

const SINGLE_DISCOUNT_VERSION: i64 = 20270122100000;

#[sqlx::test(migrations = false)]
async fn a_ticket_registered_before_the_single_discount_warning_is_never_warned_about(
    pool: PgPool,
) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    assert!(pg.stored(ticket.id()).await.discount_check_waits(false));
    let tickets = "SELECT (to_jsonb(t) - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let before = rows(&pool, tickets).await;

    sqlx::migrate!()
        .undo(&pool, SINGLE_DISCOUNT_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, tickets).await, before);
    let stored = pg.stored(ticket.id()).await;
    assert!(!stored.warns_single_discount());
    assert!(!stored.discount_check_waits(false));
}

const WITHOUT_HARVEST_VERSION: i64 = 20270217100000;

#[sqlx::test(migrations = false)]
async fn the_sem_safra_column_is_additive_and_no_older_ticket_has_the_choice(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let stock =
        "SELECT (to_jsonb(k) - 'without_harvest' - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text
                 FROM weighing.ticket_stock k ORDER BY ticket_id";
    let before = rows(&pool, stock).await;

    sqlx::migrate!()
        .undo(&pool, WITHOUT_HARVEST_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, stock).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, stock).await, before);
    assert!(!pg.stored(ticket.id()).await.stock().without_harvest());
}

const RESIDUE_VERSION: i64 = 20270301100000;

#[sqlx::test(migrations = false)]
async fn the_residue_columns_are_additive_and_the_checks_refuse_half_a_residue(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let stock = "SELECT (to_jsonb(k) - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text
                 FROM weighing.ticket_stock k ORDER BY ticket_id";
    let before = rows(&pool, stock).await;

    sqlx::migrate!()
        .undo(&pool, RESIDUE_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, stock).await, before);
    crate::migrate(&pool).await.unwrap();
    assert_eq!(rows(&pool, stock).await, before);
    assert_eq!(pg.stored(ticket.id()).await.stock().residue_answer(), None);

    let posted = "stock_status = 'posted', stock_movement_id = gen_random_uuid()";
    let residue = "residue_movement_id = gen_random_uuid(), residue_product_id = gen_random_uuid()";
    for refused in [
        format!("{posted}, {residue}"),
        format!("{posted}, {residue}, residue_grams = 0"),
        format!("{residue}, residue_grams = 1"),
        "residue_skipped = 'no_residue_product'".to_string(),
        format!("{posted}, residue_skipped = 'other'"),
        format!("{posted}, {residue}, residue_grams = 1, residue_skipped = 'no_residue_product'"),
    ] {
        let update = format!("UPDATE weighing.ticket_stock SET {refused}");
        assert!(
            sqlx::query(sqlx::AssertSqlSafe(update))
                .execute(&pool)
                .await
                .is_err(),
            "{refused}"
        );
    }
    let accepted =
        format!("UPDATE weighing.ticket_stock SET {posted}, {residue}, residue_grams = 1");
    sqlx::query(sqlx::AssertSqlSafe(accepted))
        .execute(&pool)
        .await
        .unwrap();
}

const WEIGHT_CHECK_VERSION: i64 = 20270217110000;

#[sqlx::test(migrations = false)]
async fn a_ticket_registered_before_the_heavy_weight_warning_is_never_warned_about(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let mut request = pg.request();
    request.gross_weight_kg = 62_000;
    let ticket = pg.import(request).await;
    assert!(pg.stored(ticket.id()).await.weight_check_waits());
    let tickets = "SELECT (to_jsonb(t) - ARRAY['warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let before = rows(&pool, tickets).await;

    sqlx::migrate!()
        .undo(&pool, WEIGHT_CHECK_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, tickets).await, before);
    let stored = pg.stored(ticket.id()).await;
    assert!(!stored.warns_heavy_weight());
    assert!(!stored.weight_check_waits());
}

const NO_DISCOUNT_VERSION: i64 = 20270221100000;

#[sqlx::test(migrations = false)]
async fn a_ticket_registered_before_the_no_discount_warning_is_never_warned_about(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let mut request = pg.request();
    request.discounts = Vec::new();
    let ticket = pg.import(request).await;
    assert!(pg.stored(ticket.id()).await.discount_check_waits(true));
    let tickets = "SELECT (to_jsonb(t) - 'warns_no_discount')::text
                   FROM weighing.tickets t ORDER BY id";
    let before = rows(&pool, tickets).await;

    sqlx::migrate!()
        .undo(&pool, NO_DISCOUNT_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, tickets).await, before);
    let stored = pg.stored(ticket.id()).await;
    assert!(!stored.warns_no_discount());
    assert!(!stored.discount_check_waits(true));
}

const OPEN_TICKETS_VERSION: i64 = 20270131100000;

#[sqlx::test(migrations = false)]
async fn the_open_tickets_table_is_additive_and_leaves_with_its_migration(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let tickets = "SELECT (to_jsonb(t) - ARRAY['warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
                   FROM weighing.tickets t ORDER BY id";
    let scales = "SELECT to_jsonb(s)::text FROM weighing.scales s ORDER BY id";
    let before = (rows(&pool, tickets).await, rows(&pool, scales).await);
    let table = "SELECT coalesce(to_regclass('weighing.open_tickets')::text, 'none')";
    assert_eq!(rows(&pool, table).await, ["weighing.open_tickets"]);

    sqlx::migrate!()
        .undo(&pool, OPEN_TICKETS_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, table).await, ["none"]);
    crate::migrate(&pool).await.unwrap();

    let after = (rows(&pool, tickets).await, rows(&pool, scales).await);
    assert_eq!(after, before);
    let open: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.open_tickets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(open, 0);
}

const OPEN_TICKETS_REPORTED_AT_VERSION: i64 = 20270213100000;

#[sqlx::test(migrations = false)]
async fn a_scale_registered_before_the_open_tickets_report_never_reported(pool: PgPool) {
    use crate::infra::database::testing::PgWorld;

    let _pg = PgWorld::new(pool.clone()).await;
    let scales = "SELECT (to_jsonb(s) - 'open_tickets_reported_at')::text
                  FROM weighing.scales s ORDER BY id";
    let before = rows(&pool, scales).await;
    assert!(!before.is_empty());

    sqlx::migrate!()
        .undo(&pool, OPEN_TICKETS_REPORTED_AT_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, scales).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, scales).await, before);
    let reported: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.scales WHERE open_tickets_reported_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reported, 0);
}

const MANUAL_APPROVAL_VERSION: i64 = 20270227100000;

#[sqlx::test(migrations = false)]
async fn a_manual_ticket_typed_before_the_approval_needs_none_and_is_not_rewritten(pool: PgPool) {
    use crate::infra::database::manual_ticket_tests::{create, manual};
    use crate::infra::database::testing::PgWorld;

    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    let tickets = "SELECT (to_jsonb(m) - ARRAY['approval_required', 'approval_decided_at',
                           'approval_decided_by_user_id', 'approval_refusal_reason'])::text
                   FROM weighing.manual_tickets m ORDER BY ticket_id";
    let before = rows(&pool, tickets).await;

    sqlx::migrate!()
        .undo(&pool, MANUAL_APPROVAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows(&pool, tickets).await, before);
    crate::migrate(&pool).await.unwrap();

    assert_eq!(rows(&pool, tickets).await, before);
    let stored = pg.stored(ticket.id()).await;
    assert!(!stored.manual().unwrap().approval.is_required());
    assert_eq!(stored.stock(), ticket.stock());
}
