use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::value_objects::PartnerType;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::fixtures::{member, owner};
use crate::application::usecases::manual_discount_kind::register::{
    RegisterManualDiscountKindRequest, RegisterManualDiscountKindUseCase,
};
use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
use crate::application::usecases::ticket::register::{
    ImportedDiscountRequest, RegisterTicketRequest,
};
use crate::application::usecases::ticket::register_manual::{
    ManualDiscountChoice, RegisterManualTicketRequest, RegisterManualTicketUseCase,
};
use crate::application::usecases::ticket::update::{
    DiscountChoice, UpdateTicketRequest, UpdateTicketUseCase,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::infra::database::manual_discount_kind_repository::PgManualDiscountKindRepository;
use crate::infra::database::queries::{find_inbound_totals, find_service_tickets};
use crate::infra::database::testing::PgWorld;

const UNIT_VERSION: i64 = 20261218120000;

fn code(external_id: &str, name: &str, measured: i64, kg: i64) -> ImportedDiscountRequest {
    ImportedDiscountRequest {
        external_id: external_id.to_string(),
        name: name.to_string(),
        measured_value: Some(Decimal::from(measured)),
        discount_percentage: None,
        weight_kg: Decimal::from(kg),
    }
}

fn ticket(
    pg: &PgWorld,
    external_id: &str,
    discounts: Vec<ImportedDiscountRequest>,
) -> RegisterTicketRequest {
    RegisterTicketRequest {
        external_id: external_id.to_string(),
        scale_code: external_id.to_string(),
        discounts,
        ..pg.request()
    }
}

async fn mark(pool: &PgPool, pg: &PgWorld, external_id: &str, moisture: bool) {
    sqlx::query(
        "UPDATE weighing.discount_aliases SET moisture = $3
         WHERE scale_id = $1 AND external_id = $2",
    )
    .bind(pg.world.scale.id())
    .bind(external_id)
    .bind(moisture)
    .execute(pool)
    .await
    .unwrap();
}

async fn alias_id(pool: &PgPool, pg: &PgWorld, external_id: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM weighing.discount_aliases WHERE scale_id = $1 AND external_id = $2",
    )
    .bind(pg.world.scale.id())
    .bind(external_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn flags(pool: &PgPool, ticket: Uuid) -> Vec<(String, Option<bool>)> {
    sqlx::query_as(
        "SELECT a.external_id, d.moisture
         FROM weighing.ticket_discounts d
         JOIN weighing.discount_aliases a ON a.id = d.alias_id
         WHERE d.ticket_id = $1
         ORDER BY d.position",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn choice(alias_id: Uuid, measured: i64, kg: i64) -> DiscountChoice {
    DiscountChoice {
        alias_id: Some(alias_id),
        kind_id: None,
        measured_value: Some(Decimal::from(measured)),
        discount_percentage: None,
        weight_kg: Decimal::from(kg),
    }
}

async fn correct(pg: &PgWorld, ticket: Uuid, discounts: Vec<DiscountChoice>) -> Ticket {
    UpdateTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                discounts: Some(discounts),
                ..UpdateTicketRequest::new(ticket, "Desconto digitado errado")
            },
        )
        .await
        .unwrap()
        .data
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 13).unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_imported_discount_keeps_its_code_mark_and_a_later_change_never_moves_it(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(ticket(&pg, "seed", vec![code("1", "Umidade", 18, 0)]))
        .await;
    pg.link().await;
    mark(&pool, &pg, "1", true).await;
    let before = pg
        .import(ticket(&pg, "9001", vec![code("1", "Umidade", 18, 540)]))
        .await;
    let totals = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();

    mark(&pool, &pg, "1", false).await;
    let after = pg
        .import(ticket(&pg, "9002", vec![code("1", "Umidade", 14, 300)]))
        .await;

    assert_eq!(
        flags(&pool, before.id()).await,
        [("1".to_string(), Some(true))]
    );
    assert_eq!(
        flags(&pool, after.id()).await,
        [("1".to_string(), Some(false))]
    );
    let service = find_service_tickets(&pool, pg.company_id(), &[before.id(), after.id()])
        .await
        .unwrap();
    let values = |id: Uuid| {
        service
            .iter()
            .find(|summary| summary.id == id)
            .unwrap()
            .moisture_values
            .clone()
    };
    assert_eq!(values(before.id()), [Decimal::from(18)]);
    assert!(values(after.id()).is_empty());
    let later = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();
    assert_eq!(
        later[0].final_kg_with_moisture,
        totals[0].final_kg_with_moisture
    );
    let read = GetTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            GetTicketRequest { id: before.id() },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(read.discounts()[0].moisture(), Some(true));
    assert_eq!(read.discounts()[0].name(), Some("Umidade"));
}

#[sqlx::test(migrations = false)]
async fn a_resend_keeps_a_kept_code_flag_takes_a_new_code_mark_and_drops_a_removed_one(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = pg
        .import(ticket(
            &pg,
            "9001",
            vec![code("1", "Umidade", 18, 540), code("3", "Ardidos", 1, 10)],
        ))
        .await;
    mark(&pool, &pg, "1", true).await;
    pg.import(ticket(&pg, "seed", vec![code("2", "Impureza", 1, 0)]))
        .await;
    mark(&pool, &pg, "2", true).await;

    pg.import(ticket(
        &pg,
        "9001",
        vec![code("1", "Umidade", 19, 600), code("2", "Impureza", 2, 50)],
    ))
    .await;

    assert_eq!(
        flags(&pool, first.id()).await,
        [
            ("1".to_string(), Some(false)),
            ("2".to_string(), Some(true))
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_a_kept_code_flag_takes_a_new_code_mark_and_drops_a_removed_one(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = pg
        .import(ticket(
            &pg,
            "9001",
            vec![code("1", "Umidade", 18, 540), code("3", "Ardidos", 1, 10)],
        ))
        .await;
    pg.import(ticket(&pg, "seed", vec![code("2", "Impureza", 1, 0)]))
        .await;
    mark(&pool, &pg, "1", true).await;
    mark(&pool, &pg, "2", true).await;
    let (umidade, impureza) = (
        alias_id(&pool, &pg, "1").await,
        alias_id(&pool, &pg, "2").await,
    );

    correct(
        &pg,
        first.id(),
        vec![choice(umidade, 19, 600), choice(impureza, 2, 50)],
    )
    .await;

    assert_eq!(
        flags(&pool, first.id()).await,
        [
            ("1".to_string(), Some(false)),
            ("2".to_string(), Some(true))
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_discount_saved_before_the_snapshot_stays_null_and_follows_the_live_mark(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = pg
        .import(ticket(&pg, "9001", vec![code("1", "Umidade", 18, 540)]))
        .await;
    sqlx::query("UPDATE weighing.ticket_discounts SET moisture = NULL WHERE ticket_id = $1")
        .bind(first.id())
        .execute(&pool)
        .await
        .unwrap();
    let umidade = alias_id(&pool, &pg, "1").await;

    pg.import(ticket(&pg, "9001", vec![code("1", "Umidade", 19, 540)]))
        .await;
    assert_eq!(flags(&pool, first.id()).await, [("1".to_string(), None)]);
    correct(&pg, first.id(), vec![choice(umidade, 20, 500)]).await;
    assert_eq!(flags(&pool, first.id()).await, [("1".to_string(), None)]);

    mark(&pool, &pg, "1", true).await;
    let service = find_service_tickets(&pool, pg.company_id(), &[first.id()])
        .await
        .unwrap();
    assert_eq!(service[0].moisture_values, [Decimal::from(20)]);
}

#[sqlx::test(migrations = false)]
async fn no_write_path_leaves_a_discount_without_its_moisture_flag(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let imported = pg
        .import(ticket(&pg, "9001", vec![code("1", "Umidade", 18, 540)]))
        .await;
    pg.import(ticket(&pg, "seed", vec![code("2", "Impureza", 1, 0)]))
        .await;
    pg.import(ticket(
        &pg,
        "9001",
        vec![code("1", "Umidade", 19, 540), code("2", "Impureza", 1, 10)],
    ))
    .await;
    let impureza = alias_id(&pool, &pg, "2").await;
    correct(&pg, imported.id(), vec![choice(impureza, 3, 20)]).await;
    let kinds = std::sync::Arc::new(PgManualDiscountKindRepository::new(pool.clone()));
    let kind = RegisterManualDiscountKindUseCase::new(kinds)
        .handle(
            &owner(pg.company_id()),
            RegisterManualDiscountKindRequest {
                name: "Umidade".to_string(),
                moisture: true,
                unit: Some("%".to_string()),
            },
        )
        .await
        .unwrap()
        .data;
    let manual = RegisterManualTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            RegisterManualTicketRequest {
                direction: "inbound".to_string(),
                product_id: pg.world.soybean,
                partners: vec![(PartnerType::Producer, pg.world.marco)],
                own_stock: false,
                gross_weight_kg: 45_000,
                tare_weight_kg: 15_000,
                first_weighing_at: None,
                second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
                tractor_plate: None,
                trailer_plates: Vec::new(),
                harvest_id: None,
                reason: Some("paper_ticket".to_string()),
                reason_text: None,
                source_document: None,
                weight_confirmed: false,
                discounts: vec![ManualDiscountChoice {
                    kind_id: kind.id(),
                    measured_value: Some(Decimal::from(18)),
                    discount_percentage: None,
                    weight_kg: Decimal::from(100),
                }],
            },
        )
        .await
        .unwrap()
        .data;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
                stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(manual.id())
    .execute(&pool)
    .await
    .unwrap();
    UpdateTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                discounts: Some(vec![DiscountChoice {
                    alias_id: None,
                    kind_id: Some(kind.id()),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::from(200),
                }]),
                ..UpdateTicketRequest::new(manual.id(), "Peso do desconto errado")
            },
        )
        .await
        .unwrap();

    let without: i64 =
        sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_discounts WHERE moisture IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    let written: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_discounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(without, 0);
    assert!(written >= 3);
}

#[sqlx::test(migrations = false)]
async fn the_unit_migration_leaves_every_code_without_a_unit_and_its_down_refuses_a_set_one(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    sqlx::migrate!()
        .undo(&pool, UNIT_VERSION - 1)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO weighing.discount_aliases
           (id, company_id, scale_id, external_id, name, normalized_name, moisture, created_at)
         VALUES ($1, $2, $3, '1', 'Umidade', 'umidade', true, now())",
    )
    .bind(Uuid::now_v7())
    .bind(pg.company_id())
    .bind(pg.world.scale.id())
    .execute(&pool)
    .await
    .unwrap();

    crate::migrate(&pool).await.unwrap();

    let units: Vec<Option<String>> =
        sqlx::query_scalar("SELECT unit FROM weighing.discount_aliases")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(units, [None]);
    let too_long = sqlx::query("UPDATE weighing.discount_aliases SET unit = '12345678901'")
        .execute(&pool)
        .await;
    assert!(matches!(
        too_long,
        Err(sqlx::Error::Database(error)) if error.constraint() == Some("discount_aliases_unit_check")
    ));
    sqlx::query("UPDATE weighing.discount_aliases SET unit = '%'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        sqlx::migrate!()
            .undo(&pool, UNIT_VERSION - 1)
            .await
            .is_err()
    );
    sqlx::query("UPDATE weighing.discount_aliases SET unit = NULL")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::migrate!()
        .undo(&pool, UNIT_VERSION - 1)
        .await
        .unwrap();
    let columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing' AND table_name = 'discount_aliases' AND column_name = 'unit'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(columns, 0);
}
