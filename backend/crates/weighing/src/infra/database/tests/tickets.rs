use std::sync::Arc;

use shared_kernel::events::TicketStockRequested;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{PageRequest, UseCaseError};
use sqlx::PgPool;
use tokio::sync::Barrier;
use uuid::Uuid;

use super::{link, outbox_types, register, registered, saved_scale, tickets};
use crate::application::queries::find_tickets;
use crate::application::repositories::{TicketFilter, TicketRepository};
use crate::application::usecases::support::owner;
use crate::application::usecases::ticket::register::tests::request;
use crate::application::usecases::ticket::register::{ParticipantInput, RegisterTicketUseCase};
use crate::enterprise::entities::ticket::tests::decimal;
use crate::enterprise::value_objects::{Direction, StockStatus};

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn registers_a_ticket_with_its_aliases_and_reads_it_back(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;

    let created = registered(&pool, company, scale.id(), "900").await;
    let (found, links) = tickets(&pool)
        .find_with_links(company, created.id())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(found, created);
    assert_eq!(found.stock().status, StockStatus::AwaitingLinks);
    assert_eq!(found.discounts()[0].measured_value, Some(decimal("18")));
    assert_eq!(found.net_weight_kg(), 33000);
    assert_eq!(found.final_weight_kg(), 31515);
    assert_eq!(links.product_id, None);
    assert_eq!(
        outbox_types(&pool).await,
        ["ActionPerformed", "ActionPerformed"]
    );
    let stored: (i32, i32, String) = sqlx::query_as(
        "SELECT net_weight_kg, final_weight_kg, measured_value::TEXT FROM weighing.tickets t JOIN weighing.ticket_discounts d ON d.ticket_id = t.id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (33000, 31515, "18.000".into()));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn requests_the_stock_when_the_aliases_are_already_linked(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    registered(&pool, company, scale.id(), "1").await;
    let (product, producer) = (Uuid::now_v7(), Uuid::now_v7());
    link(&pool, scale.id(), Some(product), Some(producer), false).await;

    let ticket = registered(&pool, company, scale.id(), "2").await;

    assert_eq!(ticket.stock().status, StockStatus::Requested);
    let payload: serde_json::Value = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'TicketStockRequested'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let event: TicketStockRequested = serde_json::from_value(payload).unwrap();
    assert_eq!(
        (event.ticket_id, event.product_id, event.owner_id),
        (ticket.id(), product, Some(producer))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_alias_takes_the_new_name_and_keeps_its_link(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    registered(&pool, company, scale.id(), "1").await;
    let producer = Uuid::now_v7();
    link(&pool, scale.id(), None, Some(producer), false).await;
    let mut renamed = request(scale.id(), "2");
    renamed.participants = Some(vec![ParticipantInput {
        partner_type: "producer".into(),
        external_id: "15".into(),
        name: "Marco Antônio".into(),
    }]);

    let ticket = register(&pool, company, renamed).await;
    let alias: (String, String, Option<Uuid>, i64) = sqlx::query_as(
        "SELECT name, normalized_name, partner_id, (SELECT count(*) FROM weighing.participant_aliases) FROM weighing.participant_aliases",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(ticket.participants()[0].name, "Marco Antônio");
    assert_eq!(
        alias,
        (
            "Marco Antônio".into(),
            "marco antonio".into(),
            Some(producer),
            1
        )
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_resend_returns_the_ticket_and_other_data_conflicts(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let usecase = RegisterTicketUseCase::new(tickets(&pool));
    let first = usecase
        .handle(&owner(company), request(scale.id(), "900"))
        .await
        .unwrap();
    let mut other = request(scale.id(), "900");
    other.tare_weight_kg += 1;

    let again = usecase
        .handle(&owner(company), request(scale.id(), "900"))
        .await
        .unwrap();
    let conflict = usecase.handle(&owner(company), other).await;

    assert!(first.created && !again.created);
    assert_eq!(again.data, first.data);
    assert!(matches!(
        conflict,
        Err(UseCaseError::Conflict {
            code: "ticket_conflict",
            ..
        })
    ));
    assert_eq!(outbox_types(&pool).await.len(), 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn two_identical_sends_at_once_create_one_ticket(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let usecase = Arc::new(RegisterTicketUseCase::new(tickets(&pool)));
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (usecase, barrier, scale_id) = (usecase.clone(), barrier.clone(), scale.id());
            tokio::spawn(async move {
                barrier.wait().await;
                usecase
                    .handle(&owner(company), request(scale_id, "900"))
                    .await
            })
        })
        .collect();

    let mut created = 0;
    let mut ids = Vec::new();
    for handle in handles {
        let response = handle.await.unwrap().unwrap();
        created += usize::from(response.created);
        ids.push(response.data.id());
    }

    assert_eq!(created, 1);
    ids.dedup();
    assert_eq!(ids.len(), 1);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.tickets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn tickets_of_one_scale_with_shared_codes_register_concurrently(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let usecase = Arc::new(RegisterTicketUseCase::new(tickets(&pool)));
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let (usecase, barrier, scale_id) = (usecase.clone(), barrier.clone(), scale.id());
            tokio::spawn(async move {
                let mut ticket = request(scale_id, &i.to_string());
                ticket.participants = Some(vec![
                    ParticipantInput {
                        partner_type: if i % 2 == 0 { "driver" } else { "producer" }.into(),
                        external_id: "15".into(),
                        name: format!("NOME {i}"),
                    },
                    ParticipantInput {
                        partner_type: if i % 2 == 0 { "producer" } else { "driver" }.into(),
                        external_id: "16".into(),
                        name: format!("OUTRO {i}"),
                    },
                ]);
                barrier.wait().await;
                usecase.handle(&owner(company), ticket).await
            })
        })
        .collect();

    for handle in handles {
        handle.await.unwrap().unwrap();
    }

    let aliases: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.participant_aliases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(aliases, 4);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_or_foreign_scale_accepts_no_ticket(pool: PgPool) {
    let company = Uuid::now_v7();
    let foreign = saved_scale(&pool, Uuid::now_v7()).await;
    let usecase = RegisterTicketUseCase::new(tickets(&pool));

    let result = usecase
        .handle(&owner(company), request(foreign.id(), "1"))
        .await;

    assert!(matches!(result, Err(UseCaseError::NotFound("scale"))));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn lists_with_every_filter(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let first = registered(&pool, company, scale.id(), "1").await;
    let (product, producer) = (Uuid::now_v7(), Uuid::now_v7());
    link(&pool, scale.id(), Some(product), Some(producer), false).await;
    let mut outbound = request(scale.id(), "2");
    outbound.direction = "outbound".into();
    outbound.scale_code = "B-2".into();
    outbound.second_weighing_at += chrono::Duration::hours(1);
    let second = register(&pool, company, outbound).await;
    let other = Uuid::now_v7();
    registered(&pool, other, saved_scale(&pool, other).await.id(), "1").await;
    let repository = tickets(&pool);
    let page = PageRequest::new(None, None).unwrap();
    let list = |filter: TicketFilter| {
        let repository = repository.clone();
        async move {
            let found = repository.list(company, &filter, &page).await.unwrap();
            assert_eq!(found.total as usize, found.items.len());
            found.items.iter().map(|t| t.id()).collect::<Vec<_>>()
        }
    };

    assert_eq!(
        list(TicketFilter::default()).await,
        [second.id(), first.id()]
    );
    assert_eq!(
        list(TicketFilter {
            direction: Some(Direction::Outbound),
            ..TicketFilter::default()
        })
        .await,
        [second.id()]
    );
    assert_eq!(
        list(TicketFilter {
            scale_code: Some("A-1".into()),
            ..TicketFilter::default()
        })
        .await,
        [first.id()]
    );
    assert_eq!(
        list(TicketFilter {
            stock_status: vec![StockStatus::Requested],
            ..TicketFilter::default()
        })
        .await,
        [second.id()]
    );
    assert_eq!(
        list(TicketFilter {
            stock_status: vec![StockStatus::AwaitingLinks, StockStatus::Requested],
            ..TicketFilter::default()
        })
        .await,
        [second.id(), first.id()]
    );
    assert_eq!(
        list(TicketFilter {
            stock_status: vec![StockStatus::Rejected, StockStatus::Skipped],
            ..TicketFilter::default()
        })
        .await,
        Vec::<Uuid>::new()
    );
    assert_eq!(
        list(TicketFilter {
            to: Some(second.second_weighing_at()),
            ..TicketFilter::default()
        })
        .await,
        [first.id()]
    );
    assert_eq!(
        list(TicketFilter {
            product_id: Some(product),
            ..TicketFilter::default()
        })
        .await
        .len(),
        2
    );
    assert_eq!(
        list(TicketFilter {
            partner_id: Some(producer),
            partner_type: Some(PartnerType::Customer),
            ..TicketFilter::default()
        })
        .await,
        Vec::<Uuid>::new()
    );
    assert_eq!(
        list(TicketFilter {
            partner_id: Some(producer),
            partner_type: Some(PartnerType::Producer),
            product_alias_id: Some(first.product().unwrap().alias_id),
            participant_alias_id: Some(first.participants()[0].alias_id),
            scale_id: Some(scale.id()),
            ..TicketFilter::default()
        })
        .await
        .len(),
        2
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_tickets_returns_the_carrier_partner_of_tickets_not_removed(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let mut with_carrier = request(scale.id(), "1");
    with_carrier.participants = Some(vec![ParticipantInput {
        partner_type: "carrier".into(),
        external_id: "9".into(),
        name: "TRANSPORTES".into(),
    }]);
    let ticket = register(&pool, company, with_carrier).await;
    let carrier = Uuid::now_v7();
    sqlx::query("UPDATE weighing.participant_aliases SET partner_id = $1")
        .bind(carrier)
        .execute(&pool)
        .await
        .unwrap();

    let found = find_tickets(&pool, company, &[ticket.id(), Uuid::now_v7()])
        .await
        .unwrap();
    let foreign = find_tickets(&pool, Uuid::now_v7(), &[ticket.id()])
        .await
        .unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].carrier_id, Some(carrier));
    assert_eq!(found[0].net_weight_kg, 33000);
    assert_eq!(found[0].direction, "inbound");
    assert_eq!(found[0].trailer_plates, ["XYZ9K87"]);
    assert!(foreign.is_empty());
    assert!(find_tickets(&pool, company, &[]).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_upserts_the_aliases_in_the_canonical_order(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let participants = |producer: &str, driver: &str| {
        Some(vec![
            ParticipantInput {
                partner_type: "producer".into(),
                external_id: "15".into(),
                name: producer.into(),
            },
            ParticipantInput {
                partner_type: "driver".into(),
                external_id: "16".into(),
                name: driver.into(),
            },
        ])
    };
    let mut first = request(scale.id(), "1");
    first.participants = participants("P0", "D0");
    register(&pool, company, first).await;
    let rename = "UPDATE weighing.participant_aliases SET name = $3 WHERE scale_id = $1 AND partner_type = $2";
    let mut writer = pool.begin().await.unwrap();
    sqlx::query(rename)
        .bind(scale.id())
        .bind("driver")
        .bind("D1")
        .execute(&mut *writer)
        .await
        .unwrap();
    let registering = {
        let pool = pool.clone();
        let mut second = request(scale.id(), "2");
        second.participants = participants("P2", "D2");
        tokio::spawn(async move {
            RegisterTicketUseCase::new(tickets(&pool))
                .handle(&owner(company), second)
                .await
        })
    };
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let producer = sqlx::query(rename)
        .bind(scale.id())
        .bind("producer")
        .bind("P1")
        .execute(&mut *writer)
        .await;
    writer.commit().await.unwrap();
    let second = registering.await.unwrap();

    assert!(producer.is_ok());
    assert!(second.is_ok());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_ticket_participant_uses_an_alias_of_its_own_type(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let ticket = registered(&pool, company, scale.id(), "1").await;
    let producer_alias = ticket.participants()[0].alias_id;

    let result = sqlx::query(
        "UPDATE weighing.ticket_participants SET partner_type = 'driver' WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&pool)
    .await;

    let error = result.unwrap_err();
    assert_eq!(
        error.as_database_error().and_then(|e| e.constraint()),
        Some("ticket_participants_alias_fkey")
    );
    assert_eq!(ticket.participants()[0].partner_type, PartnerType::Producer);
    assert_ne!(producer_alias, Uuid::nil());
}
