use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::{InboxEntry, TicketStockRequested};
use shared_kernel::export::ExportEntry;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::participant_alias_repository::{
    ParticipantAliasFilter, ParticipantAliasRepository,
};
use crate::application::repositories::traits::product_alias_repository::{
    ProductAliasFilter, ProductAliasRepository,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    ApprovalFilter, ManualChoices, OriginFilter, PartnerFilter, TicketFilter, TicketRepository,
    TicketSearch,
};
use crate::application::usecases::fixtures::{World, integration, member, owner, system};
use crate::application::usecases::ticket::check_duplicates::{
    CheckManualDuplicatesRequest, CheckManualDuplicatesUseCase,
};
use crate::application::usecases::ticket::decide_manual::{
    DecideManualTicketRequest, DecideManualTicketUseCase, ManualTicketDecision,
};
use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
use crate::application::usecases::ticket::list::{ListTicketsRequest, ListTicketsUseCase};
use crate::application::usecases::ticket::register::{
    RegisterTicketRequest, RegisterTicketUseCase,
};
use crate::application::usecases::ticket::register_manual::{
    RegisterManualTicketRequest, RegisterManualTicketUseCase,
};
use crate::application::usecases::ticket::report_presence::{
    ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::application::usecases::ticket::repost_surplus::{
    RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase,
};
use crate::enterprise::entities::scale::{Scale, ScaleKind};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::manual_ticket::ManualApproval;
use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::period::Period;
use crate::enterprise::value_objects::scale_review::ScaleReview;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::export_company;
use crate::infra::database::participant_alias_repository::PgParticipantAliasRepository;
use crate::infra::database::product_alias_repository::PgProductAliasRepository;
use crate::infra::database::queries::{
    count_manual_tickets_awaiting_approval, find_inbound_totals, find_refused_own_stock_exits,
    find_service_tickets, find_tickets, find_weighed_by_month,
};
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::testing::{PgWorld, action, migrate, published};

const MANUAL_VERSION: i64 = 20261216120000;
const WEIGHED_AT: &str = "2026-10-13T09:20:00-03:00";

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn another(pool: &PgPool) -> PgWorld {
    PgWorld {
        pool: pool.clone(),
        world: World::new(),
        closed_months: crate::infra::database::testing::open_months(),
        supplies: crate::infra::database::testing::no_supplies(),
    }
}

pub(super) fn manual(pg: &PgWorld) -> RegisterManualTicketRequest {
    RegisterManualTicketRequest {
        retry: None,
        direction: "inbound".to_string(),
        product_id: pg.world.soybean,
        partners: vec![
            (PartnerType::Producer, pg.world.magno),
            (PartnerType::Carrier, pg.world.joao),
        ],
        own_stock: false,
        gross_weight_kg: 45_000,
        tare_weight_kg: 15_000,
        discounts: Vec::new(),
        first_weighing_at: None,
        second_weighing_at: at(WEIGHED_AT),
        tractor_plate: Some("abc-1d23".to_string()),
        trailer_plates: vec!["DEF2G34".to_string()],
        harvest_id: None,
        reason: Some("paper_ticket".to_string()),
        reason_text: None,
        source_document: Some("NF 000.123/A".to_string()),
        weight_confirmed: false,
    }
}

fn skipped(pg: &PgWorld) -> RegisterManualTicketRequest {
    RegisterManualTicketRequest {
        gross_weight_kg: 15_000,
        ..manual(pg)
    }
}

fn usecase(pg: &PgWorld) -> RegisterManualTicketUseCase {
    RegisterManualTicketUseCase::new(pg.tickets(), pg.sources())
}

fn creator(pg: &PgWorld) -> Actor {
    member(pg.company_id(), &["manual_ticket:create"])
}

/// A ticket typed before the approval existed: it went to the stock at once.
pub(super) async fn create(pg: &PgWorld, request: RegisterManualTicketRequest) -> Ticket {
    usecase(pg)
        .before_the_approval()
        .handle(&creator(pg), request)
        .await
        .unwrap()
        .data
}

/// A ticket as a person types it now, as the database keeps it.
pub(super) async fn create_waiting(pg: &PgWorld, request: RegisterManualTicketRequest) -> Ticket {
    let ticket = usecase(pg)
        .handle(&creator(pg), request)
        .await
        .unwrap()
        .data;
    pg.stored(ticket.id()).await
}

async fn manual_scale(pg: &PgWorld) -> Scale {
    PgScaleRepository::new(pg.pool.clone())
        .manual(pg.company_id())
        .await
        .unwrap()
        .unwrap()
}

async fn rows(pool: &PgPool, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

fn constraint(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> String {
    match result {
        Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
        Err(other) => panic!("expected a constraint, got {other:?}"),
        Ok(_) => "accepted".to_string(),
    }
}

async fn manual_objects(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM information_schema.tables
            WHERE table_schema = 'weighing'
              AND table_name IN ('manual_tickets', 'manual_ticket_counters')),
           (SELECT count(*) FROM information_schema.columns
            WHERE table_schema = 'weighing' AND table_name = 'scales' AND column_name = 'kind'),
           (SELECT count(*) FROM pg_indexes
            WHERE schemaname = 'weighing' AND indexname = 'scales_manual_key')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

const SNAPSHOT: [&str; 10] = [
    "SELECT (to_jsonb(s) - 'kind' - 'open_tickets_reported_at')::text FROM weighing.scales s ORDER BY id",
    "SELECT (to_jsonb(t) - 'removal_reason' - 'removed_by_user_id' - ARRAY['warns_single_discount',
                           'single_discount_approved_at', 'single_discount_approved_by_user_id',
                           'single_discount_reason', 'warns_heavy_weight', 'weight_checked_at',
                           'weight_checked_by_user_id', 'weight_checked_kg',
                           'warns_no_discount'])::text
     FROM weighing.tickets t ORDER BY id",
    "SELECT to_jsonb(r)::text FROM weighing.ticket_products r ORDER BY ticket_id",
    "SELECT to_jsonb(r)::text FROM weighing.ticket_participants r ORDER BY ticket_id, partner_type",
    "SELECT to_jsonb(r)::text FROM weighing.ticket_discounts r ORDER BY ticket_id, alias_id",
    "SELECT (to_jsonb(r) - 'not_posted_at' - 'not_posted_by_user_id' - 'not_posted_reason'
             - 'covered_by' - 'covered_by_id' - 'covered_quantity_grams'
             - 'posted_anyway_for' - 'ever_posted' - 'stock_rejection_title_id' - 'without_harvest' - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text
     FROM weighing.ticket_stock r ORDER BY ticket_id",
    "SELECT to_jsonb(r)::text FROM weighing.ticket_corrections r ORDER BY ticket_id",
    "SELECT to_jsonb(a)::text FROM weighing.participant_aliases a ORDER BY id",
    "SELECT to_jsonb(a)::text FROM weighing.product_aliases a ORDER BY id",
    "SELECT (to_jsonb(a) - 'impurity')::text FROM weighing.discount_aliases a ORDER BY id",
];

async fn snapshot(pool: &PgPool) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    for sql in SNAPSHOT {
        all.push(rows(pool, sql).await);
    }
    all
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_additive_and_leaves_every_existing_row_as_it_was(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;
    sqlx::migrate!()
        .undo(&pool, MANUAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(manual_objects(&pool).await, (0, 0, 0));
    sqlx::query(
        "INSERT INTO weighing.ticket_corrections (ticket_id, corrected_at, user_id, reason, fields)
         VALUES ($1, now(), $2, 'Placa digitada errada', ARRAY['tractor_plate'])",
    )
    .bind(ticket.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let before = snapshot(&pool).await;
    assert!(before.iter().take(3).all(|table| !table.is_empty()));

    crate::migrate(&pool).await.unwrap();

    assert_eq!(manual_objects(&pool).await, (2, 1, 1));
    assert_eq!(snapshot(&pool).await, before);
    let kinds = rows(&pool, "SELECT kind FROM weighing.scales").await;
    assert_eq!(kinds, ["scale"]);
    assert_eq!(pg.stored(ticket.id()).await.origin().as_str(), "scale");

    sqlx::migrate!()
        .undo(&pool, MANUAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(manual_objects(&pool).await, (0, 0, 0));
    assert_eq!(snapshot(&pool).await, before);
}

async fn insert_scale(pool: &PgPool, company_id: Uuid, name: &str, kind: &str) -> String {
    constraint(
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at, kind)
             VALUES ($1, $2, $3, $4, now(), $5)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(name)
        .bind(Uuid::now_v7())
        .bind(kind)
        .execute(pool)
        .await,
    )
}

#[sqlx::test(migrations = false)]
async fn a_company_has_at_most_one_manual_scale_and_no_other_kind(pool: PgPool) {
    migrate(&pool).await;
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());

    assert_eq!(insert_scale(&pool, first, "", "manual").await, "accepted");
    assert_eq!(
        insert_scale(&pool, first, " ", "manual").await,
        "scales_manual_key"
    );
    assert_eq!(insert_scale(&pool, second, "", "manual").await, "accepted");
    assert_eq!(
        insert_scale(&pool, first, "Balança", "other").await,
        "scales_kind_check"
    );
}

#[sqlx::test(migrations = false)]
async fn the_manual_tickets_table_refuses_rows_out_of_shape(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    create(&pg, skipped(&pg)).await;
    let other = create(&pg, skipped(&pg)).await;
    sqlx::query("DELETE FROM weighing.manual_tickets WHERE ticket_id = $1")
        .bind(other.id())
        .execute(&pool)
        .await
        .unwrap();
    let insert = |number: i64,
                  reason: &'static str,
                  text: Option<String>,
                  document: Option<String>,
                  key: Option<&'static str>| {
        let pool = pool.clone();
        let company = pg.company_id();
        let id = other.id();
        async move {
            constraint(
                sqlx::query(
                    "INSERT INTO weighing.manual_tickets
                       (ticket_id, company_id, number, reason, reason_text, source_document,
                        source_document_key, created_by_user_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(id)
                .bind(company)
                .bind(number)
                .bind(reason)
                .bind(text)
                .bind(document)
                .bind(key)
                .bind(Uuid::now_v7())
                .execute(&pool)
                .await,
            )
        }
    };

    assert_eq!(
        insert(1, "paper_ticket", None, None, None).await,
        "manual_tickets_number_key"
    );
    assert_eq!(
        insert(9, "other", None, None, None).await,
        "manual_tickets_reason_text_check"
    );
    assert_eq!(
        insert(9, "paper_ticket", Some("Papel antigo".into()), None, None).await,
        "manual_tickets_reason_text_check"
    );
    assert_eq!(
        insert(9, "other", Some("a".repeat(10_001)), None, None).await,
        "manual_tickets_reason_text_length_check"
    );
    assert_eq!(
        insert(9, "paper_ticket", None, Some("12".into()), None).await,
        "manual_tickets_source_document_check"
    );
    assert_eq!(
        insert(9, "paper_ticket", None, Some("--".into()), Some("")).await,
        "manual_tickets_source_document_key_check"
    );
    assert_eq!(
        insert(9, "paper_ticket", None, Some("1".repeat(201)), Some("1")).await,
        "manual_tickets_source_document_length_check"
    );
    assert_eq!(
        insert(9, "broken", None, None, None).await,
        "manual_tickets_reason_check"
    );
    assert_eq!(
        insert(
            9,
            "other",
            Some("a".repeat(200)),
            Some("1".repeat(200)),
            Some("1")
        )
        .await,
        "accepted"
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_file_refuses_while_a_manual_scale_exists_and_is_clean_without_one(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    create(&pg, manual(&pg)).await;

    assert!(
        sqlx::migrate!()
            .undo(&pool, MANUAL_VERSION - 1)
            .await
            .is_err()
    );
    assert_eq!(manual_objects(&pool).await, (2, 1, 1));

    for statement in [
        "DELETE FROM weighing.tickets",
        "DELETE FROM weighing.scales WHERE kind = 'manual'",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    assert!(
        sqlx::migrate!()
            .undo(&pool, MANUAL_VERSION - 1)
            .await
            .is_err()
    );
    for statement in ["DELETE FROM weighing.manual_ticket_counters"] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    sqlx::migrate!()
        .undo(&pool, MANUAL_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(manual_objects(&pool).await, (0, 0, 0));
    crate::migrate(&pool).await.unwrap();
    assert_eq!(manual_objects(&pool).await, (2, 1, 1));
}

#[sqlx::test(migrations = false)]
async fn twenty_creates_at_once_take_numbers_1_to_20_on_one_manual_scale(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let usecase = Arc::new(usecase(&pg));
    let actor = creator(&pg);
    let mut running = Vec::new();
    for _ in 0..20 {
        let (usecase, actor, request) = (usecase.clone(), actor.clone(), skipped(&pg));
        running.push(tokio::spawn(async move {
            usecase.handle(&actor, request).await.unwrap().data
        }));
    }
    let mut numbers = Vec::new();
    for task in running {
        let ticket = task.await.unwrap();
        let number = ticket.manual().unwrap().number;
        assert_eq!(ticket.scale_code(), format!("M-{number}"));
        numbers.push(number);
    }
    numbers.sort();

    assert_eq!(numbers, (1..=20).collect::<Vec<_>>());
    let manual_scales: i64 =
        sqlx::query_scalar("SELECT count(*) FROM weighing.scales WHERE kind = 'manual'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(manual_scales, 1);
}

#[sqlx::test(migrations = false)]
async fn companies_number_apart_a_failure_leaves_no_gap_and_a_deleted_number_never_returns(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let other = another(&pool);
    for _ in 0..3 {
        create(&pg, skipped(&pg)).await;
    }
    assert_eq!(create(&other, skipped(&other)).await.scale_code(), "M-1");

    let failed = pg
        .tickets()
        .register_manual(
            &ManualChoices {
                company_id: pg.company_id(),
                user_id: Uuid::now_v7(),
                product_id: Some(pg.world.soybean),
                partners: vec![(PartnerType::Producer, pg.world.magno)],
                own_stock: false,
                discounts: Vec::new(),
            },
            None,
            &|_slot| {
                Err(DomainError::Invalid {
                    field: "test",
                    message: "falha".to_string(),
                })
            },
        )
        .await;
    assert!(failed.is_err());
    let third = pg
        .tickets()
        .list(
            pg.company_id(),
            &TicketFilter {
                scale_code: Some("M-3".to_string()),
                ..Default::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .items
        .remove(0);
    sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
        .bind(third.id())
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(create(&pg, skipped(&pg)).await.scale_code(), "M-4");
    assert_eq!(create(&pg, skipped(&pg)).await.scale_code(), "M-5");
}

#[sqlx::test(migrations = false)]
async fn the_manual_scale_is_never_found_through_the_scale_flows(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    let scales = PgScaleRepository::new(pool.clone());
    let hidden = manual_scale(&pg).await;
    assert_eq!(hidden.kind(), ScaleKind::Manual);
    assert_eq!(hidden.name(), "");

    let page = scales
        .list(pg.company_id(), &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert!(page.items.iter().all(|scale| scale.id() != hidden.id()));
    let company = pg.company_id();
    assert!(
        scales
            .find_by_id(company, hidden.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        scales
            .find_any(company, hidden.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        scales
            .find_many(company, &[hidden.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!scales.has_tickets(company, hidden.id()).await.unwrap());
    assert!(
        scales
            .last_tickets(company, &[hidden.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        scales
            .auto_reversal_volumes(company, &[hidden.id()], Utc::now())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(scales.save(&hidden, &action(hidden.id())).await.is_err());
    assert!(
        scales
            .set_auto_reversal(&hidden, &action(hidden.id()))
            .await
            .is_err()
    );
    assert!(scales.purge(&hidden, &action(hidden.id())).await.is_err());

    let import = RegisterTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(company),
            RegisterTicketRequest {
                scale_id: hidden.id(),
                external_id: "M-1".to_string(),
                scale_code: "M-1".to_string(),
                ..pg.request()
            },
        )
        .await;
    assert!(matches!(import, Err(UseCaseError::NotFound("scale"))));
    let presence = ReportScalePresenceUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &integration(company, &["ticket:create"]),
            ReportScalePresenceRequest {
                scale_id: hidden.id(),
                external_id: "M-1".to_string(),
                present: Some(false),
                observed_at: Some(Utc::now().to_rfc3339()),
                removed_at_scale_at: None,
                backlog: false,
                source: None,
            },
        )
        .await;
    assert!(matches!(presence, Err(UseCaseError::NotFound(_))));

    let same_code = pg
        .import(RegisterTicketRequest {
            external_id: "M-1".to_string(),
            scale_code: "M-1".to_string(),
            ..pg.request()
        })
        .await;
    assert_ne!(same_code.id(), ticket.id());
    assert_eq!(pg.stored(ticket.id()).await, ticket);

    let counts = PgCompanyDataRepository::new(pool.clone())
        .count(company)
        .await
        .unwrap();
    assert_eq!(counts.scales, 1);
}

#[sqlx::test(migrations = false)]
async fn manual_aliases_stay_out_of_the_alias_routes_but_the_ticket_reads_them(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let ticket = create(&pg, manual(&pg)).await;
    let participants = PgParticipantAliasRepository::new(pool.clone());
    let products = PgProductAliasRepository::new(pool.clone());
    let manual_producer = ticket
        .participant(PartnerType::Producer)
        .unwrap()
        .alias_id();
    let manual_product = ticket.product().unwrap().alias_id();
    let page = PageRequest::new(None, None).unwrap();
    let company = pg.company_id();

    let listed = participants
        .list(company, &ParticipantAliasFilter::default(), &page)
        .await
        .unwrap();
    assert!(
        listed
            .items
            .iter()
            .all(|alias| alias.scale_id() == pg.world.scale.id())
    );
    assert_eq!(listed.total, listed.items.len() as i64);
    let listed = products
        .list(company, &ProductAliasFilter::default(), &page)
        .await
        .unwrap();
    assert_eq!(listed.total, 1);
    assert!(
        participants
            .find_scale_alias(company, manual_producer)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        products
            .find_scale_alias(company, manual_product)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        participants
            .find_by_id(company, manual_producer)
            .await
            .unwrap()
            .is_some()
    );

    let shown = GetTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(&owner(company), GetTicketRequest { id: ticket.id() })
        .await
        .unwrap();
    let links = shown.labels.aliases().links(&shown.data);
    assert_eq!(links.product_id, Some(pg.world.soybean));
    assert_eq!(links.producer.partner_id(), Some(pg.world.magno));
    assert!(shown.labels.scale(ticket.scale_id()).is_none());
    assert_eq!(
        shown
            .labels
            .user_name(ticket.manual().unwrap().created_by_user_id),
        None
    );
}

#[sqlx::test(migrations = false)]
async fn the_hourly_awaiting_alert_ignores_a_manual_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'awaiting_links' WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&pool)
    .await
    .unwrap();

    let due = pg
        .tickets()
        .awaiting_alerts(Utc::now() + chrono::Duration::hours(1))
        .await
        .unwrap();

    assert!(due.iter().all(|scale| scale.scale_id != ticket.scale_id()));
}

#[sqlx::test(migrations = false)]
async fn every_manual_ticket_has_its_row_and_no_scale_ticket_has_one(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    create(&pg, manual(&pg)).await;
    create(&pg, skipped(&pg)).await;

    let (without, foreign): (i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM weighing.tickets t
            JOIN weighing.scales s ON s.id = t.scale_id AND s.kind = 'manual'
            WHERE NOT EXISTS (SELECT 1 FROM weighing.manual_tickets m WHERE m.ticket_id = t.id)),
           (SELECT count(*) FROM weighing.manual_tickets m
            JOIN weighing.tickets t ON t.id = m.ticket_id
            JOIN weighing.scales s ON s.id = t.scale_id AND s.kind = 'scale')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!((without, foreign), (0, 0));
}

#[sqlx::test(migrations = false)]
async fn the_public_readers_return_a_manual_ticket_as_a_scale_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    let company = pg.company_id();

    let summary = find_tickets(&pool, company, &[ticket.id()]).await.unwrap();
    assert_eq!(summary[0].scale_code, "M-1");
    assert_eq!(summary[0].carrier_id, Some(pg.world.joao));
    assert_eq!(summary[0].tractor_plate.as_deref(), Some("ABC1D23"));

    let service = find_service_tickets(&pool, company, &[ticket.id()])
        .await
        .unwrap();
    assert_eq!(service[0].owner_id, Some(pg.world.magno));
    assert_eq!(service[0].product_id, Some(pg.world.soybean));

    let day = NaiveDate::from_ymd_opt(2026, 10, 13).unwrap();
    let totals = find_inbound_totals(&pool, company, day, day).await.unwrap();
    assert_eq!(totals[0].product_id, pg.world.soybean);
    assert_eq!(totals[0].final_kg, 30_000);
}

#[sqlx::test(migrations = false)]
async fn an_own_stock_exit_refused_for_lack_of_stock_is_part_of_the_surplus_and_reposted(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(
        &pg,
        RegisterManualTicketRequest {
            direction: "outbound".to_string(),
            partners: vec![(PartnerType::Customer, pg.world.joao)],
            own_stock: true,
            ..manual(&pg)
        },
    )
    .await;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&pool)
    .await
    .unwrap();
    let find = || {
        find_refused_own_stock_exits(
            &pool,
            pg.company_id(),
            std::slice::from_ref(&pg.world.soybean),
            pg.world.harvest,
            at("2026-10-01T00:00:00-03:00"),
            at("2026-10-31T00:00:00-03:00"),
        )
    };
    let without_harvest = async |chosen: bool| {
        sqlx::query("UPDATE weighing.ticket_stock SET without_harvest = $2 WHERE ticket_id = $1")
            .bind(ticket.id())
            .bind(chosen)
            .execute(&pool)
            .await
            .unwrap();
    };

    without_harvest(true).await;
    assert!(find().await.unwrap().is_empty());
    without_harvest(false).await;
    let refused = find().await.unwrap();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].id, ticket.id());
    assert_eq!(refused[0].customer_id, Some(pg.world.joao));

    let reposted = RepostSurplusTicketsUseCase::new(pg.tickets(), pg.sources().aliases)
        .handle(
            &system(pg.company_id()),
            RepostSurplusTicketsRequest {
                harvest_id: pg.world.harvest,
                ticket_ids: vec![ticket.id()],
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "weighing.test",
                },
            },
        )
        .await
        .unwrap();
    assert_eq!(reposted.data.len(), 1);
    assert_eq!(
        pg.stored(ticket.id()).await.stock().status(),
        StockStatus::Requested
    );
}

async fn listed(pg: &PgWorld, request: ListTicketsRequest) -> Vec<String> {
    let mut codes: Vec<String> = ListTicketsUseCase::new(pg.tickets(), pg.sources())
        .handle(&member(pg.company_id(), &["ticket:read"]), request)
        .await
        .unwrap()
        .data
        .iter()
        .map(|ticket| ticket.scale_code().to_string())
        .collect();
    codes.sort();
    codes
}

fn origin(value: &str) -> ListTicketsRequest {
    ListTicketsRequest {
        origin: Some(value.to_string()),
        ..Default::default()
    }
}

fn search(text: &str) -> ListTicketsRequest {
    ListTicketsRequest {
        search: Some(text.to_string()),
        ..Default::default()
    }
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_by_origin_and_finds_a_manual_ticket_by_every_search(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    assert_eq!(listed(&pg, origin("scale")).await, ["48213"]);
    assert!(listed(&pg, origin("manual")).await.is_empty());
    create(&pg, manual(&pg)).await;
    let hidden = manual_scale(&pg).await;

    let cases: Vec<(ListTicketsRequest, Vec<&str>)> = vec![
        (origin("manual"), vec!["M-1"]),
        (origin("scale"), vec!["48213"]),
        (ListTicketsRequest::default(), vec!["48213", "M-1"]),
        (
            ListTicketsRequest {
                scale_id: Some(hidden.id()),
                ..Default::default()
            },
            vec![],
        ),
        (
            ListTicketsRequest {
                scale_id: Some(pg.world.scale.id()),
                ..Default::default()
            },
            vec!["48213"],
        ),
        (
            ListTicketsRequest {
                product_id: Some(pg.world.soybean),
                ..Default::default()
            },
            vec!["M-1"],
        ),
        (
            ListTicketsRequest {
                partner_id: Some(pg.world.magno),
                partner_type: Some("producer".to_string()),
                ..Default::default()
            },
            vec!["M-1"],
        ),
        (
            ListTicketsRequest {
                from: Some(at("2026-10-13T09:00:00-03:00")),
                to: Some(at("2026-10-13T10:00:00-03:00")),
                ..Default::default()
            },
            vec!["M-1"],
        ),
        (search("M-1"), vec!["M-1"]),
        (search("nf-000123a"), vec!["M-1"]),
        (search("antonio"), vec!["M-1"]),
        (search("Soja"), vec!["48213", "M-1"]),
        (
            ListTicketsRequest {
                search: Some("1".to_string()),
                origin: Some("manual".to_string()),
                ..Default::default()
            },
            vec!["M-1"],
        ),
    ];
    for (request, expected) in cases {
        assert_eq!(listed(&pg, request).await, expected);
    }
    assert!(matches!(
        ListTicketsUseCase::new(pg.tickets(), pg.sources())
            .handle(&owner(pg.company_id()), origin("paper"))
            .await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "origin",
            ..
        }))
    ));
}

async fn listed_and_counted(pg: &PgWorld, filter: &TicketFilter) -> (Vec<String>, i64) {
    let page = pg
        .tickets()
        .list(
            pg.company_id(),
            filter,
            &PageRequest::new(None, Some(50)).unwrap(),
        )
        .await
        .unwrap();
    let mut codes: Vec<String> = page
        .items
        .iter()
        .map(|ticket| ticket.scale_code().to_string())
        .collect();
    codes.sort();
    (codes, page.total)
}

#[sqlx::test(migrations = false)]
async fn each_filter_reaches_its_own_condition_in_the_list_and_in_the_count(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let mut scale_tickets = Vec::new();
    for number in 1..=5 {
        let mut request = pg.request();
        request.external_id = format!("900{number}");
        request.scale_code = format!("S-{number}");
        request.third_party = number == 1;
        if number == 2 {
            request.participants[0].external_id = "16".to_string();
            request.participants[0].name = "Quirino Xavante".to_string();
        }
        if number == 3 {
            request.participants[0].external_id = "17".to_string();
            request.participants[0].name = "João Antônio".to_string();
        }
        if number == 4 {
            request.tractor_plate = Some("QWE4R56".to_string());
        }
        scale_tickets.push(pg.import(request).await);
    }
    create(&pg, manual(&pg)).await;
    create(
        &pg,
        RegisterManualTicketRequest {
            partners: vec![(PartnerType::Producer, pg.world.joao)],
            source_document: Some("NF 777".to_string()),
            ..manual(&pg)
        },
    )
    .await;
    sqlx::query(
        "INSERT INTO weighing.ticket_corrections (ticket_id, corrected_at, user_id, reason, fields)
         VALUES ($1, now(), $2, 'Placa digitada errada', ARRAY['tractor_plate'])",
    )
    .bind(scale_tickets[1].id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'posted', stock_movement_id = $2, negative_balance_grams = -1
         WHERE ticket_id = $1",
    )
    .bind(scale_tickets[2].id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, outcome, detected_at, kept_at, kept_by_user_id, created_at)
         VALUES (gen_random_uuid(), $1, 'in_review', 'pending', now(), NULL, NULL, now()),
                (gen_random_uuid(), $2, 'kept', 'kept', now(), now(), gen_random_uuid(), now())",
    )
    .bind(scale_tickets[3].id())
    .bind(scale_tickets[4].id())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = 'period_closed'
         WHERE ticket_id = $1",
    )
    .bind(scale_tickets[0].id())
    .execute(&pool)
    .await
    .unwrap();

    let any = TicketFilter::default;
    let nothing = || TicketSearch::new("zzz");
    let searching = |search: TicketSearch| TicketFilter {
        search: Some(search),
        ..TicketFilter::default()
    };

    let cases: Vec<(TicketFilter, Vec<&str>)> = vec![
        (
            TicketFilter {
                scale_id: Some(pg.world.scale.id()),
                ..any()
            },
            vec!["S-1", "S-2", "S-3", "S-4", "S-5"],
        ),
        (
            TicketFilter {
                period: Period::new(
                    Some(at("2026-10-13T09:00:00-03:00")),
                    Some(at("2026-10-13T10:00:00-03:00")),
                )
                .unwrap(),
                ..any()
            },
            vec!["M-1", "M-2"],
        ),
        (
            TicketFilter {
                scale_code: Some("S-1".to_string()),
                ..any()
            },
            vec!["S-1"],
        ),
        (
            TicketFilter {
                direction: Some(scale_tickets[0].direction()),
                ..any()
            },
            vec!["M-1", "M-2", "S-1", "S-2", "S-3", "S-4", "S-5"],
        ),
        (
            TicketFilter {
                third_party: Some(true),
                ..any()
            },
            vec!["S-1"],
        ),
        (
            TicketFilter {
                corrected: Some(true),
                ..any()
            },
            vec!["S-2"],
        ),
        (
            TicketFilter {
                stock_status: Some(StockStatus::Posted),
                ..any()
            },
            vec!["S-3"],
        ),
        (
            TicketFilter {
                product_alias_id: Some(scale_tickets[0].product().unwrap().alias_id()),
                ..any()
            },
            vec!["S-1", "S-2", "S-3", "S-4", "S-5"],
        ),
        (
            TicketFilter {
                participant_alias_id: Some(
                    scale_tickets[1]
                        .participant(PartnerType::Producer)
                        .unwrap()
                        .alias_id(),
                ),
                ..any()
            },
            vec!["S-2"],
        ),
        (
            TicketFilter {
                product_id: Some(pg.world.soybean),
                ..any()
            },
            vec!["M-1", "M-2"],
        ),
        (
            TicketFilter {
                partner: Some(PartnerFilter {
                    partner_id: pg.world.joao,
                    partner_type: Some(PartnerType::Producer),
                }),
                ..any()
            },
            vec!["M-2"],
        ),
        (
            TicketFilter {
                negative_balance: Some(true),
                ..any()
            },
            vec!["S-3"],
        ),
        (
            TicketFilter {
                awaiting_month: Some(true),
                ..any()
            },
            vec!["S-1"],
        ),
        (
            TicketFilter {
                awaiting_month: Some(false),
                ..any()
            },
            vec!["M-1", "M-2", "S-2", "S-3", "S-4", "S-5"],
        ),
        (
            TicketFilter {
                removed_at_scale: Some(true),
                ..any()
            },
            vec!["S-4", "S-5"],
        ),
        (
            TicketFilter {
                scale_review: Some(ScaleReview::Removal),
                ..any()
            },
            vec!["S-4"],
        ),
        (
            TicketFilter {
                scale_kept: Some(true),
                ..any()
            },
            vec!["S-5"],
        ),
        (
            TicketFilter {
                scale_redo_target: Some(true),
                ..any()
            },
            vec!["S-1", "S-2", "S-3", "S-5"],
        ),
        (
            TicketFilter {
                origin: Some(OriginFilter::Manual),
                ..any()
            },
            vec!["M-1", "M-2"],
        ),
        (
            searching(TicketSearch {
                text: "S-5".to_string(),
                ..nothing()
            }),
            vec!["S-5"],
        ),
        (
            searching(TicketSearch {
                plate: Some("QWE4R56".to_string()),
                ..nothing()
            }),
            vec!["S-4"],
        ),
        (
            searching(TicketSearch {
                name: Some(NormalizedName::new("joao antonio")),
                ..nothing()
            }),
            vec!["S-3"],
        ),
        (
            searching(TicketSearch {
                document_key: Some("000123".to_string()),
                ..nothing()
            }),
            vec!["M-1"],
        ),
        (
            searching(TicketSearch {
                manual_number: Some(2),
                ..nothing()
            }),
            vec!["M-2"],
        ),
        (
            searching(TicketSearch {
                product_ids: vec![pg.world.soybean],
                ..nothing()
            }),
            vec!["M-1", "M-2"],
        ),
        (
            searching(TicketSearch {
                partner_ids: vec![pg.world.magno],
                ..nothing()
            }),
            vec!["M-1"],
        ),
    ];
    for (filter, expected) in cases {
        let (codes, total) = listed_and_counted(&pg, &filter).await;
        assert_eq!(codes, expected, "{filter:?}");
        assert_eq!(total, expected.len() as i64, "{filter:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_duplicate_check_matches_scale_and_manual_tickets_of_the_brasilia_day(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let scale_ticket = pg
        .import(RegisterTicketRequest {
            first_weighing_at: at("2026-10-13T23:20:00-03:00"),
            second_weighing_at: at("2026-10-13T23:30:00-03:00"),
            ..pg.request()
        })
        .await;
    let manual_ticket = create(&pg, manual(&pg)).await;
    create(
        &pg,
        RegisterManualTicketRequest {
            second_weighing_at: at("2026-10-14T00:30:00-03:00"),
            ..manual(&pg)
        },
    )
    .await;
    let check = |actor: Actor| {
        let usecase = CheckManualDuplicatesUseCase::new(pg.tickets());
        async move {
            usecase
                .handle(
                    &actor,
                    CheckManualDuplicatesRequest {
                        tractor_plate: Some("abc 1d-23".to_string()),
                        direction: "inbound".to_string(),
                        second_weighing_at: at("2026-10-13T15:00:00-03:00"),
                    },
                )
                .await
                .unwrap()
                .data
        }
    };

    let found = check(owner(pg.company_id())).await;
    assert_eq!(found.count, 2);
    let matches = found.matches.unwrap();
    assert_eq!(
        matches.iter().map(|found| found.id).collect::<Vec<_>>(),
        [manual_ticket.id(), scale_ticket.id()]
    );
    assert!(matches[0].manual && !matches[1].manual);
    assert_eq!(check(owner(Uuid::now_v7())).await.count, 0);
}

fn file(entries: &[ExportEntry], path: &str) -> String {
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_export_carries_the_origin_and_keeps_the_manual_scale_out_of_the_scales(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let ticket = create(
        &pg,
        RegisterManualTicketRequest {
            reason: Some("other".to_string()),
            reason_text: Some("Balança da filial parada".to_string()),
            ..manual(&pg)
        },
    )
    .await;
    let hidden = manual_scale(&pg).await;

    let files = export_company(&pool, pg.company_id()).await.unwrap();

    assert!(!file(&files, "balanca/balancas.csv").contains(&hidden.id().to_string()));
    let tickets = file(&files, "balanca/tickets.csv");
    let lines: Vec<&str> = tickets.lines().collect();
    assert!(lines[0].contains(
        "Origem;Número manual;Motivo do ticket manual;Nº do documento de origem;Lançado por;"
    ));
    let manual_line = lines
        .iter()
        .find(|line| line.contains(&ticket.id().to_string()))
        .unwrap();
    assert!(manual_line.contains(&format!("{};;", ticket.id())));
    assert!(manual_line.ends_with(&format!(
        "Manual;M-1;Outro: Balança da filial parada;NF 000.123/A;{};;;;;;;;;;;;;Não;;;;;",
        ticket.manual().unwrap().created_by_user_id
    )));
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("Balança;;;;;;;;;;;;;;;;;Não;;;;;"))
    );
    let codes = file(&files, "balanca/codigos_da_balanca.csv");
    assert!(codes.contains(";Ticket manual;"));
    assert!(!codes.contains(&hidden.id().to_string()));
}

#[sqlx::test(migrations = false)]
async fn a_company_with_only_manual_tickets_gets_its_files(pool: PgPool) {
    migrate(&pool).await;
    let pg = another(&pool);
    create(&pg, manual(&pg)).await;

    let files = export_company(&pool, pg.company_id()).await.unwrap();

    assert!(
        file(&files, "balanca/tickets.csv")
            .lines()
            .any(|line| line.contains(";Manual;M-1;"))
    );
}

#[sqlx::test(migrations = false)]
async fn another_company_never_reaches_a_manual_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    let hidden = manual_scale(&pg).await;
    let other = another(&pool);
    let stranger = owner(other.company_id());
    let theirs = create(&other, manual(&other)).await;
    assert_eq!(theirs.scale_code(), "M-1");

    assert!(matches!(
        GetTicketUseCase::new(other.tickets(), other.sources())
            .handle(&stranger, GetTicketRequest { id: ticket.id() })
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    let found: Vec<Uuid> = ListTicketsUseCase::new(other.tickets(), other.sources())
        .handle(&stranger, search("000123"))
        .await
        .unwrap()
        .data
        .iter()
        .map(Ticket::id)
        .collect();
    assert_eq!(found, [theirs.id()]);
    assert!(
        listed(
            &other,
            ListTicketsRequest {
                scale_id: Some(hidden.id()),
                ..Default::default()
            }
        )
        .await
        .is_empty()
    );
    assert_ne!(manual_scale(&other).await.id(), hidden.id());
    assert!(
        find_tickets(&pool, other.company_id(), &[ticket.id()])
            .await
            .unwrap()
            .is_empty()
    );
    let producer = ticket
        .participant(PartnerType::Producer)
        .unwrap()
        .alias_id();
    assert!(
        PgParticipantAliasRepository::new(pool.clone())
            .find_by_id(other.company_id(), producer)
            .await
            .unwrap()
            .is_none()
    );
    let files = export_company(&pool, other.company_id()).await.unwrap();
    assert!(!file(&files, "balanca/tickets.csv").contains(&ticket.id().to_string()));
}

#[sqlx::test(migrations = false)]
async fn a_source_document_starting_like_a_formula_is_exported_as_text(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    for document in ["=1+1", "@SOMA"] {
        create(
            &pg,
            RegisterManualTicketRequest {
                source_document: Some(document.to_string()),
                ..skipped(&pg)
            },
        )
        .await;
    }

    let files = export_company(&pool, pg.company_id()).await.unwrap();

    let tickets = file(&files, "balanca/tickets.csv");
    assert!(tickets.lines().any(|line| line.contains(";'=1+1;")));
    assert!(tickets.lines().any(|line| line.contains(";'@SOMA;")));
    assert!(!tickets.lines().any(|line| line.contains(";=1+1;")));
}

#[sqlx::test(migrations = false)]
async fn the_daily_cap_and_the_30_day_average_of_a_scale_ignore_manual_tickets(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let scales = PgScaleRepository::new(pool.clone());
    let now = at("2026-10-20T12:00:00-03:00");
    let before = scales
        .auto_reversal_volumes(pg.company_id(), &[pg.world.scale.id()], now)
        .await
        .unwrap();
    for _ in 0..3 {
        create(&pg, manual(&pg)).await;
    }

    assert_eq!(
        scales
            .auto_reversal_volumes(pg.company_id(), &[pg.world.scale.id()], now)
            .await
            .unwrap(),
        before
    );
    let hidden = manual_scale(&pg).await;
    let mut conn = pool.acquire().await.unwrap();
    let locked = crate::infra::database::ticket_repository::check_cap(
        &mut conn,
        pg.company_id(),
        crate::application::repositories::traits::ticket_repository::ReversalCap {
            scale_id: hidden.id(),
            limit: 100,
            at: Utc::now(),
        },
        None,
    )
    .await;
    assert!(locked.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_redo_target_filter_and_a_persons_pairing_leave_manual_tickets_out(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let old = pg.import(pg.request()).await;
    let target = create(&pg, manual(&pg)).await;

    assert_eq!(
        listed(
            &pg,
            ListTicketsRequest {
                scale_redo_target: Some(true),
                ..Default::default()
            }
        )
        .await,
        ["48213"]
    );
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, reason, reason_set_at, reason_set_by_user_id,
            outcome, created_at)
         VALUES ($1, $2, 'in_review', now(), 'wrong_weight_redone', now(), $3, 'pending', now())",
    )
    .bind(Uuid::now_v7())
    .bind(old.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let old = pg.stored(old.id()).await;

    let paired = crate::application::usecases::ticket::redo::pair_manually(
        &*pg.tickets(),
        &owner(pg.company_id()),
        &old,
        Some(target.id()),
        Uuid::now_v7(),
        Utc::now(),
    )
    .await;
    assert!(matches!(paired, Err(UseCaseError::NotFound("ticket"))));
}

#[sqlx::test(migrations = false)]
async fn the_daily_auto_reversal_summary_ignores_the_manual_scale(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, automatic, reversed_at, outcome, created_at)
         VALUES ($1, $2, 'excluded', $3, true, $3, 'reversed_by_system', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(ticket.id())
    .bind(at("2026-10-14T10:00:00-03:00"))
    .execute(&pool)
    .await
    .unwrap();

    let digests = pg
        .tickets()
        .auto_reversals_between(
            NaiveDate::from_ymd_opt(2026, 10, 14).unwrap(),
            at("2026-10-14T00:00:00-03:00"),
            at("2026-10-15T00:00:00-03:00"),
        )
        .await
        .unwrap();

    assert!(digests.is_empty());
}

#[sqlx::test(migrations = false)]
async fn purges_unlink_manual_aliases_and_the_company_purge_leaves_no_manual_row(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let scale_ticket = pg.import(pg.request()).await;
    pg.link().await;
    let ticket = create(&pg, manual(&pg)).await;
    let inbox = || InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "weighing.test",
    };
    let participants = PgParticipantAliasRepository::new(pool.clone());
    let products = PgProductAliasRepository::new(pool.clone());

    participants
        .unlink_partner(
            pg.company_id(),
            pg.world.magno,
            &action(ticket.id()),
            &inbox(),
        )
        .await
        .unwrap();
    products
        .unlink_product(
            pg.company_id(),
            pg.world.soybean,
            &action(ticket.id()),
            &inbox(),
        )
        .await
        .unwrap();
    let linked: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.participant_aliases WHERE partner_id = $1)
              + (SELECT count(*) FROM weighing.product_aliases WHERE product_id = $2)",
    )
    .bind(pg.world.magno)
    .bind(pg.world.soybean)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(linked, 0);
    let names = rows(
        &pool,
        "SELECT coalesce(name, '') FROM weighing.participant_aliases
         WHERE partner_type = 'producer' ORDER BY name NULLS LAST",
    )
    .await;
    assert_eq!(names, ["Magno", ""]);
    assert_eq!(pg.stored(scale_ticket.id()).await.id(), scale_ticket.id());

    let again = usecase(&pg)
        .handle(&creator(&pg), manual(&pg))
        .await
        .err()
        .unwrap();
    assert!(matches!(
        again,
        UseCaseError::NotFound("product") | UseCaseError::NotFound("partner")
    ));

    PgCompanyDataRepository::new(pool.clone())
        .purge(pg.company_id(), &action(ticket.id()), &inbox())
        .await
        .unwrap();
    let left: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM weighing.manual_tickets WHERE company_id = $1),
                (SELECT count(*) FROM weighing.manual_ticket_counters WHERE company_id = $1),
                (SELECT count(*) FROM weighing.scales WHERE company_id = $1)",
    )
    .bind(pg.company_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn a_manual_ticket_is_corrected_in_the_database_with_registry_ids(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, skipped(&pg)).await;
    let corrector = member(pg.company_id(), &["ticket:update"]);
    let usecase = crate::application::usecases::ticket::update::UpdateTicketUseCase::new(
        pg.tickets(),
        pg.sources(),
    );

    let corrected = usecase
        .handle(
            &corrector,
            crate::application::usecases::ticket::update::UpdateTicketRequest {
                partners: Some(vec![
                    (PartnerType::Producer, Some(pg.world.joao)),
                    (PartnerType::Carrier, None),
                ]),
                source_document: Some(None),
                gross_weight_kg: Some(16_000),
                ..crate::application::usecases::ticket::update::UpdateTicketRequest::new(
                    ticket.id(),
                    "Produtor e peso errados",
                )
            },
        )
        .await
        .unwrap()
        .data;

    let stored = pg.stored(ticket.id()).await;
    assert_eq!(stored.corrections(), corrected.corrections());
    assert!(stored.manual().unwrap().source_document.is_none());
    assert!(stored.participant(PartnerType::Carrier).is_none());
    assert!(stored.waits_for_approval());
    let producer: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.partner_id FROM weighing.ticket_participants p
         JOIN weighing.participant_aliases a ON a.id = p.alias_id
         WHERE p.ticket_id = $1 AND p.partner_type = 'producer' AND p.name IS NULL",
    )
    .bind(ticket.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(producer, Some(pg.world.joao));
    let document: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT source_document, source_document_key FROM weighing.manual_tickets
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(document, (None, None));
}

#[sqlx::test(migrations = false)]
async fn the_discounts_of_manual_tickets_share_one_alias_per_kind_and_count_as_moisture(
    pool: PgPool,
) {
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::value_objects::manual_discount::ManualDiscountKind::{
        Impurity, Moisture,
    };

    let pg = PgWorld::new(pool.clone()).await;
    let request = |discounts| RegisterManualTicketRequest {
        discounts,
        ..manual(&pg)
    };
    let percentages = || vec![(Moisture, Decimal::from(4)), (Impurity, Decimal::ONE)];
    let (first, second) = tokio::join!(
        create(&pg, request(percentages())),
        create(&pg, request(percentages().into_iter().rev().collect()))
    );

    assert_eq!(pg.stored(first.id()).await, first);
    assert_eq!(first.final_weight_grams(), 28_500_000);
    assert_eq!(first.discounts(), second.discounts());
    let aliases = rows(
        &pool,
        "SELECT a.external_id || ':' || a.name || ':' || a.moisture || ':' || a.impurity
         FROM weighing.discount_aliases a
         JOIN weighing.scales s ON s.id = a.scale_id AND s.kind = 'manual'
         ORDER BY 1",
    )
    .await;
    assert_eq!(
        aliases,
        [
            "impurity:Impureza:false:true",
            "moisture:Umidade:true:false"
        ]
    );

    let clean = create(&pg, skipped(&pg)).await;
    let corrected = UpdateTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                gross_weight_kg: Some(16_000),
                manual_discounts: Some(vec![(Moisture, Decimal::from(2))]),
                ..UpdateTicketRequest::new(clean.id(), "Faltou a umidade")
            },
        )
        .await
        .unwrap()
        .data;
    let stored = pg.stored(clean.id()).await;
    assert_eq!(stored.discounts(), corrected.discounts());
    assert_eq!(stored.corrections(), corrected.corrections());
    assert_eq!(stored.final_weight_grams(), 980_000);
}

async fn insert_automatic_reversal(pool: &PgPool, ticket_id: Uuid) {
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, outcome, automatic, detected_at, reversed_at, created_at)
         VALUES ($1, $2, 'excluded', 'reversed_by_system', true, now(), now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(ticket_id)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_daily_summary_ignores_the_automatic_reversals_of_a_manual_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let scale_ticket = pg.import(pg.request()).await;
    let manual_ticket = create(&pg, manual(&pg)).await;
    insert_automatic_reversal(&pool, scale_ticket.id()).await;
    insert_automatic_reversal(&pool, manual_ticket.id()).await;
    let now = Utc::now();
    let day = now
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();

    let digests = pg
        .tickets()
        .auto_reversals_between(
            day,
            now - chrono::Duration::hours(1),
            now + chrono::Duration::hours(1),
        )
        .await
        .unwrap();

    assert_eq!(digests.len(), 1);
    assert_eq!(digests[0].scale_id, pg.world.scale.id());
    assert_eq!(
        digests[0].tickets,
        [(scale_ticket.id(), scale_ticket.scale_code().to_string())]
    );
}

#[sqlx::test(migrations = false)]
async fn the_hourly_alert_lists_a_scale_ticket_waiting_for_links_but_never_a_manual_one(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let waiting = pg.import(pg.request()).await;
    let manual_ticket = create(&pg, manual(&pg)).await;
    sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'awaiting_links'")
        .execute(&pool)
        .await
        .unwrap();

    let due = pg
        .tickets()
        .awaiting_alerts(Utc::now() + chrono::Duration::hours(1))
        .await
        .unwrap();

    let ids: Vec<Uuid> = due
        .iter()
        .flat_map(|scale| scale.ticket_ids.clone())
        .collect();
    assert_eq!(ids, [waiting.id()]);
    assert!(!ids.contains(&manual_ticket.id()));
}

async fn check_duplicates(
    pg: &PgWorld,
    actor: Actor,
    plate: Option<&str>,
    direction: &str,
    at_time: &str,
) -> (i64, Option<Vec<Uuid>>) {
    let found = CheckManualDuplicatesUseCase::new(pg.tickets())
        .handle(
            &actor,
            CheckManualDuplicatesRequest {
                tractor_plate: plate.map(str::to_string),
                direction: direction.to_string(),
                second_weighing_at: at(at_time),
            },
        )
        .await
        .unwrap()
        .data;
    (
        found.count,
        found
            .matches
            .map(|matches| matches.iter().map(|found| found.id).collect()),
    )
}

#[sqlx::test(migrations = false)]
async fn the_duplicate_check_counts_all_but_lists_five_and_skips_removed_and_other_directions(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let mut inbound = Vec::new();
    for minute in 0..7 {
        inbound.push(
            create(
                &pg,
                RegisterManualTicketRequest {
                    second_weighing_at: at(&format!("2026-10-13T08:{:02}:00-03:00", minute * 5)),
                    ..manual(&pg)
                },
            )
            .await
            .id(),
        );
    }
    let removed = create(&pg, manual(&pg)).await;
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();
    create(
        &pg,
        RegisterManualTicketRequest {
            direction: "outbound".to_string(),
            partners: vec![(PartnerType::Customer, pg.world.joao)],
            own_stock: true,
            ..manual(&pg)
        },
    )
    .await;
    create(
        &pg,
        RegisterManualTicketRequest {
            tractor_plate: Some("ZZZ9Z99".to_string()),
            ..manual(&pg)
        },
    )
    .await;

    let (count, matches) = check_duplicates(
        &pg,
        owner(pg.company_id()),
        Some("ABC1D23"),
        "inbound",
        "2026-10-13T20:00:00-03:00",
    )
    .await;

    assert_eq!(count, 7);
    assert_eq!(matches.unwrap(), inbound[..5]);
    let (clerk_count, clerk_matches) = check_duplicates(
        &pg,
        creator(&pg),
        Some("abc-1d23"),
        "inbound",
        "2026-10-13T20:00:00-03:00",
    )
    .await;
    assert_eq!((clerk_count, clerk_matches), (7, None));
    let (without_plate, _) = check_duplicates(
        &pg,
        owner(pg.company_id()),
        None,
        "inbound",
        "2026-10-13T20:00:00-03:00",
    )
    .await;
    assert_eq!(without_plate, 0);
    let (next_day, _) = check_duplicates(
        &pg,
        owner(pg.company_id()),
        Some("ABC1D23"),
        "inbound",
        "2026-10-14T08:00:00-03:00",
    )
    .await;
    assert_eq!(next_day, 0);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_held_by_a_scale_removal_episode_still_counts_as_a_possible_duplicate(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let held = pg.import(pg.request()).await;
    ReportScalePresenceUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &integration(pg.company_id(), &["ticket:create"]),
            ReportScalePresenceRequest {
                scale_id: pg.world.scale.id(),
                external_id: held.external_id().to_string(),
                present: Some(false),
                observed_at: Some(Utc::now().to_rfc3339()),
                removed_at_scale_at: None,
                backlog: false,
                source: None,
            },
        )
        .await
        .unwrap();
    let episodes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_scale_removals WHERE ticket_id = $1",
    )
    .bind(held.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(episodes, 1);

    let (count, matches) = check_duplicates(
        &pg,
        owner(pg.company_id()),
        Some("ABC1D23"),
        "inbound",
        &held.second_weighing_at().to_rfc3339(),
    )
    .await;

    assert_eq!(count, 1);
    assert_eq!(matches.unwrap(), [held.id()]);
}

#[sqlx::test(migrations = false)]
async fn a_search_of_digits_finds_the_manual_number_and_the_filters_work_on_manual_tickets(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let bare = |at_time: &str| RegisterManualTicketRequest {
        tractor_plate: Some("AAA1A11".to_string()),
        trailer_plates: Vec::new(),
        source_document: None,
        second_weighing_at: at(at_time),
        ..manual(&pg)
    };
    create(&pg, bare("2026-10-13T08:00:00-03:00")).await;
    create(&pg, bare("2026-10-13T09:00:00-03:00")).await;
    create(&pg, bare("2026-10-13T10:00:00-03:00")).await;

    assert_eq!(listed(&pg, search("M-2")).await, ["M-2"]);
    assert_eq!(listed(&pg, search("m-3")).await, ["M-3"]);
    assert_eq!(listed(&pg, search("2")).await, ["M-2"]);
    assert_eq!(listed(&pg, search("4")).await, Vec::<String>::new());

    assert_eq!(
        listed(
            &pg,
            ListTicketsRequest {
                negative_balance: Some(false),
                ..Default::default()
            }
        )
        .await,
        ["M-1", "M-2", "M-3"]
    );
    assert_eq!(
        listed(
            &pg,
            ListTicketsRequest {
                stock_status: Some("requested".to_string()),
                direction: Some("inbound".to_string()),
                third_party: Some(false),
                corrected: Some(false),
                ..Default::default()
            }
        )
        .await,
        ["M-1", "M-2", "M-3"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_manual_ticket_is_stored_with_no_third_party_mark_and_no_name_copy(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, manual(&pg)).await;

    let (third_party, last_sent, names): (bool, Option<String>, i64) = sqlx::query_as(
        "SELECT t.third_party, t.last_sent_fingerprint,
                (SELECT count(*) FROM weighing.ticket_participants p
                 WHERE p.ticket_id = t.id AND p.name IS NOT NULL)
              + (SELECT count(*) FROM weighing.ticket_products p
                 WHERE p.ticket_id = t.id AND p.name IS NOT NULL)
              + (SELECT count(*) FROM weighing.participant_aliases a
                 WHERE a.scale_id = t.scale_id AND (a.name IS NOT NULL OR a.normalized_name <> ''))
              + (SELECT count(*) FROM weighing.product_aliases a
                 WHERE a.scale_id = t.scale_id AND (a.name IS NOT NULL OR a.normalized_name <> ''))
         FROM weighing.tickets t WHERE t.id = $1",
    )
    .bind(ticket.id())
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(!third_party);
    assert_eq!(last_sent, None);
    assert_eq!(names, 0);
}

async fn decide(pg: &PgWorld, ticket: &Ticket, decision: ManualTicketDecision) -> Ticket {
    DecideManualTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            DecideManualTicketRequest {
                id: ticket.id(),
                version: ticket.version(),
                decision,
            },
        )
        .await
        .unwrap()
        .data
}

#[sqlx::test(migrations = false)]
async fn a_waiting_ticket_is_stored_counted_listed_and_only_the_approval_asks_for_the_stock(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let waiting = create_waiting(&pg, manual(&pg)).await;
    let refused = create_waiting(&pg, manual(&pg)).await;
    let before_the_rule = create(&pg, manual(&pg)).await;
    assert!(waiting.waits_for_approval());
    assert_eq!(requests(&pool).await, 1);

    let refused = decide(
        &pg,
        &refused,
        ManualTicketDecision::Refuse {
            reason: "Peso não confere".to_string(),
        },
    )
    .await;
    assert_eq!(pg.stored(refused.id()).await, refused);
    assert_eq!(
        refused.manual().unwrap().approval.refusal_reason(),
        Some("Peso não confere")
    );
    assert_eq!(
        pg.stored(before_the_rule.id())
            .await
            .manual()
            .unwrap()
            .approval,
        ManualApproval::NotRequired
    );

    let summary = pg
        .tickets()
        .scale_review_summary(pg.company_id(), &[])
        .await
        .unwrap();
    assert_eq!((summary.awaiting_approval, summary.rejected), (1, 0));
    for (filter, code) in [
        (ApprovalFilter::Waiting, "M-1"),
        (ApprovalFilter::Refused, "M-2"),
        (ApprovalFilter::Clear, "M-3"),
    ] {
        let filter = TicketFilter {
            manual_approval: Some(filter),
            ..TicketFilter::default()
        };
        assert_eq!(
            listed_and_counted(&pg, &filter).await,
            (vec![code.to_string()], 1)
        );
        assert_eq!(listed_and_counted(&another(&pool), &filter).await.1, 0);
    }

    let approved = decide(&pg, &waiting, ManualTicketDecision::Approve).await;
    assert_eq!(pg.stored(waiting.id()).await, approved);
    assert_eq!(approved.stock().status(), StockStatus::Requested);
    assert_eq!(requests(&pool).await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_nobody_approved_is_not_grain_received_or_sent_until_it_is_approved(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let sent = RegisterManualTicketRequest {
        direction: "outbound".to_string(),
        ..manual(&pg)
    };
    create(&pg, manual(&pg)).await;
    let waiting = create_waiting(&pg, manual(&pg)).await;
    let waiting_exit = create_waiting(&pg, sent).await;
    let refused = create_waiting(&pg, manual(&pg)).await;
    let reason = "Peso não confere".to_string();
    decide(&pg, &refused, ManualTicketDecision::Refuse { reason }).await;
    let day = |text: &str| text.parse::<NaiveDate>().unwrap();
    let read = || async {
        let mut conn = pool.acquire().await.unwrap();
        let (company, product) = (pg.company_id(), pg.world.soybean);
        let totals = find_inbound_totals(&pool, company, day("2026-10-13"), day("2026-10-13"))
            .await
            .unwrap();
        let months = find_weighed_by_month(
            &mut conn,
            company,
            product,
            day("2026-10-01"),
            day("2026-11-01"),
        )
        .await
        .unwrap();
        assert_eq!((totals.len(), months.len()), (1, 1));
        (
            totals[0].final_kg,
            months[0].inbound_grams,
            months[0].outbound_grams,
        )
    };

    assert_eq!(read().await, (30_000, 30_000_000, 0));

    decide(&pg, &waiting, ManualTicketDecision::Approve).await;
    decide(&pg, &waiting_exit, ManualTicketDecision::Approve).await;

    assert_eq!(read().await, (60_000, 60_000_000, 30_000_000));
}

#[sqlx::test(migrations = false)]
async fn a_harvest_counts_the_manual_tickets_waiting_for_approval_that_belong_to_it(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let in_harvest = |at_text: &str| RegisterManualTicketRequest {
        harvest_id: Some(pg.world.harvest),
        second_weighing_at: at(at_text),
        ..manual(&pg)
    };
    let by_date = create_waiting(&pg, manual(&pg)).await;
    create_waiting(&pg, in_harvest("2025-02-01T09:00:00-03:00")).await;
    create_waiting(
        &pg,
        RegisterManualTicketRequest {
            second_weighing_at: at("2025-02-01T09:00:00-03:00"),
            ..manual(&pg)
        },
    )
    .await;
    create(&pg, manual(&pg)).await;
    let refused = create_waiting(&pg, manual(&pg)).await;
    let reason = "Peso não confere".to_string();
    decide(&pg, &refused, ManualTicketDecision::Refuse { reason }).await;
    let count = |company: Uuid, product: Uuid, harvest: Uuid| {
        let pool = pool.clone();
        async move {
            count_manual_tickets_awaiting_approval(
                &pool,
                company,
                &[product],
                harvest,
                at("2026-10-01T00:00:00-03:00"),
                at("2026-10-31T23:59:59-03:00"),
            )
            .await
            .unwrap()
        }
    };
    let (company, soybean, harvest) = (pg.company_id(), pg.world.soybean, pg.world.harvest);

    assert_eq!(count(company, soybean, harvest).await, 2);
    assert_eq!(count(company, Uuid::now_v7(), harvest).await, 1);
    assert_eq!(count(company, soybean, Uuid::now_v7()).await, 1);
    assert_eq!(count(Uuid::now_v7(), soybean, harvest).await, 0);

    decide(&pg, &by_date, ManualTicketDecision::Approve).await;
    assert_eq!(count(company, soybean, harvest).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_typed_before_the_rule_is_stored_waiting_once_a_correction_moves_the_stock(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = create(&pg, skipped(&pg)).await;

    crate::application::usecases::ticket::update::UpdateTicketUseCase::new(
        pg.tickets(),
        pg.sources(),
    )
    .handle(
        &member(pg.company_id(), &["ticket:update"]),
        crate::application::usecases::ticket::update::UpdateTicketRequest {
            gross_weight_kg: Some(16_000),
            ..crate::application::usecases::ticket::update::UpdateTicketRequest::new(
                ticket.id(),
                "Peso digitado errado",
            )
        },
    )
    .await
    .unwrap();

    let stored = pg.stored(ticket.id()).await;
    assert_eq!(stored.manual().unwrap().approval, ManualApproval::Waiting);
    assert!(stored.waits_for_approval());
    assert_eq!(requests(&pool).await, 0);
}

async fn requests(pool: &PgPool) -> usize {
    published::<TicketStockRequested>(pool).await.len()
}

#[sqlx::test(migrations = false)]
async fn the_table_refuses_a_decision_out_of_shape(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    create(&pg, manual(&pg)).await;
    for change in [
        "approval_required = true, approval_decided_at = now()",
        "approval_decided_at = now(), approval_decided_by_user_id = created_by_user_id",
        "approval_required = true, approval_refusal_reason = 'Peso errado'",
    ] {
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE weighing.manual_tickets SET {change}"
        )))
        .execute(&pool)
        .await;
        assert_eq!(
            constraint(result),
            "manual_tickets_approval_check",
            "{change}"
        );
    }
}
