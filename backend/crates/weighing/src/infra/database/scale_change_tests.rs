use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
use crate::application::ports::fakes::scale_program_source::FakeScaleProgramSource;
use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
use crate::application::ports::scale_program_source::ScaleProgramManifest;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    ReversalCap, TicketFilter, TicketRepository,
};
use crate::application::usecases::fixtures::{
    integration, nothing_linked, owner, suggested_before,
};
use crate::application::usecases::ticket::apply_stock_result::{
    ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
};
use crate::application::usecases::ticket::decide_scale_change::{
    DecideScaleChangeRequest, DecideScaleChangeUseCase, ScaleChangeDecision,
};
use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
use crate::application::usecases::ticket::register::{
    RegisterTicketRequest, RegisterTicketResponse, RegisterTicketUseCase,
};
use crate::application::usecases::ticket::report_presence::{
    ReportScalePresenceRequest, ReportScalePresenceUseCase,
};
use crate::application::usecases::ticket::update::{
    ParticipantChoice, UpdateTicketRequest, UpdateTicketUseCase,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::entities::ticket_change::{CorrectionSource, FieldValue};
use crate::enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
use crate::enterprise::value_objects::scale_review::{
    RedoStatus, ReviewReason, ScaleChangeStatus, ScaleReview,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::manual_exits::fakes::FakeManualExits;
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::testing::PgWorld;
use crate::infra::jobs::ScaleChangesCursor;

struct Bench {
    pg: PgWorld,
    harvest: Uuid,
}

impl Bench {
    async fn new(pool: PgPool) -> Self {
        let pg = PgWorld::new(pool).await;
        sqlx::query(
            "UPDATE weighing.scales SET auto_resolve_since = now() - interval '400 days',
                    auto_resolve_enabled_by_user_id = $2
             WHERE id = $1",
        )
        .bind(pg.world.scale.id())
        .bind(Uuid::now_v7())
        .execute(&pg.pool)
        .await
        .unwrap();
        Self {
            harvest: pg.world.harvest,
            pg,
        }
    }

    async fn answer(&self, ticket: Uuid, result: StockResult) {
        ApplyStockResultUseCase::new(
            self.pg.tickets(),
            self.pg.sources().aliases,
            Arc::new(PgScaleRepository::new(self.pg.pool.clone())),
        )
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
        self.answer(
            ticket.id(),
            StockResult::PostedIn {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
                harvest: Some(Some(self.harvest)),
                residue: None,
            },
        )
        .await;
        self.pg.stored(ticket.id()).await
    }

    async fn send(
        &self,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        RegisterTicketUseCase::new(self.pg.tickets(), self.pg.sources())
            .handle(
                &integration(self.pg.company_id(), &["ticket:create"]),
                request,
            )
            .await
    }

    async fn run_jobs(&self) {
        self.run_jobs_from(Arc::default()).await;
    }

    async fn run_jobs_from(&self, cursor: Arc<ScaleChangesCursor>) {
        crate::infra::jobs::resolve_scale_removals(
            self.pg.pool.clone(),
            Arc::new(FakeTicketLinkDirectory::default()),
            crate::infra::database::testing::open_months(),
            self.pg.supplies.clone(),
            None,
            cursor,
        )
        .await
        .unwrap();
    }
}

fn weight(external_id: &str, gross: i32, event_id: &str, pg: &PgWorld) -> RegisterTicketRequest {
    let mut request = pg.request();
    request.external_id = external_id.to_string();
    request.gross_weight_kg = gross;
    request.event_id = Some(event_id.to_string());
    request
}

fn in_stock(result: Result<RegisterTicketResponse, UseCaseError>) {
    match result {
        Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "ticket_in_stock"),
        Err(other) => panic!("expected ticket_in_stock, got {other:?}"),
        Ok(_) => panic!("expected ticket_in_stock, got Ok"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_weight_changed_at_the_scale_is_applied_only_by_a_person_through_the_database(
    pool: PgPool,
) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    assert_eq!(ticket.stock().posted_harvest(), Some(Some(bench.harvest)));

    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    let held = bench.pg.stored(ticket.id()).await;
    let change = held.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Open);
    assert_eq!(change.changes()[0].after, FieldValue::Kilograms(33_100));

    bench.run_jobs().await;
    let reviewed = bench.pg.stored(ticket.id()).await;
    assert_eq!(reviewed.stock().status(), StockStatus::Posted);
    assert_eq!(reviewed.gross_weight_kg(), 33_000);
    let change = reviewed.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
    let scale_id = bench.pg.world.scale.id();
    let used = PgScaleRepository::new(bench.pg.pool.clone())
        .auto_reversal_volumes(bench.pg.company_id(), &[scale_id], Utc::now())
        .await
        .unwrap()
        .remove(&scale_id)
        .unwrap()
        .used_last_24h;
    assert_eq!(used, 0);

    DecideScaleChangeUseCase::new(
        bench.pg.tickets(),
        bench.pg.sources(),
        nothing_linked(),
        ScaleChangeDecision::Apply,
    )
    .handle(
        &owner(bench.pg.company_id()),
        DecideScaleChangeRequest {
            id: ticket.id(),
            reason: "Conferido no papel".to_string(),
        },
    )
    .await
    .unwrap();

    bench.answer(ticket.id(), StockResult::Reversed).await;
    let applied = bench.pg.stored(ticket.id()).await;
    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(applied.stock().status(), StockStatus::Requested);
    let change = applied.latest_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Applied);
    assert_eq!(change.decision_reason(), Some("Conferido no papel"));
    let correction = applied.corrections().last().unwrap();
    assert_eq!(correction.source(), CorrectionSource::Scale);
    assert_eq!(
        correction.changes().unwrap()[0].before,
        FieldValue::Kilograms(33_000)
    );

    let retried = bench
        .send(weight("9001", 33_100, "e-2", &bench.pg))
        .await
        .unwrap();
    assert_eq!(retried.data.gross_weight_kg(), 33_100);
}

#[sqlx::test(migrations = false)]
async fn a_change_is_applied_out_of_the_stock_when_the_note_got_a_purchase_meanwhile(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    bench.run_jobs().await;
    DecideScaleChangeUseCase::new(
        bench.pg.tickets(),
        bench.pg.sources(),
        nothing_linked(),
        ScaleChangeDecision::Apply,
    )
    .handle(
        &owner(bench.pg.company_id()),
        DecideScaleChangeRequest {
            id: ticket.id(),
            reason: "Conferido no papel".to_string(),
        },
    )
    .await
    .unwrap();
    bench
        .pg
        .supplies
        .tie(bench.pg.company_id(), ticket.id(), "4820");

    bench.answer(ticket.id(), StockResult::Reversed).await;

    let applied = bench.pg.stored(ticket.id()).await;
    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(
        applied.latest_scale_change().unwrap().status(),
        ScaleChangeStatus::Applied
    );
    assert_eq!(applied.stock().status(), StockStatus::Rejected);
    assert_eq!(
        applied.stock().rejection(),
        Some("ticket_note_has_purchase")
    );
}

#[sqlx::test(migrations = false)]
async fn the_job_starts_where_its_last_run_stopped_and_from_the_oldest_after_the_end(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    let due = bench.pg.tickets().scale_changes_due(None, 1).await.unwrap();
    let cursor = Arc::new(ScaleChangesCursor::default());
    cursor.changes.set(Some(due[0]));

    for status in [ScaleChangeStatus::Open, ScaleChangeStatus::InReview] {
        bench.run_jobs_from(cursor.clone()).await;

        let stored = bench.pg.stored(ticket.id()).await;
        assert_eq!(stored.pending_scale_change().unwrap().status(), status);
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_reversed_under_the_cap_is_not_counted_against_itself(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let other = bench.posted("9002").await;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_changes
           (id, ticket_id, fingerprint, changes, detected_at, status, automatic,
            reversal_requested_at, created_at)
         SELECT gen_random_uuid(), $1, 'fp',
                '[{\"field\":\"gross_weight_kg\",\"before\":\"1\",\"after\":\"2\"}]'::jsonb,
                now(), 'superseded', true, now(), now()
         FROM generate_series(1, 2)",
    )
    .bind(other.id())
    .execute(&bench.pg.pool)
    .await
    .unwrap();
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);

    let mut reversed = bench.pg.stored(ticket.id()).await;
    reversed
        .revert_for_scale_change(Utc::now())
        .unwrap()
        .unwrap();
    bench
        .pg
        .tickets()
        .save_scale_change_resolution(
            &reversed,
            &[],
            None,
            Some(ReversalCap {
                scale_id: bench.pg.world.scale.id(),
                limit: 3,
                at: Utc::now(),
            }),
        )
        .await
        .unwrap();

    let stored = bench.pg.stored(ticket.id()).await;
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Reverting);
    assert!(change.automatic());
}

