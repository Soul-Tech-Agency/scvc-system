use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{Duration, Utc};
use shared_kernel::events::TicketRemovedAtScaleDetected;
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::{
    PresenceVerdict, TicketFilter, TicketRepository,
};
use crate::application::usecases::fixtures::{integration, member, owner};
use crate::application::usecases::ticket::keep_scale_removal::{
    KeepScaleRemovalRequest, KeepScaleRemovalUseCase,
};
use crate::application::usecases::ticket::report_presence::{
    PresenceAnswer, ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::enterprise::entities::scale_removal::{ScaleRemoval, ScaleRemovalStatus};
use crate::enterprise::entities::ticket::PresenceStep;
use crate::infra::database::testing::{PgWorld, actions, published};

fn report(pg: &PgWorld, present: bool, seconds_ago: i64) -> ReportScalePresenceRequest {
    ReportScalePresenceRequest {
        scale_id: pg.world.scale.id(),
        external_id: "9001".to_string(),
        present: Some(present),
        observed_at: Some((Utc::now() - Duration::seconds(seconds_ago)).to_rfc3339()),
        removed_at_scale_at: None,
    }
}

fn reports(pg: &PgWorld) -> ReportScalePresenceUseCase {
    ReportScalePresenceUseCase::new(pg.tickets(), pg.sources())
}

async fn send(
    pg: &PgWorld,
    present: bool,
    seconds_ago: i64,
) -> Result<PresenceAnswer, UseCaseError> {
    let key = integration(pg.company_id(), &["ticket:create"]);
    reports(pg)
        .handle(&key, report(pg, present, seconds_ago))
        .await
        .map(|response| response.answer)
}

async fn stored(pg: &PgWorld, id: Uuid) -> crate::enterprise::entities::ticket::Ticket {
    pg.stored(id).await
}

#[sqlx::test(migrations = false)]
async fn a_report_opens_and_closes_an_alert_in_one_transaction_with_its_audit_and_message(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;

    assert_eq!(
        send(&pg, false, 40).await.unwrap(),
        PresenceAnswer::Accepted
    );

    let opened = stored(&pg, ticket.id()).await;
    assert_eq!(opened.version(), ticket.version());
    assert_eq!(
        opened.pending_scale_removal().unwrap().status(),
        Some(ScaleRemovalStatus::Open)
    );
    assert!(opened.last_presence_observed_at().is_some());
    assert!(opened.scale_removal_notified_at().is_some());
    let messages = published::<TicketRemovedAtScaleDetected>(&pool).await;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].ticket_id, ticket.id());
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_detected")
            .await
            .len(),
        1
    );

    send(&pg, true, 20).await.unwrap();

    let closed = stored(&pg, ticket.id()).await;
    assert!(closed.pending_scale_removal().is_none());
    assert_eq!(closed.scale_removals().len(), 1);
    assert!(closed.scale_removals()[0].returned_at().is_some());
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_return_detected")
            .await
            .len(),
        1
    );
    assert_eq!(closed.stock(), ticket.stock());
    assert_eq!(closed.version(), ticket.version());
}

#[sqlx::test(migrations = false)]
async fn old_repeated_and_noop_reports_write_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    send(&pg, false, 20).await.unwrap();
    let outbox = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox.events")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = outbox(pool.clone()).await;

    send(&pg, false, 20).await.unwrap();
    send(&pg, true, 60).await.unwrap();
    send(&pg, false, 10).await.unwrap();

    assert_eq!(outbox(pool.clone()).await, before);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_scale_removals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn a_sixth_episode_in_a_day_is_refused_and_writes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    for index in 0..5 {
        send(&pg, false, 200 - index * 40).await.unwrap();
        send(&pg, true, 180 - index * 40).await.unwrap();
    }
    let before = stored(&pg, ticket.id()).await;

    let refused = send(&pg, false, 5).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::RateLimited {
            code: "scale_removal_limit",
            ..
        })
    ));
    let after = stored(&pg, ticket.id()).await;
    assert_eq!(after.scale_removals().len(), 5);
    assert_eq!(
        after.last_presence_observed_at(),
        before.last_presence_observed_at()
    );
}

