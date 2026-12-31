use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{Duration, Utc};
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::{
    ApprovalFilter, PresenceVerdict, REVIEW_TICKET_IDS, Recorded, ScaleReviewSummary,
    ScaleReviewTicketIds, TicketFilter, TicketRepository,
};
use crate::application::usecases::fixtures::{integration, member, nothing_linked, owner};
use crate::application::usecases::ticket::keep_scale_removal::{
    KeepScaleRemovalRequest, KeepScaleRemovalUseCase,
};
use crate::application::usecases::ticket::remove::{RemoveTicketRequest, RemoveTicketUseCase};
use crate::application::usecases::ticket::report_presence::{
    PresenceAnswer, ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::application::usecases::ticket::revert_scale_removal::{
    RevertScaleRemovalRequest, RevertScaleRemovalUseCase,
};
use crate::application::usecases::ticket::set_scale_removal_reason::{
    SetScaleRemovalReasonRequest, SetScaleRemovalReasonUseCase,
};
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::{PresenceStep, Ticket};
use crate::enterprise::value_objects::scale_review::{
    RemovalEventKind, RemovalOrigin, ReviewReason, ScaleRemovalStatus, ScaleReview,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::{PgWorld, actions};

fn report(
    pg: &PgWorld,
    external_id: &str,
    present: bool,
    seconds_ago: i64,
) -> ReportScalePresenceRequest {
    ReportScalePresenceRequest {
        scale_id: pg.world.scale.id(),
        external_id: external_id.to_string(),
        present: Some(present),
        observed_at: Some((Utc::now() - Duration::seconds(seconds_ago)).to_rfc3339()),
        removed_at_scale_at: None,
        backlog: false,
        source: None,
    }
}

async fn send(
    pg: &PgWorld,
    present: bool,
    seconds_ago: i64,
) -> Result<PresenceAnswer, UseCaseError> {
    send_for(pg, "9001", present, seconds_ago).await
}

async fn send_for(
    pg: &PgWorld,
    external_id: &str,
    present: bool,
    seconds_ago: i64,
) -> Result<PresenceAnswer, UseCaseError> {
    let key = integration(pg.company_id(), &["ticket:create"]);
    ReportScalePresenceUseCase::new(pg.tickets(), pg.sources())
        .handle(&key, report(pg, external_id, present, seconds_ago))
        .await
        .map(|response| response.answer)
}

async fn import(pg: &PgWorld, external_id: &str) -> Ticket {
    let mut request = pg.request();
    request.external_id = external_id.to_string();
    pg.import(request).await
}

async fn set_reason(pg: &PgWorld, id: Uuid, code: &str, note: Option<&str>) -> Ticket {
    SetScaleRemovalReasonUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            SetScaleRemovalReasonRequest {
                id,
                reason: Some(code.to_string()),
                note: note.map(str::to_string),
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap()
        .data
}

async fn removal_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_scale_removals")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_report_opens_and_closes_an_episode_in_one_transaction_with_its_audit(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;

    assert_eq!(
        send(&pg, false, 40).await.unwrap(),
        PresenceAnswer::Accepted
    );

    let opened = pg.stored(ticket.id()).await;
    assert_eq!(opened.version(), ticket.version() + 1);
    let removal = opened.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
    assert_eq!(removal.origin(), RemovalOrigin::AppReport);
    assert_eq!(
        removal.reasons(),
        [ReviewReason::AutoOff, ReviewReason::Backlog]
    );
    assert_eq!(
        removal
            .events()
            .iter()
            .map(|e| e.kind())
            .collect::<Vec<_>>(),
        [RemovalEventKind::Detected, RemovalEventKind::ToReview]
    );
    assert!(opened.last_presence_observed_at().is_some());
    let first_accepted: Option<chrono::DateTime<Utc>> =
        sqlx::query_scalar("SELECT presence_first_accepted_at FROM weighing.scales WHERE id = $1")
            .bind(pg.world.scale.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(first_accepted.is_some());
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_detected")
            .await
            .len(),
        1
    );

    send(&pg, true, 20).await.unwrap();

    let closed = pg.stored(ticket.id()).await;
    assert!(closed.pending_scale_removal().is_none());
    assert_eq!(closed.scale_removals().len(), 1);
    assert_eq!(
        closed.scale_removals()[0].status(),
        ScaleRemovalStatus::Returned
    );
    assert_eq!(
        closed.scale_removals()[0].events().last().unwrap().kind(),
        RemovalEventKind::Returned
    );
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_return_detected")
            .await
            .len(),
        1
    );
    assert_eq!(closed.stock(), ticket.stock());
    assert_eq!(closed.version(), ticket.version() + 1);
}

#[sqlx::test(migrations = false)]
async fn old_repeated_and_noop_reports_write_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    send(&pg, false, 20).await.unwrap();
    let outbox = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox.events")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = outbox().await;

    send(&pg, false, 20).await.unwrap();
    send(&pg, true, 60).await.unwrap();
    send(&pg, false, 10).await.unwrap();

    assert_eq!(outbox().await, before);
    assert_eq!(removal_rows(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_sixth_episode_in_a_day_is_refused_and_writes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    for index in 0..5 {
        send(&pg, false, 200 - index * 40).await.unwrap();
        send(&pg, true, 180 - index * 40).await.unwrap();
    }
    let before = pg.stored(ticket.id()).await;

    let refused = send(&pg, false, 5).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::RateLimited {
            code: "scale_removal_limit",
            ..
        })
    ));
    let after = pg.stored(ticket.id()).await;
    assert_eq!(after.scale_removals().len(), 5);
    assert_eq!(
        after.last_presence_observed_at(),
        before.last_presence_observed_at()
    );
}