#[sqlx::test(migrations = false)]
async fn a_change_in_review_is_listed_and_counted(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    let producer = || {
        let mut request = weight("9001", 33_000, "e-2", &bench.pg);
        request.participants[0].external_id = "16".to_string();
        request
    };
    in_stock(bench.send(producer()).await);
    let version = bench.pg.stored(ticket.id()).await.version();
    in_stock(bench.send(producer()).await);
    let mut renamed = producer();
    renamed.event_id = Some("e-3".to_string());
    renamed.tractor_plate = Some("XYZ9A88".to_string());
    in_stock(bench.send(renamed).await);
    let episodes: Vec<(String,)> =
        sqlx::query_as("SELECT status FROM weighing.ticket_scale_changes ORDER BY detected_at")
            .fetch_all(&bench.pg.pool)
            .await
            .unwrap();
    assert_eq!(episodes, [("in_review".to_string(),)]);
    assert_eq!(bench.pg.stored(ticket.id()).await.version(), version + 1);

    let held = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        held.pending_scale_change().unwrap().reasons(),
        [ReviewReason::ProducerChange]
    );
    let page = bench
        .pg
        .tickets()
        .list(
            bench.pg.company_id(),
            &TicketFilter {
                scale_review: Some(ScaleReview::Change),
                ..TicketFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id(), ticket.id());
    let summary = bench
        .pg
        .tickets()
        .scale_review_summary(bench.pg.company_id(), &[])
        .await
        .unwrap();
    assert_eq!(summary.changes, 1);
}