#[sqlx::test(migrations = false)]
async fn reports_at_once_open_one_alert_never_fail_and_keep_the_latest_mark(pool: PgPool) {
    let pg = Arc::new(PgWorld::new(pool.clone()).await);
    let ticket = pg.import(pg.request()).await;

    let mut tasks = Vec::new();
    for index in 0..12 {
        let pg = pg.clone();
        tasks.push(tokio::spawn(async move {
            send(&pg, false, 100 - index * 5).await
        }));
    }
    for task in tasks {
        assert_eq!(task.await.unwrap().unwrap(), PresenceAnswer::Accepted);
    }

    let after = stored(&pg, ticket.id()).await;
    assert_eq!(after.scale_removals().len(), 1);
    assert_eq!(
        published::<TicketRemovedAtScaleDetected>(&pool).await.len(),
        1
    );
    let newest = after.last_presence_observed_at().unwrap();
    assert!(newest > Utc::now() - Duration::seconds(50));
    assert_eq!(after.version(), ticket.version());
}

#[sqlx::test(migrations = false)]
async fn a_return_and_a_delete_racing_end_in_a_state_the_order_explains(pool: PgPool) {
    let pg = Arc::new(PgWorld::new(pool.clone()).await);
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 120).await.unwrap();

    let mut tasks = Vec::new();
    for index in 0..8 {
        let pg = pg.clone();
        tasks.push(tokio::spawn(async move {
            send(&pg, index % 2 == 0, 100 - index * 10).await
        }));
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }

    let after = stored(&pg, ticket.id()).await;
    let open = after
        .scale_removals()
        .iter()
        .filter(|r| !r.is_returned())
        .count();
    assert!(open <= 1);
    let latest_present = after.pending_scale_removal().is_none();
    assert_eq!(latest_present, open == 0);
    assert!(after.scale_removals().len() <= 5);
}

