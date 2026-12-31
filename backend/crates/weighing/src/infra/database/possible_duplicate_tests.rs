use std::time::Duration;

use chrono::Utc;
use shared_kernel::events::TicketStockRequested;
use shared_kernel::{Caller, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::do_not_post::hold_load;
use super::do_not_post_tests::{job, mark, waiting_with_links};
use super::manual_ticket_tests::{create, manual};
use crate::application::repositories::traits::ticket_repository::{
    PossibleDuplicate, TicketRepository,
};
use crate::application::usecases::fixtures::owner;
use crate::application::usecases::ticket::list::{ListTicketsRequest, ListTicketsUseCase};
use crate::application::usecases::ticket::register::RegisterTicketRequest;
use crate::application::usecases::ticket::register_manual::RegisterManualTicketRequest;
use crate::application::usecases::ticket::repost::{RepostTicketRequest, RepostTicketUseCase};
use crate::application::usecases::ticket::repost_due::{
    RepostDueTicketsRequest, RepostDueTicketsUseCase,
};
use crate::application::usecases::ticket::request_stock::RequestTicketStockRequest;
use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
use crate::enterprise::entities::ticket::{POSSIBLE_DUPLICATE, Ticket, TicketLinks};
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::{PgWorld, action, actions, published};

const WARNING: &str =
    "Possível duplicado do ticket 48213, marcado «Não lançar». Confira antes de lançar.";

async fn marked(pg: &PgWorld) -> Ticket {
    let ticket = waiting_with_links(pg).await;
    let mut conn = pg.pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &ticket, "movement", Uuid::now_v7()).await);
    pg.stored(ticket.id()).await
}

fn another(pg: &PgWorld) -> RegisterTicketRequest {
    RegisterTicketRequest {
        external_id: "9002".to_string(),
        scale_code: "1240".to_string(),
        ..pg.request()
    }
}

async fn with_linked_codes(pool: &PgPool) -> PgWorld {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(RegisterTicketRequest {
        tractor_plate: None,
        ..pg.request()
    })
    .await;
    pg.link().await;
    pg
}

fn assert_waits(ticket: &Ticket) {
    assert_eq!(ticket.stock().status(), StockStatus::Rejected);
    assert_eq!(ticket.stock().rejection(), Some(POSSIBLE_DUPLICATE));
}

async fn repost(pg: &PgWorld, id: Uuid, post_anyway: bool) -> Result<Ticket, UseCaseError> {
    RepostTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            RepostTicketRequest {
                id,
                harvest_id: None,
                post_anyway,
                reason: None,
            },
        )
        .await
        .map(|response| response.data)
}

fn assert_refused(result: Result<Ticket, UseCaseError>, expected: &str) {
    let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = result else {
        panic!("a possible duplicate is refused without the confirmation");
    };
    assert_eq!(code, "possible_duplicate");
    assert_eq!(message, expected);
}