#[sqlx::test(migrations = false)]
async fn the_routes_list_and_count_a_change_in_review_alike(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    let mut producer = weight("9001", 33_000, "e-2", &bench.pg);
    producer.participants[0].external_id = "16".to_string();
    let world = &bench.pg.world;
    let router = crate::infra::http::router(
        bench.pg.pool.clone(),
        Arc::new(world.partners()),
        Arc::new(world.products()),
        Arc::new(world.harvests()),
        Arc::new(world.memberships()),
        AwaitingAlertMode::Hourly,
        Arc::new(FakeScaleProgramSource::answering(
            ScaleProgramManifest::NotConfigured,
        )),
        Arc::new(FakeClosedHarvests::default()),
        Arc::new(FakeManualExits::default()),
        crate::infra::database::testing::open_months(),
        bench.pg.supplies.clone(),
        nothing_linked(),
    );
    let get = async |uri: &str| -> Value {
        let mut request = Request::get(uri).body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(owner(bench.pg.company_id()));
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    };
    let summary = get("/scale-reviews/summary").await;
    assert_eq!(summary["data"]["changes"], 0);

    in_stock(bench.send(producer).await);

    let listed = get("/tickets?scale_review=change").await;
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["id"], ticket.id().to_string());
    let summary = get("/scale-reviews/summary").await;
    assert_eq!(
        summary["data"],
        json!({ "removals": 0, "changes": 1, "reasons_pending": 0, "months_closed": 0,
                "awaiting_links": 0, "rejected": 0,
                "possible_duplicates": 0, "single_discounts": 1, "can_decide": true,
                "ticket_ids": {
                    "removals": [], "changes": [ticket.id()], "reasons_pending": [],
                    "months_closed": [], "awaiting_links": [], "rejected": [],
                    "possible_duplicates": [], "awaiting_approval": [],
                    "single_discounts": [ticket.id()]
                } })
    );
}