#[sqlx::test(migrations = false)]
async fn reports_at_once_open_one_episode_never_fail_and_keep_the_latest_mark(pool: PgPool) {
    let pg = Arc::new(PgWorld::new(pool.clone()).await);
    let ticket = pg.import(pg.request()).await;

    let mut tasks = Vec::new();
    for index in 0..4 {
        let pg = pg.clone();
        tasks.push(tokio::spawn(async move {
            send(&pg, false, 100 - index * 5).await
        }));
    }
    for task in tasks {
        assert_eq!(task.await.unwrap().unwrap(), PresenceAnswer::Accepted);
    }

    let after = pg.stored(ticket.id()).await;
    assert_eq!(after.scale_removals().len(), 1);
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_detected")
            .await
            .len(),
        1
    );
    assert!(after.last_presence_observed_at().unwrap() > Utc::now() - Duration::seconds(90));
    assert_eq!(after.version(), ticket.version() + 1);
}

fn opened_at(detected_at: chrono::DateTime<Utc>) -> PresenceStep {
    PresenceStep::Opened {
        mark: Utc::now(),
        removal: Box::new(ScaleRemoval::to_review(
            detected_at,
            None,
            RemovalOrigin::AppReport,
            Vec::new(),
            Utc::now(),
        )),
    }
}