async fn refuse(pg: &PgWorld, id: Uuid, code: &str) {
    let mut ticket = pg.stored(id).await;
    assert!(ticket.record_rejected(code));
    pg.tickets().save(&ticket, &action(id), &[]).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_import_with_the_same_load_as_a_marked_ticket_waits_for_a_person(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let marked = marked(&pg).await;

    let ticket = pg.import(another(&pg)).await;

    assert_waits(&ticket);
    assert_waits(&pg.stored(ticket.id()).await);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
    let recorded = actions(&pool, "weighing.ticket.possible_duplicate").await;
    assert_eq!(recorded.len(), 1);
    assert_eq!(
        recorded[0]["after"]["possible_duplicates"][0]["ticket_id"],
        serde_json::json!(marked.id())
    );
    assert_eq!(
        pg.tickets()
            .possible_duplicates(pg.company_id(), &[ticket.id(), marked.id()])
            .await
            .unwrap(),
        [PossibleDuplicate {
            ticket_id: ticket.id(),
            other_id: marked.id(),
            other_code: "48213".to_string(),
            other_do_not_post: true,
            other_removed_at_scale: false,
        }]
    );
}

#[sqlx::test(migrations = false)]
async fn a_ticket_of_another_load_goes_to_the_stock(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    marked(&pg).await;
    let day_later = chrono::Duration::days(1);
    let others = [
        RegisterTicketRequest {
            external_id: "1".to_string(),
            tractor_plate: Some("XYZ9A99".to_string()),
            ..another(&pg)
        },
        RegisterTicketRequest {
            external_id: "2".to_string(),
            tractor_plate: None,
            ..another(&pg)
        },
        RegisterTicketRequest {
            external_id: "3".to_string(),
            direction: "outbound".to_string(),
            ..another(&pg)
        },
        RegisterTicketRequest {
            external_id: "4".to_string(),
            first_weighing_at: pg.request().first_weighing_at + day_later,
            second_weighing_at: pg.request().second_weighing_at + day_later,
            ..another(&pg)
        },
    ];

    for request in others {
        let ticket = pg.import(request).await;
        assert_eq!(
            ticket.stock().status(),
            StockStatus::Requested,
            "{}",
            ticket.external_id()
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_marked_ticket_of_another_company_holds_nothing(pool: PgPool) {
    marked(&PgWorld::new(pool.clone()).await).await;
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(RegisterTicketRequest {
        tractor_plate: None,
        ..pg.request()
    })
    .await;
    pg.link().await;

    let ticket = pg.import(another(&pg)).await;

    assert_eq!(ticket.stock().status(), StockStatus::Requested);
}

#[sqlx::test(migrations = false)]
async fn the_jobs_hold_a_possible_duplicate(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = pg.import(pg.request()).await;
    let waiting = pg.import(another(&pg)).await;
    pg.link().await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &first, "movement", Uuid::now_v7()).await);

    job(&pg)
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();
    assert_waits(&pg.stored(waiting.id()).await);

    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_rejection = 'insufficient_stock', repost_due = true WHERE ticket_id = $1",
    )
    .bind(waiting.id())
    .execute(&pool)
    .await
    .unwrap();
    RepostDueTicketsUseCase::new(pg.tickets(), pg.sources().aliases)
        .handle(&Caller::system(None), RepostDueTicketsRequest)
        .await
        .unwrap();

    assert_waits(&pg.stored(waiting.id()).await);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_correction_compares_again(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    marked(&pg).await;
    let ticket = pg.import(another(&pg)).await;
    let correct = |request: UpdateTicketRequest| {
        let usecase = UpdateTicketUseCase::new(pg.tickets(), pg.sources());
        let actor = owner(pg.company_id());
        async move { usecase.handle(&actor, request).await.unwrap().data }
    };

    let still = correct(UpdateTicketRequest {
        tare_weight_kg: Some(14_000),
        ..UpdateTicketRequest::new(ticket.id(), "Tara errada")
    })
    .await;
    assert_waits(&still);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());

    let other_truck = correct(UpdateTicketRequest {
        tractor_plate: Some(Some("XYZ9A99".to_string())),
        ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
    })
    .await;
    assert_eq!(other_truck.stock().status(), StockStatus::Requested);
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_person_posts_it_anyway_once_for_that_load(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let marked = marked(&pg).await;
    let ticket = pg.import(another(&pg)).await;

    assert_refused(repost(&pg, ticket.id(), false).await, WARNING);
    assert_waits(&pg.stored(ticket.id()).await);

    let posted = repost(&pg, ticket.id(), true).await.unwrap();
    assert_eq!(posted.stock().status(), StockStatus::Requested);
    assert_eq!(
        pg.stored(ticket.id()).await.stock().posted_anyway_for(),
        ticket.load_key().as_deref()
    );
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
    let recorded = actions(&pool, "weighing.ticket.repost").await;
    assert_eq!(
        recorded[0]["after"]["possible_duplicates"][0]["ticket_id"],
        serde_json::json!(marked.id())
    );
    assert!(
        pg.tickets()
            .possible_duplicates(pg.company_id(), &[ticket.id(), marked.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(pg.stored(marked.id()).await.stock().do_not_post());

    refuse(&pg, ticket.id(), "insufficient_stock").await;
    let again = repost(&pg, ticket.id(), false).await.unwrap();
    assert_eq!(again.stock().status(), StockStatus::Requested);

    refuse(&pg, ticket.id(), "insufficient_stock").await;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET posted_anyway_for = 'inbound:ABC1D23:2026-10-12'
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&pool)
    .await
    .unwrap();
    assert_refused(repost(&pg, ticket.id(), false).await, WARNING);
}

#[sqlx::test(migrations = false)]
async fn the_warning_says_when_the_marked_ticket_is_deleted_at_the_scale(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let marked = marked(&pg).await;
    let ticket = pg.import(another(&pg)).await;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, reason, reason_set_at, reason_set_by_user_id,
            outcome, created_at)
         VALUES ($1, $2, 'in_review', now(), 'wrong_weight_redone', now(), $3, 'pending', now())",
    )
    .bind(Uuid::now_v7())
    .bind(marked.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();

    assert_refused(
        repost(&pg, ticket.id(), false).await,
        "Possível duplicado do ticket 48213, marcado «Não lançar» e excluído na balança. \
         Confira antes de lançar.",
    );
}

#[sqlx::test(migrations = false)]
async fn a_ticket_posted_before_the_mark_stays_and_both_show_the_warning(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = waiting_with_links(&pg).await;
    let sent = pg.import(another(&pg)).await;
    assert_eq!(sent.stock().status(), StockStatus::Requested);
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &first, "movement", Uuid::now_v7()).await);

    let found = pg
        .tickets()
        .possible_duplicates(pg.company_id(), &[first.id(), sent.id()])
        .await
        .unwrap();

    let pairs: Vec<_> = found
        .iter()
        .map(|found| (found.ticket_id, found.other_id, found.other_do_not_post))
        .collect();
    assert_eq!(
        pairs,
        [
            (first.id(), sent.id(), false),
            (sent.id(), first.id(), true)
        ]
    );
    pg.tickets()
        .save(&pg.stored(sent.id()).await, &action(sent.id()), &[])
        .await
        .unwrap();
    assert_eq!(
        pg.stored(sent.id()).await.stock().status(),
        StockStatus::Requested
    );
}

#[sqlx::test(migrations = false)]
async fn posting_waits_for_the_mark_of_the_same_load_and_then_is_held(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let first = pg.import(pg.request()).await;
    let waiting = pg.import(another(&pg)).await;
    pg.link().await;
    let mut marking = pool.begin().await.unwrap();
    hold_load(&mut marking, &first).await.unwrap();
    assert!(mark(&mut marking, &first, "movement", Uuid::now_v7()).await);

    let posting_job = job(&pg);
    let mut posting = tokio::spawn(async move {
        posting_job
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
    });
    let waits = tokio::time::timeout(Duration::from_millis(500), &mut posting).await;
    assert!(waits.is_err(), "the post waits for the mark of its load");
    marking.commit().await.unwrap();
    posting.await.unwrap().unwrap();

    assert_waits(&pg.stored(waiting.id()).await);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_the_tickets_that_wait_and_names_the_marked_one(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let marked = marked(&pg).await;
    let ticket = pg.import(another(&pg)).await;
    let list = |possible_duplicate| {
        let usecase = ListTicketsUseCase::new(pg.tickets(), pg.sources());
        let actor = owner(pg.company_id());
        async move {
            usecase
                .handle(
                    &actor,
                    ListTicketsRequest {
                        possible_duplicate: Some(possible_duplicate),
                        ..Default::default()
                    },
                )
                .await
                .unwrap()
        }
    };

    let waiting = list(true).await;
    let others = list(false).await;

    assert_eq!(waiting.meta.total, 1);
    assert_eq!(waiting.data[0].id(), ticket.id());
    assert_eq!(waiting.possible_duplicates[0].other_id, marked.id());
    assert_eq!(others.meta.total, 1);
    assert_eq!(others.data[0].id(), marked.id());
}

#[sqlx::test(migrations = false)]
async fn a_decision_on_a_deletion_answers_the_ticket_as_it_was_saved(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    marked(&pg).await;
    let waiting = pg.import(another(&pg)).await;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, reason, reason_set_at, reason_set_by_user_id,
            outcome, created_at)
         VALUES ($1, $2, 'in_review', now(), 'wrong_weight_redone', now(), $3, 'pending', now())",
    )
    .bind(Uuid::now_v7())
    .bind(waiting.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let mut ticket = pg.stored(waiting.id()).await;
    let kept = ticket
        .keep_scale_removal(Uuid::now_v7(), Utc::now())
        .unwrap();
    let links = TicketLinks {
        product_id: Some(pg.world.soybean),
        producer: ParticipantLink::Partner(pg.world.magno),
        ..TicketLinks::default()
    };
    assert!(ticket.repost(None, &links).unwrap().is_some());

    let saved = pg
        .tickets()
        .save_scale_removal(&ticket, &kept.after, &[])
        .await
        .unwrap();

    assert_waits(&saved.unwrap());
    assert_waits(&pg.stored(waiting.id()).await);
}

#[sqlx::test(migrations = false)]
async fn a_scale_ticket_of_a_truck_already_typed_waits_until_a_person_posts_it(pool: PgPool) {
    let pg = with_linked_codes(&pool).await;
    let typed = create(&pg, manual(&pg)).await;
    assert_eq!(typed.stock().status(), StockStatus::Requested);

    let ticket = pg.import(another(&pg)).await;

    assert_waits(&ticket);
    assert_waits(&pg.stored(ticket.id()).await);
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
    assert_eq!(
        pg.tickets()
            .possible_duplicates(pg.company_id(), &[ticket.id(), typed.id()])
            .await
            .unwrap(),
        [PossibleDuplicate {
            ticket_id: ticket.id(),
            other_id: typed.id(),
            other_code: "M-1".to_string(),
            other_do_not_post: false,
            other_removed_at_scale: false,
        }]
    );
    assert_refused(
        repost(&pg, ticket.id(), false).await,
        "Possível duplicado do ticket M-1, do mesmo caminhão e dia, já no estoque. \
         Confira antes de lançar.",
    );

    let posted = repost(&pg, ticket.id(), true).await.unwrap();

    assert_eq!(posted.stock().status(), StockStatus::Requested);
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 2);
    let recorded = actions(&pool, "weighing.ticket.repost").await;
    assert_eq!(
        recorded[0]["after"]["possible_duplicates"][0]["ticket_id"],
        serde_json::json!(typed.id())
    );
}