#[sqlx::test(migrations = false)]
async fn no_job_links_a_deleted_ticket_to_the_one_made_again_and_a_pair_from_before_stays(
    pool: PgPool,
) {
    let bench = Bench::new(pool).await;
    let (old, new) = deleted_and_made_again(&bench).await;
    let read = async || {
        GetTicketUseCase::new(bench.pg.tickets(), bench.pg.sources())
            .handle(
                &owner(bench.pg.company_id()),
                GetTicketRequest { id: old.id() },
            )
            .await
            .unwrap()
    };

    bench.run_jobs().await;

    let got = read().await;
    assert!(got.redos.is_empty());
    assert!(got.data.pending_scale_removal().unwrap().reason().is_none());

    let pair = suggested_before(bench.pg.tickets().as_ref(), &old, new.id()).await;
    bench.run_jobs().await;

    let got = read().await;
    assert_eq!(got.redos.len(), 1);
    assert_eq!(got.redos[0].redo.id(), pair);
    assert_eq!(got.redos[0].redo.status(), RedoStatus::Suggested);
    assert_eq!(got.redos[0].redo.new_ticket_id(), new.id());
    assert_eq!(got.redos[0].other_scale_code, new.scale_code());
    assert_eq!(got.redos[0].difference_grams, 120_000);
    assert!(got.data.pending_scale_removal().unwrap().reason().is_none());
    let from_new = bench
        .pg
        .tickets()
        .find_redos(bench.pg.company_id(), new.id())
        .await
        .unwrap();
    assert_eq!(from_new[0].difference_grams, 120_000);
    assert!(
        bench
            .pg
            .tickets()
            .find_redos(Uuid::now_v7(), new.id())
            .await
            .unwrap()
            .is_empty()
    );
    let files =
        crate::infra::database::export::export_company(&bench.pg.pool, bench.pg.company_id())
            .await
            .unwrap();
    let redos = files
        .iter()
        .find(|entry| entry.path() == "balanca/tickets_refeitos_na_balanca.csv")
        .unwrap();
    let text = String::from_utf8_lossy(redos.bytes()).to_string();
    assert!(text.contains(&old.id().to_string()));
    assert!(text.contains(&new.id().to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_change_episodes_are_exported_with_the_company(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);

    let files =
        crate::infra::database::export::export_company(&bench.pg.pool, bench.pg.company_id())
            .await
            .unwrap();

    let changes = files
        .iter()
        .find(|entry| entry.path() == "balanca/alteracoes_na_balanca_dos_tickets.csv")
        .unwrap();
    let text = String::from_utf8_lossy(changes.bytes()).to_string();
    assert!(text.contains(&ticket.id().to_string()));
    assert!(text.contains("gross_weight_kg"));
}

async fn deleted_and_made_again(bench: &Bench) -> (Ticket, Ticket) {
    let old = bench.posted("9001").await;
    report_deleted(bench, "9001").await;
    let mut again = bench.pg.request();
    again.external_id = "9002".to_string();
    again.gross_weight_kg = 33_120;
    (old, bench.pg.import(again).await)
}

async fn report_deleted(bench: &Bench, external_id: &str) {
    ReportScalePresenceUseCase::new(bench.pg.tickets(), bench.pg.sources())
        .handle(
            &integration(bench.pg.company_id(), &["ticket:create"]),
            ReportScalePresenceRequest {
                scale_id: bench.pg.world.scale.id(),
                external_id: external_id.to_string(),
                present: Some(false),
                observed_at: Some((Utc::now() - Duration::seconds(30)).to_rfc3339()),
                removed_at_scale_at: None,
                backlog: false,
                source: None,
            },
        )
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn no_participant_name_is_copied_into_the_change_or_correction_history(pool: PgPool) {
    let bench = Bench::new(pool).await;
    bench.posted("9001").await;
    let mut request = weight("9001", 33_100, "e-2", &bench.pg);
    request.participants[0].external_id = "16".to_string();
    request.participants[0].name = "Produtor Sigiloso".to_string();
    request.participants[1].external_id = "8".to_string();
    request.participants[1].name = "Motorista Sigiloso".to_string();
    request.tractor_plate = Some("XYZ9A88".to_string());
    in_stock(bench.send(request).await);

    let stored: Vec<(String,)> = sqlx::query_as(
        "SELECT changes::text FROM weighing.ticket_scale_changes
         UNION ALL
         SELECT changes::text FROM weighing.ticket_corrections WHERE changes IS NOT NULL",
    )
    .fetch_all(&bench.pg.pool)
    .await
    .unwrap();

    assert!(stored.len() >= 2);
    for (text,) in &stored {
        assert!(!text.contains("Sigiloso"), "{text}");
    }
    assert!(stored.iter().any(|(text,)| text.contains("XYZ9A88")));
}

async fn correct_by_hand(bench: &Bench, request: UpdateTicketRequest) {
    UpdateTicketUseCase::new(bench.pg.tickets(), bench.pg.sources())
        .handle(&owner(bench.pg.company_id()), request)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn only_the_new_weight_waits_and_the_producer_and_plate_of_a_person_stay(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench
        .pg
        .import(weight("9001", 33_000, "e-1", &bench.pg))
        .await;
    let mut other = weight("9002", 33_000, "e-2", &bench.pg);
    other.participants[0].external_id = "16".to_string();
    other.participants[0].name = "Ana".to_string();
    let other = bench.pg.import(other).await;
    let ana = other.participant(PartnerType::Producer).unwrap().alias_id();
    correct_by_hand(
        &bench,
        UpdateTicketRequest {
            tractor_plate: Some(Some("XYZ9A88".to_string())),
            participants: vec![ParticipantChoice {
                partner_type: PartnerType::Producer,
                alias_id: Some(ana),
            }],
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        },
    )
    .await;

    let mut request = weight("9001", 33_100, "e-3", &bench.pg);
    request.participants[1].name = "JOSÉ".to_string();
    in_stock(bench.send(request).await);

    let stored = bench.pg.stored(ticket.id()).await;
    let role = |partner_type| stored.participant(partner_type).unwrap();
    assert_eq!(role(PartnerType::Producer).alias_id(), ana);
    assert_eq!(role(PartnerType::Driver).name(), Some("JOSÉ"));
    assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A88");
    let waiting = stored.pending_scale_change().unwrap().changes();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].field, "gross_weight_kg");
}

#[sqlx::test(migrations = false)]
async fn a_correction_older_than_the_history_stays_when_only_the_driver_changes(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    correct_by_hand(
        &bench,
        UpdateTicketRequest {
            tractor_plate: Some(Some("XYZ9A88".to_string())),
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        },
    )
    .await;
    sqlx::query("UPDATE weighing.ticket_corrections SET changes = NULL")
        .execute(&bench.pg.pool)
        .await
        .unwrap();

    let mut request = weight("9001", 33_000, "e-2", &bench.pg);
    request.participants[1].name = "JOSÉ".to_string();
    let sent = bench.send(request).await.unwrap().data;

    assert_eq!(
        sent.participant(PartnerType::Driver).unwrap().name(),
        Some("JOSÉ")
    );
    assert_eq!(sent.tractor_plate().unwrap().as_str(), "XYZ9A88");
    assert!(sent.pending_scale_change().is_none());
}

#[sqlx::test(migrations = false)]
async fn a_pair_of_another_company_is_not_found_and_a_rejected_one_stays_rejected(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let (old, new) = deleted_and_made_again(&bench).await;
    let repository = bench.pg.tickets();
    let pair = suggested_before(repository.as_ref(), &old, new.id()).await;

    assert!(
        repository
            .find_redo(Uuid::now_v7(), pair)
            .await
            .unwrap()
            .is_none()
    );
    let before = repository
        .find_redo(bench.pg.company_id(), pair)
        .await
        .unwrap()
        .unwrap();
    assert!(before.is_open());
    crate::application::usecases::ticket::redo::RejectScaleRedoUseCase::new(
        bench.pg.tickets(),
        bench.pg.sources(),
    )
    .handle(
        &owner(bench.pg.company_id()),
        crate::application::usecases::ticket::redo::RejectScaleRedoRequest { id: pair },
    )
    .await
    .unwrap();

    bench.run_jobs().await;

    let statuses: Vec<(String,)> = sqlx::query_as("SELECT status FROM weighing.ticket_scale_redos")
        .fetch_all(&bench.pg.pool)
        .await
        .unwrap();
    assert_eq!(statuses, [("rejected".to_string(),)]);
}

#[sqlx::test(migrations = false)]
async fn the_batched_open_pairs_leave_out_rejected_ones_and_other_companies(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let (old, new) = deleted_and_made_again(&bench).await;
    let repository = bench.pg.tickets();
    suggested_before(repository.as_ref(), &old, new.id()).await;
    let ids = [old.id(), new.id()];

    let open = repository
        .find_open_redos(bench.pg.company_id(), &ids)
        .await
        .unwrap();

    assert_eq!(open.len(), 2);
    let of_new = open.iter().find(|view| view.ticket_id == new.id()).unwrap();
    assert!(of_new.other_removed_at.is_some());
    let of_old = open.iter().find(|view| view.ticket_id == old.id()).unwrap();
    assert!(of_old.other_removed_at.is_none());
    assert!(
        repository
            .find_open_redos(Uuid::now_v7(), &ids)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repository
            .find_open_redos(bench.pg.company_id(), &[])
            .await
            .unwrap()
            .is_empty()
    );

    crate::application::usecases::ticket::redo::RejectScaleRedoUseCase::new(
        bench.pg.tickets(),
        bench.pg.sources(),
    )
    .handle(
        &owner(bench.pg.company_id()),
        crate::application::usecases::ticket::redo::RejectScaleRedoRequest {
            id: open[0].redo.id(),
        },
    )
    .await
    .unwrap();

    assert!(
        repository
            .find_open_redos(bench.pg.company_id(), &ids)
            .await
            .unwrap()
            .is_empty()
    );
    let all = repository
        .find_redos(bench.pg.company_id(), old.id())
        .await
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].redo.status(), RedoStatus::Rejected);
}

