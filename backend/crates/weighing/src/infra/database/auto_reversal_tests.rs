use std::sync::Arc;

use chrono::{Duration, Utc};
use shared_kernel::events::{InboxEntry, TicketStockRequested, TicketStockReversalRequested};
use shared_kernel::{Actor, Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CapNotice, ReversalCap, TicketRepository,
};
use crate::application::usecases::fixtures::integration;
use crate::application::usecases::fixtures::owner;
use crate::application::usecases::scale::set_auto_reversal::{
    SetScaleAutoReversalRequest, SetScaleAutoReversalUseCase,
};
use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};
use crate::application::usecases::ticket::month_of;
use crate::application::usecases::ticket::report_presence::{
    ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::application::usecases::ticket::resolve_scale_removals::{
    ResolveScaleRemovalsRequest, ResolveScaleRemovalsUseCase,
};
use crate::application::usecases::ticket::summarize_auto_reversals::{
    SummarizeAutoReversalsRequest, SummarizeAutoReversalsUseCase,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::{
    RemovalEventKind, RemovalOutcome, ReviewReason, ScaleRemovalStatus,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkDetail, TicketLinkKind};
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::testing::{PgWorld, actions, published};
use shared_kernel::events::{
    ScaleAutoReversalCapReached, ScaleAutoReversalsSummarized, TicketScaleRemovalToReview,
};

const MONTH_CLOSED_DOWN: &str =
    include_str!("../../../migrations/20270110120100_document_month_closed_review.down.sql");

struct Bench {
    pg: PgWorld,
    links: Arc<FakeTicketLinkDirectory>,
}

impl Bench {
    async fn new(pool: PgPool) -> Self {
        let pg = PgWorld::new(pool).await;
        Self {
            pg,
            links: Arc::new(FakeTicketLinkDirectory::default()),
        }
    }

    fn scales(&self) -> Arc<PgScaleRepository> {
        Arc::new(PgScaleRepository::new(self.pg.pool.clone()))
    }

    async fn turn_on(&self) {
        SetScaleAutoReversalUseCase::new(self.scales(), Arc::new(self.pg.world.memberships()))
            .handle(
                &owner(self.pg.company_id()),
                SetScaleAutoReversalRequest {
                    id: self.pg.world.scale.id(),
                    enabled: true,
                },
            )
            .await
            .unwrap();
        sqlx::query(
            "UPDATE weighing.scales
             SET presence_first_accepted_at = now() - interval '2 days',
                 auto_resolve_since = now() - interval '400 days'
             WHERE id = $1",
        )
        .bind(self.pg.world.scale.id())
        .execute(&self.pg.pool)
        .await
        .unwrap();
    }

    async fn answer(&self, ticket: Uuid, result: StockResult) {
        ApplyStockResultUseCase::new(self.pg.tickets(), self.pg.sources().aliases, self.scales())
            .handle(
                &Actor::system(None, self.pg.company_id()),
                ApplyStockResultRequest {
                    ticket_id: ticket,
                    result,
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "weighing.test",
                    },
                },
            )
            .await
            .unwrap();
    }

    async fn posted(&self, external_id: &str) -> Ticket {
        let mut request = self.pg.request();
        request.external_id = external_id.to_string();
        let ticket = self.pg.import(request).await;
        self.pg.link().await;
        crate::infra::jobs::request_ticket_stock(
            self.pg.pool.clone(),
            crate::infra::database::testing::open_months(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            self.pg.stored(ticket.id()).await.stock().status(),
            StockStatus::Requested
        );
        self.answer(
            ticket.id(),
            StockResult::Posted {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
            },
        )
        .await;
        ticket
    }

    async fn report(&self, external_id: &str, present: bool, seconds_ago: i64) {
        ReportScalePresenceUseCase::new(self.pg.tickets(), self.pg.sources())
            .handle(
                &integration(self.pg.company_id(), &["ticket:create"]),
                ReportScalePresenceRequest {
                    scale_id: self.pg.world.scale.id(),
                    external_id: external_id.to_string(),
                    present: Some(present),
                    observed_at: Some((Utc::now() - Duration::seconds(seconds_ago)).to_rfc3339()),
                    removed_at_scale_at: None,
                    backlog: false,
                    source: None,
                },
            )
            .await
            .unwrap();
    }

    async fn resolve(&self) -> usize {
        ResolveScaleRemovalsUseCase::new(
            self.pg.tickets(),
            self.scales(),
            self.pg.sources().aliases,
            self.links.clone(),
        )
        .handle(&Caller::system(None), ResolveScaleRemovalsRequest)
        .await
        .unwrap()
        .data
        .len()
    }
}

#[sqlx::test(migrations = false)]
async fn a_deleted_ticket_is_reverted_by_the_system_and_reposted_when_it_comes_back(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    bench.turn_on().await;
    bench.report("9001", false, 30).await;
    assert_eq!(
        bench
            .pg
            .stored(ticket.id())
            .await
            .pending_scale_removal()
            .unwrap()
            .status(),
        ScaleRemovalStatus::Open
    );

    assert_eq!(bench.resolve().await, 1);

    let reverting = bench.pg.stored(ticket.id()).await;
    assert_eq!(reverting.stock().status(), StockStatus::ReversalRequested);
    let removal = reverting.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::Reverting);
    assert!(removal.automatic());
    assert_eq!(
        published::<TicketStockReversalRequested>(&pool).await.len(),
        1
    );
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_reversal_requested")
            .await
            .len(),
        1
    );
    let used = bench
        .scales()
        .auto_reversal_volumes(
            bench.pg.company_id(),
            &[bench.pg.world.scale.id()],
            Utc::now(),
        )
        .await
        .unwrap()[&bench.pg.world.scale.id()];
    assert_eq!(used.used_last_24h, 1);

    bench.answer(ticket.id(), StockResult::Reversed).await;
    assert_eq!(bench.resolve().await, 1);
    assert_eq!(bench.resolve().await, 0);
    let excluded = bench.pg.stored(ticket.id()).await;
    let removal = excluded.pending_scale_removal().unwrap();
    assert_eq!(removal.outcome(), RemovalOutcome::ReversedBySystem);
    assert!(!removal.owes_links_recheck());

    bench.report("9001", true, 5).await;

    let back = bench.pg.stored(ticket.id()).await;
    assert_eq!(back.stock().status(), StockStatus::Requested);
    let removal = back.latest_scale_removal().unwrap();
    assert_eq!(removal.outcome(), RemovalOutcome::ReturnedReposted);
    assert!(removal.reposted_at().is_some());
    assert_eq!(
        removal.events().last().unwrap().kind(),
        RemovalEventKind::Reposted
    );
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_linked_ticket_goes_to_review_with_its_links_stored_and_one_message(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    bench.turn_on().await;
    bench.links.link(
        bench.pg.company_id(),
        ticket.id(),
        TicketLink {
            kind: TicketLinkKind::ServiceContract,
            reference: Some("CT-7".to_string()),
            record_id: Some(Uuid::now_v7()),
            detail: Some(TicketLinkDetail {
                contract_id: Some(Uuid::now_v7()),
                contract_number: Some("CT-7".to_string()),
                ..TicketLinkDetail::default()
            }),
        },
    );
    bench.report("9001", false, 30).await;

    bench.resolve().await;

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    let removal = stored.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
    assert_eq!(removal.reasons(), [ReviewReason::Linked]);
    assert_eq!(removal.links()[0].kind, TicketLinkKind::ServiceContract);
    assert_eq!(
        removal.links()[0]
            .detail
            .as_ref()
            .unwrap()
            .contract_number
            .as_deref(),
        Some("CT-7")
    );
    assert!(removal.notified_at().is_some());
    assert_eq!(
        published::<TicketScaleRemovalToReview>(&pool).await.len(),
        1
    );
    assert!(
        published::<TicketStockReversalRequested>(&pool)
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_owners_are_told_of_the_cap_once_and_a_second_notice_is_a_conflict(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    for index in 0..4 {
        let external_id = format!("90{index}");
        bench.posted(&external_id).await;
        bench.report(&external_id, false, 30).await;
    }

    bench.resolve().await;

    assert_eq!(
        published::<TicketStockReversalRequested>(&pool).await.len(),
        3
    );
    assert_eq!(
        published::<ScaleAutoReversalCapReached>(&pool).await.len(),
        1
    );
    let (notified,): (Option<chrono::DateTime<Utc>>,) =
        sqlx::query_as("SELECT auto_cap_notified_at FROM weighing.scales WHERE id = $1")
            .bind(bench.pg.world.scale.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(notified.is_some());
}

#[sqlx::test(migrations = false)]
async fn only_open_episodes_out_of_flight_and_unchecked_automatic_reversals_are_due(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    let open = bench.posted("9001").await;
    bench.report("9001", false, 30).await;
    let mut request = bench.pg.request();
    request.external_id = "9002".to_string();
    let in_flight = bench.pg.import(request).await;
    assert_eq!(in_flight.stock().status(), StockStatus::Requested);
    bench.report("9002", false, 30).await;
    let reviewed = bench.posted("9003").await;
    sqlx::query("UPDATE weighing.scales SET auto_resolve_since = NULL, auto_resolve_enabled_by_user_id = NULL WHERE id = $1")
        .bind(bench.pg.world.scale.id())
        .execute(&pool)
        .await
        .unwrap();
    bench.report("9003", false, 30).await;

    let due: Vec<Uuid> = bench
        .pg
        .tickets()
        .scale_removals_due(None, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|due| due.key.id)
        .collect();

    assert_eq!(due, [open.id()]);
    assert_eq!(
        bench.pg.stored(in_flight.id()).await.stock().status(),
        StockStatus::Requested
    );
    assert_eq!(
        bench
            .pg
            .stored(reviewed.id())
            .await
            .pending_scale_removal()
            .unwrap()
            .status(),
        ScaleRemovalStatus::InReview
    );
}

#[sqlx::test(migrations = false)]
async fn a_cap_notice_within_24_hours_is_refused_and_writes_nothing(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    sqlx::query(
        "UPDATE weighing.scales SET auto_cap_notified_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(bench.pg.world.scale.id())
    .execute(&pool)
    .await
    .unwrap();
    bench.report("9001", false, 30).await;
    let stored = bench.pg.stored(ticket.id()).await;
    let removal = stored.pending_scale_removal().unwrap().clone();

    let result = bench
        .pg
        .tickets()
        .save_scale_resolution(
            &stored,
            &removal,
            &[],
            Some(CapNotice {
                scale_id: bench.pg.world.scale.id(),
                at: Utc::now(),
            }),
            None,
        )
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        bench.pg.stored(ticket.id()).await.version(),
        stored.version()
    );
}

#[sqlx::test(migrations = false)]
async fn the_daily_summary_lists_the_automatic_reversals_of_the_day_once(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    bench.turn_on().await;
    bench.report("9001", false, 30).await;
    bench.resolve().await;
    bench.answer(ticket.id(), StockResult::Reversed).await;
    let day = Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let summarize = || async {
        SummarizeAutoReversalsUseCase::new(bench.pg.tickets())
            .handle(&Caller::system(None), SummarizeAutoReversalsRequest { day })
            .await
            .unwrap()
            .data
    };

    let sent = summarize().await;
    let again = summarize().await;

    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].ticket_count, 1);
    assert_eq!(sent[0].scale_codes, [ticket.scale_code().to_string()]);
    assert!(again.is_empty());
    assert_eq!(published::<ScaleAutoReversalsSummarized>(&pool).await, sent);
}

#[sqlx::test(migrations = false)]
async fn the_switch_is_stored_with_who_turned_it_on_and_read_back(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let scales = bench.scales();
    let owner = owner(bench.pg.company_id());

    SetScaleAutoReversalUseCase::new(scales.clone(), Arc::new(bench.pg.world.memberships()))
        .handle(
            &owner,
            SetScaleAutoReversalRequest {
                id: bench.pg.world.scale.id(),
                enabled: true,
            },
        )
        .await
        .unwrap();

    let stored = scales
        .find_by_id(bench.pg.company_id(), bench.pg.world.scale.id())
        .await
        .unwrap()
        .unwrap();
    assert!(stored.auto_resolve_since().is_some());
    assert_eq!(stored.auto_resolve_enabled_by_user_id(), owner.user_id());
    assert_eq!(
        actions(&pool, "weighing.scale.auto_reversal_set")
            .await
            .len(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversal_saved_over_the_cap_is_refused_inside_the_locked_transaction(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    for index in 0..3 {
        let external_id = format!("90{index}");
        bench.posted(&external_id).await;
        bench.report(&external_id, false, 30).await;
    }
    bench.resolve().await;
    let late = bench.posted("999").await;
    bench.report("999", false, 30).await;
    let mut resolved = bench.pg.stored(late.id()).await;
    resolved
        .resolve_scale_removal(Vec::new(), &[], Utc::now())
        .unwrap();
    let removal = resolved.pending_scale_removal().unwrap().clone();
    let cap = |limit| {
        Some(ReversalCap {
            scale_id: bench.pg.world.scale.id(),
            limit,
            at: Utc::now(),
        })
    };

    let refused = bench
        .pg
        .tickets()
        .save_scale_resolution(&resolved, &removal, &[], None, cap(3))
        .await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        bench
            .pg
            .stored(late.id())
            .await
            .pending_scale_removal()
            .unwrap()
            .status(),
        ScaleRemovalStatus::Open
    );
    bench
        .pg
        .tickets()
        .save_scale_resolution(&resolved, &removal, &[], None, cap(4))
        .await
        .unwrap();
    assert_eq!(
        bench
            .pg
            .stored(late.id())
            .await
            .pending_scale_removal()
            .unwrap()
            .status(),
        ScaleRemovalStatus::Reverting
    );
}

#[sqlx::test(migrations = false)]
async fn a_deletion_in_a_closed_month_stays_in_review_even_after_the_version_goes_back(
    pool: PgPool,
) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    let ticket = bench.posted("900").await;
    bench.report("900", false, 30).await;
    let month = month_of(ticket.second_weighing_at());
    bench.pg.closed_months.close(bench.pg.company_id(), month);
    let in_review = || async {
        bench
            .pg
            .tickets()
            .scale_review_summary(bench.pg.company_id())
            .await
            .unwrap()
            .removals
    };

    bench.resolve().await;

    let reasons = |ticket: Ticket| ticket.pending_scale_removal().unwrap().reasons().to_vec();
    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    assert_eq!(reasons(stored), [ReviewReason::MonthClosed]);
    assert_eq!(in_review().await, 1);

    sqlx::raw_sql(MONTH_CLOSED_DOWN)
        .execute(&pool)
        .await
        .unwrap();

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(reasons(stored), [ReviewReason::StockRejected]);
    assert_eq!(in_review().await, 1);
}