#[sqlx::test(migrations = false)]
async fn a_manual_ticket_of_a_truck_already_weighed_waits_and_is_counted(pool: PgPool) {
    let pg = with_linked_codes(&pool).await;
    let weighed = pg.import(another(&pg)).await;
    assert_eq!(weighed.stock().status(), StockStatus::Requested);

    let typed = create(&pg, manual(&pg)).await;

    assert_waits(&typed);
    assert_waits(&pg.stored(typed.id()).await);
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
    let recorded = actions(&pool, "weighing.ticket.possible_duplicate").await;
    assert_eq!(
        recorded[0]["after"]["possible_duplicates"][0]["ticket_id"],
        serde_json::json!(weighed.id())
    );
    let summary = pg
        .tickets()
        .scale_review_summary(pg.company_id(), &[])
        .await
        .unwrap();
    assert_eq!((summary.possible_duplicates, summary.rejected), (1, 0));
}

#[sqlx::test(migrations = false)]
async fn removing_the_other_ticket_of_the_truck_lets_the_waiting_one_go(pool: PgPool) {
    let pg = with_linked_codes(&pool).await;
    let typed = create(&pg, manual(&pg)).await;
    let ticket = pg.import(another(&pg)).await;
    assert_waits(&ticket);
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(typed.id())
        .execute(&pool)
        .await
        .unwrap();

    let posted = repost(&pg, ticket.id(), false).await.unwrap();

    assert_eq!(posted.stock().status(), StockStatus::Requested);
}