#[sqlx::test(migrations = false)]
async fn a_change_sent_to_review_keeps_its_notice_time_so_the_next_one_stays_quiet(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9101").await;
    let producer = |event_id: &str, plate: &str| {
        let mut request = weight("9101", 33_000, event_id, &bench.pg);
        request.participants[0].external_id = "16".to_string();
        request.tractor_plate = Some(plate.to_string());
        request
    };

    in_stock(bench.send(producer("e-2", "ABC1D23")).await);
    let first: (Option<chrono::DateTime<Utc>>,) =
        sqlx::query_as("SELECT notified_at FROM weighing.ticket_scale_changes")
            .fetch_one(&bench.pg.pool)
            .await
            .unwrap();
    in_stock(bench.send(producer("e-3", "XYZ9A88")).await);
    let after: Vec<(Option<chrono::DateTime<Utc>>,)> =
        sqlx::query_as("SELECT notified_at FROM weighing.ticket_scale_changes")
            .fetch_all(&bench.pg.pool)
            .await
            .unwrap();

    assert!(first.0.is_some());
    assert_eq!(after, [first]);
    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        stored.pending_scale_change().unwrap().notified_at(),
        after[0].0
    );
}

const POSTING_HISTORY_VERSION: i64 = 20270113100000;

#[sqlx::test(migrations = false)]
async fn the_posting_history_columns_are_additive_and_leave_every_row_as_it_was(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    let rows = || async {
        sqlx::query_as::<_, (String, String)>(
            "SELECT (to_jsonb(k) - 'ever_posted' - 'stock_rejection_title_id' - 'without_harvest' - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text,
                    (to_jsonb(g) - 'links_checked_at' - 'decision_reason')::text
             FROM weighing.ticket_stock k
             JOIN weighing.ticket_scale_changes g ON g.ticket_id = k.ticket_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let columns = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM information_schema.columns
             WHERE table_schema = 'weighing' AND is_nullable = 'YES'
               AND (table_name, column_name) IN (('ticket_stock', 'ever_posted'),
                                                 ('ticket_scale_changes', 'links_checked_at'))",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = rows().await;
    assert_eq!(before.len(), 1);
    assert_eq!(columns().await, 2);

    sqlx::migrate!()
        .undo(&pool, POSTING_HISTORY_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(columns().await, 0);
    assert_eq!(rows().await, before);

    crate::migrate(&pool).await.unwrap();
    assert_eq!(columns().await, 2);
    assert_eq!(rows().await, before);
    let stored = bench.pg.stored(ticket.id()).await;
    assert!(stored.was_ever_posted());
    assert_eq!(
        stored.pending_scale_change().unwrap().links_checked_at(),
        None
    );
}

const DECISION_REASON_VERSION: i64 = 20270115100000;

#[sqlx::test(migrations = false)]
async fn the_decision_reason_is_additive_and_a_change_waiting_before_it_still_opens(pool: PgPool) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    let rows = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT (to_jsonb(g) - 'decision_reason')::text FROM weighing.ticket_scale_changes g",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = rows().await;
    assert_eq!(before.len(), 1);

    sqlx::migrate!()
        .undo(&pool, DECISION_REASON_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(rows().await, before);

    crate::migrate(&pool).await.unwrap();
    assert_eq!(rows().await, before);
    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        stored.pending_scale_change().unwrap().decision_reason(),
        None
    );
}

async fn changes_shown(bench: &Bench, company_id: Uuid) -> (i64, i64) {
    let tickets = bench.pg.tickets();
    let counted = tickets.scale_review_summary(company_id, &[]).await.unwrap();
    let listed = tickets
        .list(
            company_id,
            &TicketFilter {
                scale_review: Some(ScaleReview::Change),
                ..TicketFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(listed.total, listed.items.len() as i64);
    (counted.changes, listed.total)
}

async fn detected_ago(bench: &Bench, age: &str) {
    sqlx::query(
        "UPDATE weighing.ticket_scale_changes SET detected_at = now() - $1::text::interval",
    )
    .bind(age)
    .execute(&bench.pg.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_change_open_for_more_than_ten_minutes_is_counted_and_listed_as_one_in_review(
    pool: PgPool,
) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    let company_id = bench.pg.company_id();

    detected_ago(&bench, "9 minutes").await;
    assert_eq!(changes_shown(&bench, company_id).await, (0, 0));

    detected_ago(&bench, "11 minutes").await;
    assert_eq!(changes_shown(&bench, company_id).await, (1, 1));
    assert_eq!(changes_shown(&bench, Uuid::now_v7()).await, (0, 0));
    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::Open
    );

    bench.run_jobs().await;
    assert_eq!(changes_shown(&bench, company_id).await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_change_made_after_the_deletion_is_shown_even_if_the_job_leaves_it_open(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, origin, outcome, reasons, automatic, detected_at, created_at)
         VALUES (gen_random_uuid(), $1, 'in_review', 'app_report', 'pending', '{auto_off}',
                 false, now() - interval '1 hour', now() - interval '1 hour')",
    )
    .bind(ticket.id())
    .execute(&bench.pg.pool)
    .await
    .unwrap();
    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);
    detected_ago(&bench, "11 minutes").await;

    bench.run_jobs().await;

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::Open
    );
    assert_eq!(changes_shown(&bench, bench.pg.company_id()).await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_ticket_once_posted_holds_the_scales_changes_out_of_the_stock_through_the_database(
    pool: PgPool,
) {
    let bench = Bench::new(pool.clone()).await;
    let ticket = bench.posted("9001").await;
    sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'reversal_requested'")
        .execute(&pool)
        .await
        .unwrap();
    bench.answer(ticket.id(), StockResult::Reversed).await;
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'rejected', stock_rejection = 'insufficient_stock',
             stock_weight_grams = NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        bench.pg.stored(ticket.id()).await.stock().ever_posted(),
        Some(true)
    );

    in_stock(bench.send(weight("9001", 33_100, "e-2", &bench.pg)).await);

    let stored = bench.pg.stored(ticket.id()).await;
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert!(stored.pending_scale_change().is_some());
}

#[sqlx::test(migrations = false)]
async fn a_change_born_in_review_is_due_until_its_links_are_read(pool: PgPool) {
    let bench = Bench::new(pool).await;
    let ticket = bench.posted("9001").await;
    let mut request = weight("9001", 33_000, "e-2", &bench.pg);
    request.participants[0].external_id = "16".to_string();
    in_stock(bench.send(request).await);
    let due = || async {
        bench
            .pg
            .tickets()
            .scale_changes_due(None, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|due| due.key.id)
            .collect::<Vec<Uuid>>()
    };
    assert_eq!(due().await, [ticket.id()]);

    bench.run_jobs().await;

    assert!(due().await.is_empty());
    let stored = bench.pg.stored(ticket.id()).await;
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert!(change.links_checked_at().is_some());
}
