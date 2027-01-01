use std::sync::Arc;

use chrono::{Duration, Utc};
use shared_kernel::events::{InboxEntry, TicketStockRequested, TicketStockReversalRequested};
use shared_kernel::{Actor, Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CapNotice, HeldTicket, ReversalCap, TicketRepository,
};
use crate::application::usecases::fixtures::integration;
use crate::application::usecases::fixtures::{nothing_linked, owner, scale};
use crate::application::usecases::scale::set_auto_reversal::{
    SetScaleAutoReversalRequest, SetScaleAutoReversalUseCase,
};
use crate::application::usecases::ticket::LastTried;
use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};
use crate::application::usecases::ticket::keep_scale_removal::{
    KeepScaleRemovalRequest, KeepScaleRemovalUseCase,
};
use crate::application::usecases::ticket::month_of;
use crate::application::usecases::ticket::register::RegisterTicketRequest;
use crate::application::usecases::ticket::report_presence::{
    ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::application::usecases::ticket::resolve_scale_removals::{
    ResolveScaleRemovalsRequest, ResolveScaleRemovalsUseCase,
};
use crate::application::usecases::ticket::revert::{RevertTicketRequest, RevertTicketUseCase};
use crate::application::usecases::ticket::revert_scale_removal::{
    RevertScaleRemovalRequest, RevertScaleRemovalUseCase,
};
use crate::application::usecases::ticket::set_scale_removal_reason::{
    SetScaleRemovalReasonRequest, SetScaleRemovalReasonUseCase,
};
use crate::application::usecases::ticket::summarize_auto_reversals::{
    SummarizeAutoReversalsRequest, SummarizeAutoReversalsUseCase,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::{
    RemovalOutcome, ReviewReason, ScaleRemovalStatus,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkDetail, TicketLinkKind};
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::testing::{PgWorld, action, actions, published};
use shared_kernel::events::{ScaleAutoReversalsSummarized, TicketScaleRemovalToReview};

const MONTH_CLOSED_DOWN: &str =
    include_str!("../../../migrations/20270118100200_document_month_closed_review.down.sql");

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
        sqlx::query(
            "UPDATE weighing.scales
             SET presence_first_accepted_at = now() - interval '2 days',
                 auto_resolve_since = now() - interval '400 days',
                 auto_resolve_enabled_by_user_id = $2
             WHERE id = $1",
        )
        .bind(self.pg.world.scale.id())
        .bind(Uuid::now_v7())
        .execute(&self.pg.pool)
        .await
        .unwrap();
    }

    /// An episode a version with the automatic reversal left waiting for the resolver.
    async fn left_open(&self, ticket: Uuid) {
        sqlx::query(
            "UPDATE weighing.ticket_scale_removals
             SET status = 'open', reasons = '{}', notified_at = NULL
             WHERE ticket_id = $1",
        )
        .bind(ticket)
        .execute(&self.pg.pool)
        .await
        .unwrap();
    }

    /// An episode a version with the automatic reversal left waiting for the stock.
    async fn left_reverting(&self, ticket: Uuid) {
        self.left_open(ticket).await;
        let mut stored = self.pg.stored(ticket).await;
        stored
            .resolve_scale_removal(Vec::new(), &[], Utc::now())
            .unwrap();
        let removal = stored.pending_scale_removal().unwrap().clone();
        self.pg
            .tickets()
            .save_scale_resolution(&stored, &removal, &[], None, None)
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
            self.pg.supplies.clone(),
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

    async fn refuse_by_the_month(&self, id: Uuid) {
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = 'rejected', stock_rejection = 'period_closed',
                 stock_movement_id = NULL
             WHERE ticket_id = $1",
        )
        .bind(id)
        .execute(&self.pg.pool)
        .await
        .unwrap();
    }

    /// A ticket that arrived while its month was closed.
    async fn arrived_in_the_closed_month(
        &self,
        external_id: &str,
        change: impl FnOnce(&mut RegisterTicketRequest),
    ) -> Uuid {
        let mut request = self.pg.request();
        request.external_id = external_id.to_string();
        change(&mut request);
        let id = self.pg.import(request).await.id();
        self.refuse_by_the_month(id).await;
        id
    }

    /// The tickets the reopened month lets into the stock, oldest first.
    async fn free(&self) -> Vec<Uuid> {
        let tickets = self.pg.tickets();
        let month = month_of(self.pg.request().second_weighing_at);
        let months = tickets.months_awaited().await.unwrap();
        let keys = tickets
            .awaiting_months(&[(self.pg.company_id(), month)], None, 10)
            .await
            .unwrap();
        assert_eq!(months.is_empty(), keys.is_empty());
        keys.iter().map(|key| key.id).collect()
    }

    async fn held(&self, ids: &[Uuid]) -> Vec<Uuid> {
        self.pg
            .tickets()
            .old_ones_in_review(self.pg.company_id(), ids)
            .await
            .unwrap()
            .iter()
            .map(|held| held.ticket_id)
            .collect()
    }

    /// The load 901 is in the stock and its month closes; then arrive its deletion and the loads
    /// 902 to 907, alike, the last one being 901 weighed again. The month is open again.
    async fn day_with_a_deleted_load(&self) -> (Uuid, Vec<Uuid>) {
        let deleted = self.posted("901").await.id();
        let mut waiting = Vec::new();
        for external_id in ["902", "903", "904", "905", "906", "907"] {
            waiting.push(self.arrived_in_the_closed_month(external_id, |_| {}).await);
        }
        assert_eq!(self.free().await, waiting);
        self.report("901", false, 30).await;
        assert!(self.free().await.is_empty());
        (deleted, waiting)
    }

    /// "Aceitar" on the deletion, which the stock has yet to answer.
    async fn accept(&self, deleted: Uuid) {
        RevertScaleRemovalUseCase::new(self.pg.tickets(), self.pg.sources(), nothing_linked())
            .handle(
                &owner(self.pg.company_id()),
                RevertScaleRemovalRequest {
                    id: deleted,
                    reason: Some("wrong_weight_redone".to_string()),
                    note: None,
                    redo_ticket_id: None,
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
        .handle(
            &Caller::system(None),
            ResolveScaleRemovalsRequest {
                last_tried: &LastTried::default(),
            },
        )
        .await
        .unwrap()
        .data
        .len()
    }
}

#[sqlx::test(migrations = false)]
async fn a_deleted_ticket_waits_in_review_in_the_stock_even_with_the_old_setting_on(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    let left = bench.posted("9002").await;
    bench.turn_on().await;
    bench.report("9001", false, 30).await;
    bench.report("9002", false, 30).await;
    bench.left_open(left.id()).await;

    assert_eq!(bench.resolve().await, 2);
    assert_eq!(bench.resolve().await, 0);

    for id in [ticket.id(), left.id()] {
        let stored = bench.pg.stored(id).await;
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
    }
    assert!(
        published::<TicketStockReversalRequested>(&pool)
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversal_under_way_when_the_version_changed_ends_in_review_even_if_it_comes_back(
    pool: PgPool,
) {
    let bench = Bench::new(pool.clone()).await;
    let after = bench.posted("9001").await;
    let during = bench.posted("9002").await;
    for (ticket, external_id) in [(&after, "9001"), (&during, "9002")] {
        bench.report(external_id, false, 30).await;
        bench.left_reverting(ticket.id()).await;
    }
    let requested = published::<TicketStockRequested>(&pool).await.len();
    bench.report("9002", true, 20).await;

    bench.answer(after.id(), StockResult::Reversed).await;
    bench.answer(during.id(), StockResult::Reversed).await;
    bench.resolve().await;
    bench.report("9001", true, 5).await;
    bench.resolve().await;

    assert_eq!(bench.resolve().await, 0);
    for id in [after.id(), during.id()] {
        let stored = bench.pg.stored(id).await;
        assert_eq!(stored.stock().status(), StockStatus::Reverted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.outcome(), RemovalOutcome::Pending);
        assert!(removal.reversed_at().is_some());
        assert!(removal.is_back_in_review());
    }
    assert_eq!(
        published::<TicketStockRequested>(&pool).await.len(),
        requested
    );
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
            allocated: false,
        },
    );
    bench.report("9001", false, 30).await;

    bench.resolve().await;

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    let removal = stored.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
    assert_eq!(
        removal.reasons(),
        [ReviewReason::AutoOff, ReviewReason::Linked]
    );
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
async fn open_episodes_out_of_flight_and_reviews_without_their_links_are_due(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let open = bench.posted("9001").await;
    bench.report("9001", false, 30).await;
    bench.left_open(open.id()).await;
    let mut request = bench.pg.request();
    request.external_id = "9002".to_string();
    let in_flight = bench.pg.import(request).await;
    assert_eq!(in_flight.stock().status(), StockStatus::Requested);
    bench.report("9002", false, 30).await;
    bench.left_open(in_flight.id()).await;
    let reviewed = bench.posted("9003").await;
    bench.report("9003", false, 30).await;
    let due = || async {
        bench
            .pg
            .tickets()
            .scale_removals_due(None, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|due| due.key.id)
            .collect::<Vec<Uuid>>()
    };

    assert_eq!(due().await, [open.id(), reviewed.id()]);

    bench.resolve().await;

    assert!(due().await.is_empty());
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
    bench.report("9001", false, 30).await;
    bench.left_reverting(ticket.id()).await;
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
async fn an_old_setting_is_read_back_and_turned_off(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    let scales = bench.scales();
    let stored = || async {
        scales
            .find_by_id(bench.pg.company_id(), bench.pg.world.scale.id())
            .await
            .unwrap()
            .unwrap()
    };
    assert!(stored().await.auto_resolve_since().is_some());

    SetScaleAutoReversalUseCase::new(scales.clone(), Arc::new(bench.pg.world.memberships()))
        .handle(
            &owner(bench.pg.company_id()),
            SetScaleAutoReversalRequest {
                id: bench.pg.world.scale.id(),
                enabled: false,
            },
        )
        .await
        .unwrap();

    let off = stored().await;
    assert!(off.auto_resolve_since().is_none());
    assert!(off.auto_resolve_enabled_by_user_id().is_none());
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
    for index in 0..3 {
        let external_id = format!("90{index}");
        let ticket = bench.posted(&external_id).await;
        bench.report(&external_id, false, 30).await;
        bench.left_reverting(ticket.id()).await;
    }
    let late = bench.posted("999").await;
    bench.report("999", false, 30).await;
    bench.left_open(late.id()).await;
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
async fn a_deletion_after_a_return_is_stored_in_the_history_of_the_same_review(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    bench.report("9001", false, 30).await;
    bench.left_reverting(ticket.id()).await;
    bench.answer(ticket.id(), StockResult::Reversed).await;
    bench.resolve().await;
    bench.report("9001", true, 20).await;
    let back = bench.pg.stored(ticket.id()).await;
    assert!(back.pending_scale_removal().unwrap().is_back_in_review());

    bench.report("9001", false, 10).await;

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.version(), back.version() + 1);
    assert_eq!(stored.scale_removals().len(), 1);
    let removal = stored.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
    assert!(!removal.is_back_in_review());
    assert_eq!(
        removal.events().len(),
        back.pending_scale_removal().unwrap().events().len() + 1
    );
    assert_eq!(
        actions(&pool, "weighing.ticket.scale_removal_detected")
            .await
            .len(),
        2
    );
}

#[sqlx::test(migrations = false)]
async fn the_redo_of_a_ticket_in_review_waits_for_the_persons_decision(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let old = bench.posted("900").await;
    let new = bench.posted("901").await;
    bench.refuse_by_the_month(new.id()).await;
    let free = || bench.free();
    assert_eq!(free().await, [new.id()]);

    bench.report("900", false, 30).await;
    assert!(free().await.is_empty());
    let summary = bench
        .pg
        .tickets()
        .scale_review_summary(bench.pg.company_id(), &[])
        .await
        .unwrap();
    assert_eq!((summary.removals, summary.months_closed), (1, 1));
    sqlx::query("UPDATE weighing.tickets SET scale_code = 'S-900' WHERE id = $1")
        .bind(old.id())
        .execute(&pool)
        .await
        .unwrap();
    let tickets = bench.pg.tickets();
    let ids = [old.id(), new.id()];
    let held = [HeldTicket {
        ticket_id: new.id(),
        old_id: old.id(),
        old_code: "S-900".to_string(),
    }];
    assert_eq!(
        tickets
            .old_ones_in_review(bench.pg.company_id(), &ids)
            .await
            .unwrap(),
        held
    );
    assert!(
        tickets
            .old_ones_in_review(Uuid::now_v7(), &ids)
            .await
            .unwrap()
            .is_empty()
    );

    let mark = |status: &'static str, marked: bool| {
        sqlx::query(
            "UPDATE weighing.ticket_stock
             SET stock_status = $2, stock_rejection = CASE WHEN $3 THEN NULL ELSE 'period_closed' END,
                 not_posted_at = CASE WHEN $3 THEN now() END,
                 not_posted_by_user_id = CASE WHEN $3 THEN gen_random_uuid() END,
                 not_posted_reason = CASE WHEN $3 THEN 'Venda digitada' END,
                 covered_by = CASE WHEN $3 THEN 'movement' END,
                 covered_by_id = CASE WHEN $3 THEN gen_random_uuid() END
             WHERE ticket_id = $1",
        )
        .bind(new.id())
        .bind(status)
        .bind(marked)
        .execute(&pool)
    };
    mark("skipped", true).await.unwrap();
    assert!(free().await.is_empty());
    assert_eq!(
        tickets
            .old_ones_in_review(bench.pg.company_id(), &ids)
            .await
            .unwrap(),
        held
    );
    mark("rejected", false).await.unwrap();

    let pair = "INSERT INTO weighing.ticket_scale_redos
                  (id, old_ticket_id, new_ticket_id, status, suggested_at)
                VALUES ($1, $2, $3, 'suggested', now())";
    sqlx::query(pair)
        .bind(Uuid::now_v7())
        .bind(old.id())
        .bind(new.id())
        .execute(&pool)
        .await
        .unwrap();
    assert!(free().await.is_empty());

    sqlx::raw_sql(
        "UPDATE weighing.ticket_scale_redos SET status = 'rejected', resolved_at = now()",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(free().await, [new.id()]);
    assert!(
        tickets
            .old_ones_in_review(bench.pg.company_id(), &ids)
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::raw_sql("DELETE FROM weighing.ticket_scale_redos")
        .execute(&pool)
        .await
        .unwrap();
    assert!(free().await.is_empty());
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'reverted', stock_movement_id = NULL
         WHERE ticket_id = $1",
    )
    .bind(old.id())
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(free().await, [new.id()]);
}

#[sqlx::test(migrations = false)]
async fn only_a_like_ticket_received_within_48_hours_waits_for_the_deleted_one(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    bench.posted("900").await;
    let like = bench.arrived_in_the_closed_month("901", |_| {}).await;
    let other_direction = bench
        .arrived_in_the_closed_month("902", |request| request.direction = "outbound".to_string())
        .await;
    let other_producer = bench
        .arrived_in_the_closed_month("903", |request| {
            request.participants[0].external_id = "16".to_string();
        })
        .await;
    let other_product = bench
        .arrived_in_the_closed_month("904", |request| {
            request.product.as_mut().unwrap().external_id = "4".to_string();
        })
        .await;
    let on_the_other_scale = bench.arrived_in_the_closed_month("905", |_| {}).await;
    let other_scale = scale(bench.pg.company_id(), "Balança do silo");
    bench
        .scales()
        .register(&other_scale, &action(other_scale.id()))
        .await
        .unwrap();
    sqlx::query("UPDATE weighing.tickets SET scale_id = $2 WHERE id = $1")
        .bind(on_the_other_scale)
        .bind(other_scale.id())
        .execute(&pool)
        .await
        .unwrap();
    let others = [
        other_direction,
        other_producer,
        other_product,
        on_the_other_scale,
    ];

    bench.report("900", false, 30).await;

    assert_eq!(bench.free().await, others);
    let mut everyone = others.to_vec();
    everyone.push(like);
    assert_eq!(bench.held(&everyone).await, [like]);

    for (received, deleted_at_the_scale, waits) in [
        (-49, None, false),
        (-47, None, true),
        (47, None, true),
        (49, None, false),
        (0, Some(-47), true),
        (0, Some(-49), false),
    ] {
        sqlx::query(
            "WITH removal AS (
               UPDATE weighing.ticket_scale_removals
               SET removed_at_scale_at = detected_at + make_interval(hours => $3)
               RETURNING detected_at)
             UPDATE weighing.tickets
             SET created_at = removal.detected_at + make_interval(hours => $2)
             FROM removal
             WHERE id = $1",
        )
        .bind(like)
        .bind(received)
        .bind(deleted_at_the_scale)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            bench.held(&[like]).await.contains(&like),
            waits,
            "received at {received} h, deleted at {deleted_at_the_scale:?} h"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_day_held_by_a_deleted_load_enters_whole_once_the_deletion_is_accepted(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let (deleted, waiting) = bench.day_with_a_deleted_load().await;

    bench.accept(deleted).await;
    assert!(bench.free().await.is_empty());

    bench.answer(deleted, StockResult::Reversed).await;
    assert_eq!(bench.free().await, waiting);
}

#[sqlx::test(migrations = false)]
async fn pairing_the_deleted_load_by_hand_leaves_only_its_redo_waiting(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let (deleted, waiting) = bench.day_with_a_deleted_load().await;
    let (redo, others) = waiting.split_last().unwrap();

    SetScaleRemovalReasonUseCase::new(bench.pg.tickets(), bench.pg.sources())
        .handle(
            &owner(bench.pg.company_id()),
            SetScaleRemovalReasonRequest {
                id: deleted,
                reason: Some("wrong_weight_redone".to_string()),
                note: None,
                redo_ticket_id: Some(*redo),
            },
        )
        .await
        .unwrap();
    assert_eq!(bench.free().await, others);
    assert_eq!(bench.held(&waiting).await, [*redo]);

    bench.accept(deleted).await;
    bench.answer(deleted, StockResult::Reversed).await;
    assert_eq!(bench.free().await, waiting);
}

#[sqlx::test(migrations = false)]
async fn a_deleted_load_whose_grain_was_sold_is_kept_then_undone_after_the_day_enters(
    pool: PgPool,
) {
    let bench = Bench::new(pool).await;
    let (deleted, waiting) = bench.day_with_a_deleted_load().await;
    let sold = StockResult::ReversalRejected {
        code: "insufficient_stock".to_string(),
        title_id: None,
    };

    bench.accept(deleted).await;
    bench.answer(deleted, sold).await;
    let removal = bench.pg.stored(deleted).await;
    let removal = removal.pending_scale_removal().unwrap();
    assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
    assert!(removal.reasons().contains(&ReviewReason::InsufficientStock));
    assert!(bench.free().await.is_empty());

    KeepScaleRemovalUseCase::new(bench.pg.tickets(), bench.pg.sources())
        .handle(
            &owner(bench.pg.company_id()),
            KeepScaleRemovalRequest {
                id: deleted,
                reason: Some("truck_cancelled".to_string()),
                note: None,
                redo_ticket_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(bench.free().await, waiting);

    let undone = RevertTicketUseCase::new(bench.pg.tickets(), bench.pg.sources(), nothing_linked())
        .handle(
            &owner(bench.pg.company_id()),
            RevertTicketRequest {
                id: deleted,
                reason: "Carga excluída na balança".to_string(),
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(undone.stock().status(), StockStatus::ReversalRequested);
}

#[sqlx::test(migrations = false)]
async fn a_deletion_in_a_closed_month_stays_in_review_even_after_the_version_goes_back(
    pool: PgPool,
) {
    let bench = Bench::new(pool.clone()).await;
    bench.turn_on().await;
    let ticket = bench.posted("900").await;
    bench.report("900", false, 30).await;
    bench.left_open(ticket.id()).await;
    let month = month_of(ticket.second_weighing_at());
    bench.pg.closed_months.close(bench.pg.company_id(), month);
    let in_review = || async {
        bench
            .pg
            .tickets()
            .scale_review_summary(bench.pg.company_id(), &[])
            .await
            .unwrap()
            .removals
    };

    bench.resolve().await;

    let reasons = |ticket: Ticket| ticket.pending_scale_removal().unwrap().reasons().to_vec();
    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    assert_eq!(
        reasons(stored),
        [ReviewReason::AutoOff, ReviewReason::MonthClosed]
    );
    assert_eq!(in_review().await, 1);

    sqlx::raw_sql(MONTH_CLOSED_DOWN)
        .execute(&pool)
        .await
        .unwrap();

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        reasons(stored),
        [ReviewReason::AutoOff, ReviewReason::StockRejected]
    );
    assert_eq!(in_review().await, 1);
}