#[sqlx::test(migrations = false)]
async fn once_the_weighed_twin_is_removed_the_next_trips_of_the_truck_go_to_the_stock(
    pool: PgPool,
) {
    let pg = with_linked_codes(&pool).await;
    create(&pg, manual(&pg)).await;
    let trip = |external_id: &str| RegisterTicketRequest {
        external_id: external_id.to_string(),
        ..another(&pg)
    };
    let twin = pg.import(trip("9002")).await;
    let second = pg.import(trip("9003")).await;
    assert_waits(&twin);
    assert_waits(&second);
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(twin.id())
        .execute(&pool)
        .await
        .unwrap();

    let third = pg.import(trip("9004")).await;
    let second = repost(&pg, second.id(), false).await.unwrap();

    assert_eq!(third.stock().status(), StockStatus::Requested);
    assert_eq!(second.stock().status(), StockStatus::Requested);
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(twin.id())
    .execute(&pool)
    .await
    .unwrap();
    assert_waits(&pg.import(trip("9005")).await);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_removed_for_another_reason_does_not_free_the_next_trip(pool: PgPool) {
    let pg = with_linked_codes(&pool).await;
    let trip = |external_id: &str| RegisterTicketRequest {
        external_id: external_id.to_string(),
        ..another(&pg)
    };
    let before = pg.import(trip("9002")).await;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = 'possible_duplicate'
         WHERE ticket_id = $1",
    )
    .bind(before.id())
    .execute(&pool)
    .await
    .unwrap();
    let remove = async |id: Uuid, minutes: i32| {
        sqlx::query(
            "UPDATE weighing.tickets SET deleted_at = now() + make_interval(mins => $2)
             WHERE id = $1",
        )
        .bind(id)
        .bind(minutes)
        .execute(&pool)
        .await
        .unwrap();
    };
    remove(before.id(), -60).await;
    create(&pg, manual(&pg)).await;
    let tried = pg.import(trip("9003")).await;
    assert_waits(&tried);

    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, reason, reason_set_at, created_at)
         VALUES ($1, $2, 'in_review', now(), 'test', now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(tried.id())
    .execute(&pool)
    .await
    .unwrap();
    remove(tried.id(), 0).await;
    assert_waits(&pg.import(trip("9004")).await);

    sqlx::query(
        "UPDATE weighing.ticket_scale_removals SET reason = 'duplicate' WHERE ticket_id = $1",
    )
    .bind(tried.id())
    .execute(&pool)
    .await
    .unwrap();
    let next = pg.import(trip("9005")).await;
    assert_eq!(next.stock().status(), StockStatus::Requested);
}