fn conflicting_step(existing: &ScaleRemoval) -> PresenceStep {
    PresenceStep::Opened {
        mark: Utc::now(),
        removal: ScaleRemoval::open(existing.detected_at(), None, Utc::now()),
        notified_at: None,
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
    let existing = stored(&pg, ticket.id()).await.scale_removals()[0].clone();
    let calls = AtomicUsize::new(0);
    let decide = |_: &crate::enterprise::entities::ticket::Ticket| {
        let call = calls.fetch_add(1, Ordering::SeqCst);
        let step = if call == 0 {
            conflicting_step(&existing)
        } else {
            PresenceStep::Opened {
                mark: Utc::now(),
                removal: ScaleRemoval::open(Utc::now(), None, Utc::now()),
                notified_at: None,
            }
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
    assert_eq!(stored(&pg, ticket.id()).await.scale_removals().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_race_that_never_clears_answers_a_conflict_and_writes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    send(&pg, true, 50).await.unwrap();
    let existing = stored(&pg, ticket.id()).await.scale_removals()[0].clone();
    let calls = AtomicUsize::new(0);
    let decide = |_: &crate::enterprise::entities::ticket::Ticket| {
        calls.fetch_add(1, Ordering::SeqCst);
        Ok(PresenceVerdict {
            step: conflicting_step(&existing),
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
    assert_eq!(stored(&pg, ticket.id()).await.scale_removals().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_stale_mark_never_moves_the_mark_back(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 10).await.unwrap();
    let mark = stored(&pg, ticket.id()).await.last_presence_observed_at();
    let decide = |_: &crate::enterprise::entities::ticket::Ticket| {
        Ok(PresenceVerdict {
            step: PresenceStep::Moved {
                mark: Utc::now() - Duration::seconds(100),
                kept_noop: false,
            },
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
    assert_eq!(
        stored(&pg, ticket.id()).await.last_presence_observed_at(),
        mark
    );
}

#[sqlx::test(migrations = false)]
async fn the_same_external_id_in_another_companys_scale_is_never_reached(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let stranger = integration(Uuid::now_v7(), &["ticket:create"]);
    let missing = ReportScalePresenceRequest {
        scale_id: Uuid::now_v7(),
        ..report(&pg, false, 30)
    };

    let other_company = reports(&pg).handle(&stranger, report(&pg, false, 30)).await;
    let unknown = reports(&pg).handle(&stranger, missing).await;

    for result in [other_company, unknown] {
        assert!(matches!(result, Err(UseCaseError::NotFound(_))));
    }
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_scale_removals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrations = false)]
async fn keeping_clears_the_alert_with_who_and_when_and_audits_it(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    let keeper = member(pg.company_id(), &["ticket:update"]);
    let keep = KeepScaleRemovalUseCase::new(pg.tickets(), pg.sources());

    let kept = keep
        .handle(&keeper, KeepScaleRemovalRequest { id: ticket.id() })
        .await
        .unwrap()
        .data;

    assert_eq!(
        kept.pending_scale_removal().unwrap().status(),
        Some(ScaleRemovalStatus::Kept)
    );
    let after = stored(&pg, ticket.id()).await;
    assert_eq!(after.version(), ticket.version() + 1);
    assert_eq!(
        after.pending_scale_removal().unwrap().kept_by_user_id(),
        keeper.user_id()
    );
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_kept")
            .await
            .len(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_keep_after_the_alert_came_back_is_a_conflict_and_changes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    let mut loaded = stored(&pg, ticket.id()).await;
    send(&pg, true, 30).await.unwrap();
    let user = Uuid::now_v7();
    let (_, kept) = loaded.keep_scale_removal(user, Utc::now()).unwrap();
    let action = crate::infra::database::testing::action(ticket.id());

    let result = pg
        .tickets()
        .keep_scale_removal(&loaded, &kept, &action)
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let after = stored(&pg, ticket.id()).await;
    assert_eq!(after.version(), ticket.version());
    assert!(after.scale_removals()[0].kept_at().is_none());
}

#[sqlx::test(migrations = false)]
async fn the_list_filter_finds_only_open_alerts_once_per_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let open = pg.import(pg.request()).await;
    let mut other = pg.request();
    other.external_id = "9002".to_string();
    let kept = pg.import(other).await;
    let mut third = pg.request();
    third.external_id = "9003".to_string();
    let clean = pg.import(third).await;
    send(&pg, false, 120).await.unwrap();
    send(&pg, true, 110).await.unwrap();
    send(&pg, false, 100).await.unwrap();
    let key = integration(pg.company_id(), &["ticket:create"]);
    reports(&pg)
        .handle(
            &key,
            ReportScalePresenceRequest {
                external_id: "9002".to_string(),
                ..report(&pg, false, 90)
            },
        )
        .await
        .unwrap();
    KeepScaleRemovalUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            KeepScaleRemovalRequest { id: kept.id() },
        )
        .await
        .unwrap();

    let ids = |wanted| {
        let pg = &pg;
        async move {
            pg.tickets()
                .list(
                    pg.company_id(),
                    &TicketFilter {
                        removed_at_scale: Some(wanted),
                        ..TicketFilter::default()
                    },
                    &PageRequest::new(Some(1), Some(50)).unwrap(),
                )
                .await
                .unwrap()
        }
    };

    let yes = ids(true).await;
    let no = ids(false).await;
    assert_eq!(yes.total, 1);
    assert_eq!(yes.items[0].id(), open.id());
    assert_eq!(yes.items[0].scale_removals().len(), 2);
    assert_eq!(no.total, 2);
    let mut expected = vec![kept.id(), clean.id()];
    expected.sort();
    let mut got: Vec<Uuid> = no.items.iter().map(|ticket| ticket.id()).collect();
    got.sort();
    assert_eq!(got, expected);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_domain_step_is_not_a_database_error(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let decide = |_: &crate::enterprise::entities::ticket::Ticket| {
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
async fn the_export_carries_the_episodes_and_the_two_ticket_marks(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    send(&pg, false, 60).await.unwrap();
    send(&pg, true, 30).await.unwrap();
    send(&pg, false, 10).await.unwrap();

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
        .split("\r\n")
        .collect();
    assert_eq!(
        lines[0],
        "Id do ticket;Detectado em;Excluído na balança em;Mantido no sistema em;\
         Id do usuário que manteve;Voltou na balança em"
    );
    assert!(lines[1].starts_with(&ticket.id().to_string()));
    assert!(!lines[1].ends_with(';'));
    assert!(lines[2].starts_with(&ticket.id().to_string()));
    assert!(lines[2].ends_with(";;;;"));
    let tickets = text("balanca/tickets.csv");
    let row = tickets.split("\r\n").nth(1).unwrap();
    let marks: Vec<&str> = row.split(';').rev().take(2).collect();
    assert!(marks.iter().all(|mark| mark.len() == 19), "{marks:?}");
}