#[sqlx::test(migrations = false)]
async fn a_unique_violation_on_the_episodes_rereads_and_evaluates_again_instead_of_a_500(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    send(&pg, true, 50).await.unwrap();
    let existing = pg.stored(ticket.id()).await.scale_removals()[0].detected_at();
    let calls = AtomicUsize::new(0);
    let decide = |_: &Ticket| {
        let call = calls.fetch_add(1, Ordering::SeqCst);
        let step = if call == 0 {
            opened_at(existing)
        } else {
            opened_at(Utc::now())
        };
        Ok(PresenceVerdict {
            step,
            action: None,
            events: Vec::new(),
        })
    };

    let verdict = pg
        .tickets()
        .report_presence(pg.company_id(), pg.world.scale.id(), "9001", &decide)
        .await
        .unwrap();

    assert!(verdict.is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(pg.stored(ticket.id()).await.scale_removals().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_race_that_never_clears_answers_a_conflict_and_writes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    send(&pg, true, 50).await.unwrap();
    let existing = pg.stored(ticket.id()).await.scale_removals()[0].detected_at();
    let calls = AtomicUsize::new(0);
    let decide = |_: &Ticket| {
        calls.fetch_add(1, Ordering::SeqCst);
        Ok(PresenceVerdict {
            step: opened_at(existing),
            action: None,
            events: Vec::new(),
        })
    };

    let result = pg
        .tickets()
        .report_presence(pg.company_id(), pg.world.scale.id(), "9001", &decide)
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(pg.stored(ticket.id()).await.scale_removals().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_domain_step_is_not_a_database_error(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let decide = |_: &Ticket| {
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "observed_at",
            message: "x".to_string(),
        }))
    };

    let result = pg
        .tickets()
        .report_presence(pg.company_id(), pg.world.scale.id(), "9001", &decide)
        .await;

    assert!(matches!(result, Err(UseCaseError::Domain(_))));
}

#[sqlx::test(migrations = false)]
async fn the_same_external_id_in_another_companys_scale_is_never_reached(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let stranger = integration(Uuid::now_v7(), &["ticket:create"]);
    let usecase = ReportScalePresenceUseCase::new(pg.tickets(), pg.sources());

    let other_company = usecase
        .handle(&stranger, report(&pg, "9001", false, 30))
        .await;
    let unknown = usecase
        .handle(
            &stranger,
            ReportScalePresenceRequest {
                scale_id: Uuid::now_v7(),
                ..report(&pg, "9001", false, 30)
            },
        )
        .await;

    for result in [other_company, unknown] {
        assert!(matches!(result, Err(UseCaseError::NotFound(_))));
    }
    assert_eq!(removal_rows(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_reason_and_each_of_its_versions_are_stored_with_the_episode(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();

    set_reason(&pg, ticket.id(), "test", None).await;
    let changed = set_reason(
        &pg,
        ticket.id(),
        "other",
        Some("Pesagem de calibração da balança"),
    )
    .await;

    let stored = pg.stored(ticket.id()).await;
    assert_eq!(
        stored.pending_scale_removal(),
        changed.pending_scale_removal()
    );
    let removal = stored.pending_scale_removal().unwrap();
    assert_eq!(
        removal.reason().unwrap().note(),
        Some("Pesagem de calibração da balança")
    );
    let events: Vec<_> = removal.events().iter().map(|e| e.kind()).collect();
    assert_eq!(
        events,
        [
            RemovalEventKind::Detected,
            RemovalEventKind::ToReview,
            RemovalEventKind::ReasonSet,
            RemovalEventKind::ReasonChanged
        ]
    );
    let last = removal.events().last().unwrap();
    assert_eq!(last.before_reason().unwrap().code().as_str(), "test");
    let audit = actions(&pool, "weighing.ticket.scale_removal_reason_set").await;
    assert_eq!(audit.len(), 2);
    assert_eq!(
        audit[1]["personal_fields"],
        serde_json::json!(["/reason_note"])
    );
}

#[sqlx::test(migrations = false)]
async fn a_review_decision_is_saved_with_the_ticket_and_the_stock_event(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    let person = member(pg.company_id(), &["ticket:update"]);

    let reverted = RevertScaleRemovalUseCase::new(pg.tickets(), pg.sources(), nothing_linked())
        .handle(
            &person,
            RevertScaleRemovalRequest {
                id: ticket.id(),
                reason: Some("duplicate".to_string()),
                note: None,
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap()
        .data;

    let stored = pg.stored(ticket.id()).await;
    let removal = stored.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
    assert_eq!(stored.version(), ticket.version() + 2);
    assert_eq!(
        stored.pending_scale_removal(),
        reverted.pending_scale_removal()
    );
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_reverted_by_user")
            .await
            .len(),
        1
    );

    KeepScaleRemovalUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &person,
            KeepScaleRemovalRequest {
                id: ticket.id(),
                reason: None,
                note: None,
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap();
    let kept = pg.stored(ticket.id()).await;
    assert_eq!(
        kept.pending_scale_removal().unwrap().status(),
        ScaleRemovalStatus::Kept
    );
    assert_eq!(
        kept.pending_scale_removal().unwrap().kept_by_user_id(),
        person.user_id()
    );
}

#[sqlx::test(migrations = false)]
async fn a_decision_racing_a_return_at_the_scale_is_a_conflict_and_changes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    set_reason(&pg, ticket.id(), "test", None).await;
    let mut loaded = pg.stored(ticket.id()).await;
    send(&pg, true, 30).await.unwrap();
    let change = loaded
        .keep_scale_removal(Uuid::now_v7(), Utc::now())
        .unwrap();
    let action = crate::infra::database::testing::action(ticket.id());

    let result = pg
        .tickets()
        .save_scale_removal(&loaded, &change.after, &[Recorded::action(action)])
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let after = pg.stored(ticket.id()).await;
    assert_eq!(after.version(), loaded.version());
    assert_eq!(
        after.scale_removals()[0].status(),
        ScaleRemovalStatus::Returned
    );
}

async fn ids(pg: &PgWorld, filter: TicketFilter) -> Vec<Uuid> {
    pg.tickets()
        .list(
            pg.company_id(),
            &filter,
            &PageRequest::new(Some(1), Some(50)).unwrap(),
        )
        .await
        .unwrap()
        .items
        .iter()
        .map(Ticket::id)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_summary_names_for_each_count_the_tickets_its_filter_finds(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let mut tickets = Vec::new();
    for external_id in 1..=9 {
        tickets.push(import(&pg, &external_id.to_string()).await.id());
    }
    pg.link().await;
    send_for(&pg, "1", false, 60).await.unwrap();
    send_for(&pg, "2", false, 50).await.unwrap();
    set_reason(&pg, tickets[0], "test", None).await;
    for change in [
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = CASE ticket_id
               WHEN $1[4] THEN 'period_closed' WHEN $1[5] THEN 'insufficient_stock'
               WHEN $1[6] THEN 'possible_duplicate' WHEN $1[7] THEN 'awaiting_approval'
               ELSE 'approval_refused' END
         WHERE ticket_id = ANY(($1::uuid[])[4:8])",
        "INSERT INTO weighing.ticket_scale_changes
           (id, ticket_id, fingerprint, changes, detected_at, status, created_at)
         SELECT gen_random_uuid(), ($1::uuid[])[3], 'fp',
                '[{\"field\":\"gross_weight_kg\",\"before\":\"1\",\"after\":\"2\"}]'::jsonb,
                now(), 'in_review', now()",
        "DELETE FROM weighing.ticket_discounts WHERE ticket_id = ($1::uuid[])[8]",
        "UPDATE weighing.tickets SET warns_single_discount = false, warns_no_discount = false
         WHERE id = ($1::uuid[])[9]",
    ] {
        sqlx::query(change)
            .bind(&tickets)
            .execute(&pool)
            .await
            .unwrap();
    }
    let soybean = [pg.world.soybean];
    let unlinked = [tickets[0], tickets[1], tickets[2], tickets[8]];

    let summary = pg
        .tickets()
        .scale_review_summary(pg.company_id(), &soybean)
        .await
        .unwrap();

    let named = &summary.ticket_ids;
    let review = |review| TicketFilter {
        scale_review: Some(review),
        ..TicketFilter::default()
    };
    for (filter, count, named, expected) in [
        (
            review(ScaleReview::Removal),
            summary.removals,
            &named.removals,
            &tickets[..2],
        ),
        (
            review(ScaleReview::Change),
            summary.changes,
            &named.changes,
            &tickets[2..3],
        ),
        (
            review(ScaleReview::ReasonPending),
            summary.reasons_pending,
            &named.reasons_pending,
            &tickets[1..2],
        ),
        (
            review(ScaleReview::MonthClosed),
            summary.months_closed,
            &named.months_closed,
            &tickets[3..4],
        ),
        (
            TicketFilter {
                stock_status: Some(StockStatus::AwaitingLinks),
                ..TicketFilter::default()
            },
            summary.awaiting_links,
            &named.awaiting_links,
            &unlinked[..],
        ),
        (
            TicketFilter {
                stock_status: Some(StockStatus::Rejected),
                possible_duplicate: Some(false),
                awaiting_month: Some(false),
                manual_approval: Some(ApprovalFilter::Clear),
                ..TicketFilter::default()
            },
            summary.rejected,
            &named.rejected,
            &tickets[4..5],
        ),
        (
            TicketFilter {
                possible_duplicate: Some(true),
                ..TicketFilter::default()
            },
            summary.possible_duplicates,
            &named.possible_duplicates,
            &tickets[5..6],
        ),
        (
            TicketFilter {
                manual_approval: Some(ApprovalFilter::Waiting),
                ..TicketFilter::default()
            },
            summary.awaiting_approval,
            &named.awaiting_approval,
            &tickets[6..7],
        ),
        (
            TicketFilter {
                single_discount_waiting: Some(true),
                discounted_product_ids: soybean.to_vec(),
                ..TicketFilter::default()
            },
            summary.single_discounts,
            &named.single_discounts,
            &tickets[..8],
        ),
    ] {
        let sorted = |ids: &[Uuid]| {
            let mut ids = ids.to_vec();
            ids.sort_unstable();
            ids
        };
        assert_eq!(count, expected.len() as i64, "{filter:?}");
        assert_eq!(sorted(named), sorted(expected), "{filter:?}");
        assert_eq!(sorted(&ids(&pg, filter).await), sorted(expected));
    }
    assert_eq!(
        summary.ticket_ids.removals,
        [tickets[1], tickets[0]],
        "the last to enter first"
    );
}

#[sqlx::test(migrations = false)]
async fn the_summary_names_the_newest_tickets_of_a_long_count_and_counts_them_all(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let oldest = import(&pg, "9000").await;
    sqlx::query(
        "WITH new AS (
           INSERT INTO weighing.tickets
             (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
              gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
              created_at)
           SELECT gen_random_uuid(), $1, $2, n::text, n::text, 'outbound', 15000, 45000,
                  '2026-03-01T11:00:00-03:00', '2026-03-01T12:00:00-03:00', 'f',
                  now() + n * interval '1 minute'
           FROM generate_series(1, $3::int) n
           RETURNING id
         )
         INSERT INTO weighing.ticket_stock (ticket_id, stock_status)
         SELECT id, 'awaiting_links' FROM new",
    )
    .bind(pg.company_id())
    .bind(pg.world.scale.id())
    .bind(REVIEW_TICKET_IDS as i32)
    .execute(&pool)
    .await
    .unwrap();
    let newest: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM weighing.tickets WHERE id <> $1 ORDER BY created_at DESC",
    )
    .bind(oldest.id())
    .fetch_all(&pool)
    .await
    .unwrap();

    let summary = pg
        .tickets()
        .scale_review_summary(pg.company_id(), &[])
        .await
        .unwrap();

    assert_eq!(summary.awaiting_links, REVIEW_TICKET_IDS as i64 + 1);
    assert_eq!(summary.ticket_ids.awaiting_links, newest);
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_find_each_scale_state_once_and_the_review_oldest_first(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let older = import(&pg, "9001").await;
    let newer = import(&pg, "9002").await;
    let kept = import(&pg, "9003").await;
    let back = import(&pg, "9004").await;
    let clean = import(&pg, "9005").await;
    send_for(&pg, "9004", false, 140).await.unwrap();
    send_for(&pg, "9004", true, 130).await.unwrap();
    send_for(&pg, "9001", false, 120).await.unwrap();
    send_for(&pg, "9002", false, 110).await.unwrap();
    send_for(&pg, "9003", false, 100).await.unwrap();
    set_reason(&pg, newer.id(), "test", None).await;
    set_reason(&pg, kept.id(), "test", None).await;
    KeepScaleRemovalUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            KeepScaleRemovalRequest {
                id: kept.id(),
                reason: None,
                note: None,
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap();
    let sorted = |mut ids: Vec<Uuid>| {
        ids.sort();
        ids
    };

    assert_eq!(
        ids(
            &pg,
            TicketFilter {
                scale_review: Some(ScaleReview::Removal),
                ..TicketFilter::default()
            }
        )
        .await,
        [older.id(), newer.id()]
    );
    assert_eq!(
        ids(
            &pg,
            TicketFilter {
                scale_review: Some(ScaleReview::ReasonPending),
                ..TicketFilter::default()
            }
        )
        .await,
        [older.id()]
    );
    assert!(
        ids(
            &pg,
            TicketFilter {
                scale_review: Some(ScaleReview::Change),
                ..TicketFilter::default()
            }
        )
        .await
        .is_empty()
    );
    assert_eq!(
        ids(
            &pg,
            TicketFilter {
                scale_kept: Some(true),
                ..TicketFilter::default()
            }
        )
        .await,
        [kept.id()]
    );
    assert_eq!(
        sorted(
            ids(
                &pg,
                TicketFilter {
                    removed_at_scale: Some(true),
                    ..TicketFilter::default()
                }
            )
            .await
        ),
        sorted(vec![older.id(), newer.id(), kept.id()])
    );
    assert_eq!(
        sorted(
            ids(
                &pg,
                TicketFilter {
                    scale_redo_target: Some(true),
                    ..TicketFilter::default()
                }
            )
            .await
        ),
        sorted(vec![kept.id(), back.id(), clean.id()])
    );
    let all = [&clean, &back, &kept, &newer, &older].map(Ticket::id);
    assert_eq!(
        pg.tickets()
            .scale_review_summary(pg.company_id(), &[])
            .await
            .unwrap(),
        ScaleReviewSummary {
            removals: 2,
            changes: 0,
            reasons_pending: 1,
            months_closed: 0,
            awaiting_links: 5,
            rejected: 0,
            possible_duplicates: 0,
            awaiting_approval: 0,
            single_discounts: 5,
            ticket_ids: ScaleReviewTicketIds {
                removals: vec![newer.id(), older.id()],
                reasons_pending: vec![older.id()],
                awaiting_links: all.to_vec(),
                single_discounts: all.to_vec(),
                ..ScaleReviewTicketIds::default()
            },
        }
    );
    assert!(
        pg.tickets()
            .scale_review_summary(Uuid::now_v7(), &[])
            .await
            .unwrap()
            == ScaleReviewSummary::default()
    );

    RevertScaleRemovalUseCase::new(pg.tickets(), pg.sources(), nothing_linked())
        .handle(
            &owner(pg.company_id()),
            RevertScaleRemovalRequest {
                id: newer.id(),
                reason: None,
                note: None,
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap();
    for (excluded, expected) in [
        (true, vec![newer.id()]),
        (false, vec![older.id(), kept.id(), back.id(), clean.id()]),
    ] {
        let filter = TicketFilter {
            scale_excluded: Some(excluded),
            ..TicketFilter::default()
        };
        assert_eq!(sorted(ids(&pg, filter).await), sorted(expected));
    }
}

#[sqlx::test(migrations = false)]
async fn a_ticket_deleted_at_the_scale_is_skipped_by_the_stock_job_and_kept_when_removed(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    pg.link().await;

    assert!(
        pg.tickets()
            .awaiting_complete(None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let awaiting: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_stock WHERE stock_status = 'awaiting_links'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(awaiting, 1);

    RemoveTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            RemoveTicketRequest {
                id: ticket.id(),
                reason: "Ticket duplicado".to_string(),
            },
        )
        .await
        .unwrap();
    let removed = pg.stored(ticket.id()).await;
    assert!(removed.is_removed());
    assert_eq!(removed.scale_removals().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_export_carries_the_episodes_and_their_history(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    set_reason(
        &pg,
        ticket.id(),
        "other",
        Some("Pesagem de calibração da balança"),
    )
    .await;
    send(&pg, true, 30).await.unwrap();

    let files = crate::infra::database::export::export_company(&pool, pg.company_id())
        .await
        .unwrap();

    let text = |path: &str| {
        let entry = files.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    };
    let removals = text("balanca/exclusoes_na_balanca_dos_tickets.csv");
    let lines: Vec<&str> = removals
        .trim_start_matches('\u{feff}')
        .trim_end()
        .split("\r\n")
        .collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].contains(&ticket.id().to_string()));
    assert!(lines[1].contains("Voltou na balança"));
    assert!(lines[1].contains("Outro;Pesagem de calibração da balança"));
    let history = text("balanca/historico_das_exclusoes_na_balanca.csv");
    let lines: Vec<&str> = history
        .trim_start_matches('\u{feff}')
        .trim_end()
        .split("\r\n")
        .collect();
    assert_eq!(lines.len(), 5);
    for event in [
        "Excluído na balança;Balança",
        "Enviado para revisão;Balança",
        "Motivo informado;Usuário",
        "Voltou na balança;Balança",
    ] {
        assert!(lines.iter().any(|line| line.contains(event)), "{event}");
    }
}

#[sqlx::test(migrations = false)]
async fn opening_an_episode_makes_every_copy_read_before_it_stale(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let read_before = pg.stored(ticket.id()).await;

    send(&pg, false, 30).await.unwrap();

    let stale = pg
        .tickets()
        .save(
            &read_before,
            &crate::infra::database::testing::action(ticket.id()),
            &[],
        )
        .await;
    assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
    let read_after = pg.stored(ticket.id()).await;
    send(&pg, false, 20).await.unwrap();
    send(&pg, true, 10).await.unwrap();
    assert_eq!(pg.stored(ticket.id()).await.version(), read_after.version());
}