#[sqlx::test(migrations = false)]
async fn a_typed_ticket_without_a_plate_of_another_day_or_company_holds_nothing(pool: PgPool) {
    let elsewhere = with_linked_codes(&pool).await;
    create(&elsewhere, manual(&elsewhere)).await;
    let pg = with_linked_codes(&pool).await;
    let day_later = chrono::Duration::days(1);
    let typed_before_the_rule = create(&pg, manual(&pg)).await;
    sqlx::query("UPDATE weighing.tickets SET tractor_plate = NULL WHERE id = $1")
        .bind(typed_before_the_rule.id())
        .execute(&pool)
        .await
        .unwrap();
    let another_day = create(
        &pg,
        RegisterManualTicketRequest {
            second_weighing_at: manual(&pg).second_weighing_at + day_later,
            ..manual(&pg)
        },
    )
    .await;
    for typed in [typed_before_the_rule, another_day] {
        assert_eq!(typed.stock().status(), StockStatus::Requested);
    }

    let ticket = pg.import(another(&pg)).await;
    let without_plate = pg
        .import(RegisterTicketRequest {
            external_id: "9003".to_string(),
            tractor_plate: None,
            ..another(&pg)
        })
        .await;

    assert_eq!(ticket.stock().status(), StockStatus::Requested);
    assert_eq!(without_plate.stock().status(), StockStatus::Requested);
}
