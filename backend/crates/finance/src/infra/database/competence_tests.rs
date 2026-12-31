//! ADR 0028 F1 against Postgres: the migrations, the live triggers (fiscal projection,
//! documents write, the stale subscriber), the recompute, and the purchase write's guards.
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use shared_kernel::Actor;
use shared_kernel::events::{FiscalNoteChanged, WithholdingCompetenceStale};
use sqlx::PgPool;
use uuid::Uuid;

use super::competence::PgCompetence;
use super::document_tests::{Docs, fields, form, pdf};
use crate::application::repositories::traits::competence_mover::{
    ApplyRequest, CompetenceMover, PlanRequest, RecomputeScope, Recomputed,
};
use crate::application::repositories::traits::unit_of_work::{
    Changes, MonthlyWithholdingChange, Stored,
};
use crate::application::usecases::document::fields::{
    UpdateDocumentRequest, UpdateDocumentUseCase,
};
use crate::application::usecases::document::fiscal_note::ProjectFiscalNoteUseCase;
use crate::application::usecases::document::link::UnlinkDocumentUseCase;
use crate::application::usecases::fixtures::{date, inbox, moment, sacks};
use crate::application::usecases::purchase::SpotPriceInput;
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::purchase::reject::{
    RejectPurchaseRequest, RejectPurchaseUseCase,
};
use crate::application::usecases::withholding_competence::refresh::RefreshCompetenceUseCase;
use crate::enterprise::entities::board_price::{BoardPrice, BoardPriceRecord};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxDraft};
use crate::enterprise::value_objects::competence::tests::nfe_key;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;

const FUNRURAL: i64 = 48_900;
const STOPS_UP: &str =
    include_str!("../../../migrations/20270127120000_add_withholding_notices_stops.up.sql");
const STOPS_DOWN: &str =
    include_str!("../../../migrations/20270127120000_add_withholding_notices_stops.down.sql");
const NOTICES_UP: &str =
    include_str!("../../../migrations/20270127110000_create_withholding_notices.up.sql");
const NOTICES_DOWN: &str =
    include_str!("../../../migrations/20270127110000_create_withholding_notices.down.sql");

struct Case {
    docs: Docs,
    funrural: WithholdingTax,
}

impl Case {
    async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        docs.kit.stock.set(
            docs.company_id(),
            docs.kit.soybean.id,
            Some(docs.kit.producer),
            Some(docs.kit.harvest.id),
            sacks(100_000),
        );
        let funrural = WithholdingTax::new(WithholdingTaxDraft {
            company_id: docs.company_id(),
            name: "Funrural",
            rate: WithholdingRate::new(163).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: docs.kit.government,
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::None,
        })
        .unwrap();
        let mut changes = Changes::audited(shared_kernel::events::ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "finance.test",
            "test",
            funrural.id(),
        ));
        changes.board_prices.push(
            BoardPrice::restore(BoardPriceRecord {
                id: Uuid::now_v7(),
                company_id: docs.company_id(),
                product_id: docs.kit.soybean.id,
                effective_at: moment("2026-01-01T11:00:00Z"),
                price_per_sack: 6_000,
                created_at: Utc::now(),
            })
            .unwrap(),
        );
        changes
            .withholding_taxes
            .push(Stored::New(funrural.clone()));
        assert!(
            docs.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        Self { docs, funrural }
    }

    fn pool(&self) -> &PgPool {
        &self.docs.pool
    }

    async fn purchase(&self, purchased_on: &str) -> Purchase {
        self.purchase_of(purchased_on, sacks(500)).await
    }

    async fn purchase_withholding(&self, purchased_on: &str, withheld: i64) -> Purchase {
        let rate = WithholdingRate::new(163).unwrap();
        let start = withheld * 10_000 / 163;
        let value = (start - 2..=start + 2)
            .find(|value| rate.amount_of(*value).unwrap() == withheld)
            .unwrap();
        let purchase = self.purchase_of(purchased_on, value * 10).await;
        assert_eq!(purchase.withheld_value(), Some(withheld));
        purchase
    }

    async fn purchase_of(&self, purchased_on: &str, quantity: i64) -> Purchase {
        RegisterPurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .handle(
                &self.docs.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: self.docs.kit.producer,
                    product_id: self.docs.kit.soybean.id,
                    harvest_id: Some(self.docs.kit.harvest.id),
                    quantity,
                    purchased_on: date(purchased_on),
                    purchased_at: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn stored(&self, purchase: &Purchase) -> Purchase {
        self.docs
            .repositories
            .purchases
            .find(self.docs.company_id(), purchase.id())
            .await
            .unwrap()
            .unwrap()
    }

    async fn payable_of(&self, purchase: &Purchase) -> Uuid {
        sqlx::query_scalar(
            "SELECT id FROM finance.titles WHERE origin = 'purchase' AND origin_id = $1
               AND deleted_at IS NULL",
        )
        .bind(purchase.id())
        .fetch_one(self.pool())
        .await
        .unwrap()
    }

    async fn month(&self, month: &str) -> Option<Title> {
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT t.id FROM finance.titles t
             JOIN finance.monthly_withholdings m ON m.id = t.origin_id
             WHERE t.origin = 'monthly_withholding' AND t.deleted_at IS NULL
               AND m.company_id = $1 AND m.tax_id = $2 AND m.month = $3",
        )
        .bind(self.docs.company_id())
        .bind(self.funrural.id())
        .bind(date(month))
        .fetch_optional(self.pool())
        .await
        .unwrap();
        match id {
            Some(id) => self
                .docs
                .repositories
                .titles
                .find(self.docs.company_id(), id)
                .await
                .unwrap(),
            None => None,
        }
    }

    async fn amount(&self, month: &str) -> i64 {
        self.month(month).await.map_or(0, |title| title.amount())
    }

    async fn note(
        &self,
        purchase: &Purchase,
        issued_on: Option<&str>,
        version: i64,
        replay: bool,
    ) -> Uuid {
        let invoice_id = Uuid::now_v7();
        self.note_again(invoice_id, Some(purchase.id()), issued_on, version, replay)
            .await;
        invoice_id
    }

    async fn note_again(
        &self,
        invoice_id: Uuid,
        purchase_id: Option<Uuid>,
        issued_on: Option<&str>,
        version: i64,
        replay: bool,
    ) {
        ProjectFiscalNoteUseCase::new(self.docs.repositories.documents.clone())
            .handle(
                &Actor::system(None, self.docs.company_id()),
                &FiscalNoteChanged {
                    company_id: self.docs.company_id(),
                    invoice_id,
                    access_key: None,
                    direction: "received".to_string(),
                    status: "active".to_string(),
                    operation: purchase_id.map(|_| "purchase".to_string()),
                    operation_id: purchase_id,
                    version,
                    issued_on: issued_on.map(date),
                    replay,
                    number: None,
                    homologation: false,
                },
            )
            .await
            .unwrap();
    }

    async fn attach_key(&self, purchase: &Purchase, key: &str) -> Uuid {
        let payable = self.payable_of(purchase).await;
        self.docs
            .attach(
                crate::application::usecases::document::create::CreateForm {
                    fields: fields(&[("access_key", key)]),
                    ..form(DocType::NotaFiscal, &[LinkTarget::Title(payable)])
                },
                pdf(key),
            )
            .await
            .view
            .document
            .id()
    }

    async fn audits(&self, action: &str) -> i64 {
        self.docs.audits(action).await
    }

    async fn stale_events(&self) -> Vec<WithholdingCompetenceStale> {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'WithholdingCompetenceStale' ORDER BY id",
        )
        .fetch_all(self.pool())
        .await
        .unwrap()
        .into_iter()
        .map(|payload| serde_json::from_value(payload).unwrap())
        .collect()
    }

    async fn notices(&self) -> Vec<WithholdingNotice> {
        self.docs
            .repositories
            .withholding_taxes
            .notices(
                self.docs.company_id(),
                date("2026-01-01")
                    .and_time(chrono::NaiveTime::MIN)
                    .and_utc(),
                false,
            )
            .await
            .unwrap()
    }

    async fn settle_month(&self, month: &str, amount: i64) {
        let title = self.month(month).await.unwrap();
        self.docs.settle(&title, amount, 0, 0).await;
    }

    fn mover(&self) -> PgCompetence {
        PgCompetence::new(self.pool().clone())
    }

    fn plan_request(&self, force: bool) -> PlanRequest {
        PlanRequest {
            company_id: self.docs.company_id(),
            scope: RecomputeScope::default(),
            force,
            today: crate::enterprise::value_objects::calendar::today(),
        }
    }

    async fn category(&self) -> Uuid {
        sqlx::query_scalar(
            "SELECT id FROM finance.categories WHERE company_id = $1 AND system_key = 'withheld_tax'",
        )
        .bind(self.docs.company_id())
        .fetch_one(self.pool())
        .await
        .unwrap()
    }

    async fn apply(&self, force: bool, digest: &str) -> Recomputed {
        self.mover()
            .apply(&ApplyRequest {
                plan: self.plan_request(force),
                plan_digest: digest.to_string(),
                run_id: Uuid::now_v7(),
                actor: self.docs.owner(),
                category_id: self.category().await,
                note: force.then(|| "Conferido com o contador".to_string()),
            })
            .await
            .unwrap()
    }
}

fn month(text: &str) -> NaiveDate {
    date(text)
}

#[sqlx::test(migrations = false)]
async fn a_fiscal_invoice_of_october_moves_a_september_purchase_in_the_same_transaction(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "fiscal_invoice");
    assert_eq!(stored.version(), purchase.version() + 1);
    assert!(case.month("2026-09-01").await.is_none());
    let october = case.month("2026-10-01").await.unwrap();
    assert_eq!(october.amount(), FUNRURAL);
    assert_eq!(october.installments()[0].due_on(), date("2026-11-20"));
    assert_eq!(case.audits("finance.purchase.competence_change").await, 1);
    let notices = case.notices().await;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].tax_name, "Funrural");
    assert_eq!(
        notices[0].change,
        WithholdingChange::MonthMoved {
            purchase_id: purchase.id(),
            previous: month("2026-09-01"),
            month: month("2026-10-01"),
        }
    );
}

#[sqlx::test(migrations = false)]
async fn a_note_never_moves_a_purchase_out_of_or_into_a_guide_with_any_payment(pool: PgPool) {
    let case = Case::new(&pool).await;
    for day in ["2026-09-05", "2026-09-10"] {
        case.purchase(day).await;
    }
    let leaving = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", 1).await;
    let entering = case.purchase("2026-08-28").await;

    case.note(&leaving, Some("2026-10-02"), 1, false).await;
    case.note(&entering, Some("2026-09-02"), 1, false).await;

    for (purchase, stays, reason) in [
        (&leaving, "2026-09-01", "held_leaving_settled"),
        (&entering, "2026-08-01", "held_entering_settled"),
    ] {
        let stored = case.stored(purchase).await;
        assert_eq!(stored.competence().month(), month(stays));
        assert_eq!(
            stored.competence().pending().unwrap().reason().as_str(),
            reason
        );
    }
    assert_eq!(case.amount("2026-09-01").await, 3 * FUNRURAL);
    assert!(case.notices().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_holds_the_note_until_the_owner_recomputes_after_the_reopen(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, '2026-10-01', $1, now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(case.docs.company_id())
    .execute(&pool)
    .await
    .unwrap();

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(
        stored.competence().pending().unwrap().reason().as_str(),
        "held_period_closed"
    );
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert!(case.notices().await.is_empty());

    sqlx::query(
        "UPDATE finance.month_closes SET reopened_by = closed_by, reopened_at = now(),
           reopen_reason = 'Nota chegou atrasada', reopen_cause = 'month_reopen'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let Recomputed::Planned(dry) = case
        .mover()
        .dry_run(&case.plan_request(false))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    case.apply(false, &dry.digest).await;

    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    assert!(case.notices().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_notices_migration_is_undone_only_while_it_keeps_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let mut tx = pool.begin().await.unwrap();
    for sql in [STOPS_DOWN, NOTICES_DOWN, NOTICES_UP, STOPS_UP] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(case.stored(&purchase).await, purchase);
    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(NOTICES_DOWN))
        .execute(&pool)
        .await;

    let message = refused.unwrap_err().to_string();
    assert!(message.contains("undoing would lose it"), "{message}");
}

#[sqlx::test(migrations = false)]
async fn a_tax_and_a_producer_no_longer_withheld_are_kept_and_block_the_undoing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let reason = || WithholdingReason::parse("reason", "Produtor isento por liminar").unwrap();
    let producer_id = Uuid::now_v7();
    let kept: Vec<WithholdingNotice> = [
        WithholdingChange::TaxStopped { reason: reason() },
        WithholdingChange::ProducerStopped {
            producer_id,
            reason: reason(),
        },
    ]
    .map(|change| WithholdingNotice::new(case.docs.company_id(), &["Funrural"], change, None))
    .into();
    case.docs
        .repositories
        .unit_of_work
        .commit(Changes {
            withholding_notices: kept.clone(),
            ..Changes::default()
        })
        .await
        .unwrap();

    let mut stored = case.notices().await;
    stored.sort_by_key(|notice| notice.id);
    assert_eq!(stored, kept);
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(STOPS_DOWN))
        .execute(&pool)
        .await;

    let message = refused.unwrap_err().to_string();
    assert!(message.contains("undoing would lose it"), "{message}");
}

#[sqlx::test(migrations = false)]
async fn a_live_link_that_would_empty_a_paid_september_holds_it_as_emptying_settled_month(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", FUNRURAL).await;

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(
        (pending.month(), pending.reason().as_str()),
        (month("2026-10-01"), "emptying_settled_month")
    );
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_paid_september_holds_the_move_as_pending_and_moves_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let purchase = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", 2 * FUNRURAL).await;

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(pending.month(), month("2026-10-01"));
    assert_eq!(pending.reason().as_str(), "held_leaving_settled");
    assert_eq!(case.amount("2026-09-01").await, 2 * FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_replayed_note_marks_awaiting_recompute_without_moving_money(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;

    case.note(&purchase, Some("2026-10-02"), 1, true).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(
        stored.competence().pending().unwrap().reason().as_str(),
        "awaiting_recompute"
    );
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 0);
    assert_eq!(case.audits("finance.purchase.competence_change").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_holds_the_note_the_document_and_the_forced_recompute(pool: PgPool) {
    let case = Case::new(&pool).await;
    let noted = case.purchase("2026-10-28").await;
    let attached = case.purchase("2026-10-29").await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
    )
    .bind(case.docs.company_id())
    .bind(month("2026-10-01"))
    .execute(&pool)
    .await
    .unwrap();

    case.note(&noted, Some("2026-11-02"), 1, false).await;
    case.attach_key(&attached, &nfe_key("2611", "55")).await;
    let Recomputed::Planned(planned) = case
        .mover()
        .dry_run(&case.plan_request(true))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    case.apply(true, &planned.digest).await;

    for purchase in [&noted, &attached] {
        let stored = case.stored(purchase).await;
        assert_eq!(stored.competence().month(), month("2026-10-01"));
        let pending = stored.competence().pending().unwrap();
        assert_eq!(pending.month(), month("2026-11-01"));
        assert_eq!(pending.reason().as_str(), "held_period_closed");
    }
    assert_eq!(case.amount("2026-10-01").await, 2 * FUNRURAL);
    assert_eq!(case.amount("2026-11-01").await, 0);
}

/// Two purchases of October, one undone after the month closed with `paid` on its guide.
async fn undone_in_a_closed_october(case: &Case, paid: i64) -> (Purchase, Purchase) {
    let kept = case.purchase("2026-10-28").await;
    let undone = case.purchase("2026-10-29").await;
    if paid > 0 {
        case.settle_month("2026-10-01", paid).await;
    }
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
    )
    .bind(case.docs.company_id())
    .bind(month("2026-10-01"))
    .execute(case.pool())
    .await
    .unwrap();

    RejectPurchaseUseCase::new(case.docs.repositories.clone())
        .handle(
            &Actor::system(None, case.docs.company_id()),
            RejectPurchaseRequest {
                purchase_id: undone.id(),
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();
    (kept, undone)
}

async fn reopen_october(case: &Case) {
    sqlx::query(
        "UPDATE finance.month_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(),
             reopen_reason = 'Compra desfeita depois', reopen_cause = 'month_reopen'
         WHERE company_id = $1",
    )
    .bind(case.docs.company_id())
    .execute(case.pool())
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_purchase_undone_in_a_closed_month_leaves_it_by_the_recompute_after_the_reopen(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let (kept, undone) = undone_in_a_closed_october(&case, 0).await;

    let pending = case.stored(&undone).await.competence().pending().unwrap();
    assert_eq!(pending.month(), month("2026-10-01"));
    assert_eq!(pending.reason().as_str(), "held_period_closed");
    assert_eq!(case.amount("2026-10-01").await, 2 * FUNRURAL);

    reopen_october(&case).await;
    let Recomputed::Planned(planned) = case
        .mover()
        .dry_run(&case.plan_request(false))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    case.apply(false, &planned.digest).await;

    let stored = case.stored(&undone).await;
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(stored.withholdings()[0].status().as_str(), "canceled");
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    assert_eq!(case.stored(&kept).await.competence().pending(), None);
}

#[sqlx::test(migrations = false)]
async fn a_forced_recompute_keeps_what_was_paid_for_an_undone_purchase_as_reverted(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (_, undone) = undone_in_a_closed_october(&case, 2 * FUNRURAL).await;
    reopen_october(&case).await;

    for (force, status, pending) in [
        (false, "withheld", Some("held_leaving_settled")),
        (true, "reverted", None),
    ] {
        let Recomputed::Planned(planned) = case
            .mover()
            .dry_run(&case.plan_request(force))
            .await
            .unwrap()
        else {
            panic!("expected a plan");
        };
        case.apply(force, &planned.digest).await;

        let stored = case.stored(&undone).await;
        let reason = stored
            .competence()
            .pending()
            .map(|pending| pending.reason().as_str());
        assert_eq!(stored.withholdings()[0].status().as_str(), status);
        assert_eq!(reason, pending);
        assert_eq!(case.amount("2026-10-01").await, 2 * FUNRURAL);
    }
}

#[sqlx::test(migrations = false)]
async fn an_old_event_without_an_issue_date_keeps_the_stored_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let invoice = case.note(&purchase, Some("2026-10-02"), 1, false).await;

    case.note_again(invoice, Some(purchase.id()), None, 2, false)
        .await;

    let issued_on: Option<NaiveDate> =
        sqlx::query_scalar("SELECT issued_on FROM finance.fiscal_notes WHERE invoice_id = $1")
            .bind(invoice)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(issued_on, Some(date("2026-10-02")));
    assert_eq!(
        case.stored(&purchase).await.competence().month(),
        month("2026-10-01")
    );
}

#[sqlx::test(migrations = false)]
async fn a_note_without_its_issue_date_yet_changes_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;

    case.note(&purchase, None, 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(stored.version(), purchase.version());
}

#[sqlx::test(migrations = false)]
async fn attaching_a_nota_fiscal_with_an_october_key_moves_the_purchase_at_once(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;

    case.attach_key(&purchase, &nfe_key("2610", "55")).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "access_key");
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-09-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn editing_the_key_from_september_to_october_moves_the_purchase_in_the_same_save(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let document = case.attach_key(&purchase, &nfe_key("2609", "55")).await;
    assert_eq!(
        case.stored(&purchase).await.competence().source().as_str(),
        "access_key"
    );

    UpdateDocumentUseCase::new(case.docs.documents())
        .handle(
            &case.docs.owner(),
            UpdateDocumentRequest {
                id: document,
                fields: fields(&[("access_key", &nfe_key("2610", "55"))]),
                description: None,
                version: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        case.stored(&purchase).await.competence().month(),
        month("2026-10-01")
    );
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn unlinking_the_only_october_note_falls_back_to_the_purchase_month(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let document = case.attach_key(&purchase, &nfe_key("2610", "55")).await;
    let link: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.document_links WHERE document_id = $1 AND unlinked_at IS NULL",
    )
    .bind(document)
    .fetch_one(&pool)
    .await
    .unwrap();

    UnlinkDocumentUseCase::new(case.docs.documents())
        .handle(&case.docs.owner(), document, link)
        .await
        .unwrap();

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(stored.competence().source().as_str(), "purchased_on");
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_link_during_an_apply_is_saved_and_resolved_later_by_the_stale_subscriber(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let mut apply = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('finance-wh-competence:' || $1::text, 0))",
    )
    .bind(case.docs.company_id())
    .execute(&mut *apply)
    .await
    .unwrap();

    case.attach_key(&purchase, &nfe_key("2610", "55")).await;

    assert_eq!(
        case.stored(&purchase).await.competence().month(),
        month("2026-09-01")
    );
    let stale = case.stale_events().await;
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].purchase_ids, vec![purchase.id()]);
    assert_eq!(stale[0].cause, "document");
    let refresh =
        RefreshCompetenceUseCase::new(case.docs.repositories.clone(), Arc::new(case.mover()));
    let system = Actor::system(None, case.docs.company_id());
    assert!(refresh.handle(&system, &stale[0]).await.is_err());

    apply.rollback().await.unwrap();
    refresh.handle(&system, &stale[0]).await.unwrap();

    assert_eq!(
        case.stored(&purchase).await.competence().month(),
        month("2026-10-01")
    );
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn the_recompute_plans_without_writing_then_applies_with_the_same_digest(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    case.note(&purchase, Some("2026-10-02"), 1, true).await;

    let Recomputed::Planned(dry) = case
        .mover()
        .dry_run(&case.plan_request(false))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    assert_eq!(dry.plan.items[0].outcome.unwrap().as_str(), "move");
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);

    assert_eq!(case.apply(false, "other").await, Recomputed::PlanChanged);
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);

    let Recomputed::Planned(applied) = case.apply(false, &dry.digest).await else {
        panic!("expected the apply");
    };
    assert_eq!(applied.digest, dry.digest);
    assert_eq!(case.amount("2026-09-01").await, 0);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(
        case.audits("finance.purchase_withholding.recompute_competence")
            .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_competence_move_never_leaves_a_paid_month_below_what_was_paid(pool: PgPool) {
    let case = Case::new(&pool).await;
    let kept = case.purchase("2026-09-10").await;
    let moved = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", 2 * FUNRURAL).await;
    case.note(&moved, Some("2026-10-02"), 1, false).await;
    assert_eq!(
        case.stored(&moved)
            .await
            .competence()
            .pending()
            .unwrap()
            .reason()
            .as_str(),
        "held_leaving_settled"
    );

    for force in [false, true] {
        let Recomputed::Planned(dry) = case
            .mover()
            .dry_run(&case.plan_request(force))
            .await
            .unwrap()
        else {
            panic!("expected a plan");
        };
        let Recomputed::Planned(applied) = case.apply(force, &dry.digest).await else {
            panic!("expected the apply");
        };

        let item = applied
            .plan
            .items
            .iter()
            .find(|item| item.purchase_id == moved.id())
            .unwrap();
        assert_eq!(item.outcome.unwrap().as_str(), "held_leaving_settled");
        let september = applied
            .plan
            .months
            .iter()
            .find(|figures| figures.month == month("2026-09-01"))
            .unwrap();
        assert_eq!(september.withheld_after, 2 * FUNRURAL);
        assert_eq!(september.overpaid_after, 0);
        assert_eq!(case.amount("2026-09-01").await, 2 * FUNRURAL);
        assert_eq!(case.amount("2026-10-01").await, 0);
        let stored = case.stored(&moved).await;
        assert_eq!(stored.competence().month(), month("2026-09-01"));
        assert_eq!(
            stored.competence().pending().unwrap().month(),
            month("2026-10-01")
        );
    }
    assert_eq!(
        case.stored(&kept).await.competence().month(),
        month("2026-09-01")
    );
}

#[sqlx::test(migrations = false)]
async fn a_live_link_never_takes_a_purchase_off_a_guide_paid_in_part(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-10").await;
    let moved = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", 1_000).await;

    case.note(&moved, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&moved).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(
        (pending.month(), pending.reason().as_str()),
        (month("2026-10-01"), "held_leaving_settled")
    );
    assert_eq!(case.amount("2026-09-01").await, 2 * FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_undone_with_its_guide_paid_in_part_leaves_the_guide_as_it_is(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-10").await;
    let undone = case.purchase("2026-09-28").await;
    case.settle_month("2026-09-01", 1_000).await;

    RejectPurchaseUseCase::new(case.docs.repositories.clone())
        .handle(
            &Actor::system(None, case.docs.company_id()),
            RejectPurchaseRequest {
                purchase_id: undone.id(),
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();

    let stored = case.stored(&undone).await;
    assert_eq!(stored.withholdings()[0].status().as_str(), "reverted");
    let guide = case.month("2026-09-01").await.unwrap();
    assert_eq!((guide.amount(), guide.settled()), (2 * FUNRURAL, 1_000));
}

#[sqlx::test(migrations = false)]
async fn a_forced_apply_never_empties_a_paid_month_and_applies_the_rest(pool: PgPool) {
    let case = Case::new(&pool).await;
    let lone = case.purchase("2026-09-10").await;
    let other = case.purchase("2026-08-20").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    case.note(&lone, Some("2026-10-02"), 1, true).await;
    case.note(&other, Some("2026-10-03"), 1, true).await;

    let Recomputed::Planned(dry) = case
        .mover()
        .dry_run(&case.plan_request(true))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    let Recomputed::Planned(applied) = case.apply(true, &dry.digest).await else {
        panic!("expected the apply");
    };

    let outcome_of = |purchase: &Purchase| {
        applied
            .plan
            .items
            .iter()
            .find(|item| item.purchase_id == purchase.id())
            .and_then(|item| item.outcome)
            .map(|outcome| outcome.as_str())
    };
    assert_eq!(outcome_of(&lone), Some("emptying_settled_month"));
    assert_eq!(outcome_of(&other), Some("move"));
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-08-01").await, 0);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    let stored = case.stored(&lone).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(pending.reason().as_str(), "emptying_settled_month");
    assert_eq!(pending.month(), month("2026-10-01"));
    assert_eq!(
        case.stored(&other).await.competence().month(),
        month("2026-10-01")
    );
}

#[sqlx::test(migrations = false)]
async fn the_reference_flow_forced_apply_keeps_september_at_what_was_paid_and_holds_both_purchases_leaving_it(
    pool: PgPool,
) {
    const SEPTEMBER_PAID: i64 = 2_341_825;
    const SEPTEMBER_KEPT: i64 = 2_323_385;
    const OCTOBER_BEFORE: i64 = 1_724_010;
    const FIRST_LEAVER: i64 = 10_130;
    const SECOND_LEAVER: i64 = 8_310;
    assert_eq!(
        SEPTEMBER_KEPT + FIRST_LEAVER + SECOND_LEAVER,
        SEPTEMBER_PAID
    );
    assert_eq!(OCTOBER_BEFORE + FIRST_LEAVER + SECOND_LEAVER, 1_742_450);
    assert_eq!(SEPTEMBER_PAID - SEPTEMBER_KEPT, 18_440);

    let case = Case::new(&pool).await;
    let kept = case
        .purchase_withholding("2026-09-05", SEPTEMBER_KEPT)
        .await;
    let first = case.purchase_withholding("2026-09-25", FIRST_LEAVER).await;
    let second = case.purchase_withholding("2026-09-29", SECOND_LEAVER).await;
    let october = case
        .purchase_withholding("2026-10-10", OCTOBER_BEFORE)
        .await;
    assert_eq!(case.amount("2026-09-01").await, SEPTEMBER_PAID);
    assert_eq!(case.amount("2026-10-01").await, OCTOBER_BEFORE);
    case.settle_month("2026-09-01", SEPTEMBER_PAID).await;
    case.note(&first, Some("2026-10-01"), 1, false).await;
    case.note(&second, Some("2026-10-02"), 1, false).await;

    let Recomputed::Planned(dry) = case
        .mover()
        .dry_run(&case.plan_request(true))
        .await
        .unwrap()
    else {
        panic!("expected a plan");
    };
    let Recomputed::Planned(applied) = case.apply(true, &dry.digest).await else {
        panic!("expected the apply");
    };

    assert_eq!(applied.digest, dry.digest);
    let outcome_of = |purchase: &Purchase| {
        applied
            .plan
            .items
            .iter()
            .find(|item| item.purchase_id == purchase.id())
            .and_then(|item| item.outcome)
            .map(|outcome| outcome.as_str())
    };
    assert_eq!(outcome_of(&first), Some("held_leaving_settled"));
    assert_eq!(outcome_of(&second), Some("held_leaving_settled"));
    assert_eq!(outcome_of(&kept), None);
    assert_eq!(outcome_of(&october), None);
    let figures_of = |text: &str| {
        applied
            .plan
            .months
            .iter()
            .find(|figures| figures.month == month(text))
            .unwrap()
    };
    let september = figures_of("2026-09-01");
    assert_eq!(
        (
            september.withheld_before,
            september.withheld_after,
            september.settled,
            september.payable_after,
            september.overpaid_after,
            september.delta,
        ),
        (
            SEPTEMBER_PAID,
            SEPTEMBER_PAID,
            SEPTEMBER_PAID,
            SEPTEMBER_PAID,
            0,
            0
        )
    );
    let october_figures = figures_of("2026-10-01");
    assert_eq!(
        (
            october_figures.withheld_after,
            october_figures.settled,
            october_figures.payable_after,
            october_figures.overpaid_after,
        ),
        (OCTOBER_BEFORE, 0, OCTOBER_BEFORE, 0)
    );
    assert_eq!(case.amount("2026-09-01").await, SEPTEMBER_PAID);
    assert_eq!(case.amount("2026-10-01").await, OCTOBER_BEFORE);
    for leaver in [&first, &second] {
        let stored = case.stored(leaver).await;
        assert_eq!(stored.competence().month(), month("2026-09-01"));
        let pending = stored.competence().pending().unwrap();
        assert_eq!(
            (pending.month(), pending.reason().as_str()),
            (month("2026-10-01"), "held_leaving_settled")
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_reverted_withholding_never_moves_on_a_live_link_a_replay_or_a_recompute(pool: PgPool) {
    let case = Case::new(&pool).await;
    let canceled = case.purchase("2026-09-10").await;
    case.purchase("2026-10-15").await;
    let leaver = case.purchase("2026-08-20").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    RejectPurchaseUseCase::new(case.docs.repositories.clone())
        .handle(
            &case.docs.kit.system(),
            RejectPurchaseRequest {
                purchase_id: canceled.id(),
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();
    let withheld = |month: &'static str| {
        let pool = pool.clone();
        let company_id = case.docs.company_id();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT COALESCE(SUM(w.amount), 0)::bigint
                 FROM finance.purchase_withholdings w
                 JOIN finance.purchases p ON p.id = w.purchase_id
                 WHERE p.company_id = $1 AND w.status IN ('withheld', 'reverted')
                   AND COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
                       = $2",
            )
            .bind(company_id)
            .bind(date(month))
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(withheld("2026-09-01").await, FUNRURAL);

    let invoice = case.note(&canceled, Some("2026-10-02"), 1, false).await;
    case.note_again(invoice, Some(canceled.id()), Some("2026-10-02"), 2, true)
        .await;
    for force in [false, true] {
        let Recomputed::Planned(dry) = case
            .mover()
            .dry_run(&case.plan_request(force))
            .await
            .unwrap()
        else {
            panic!("expected a plan");
        };
        let Recomputed::Planned(_) = case.apply(force, &dry.digest).await else {
            panic!("expected the apply");
        };
    }
    case.note(&leaver, Some("2026-10-03"), 1, false).await;

    let stored = case.stored(&canceled).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(withheld("2026-09-01").await, FUNRURAL);
    assert_eq!(withheld("2026-10-01").await, 2 * FUNRURAL);
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
    assert_eq!(case.amount("2026-10-01").await, 2 * FUNRURAL);
    assert_eq!(
        case.stored(&leaver).await.competence().month(),
        month("2026-10-01")
    );
}

#[sqlx::test(migrations = false)]
async fn a_purchase_write_read_before_a_move_fails_its_version_check(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    let read = case.stored(&purchase).await;
    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let mut changes = Changes::audited(shared_kernel::events::ActionPerformed::new(
        &shared_kernel::Caller::system(None),
        "finance.test",
        "purchase",
        purchase.id(),
    ));
    changes.purchases.push(Stored::Changed(read));
    let refused = case.docs.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(
        refused,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    assert_eq!(
        case.stored(&purchase).await.competence().month(),
        month("2026-10-01")
    );
}

#[sqlx::test(migrations = false)]
async fn a_tax_taken_off_a_guide_paid_after_it_was_read_answers_conflict_and_writes_nothing(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    for (day, guide, paid) in [
        ("2026-08-10", "2026-08-01", 0),
        ("2026-09-10", "2026-09-01", 1_000),
    ] {
        case.purchase(day).await;
        let purchase = case.purchase(day).await;
        let read = case.stored(&purchase).await;
        let payable_id = case.payable_of(&purchase).await;
        let titles = &case.docs.repositories.titles;
        let company_id = case.docs.company_id();
        let payable = titles.find(company_id, payable_id).await.unwrap().unwrap();
        assert_eq!(case.month(guide).await.unwrap().settled(), 0);
        let mut without = read.clone();
        without.withhold(&[]).unwrap();
        let mut gross = payable.clone();
        gross.adjust(FUNRURAL).unwrap();
        let mut changes = Changes::audited(shared_kernel::events::ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "finance.test",
            "purchase",
            purchase.id(),
        ));
        changes.purchases.push(Stored::Changed(without));
        changes.titles.push(Stored::Changed(gross));
        changes.monthly_withholdings.push(MonthlyWithholdingChange {
            purchase_id: purchase.id(),
            month: MonthlyWithholding::new(&case.funrural, month(guide)),
            delta: -FUNRURAL,
            payable: None,
            exit: None,
        });
        if paid > 0 {
            case.settle_month(guide, paid).await;
        }

        let saved = case.docs.repositories.unit_of_work.commit(changes).await;

        if paid == 0 {
            assert!(saved.unwrap());
            assert_eq!(case.amount(guide).await, FUNRURAL);
            continue;
        }
        assert!(matches!(
            saved,
            Err(shared_kernel::RepositoryError::Conflict(_))
        ));
        assert_eq!(case.stored(&purchase).await, read);
        assert_eq!(
            titles.find(company_id, payable_id).await.unwrap().unwrap(),
            payable
        );
        let kept = case.month(guide).await.unwrap();
        assert_eq!((kept.amount(), kept.settled()), (2 * FUNRURAL, paid));
    }
}

#[sqlx::test(migrations = false)]
async fn a_purchase_write_waiting_on_a_locked_month_answers_conflict_after_the_timeout(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-10").await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.monthly_withholdings FOR UPDATE")
        .execute(&mut *holder)
        .await
        .unwrap();

    let refused =
        RegisterPurchaseUseCase::new(case.docs.repositories.clone(), case.docs.kit.ports.clone())
            .handle(
                &case.docs.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: case.docs.kit.producer,
                    product_id: case.docs.kit.soybean.id,
                    harvest_id: Some(case.docs.kit.harvest.id),
                    quantity: sacks(500),
                    purchased_on: date("2026-09-11"),
                    purchased_at: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await;
    holder.rollback().await.unwrap();

    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::Repository(
            shared_kernel::RepositoryError::Conflict(_)
        ))
    ));
}

const FILL: &str =
    include_str!("../../../migrations/20261126100100_fill_purchases_competence.up.sql");
const COMPETENCE_DOWN: &str =
    include_str!("../../../migrations/20261126100000_add_purchases_competence.down.sql");

#[sqlx::test(migrations = false)]
async fn the_fill_copies_the_purchase_month_and_changes_no_version_or_amount(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    sqlx::query(
        "UPDATE finance.purchases SET competence = NULL, competence_source = NULL WHERE id = $1",
    )
    .bind(purchase.id())
    .execute(&pool)
    .await
    .unwrap();
    let before: (i64, i64) = sqlx::query_as(
        "SELECT p.version, w.amount FROM finance.purchases p
         JOIN finance.purchase_withholdings w ON w.purchase_id = p.id WHERE p.id = $1",
    )
    .bind(purchase.id())
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(FILL))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let after: (Option<NaiveDate>, Option<String>, i64, i64) = sqlx::query_as(
        "SELECT p.competence, p.competence_source, p.version, w.amount FROM finance.purchases p
         JOIN finance.purchase_withholdings w ON w.purchase_id = p.id WHERE p.id = $1",
    )
    .bind(purchase.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after.0, Some(date("2026-09-01")));
    assert_eq!(after.1.as_deref(), Some("purchased_on"));
    assert_eq!((after.2, after.3), before);
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn a_new_purchase_is_written_with_its_competence_never_null(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;

    let stored: (Option<NaiveDate>, Option<String>) =
        sqlx::query_as("SELECT competence, competence_source FROM finance.purchases WHERE id = $1")
            .bind(purchase.id())
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(
        stored,
        (Some(date("2026-09-01")), Some("purchased_on".to_string()))
    );
}

#[sqlx::test(migrations = false)]
async fn the_competence_down_migration_refuses_while_a_month_moved(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    case.note(&purchase, Some("2026-10-02"), 1, false).await;
    super::testing::revert_latest(&pool).await;

    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(COMPETENCE_DOWN))
        .execute(&mut *tx)
        .await;

    let message = refused.unwrap_err().to_string();
    assert!(message.contains("moved competence"), "{message}");
}

#[sqlx::test(migrations = false)]
async fn the_withheld_list_follows_the_stored_competence(pool: PgPool) {
    use crate::application::repositories::traits::purchase_withholding_repository::PurchaseWithholdingFilter;
    use crate::enterprise::value_objects::period::DatePeriod;

    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-28").await;
    case.note(&purchase, Some("2026-10-02"), 1, false).await;
    let october = DatePeriod::new(Some(date("2026-10-01")), Some(date("2026-10-31"))).unwrap();
    let list = |by_competence| {
        let repository = case.docs.repositories.purchase_withholdings.clone();
        let company_id = case.docs.company_id();
        async move {
            repository
                .list(
                    company_id,
                    &PurchaseWithholdingFilter {
                        period: october,
                        by_competence,
                        ..PurchaseWithholdingFilter::default()
                    },
                    &shared_kernel::PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap()
        }
    };

    let by_competence = list(true).await;
    let by_purchase = list(false).await;

    assert_eq!(by_competence.items.len(), 1);
    assert_eq!(by_competence.items[0].competence, date("2026-10-01"));
    assert!(by_competence.items[0].guide.is_some());
    assert!(by_purchase.items.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_link_racing_a_purchase_update_never_deadlocks_and_keeps_the_months_consistent(
    pool: PgPool,
) {
    use crate::application::usecases::purchase::update::{
        UpdatePurchaseRequest, UpdatePurchaseUseCase,
    };

    let case = Case::new(&pool).await;
    let owner = case.docs.owner();
    let updater =
        UpdatePurchaseUseCase::new(case.docs.repositories.clone(), case.docs.kit.ports.clone());
    for round in 0..4 {
        let purchase = case.purchase("2026-09-28").await;
        let key = nfe_key("2610", "55");
        let marker = format!("{key}-{round}");
        let payable = case.payable_of(&purchase).await;
        let link = case.docs.create(
            &owner,
            crate::application::usecases::document::create::CreateForm {
                fields: fields(&[("access_key", &key)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(payable)])
            },
            pdf(&marker),
        );
        let update = updater.handle(
            &owner,
            UpdatePurchaseRequest {
                id: purchase.id(),
                withholding_tax_ids: Some(vec![]),
                withholding_reason: Some("Produtor isento por liminar".to_string()),
                ..UpdatePurchaseRequest::default()
            },
        );
        let (linked, updated) = tokio::join!(link, update);
        for result in [linked.err(), updated.err()].into_iter().flatten() {
            assert!(
                matches!(
                    result,
                    shared_kernel::UseCaseError::Repository(
                        shared_kernel::RepositoryError::Conflict(_)
                    ) | shared_kernel::UseCaseError::Domain(
                        shared_kernel::DomainError::Rule { .. }
                    )
                ),
                "{result:?}"
            );
        }
        sqlx::query("DELETE FROM finance.document_invoices")
            .execute(&pool)
            .await
            .unwrap();
    }

    let inconsistent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.monthly_withholdings m
         LEFT JOIN finance.titles t ON t.origin = 'monthly_withholding' AND t.origin_id = m.id
           AND t.deleted_at IS NULL
         LEFT JOIN LATERAL (SELECT COALESCE(SUM(amount), 0)::bigint AS amount
                            FROM finance.installments WHERE title_id = t.id) i ON true
         WHERE COALESCE(i.amount, 0) <> (
           SELECT COALESCE(SUM(w.amount), 0) FROM finance.purchase_withholdings w
           JOIN finance.purchases p ON p.id = w.purchase_id
           WHERE w.tax_id = m.tax_id AND w.status IN ('withheld', 'reverted')
             AND w.amount IS NOT NULL AND p.competence = m.month)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inconsistent, 0);
}

const L1_QUERY: &str = include_str!("../../../docs/queries/l1-payable-vs-withheld.sql");

type L1Row = (Uuid, String, NaiveDate, i64, i64, i64, i64, i64);

#[test]
fn the_l1_query_is_one_read_only_transaction_that_writes_nothing() {
    let statements: String = L1_QUERY
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n")
        .to_uppercase();
    assert!(statements.trim_start().starts_with("BEGIN READ ONLY;"));
    assert!(statements.trim_end().ends_with("ROLLBACK;"));
    let words: Vec<&str> = statements
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .collect();
    for forbidden in [
        "INSERT",
        "UPDATE",
        "DELETE",
        "MERGE",
        "CREATE",
        "ALTER",
        "DROP",
        "TRUNCATE",
        "GRANT",
        "REVOKE",
        "COPY",
        "TEMP",
        "TEMPORARY",
        "COMMIT",
        "DO",
        "CALL",
    ] {
        assert!(!words.contains(&forbidden), "{forbidden}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_l1_query_lists_only_the_months_whose_payable_differs_from_max_of_withheld_and_paid(
    pool: PgPool,
) {
    use sqlx::Row;

    let case = Case::new(&pool).await;
    case.purchase("2026-09-10").await;
    case.purchase("2026-10-10").await;
    case.purchase("2026-11-10").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let october = case.month("2026-10-01").await.unwrap();
    sqlx::query("UPDATE finance.installments SET amount = amount + 100 WHERE title_id = $1")
        .bind(october.id())
        .execute(&pool)
        .await
        .unwrap();
    let november = case.month("2026-11-01").await.unwrap();
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
        .bind(november.id())
        .execute(&pool)
        .await
        .unwrap();

    let rows = sqlx::raw_sql(L1_QUERY).fetch_all(&pool).await.unwrap();

    let found: Vec<L1Row> = rows
        .iter()
        .map(|row| {
            (
                row.get("company_id"),
                row.get("tax"),
                row.get("month"),
                row.get("payable_total"),
                row.get("w"),
                row.get("s"),
                row.get("expected"),
                row.get("difference"),
            )
        })
        .collect();
    for row in &found {
        println!("{row:?}");
    }
    let company_id = case.docs.company_id();
    assert_eq!(
        found,
        [
            (
                company_id,
                "Funrural".to_string(),
                month("2026-10-01"),
                FUNRURAL + 100,
                FUNRURAL,
                0,
                FUNRURAL,
                100
            ),
            (
                company_id,
                "Funrural".to_string(),
                month("2026-11-01"),
                0,
                FUNRURAL,
                0,
                FUNRURAL,
                -FUNRURAL
            ),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_service_contract_waiver_and_a_funrural_competence_move_do_not_interfere(pool: PgPool) {
    use crate::application::usecases::movement::apply::{
        ApplyMovementRequest, ApplyMovementUseCase,
    };
    use crate::application::usecases::service_contract::fixtures::{request, ticket};
    use crate::application::usecases::service_contract::link_register::{
        RegisterServiceTicketLinksRequest, RegisterServiceTicketLinksUseCase,
    };
    use crate::application::usecases::service_contract::register::RegisterServiceContractUseCase;

    let case = Case::new(&pool).await;
    let kit = &case.docs.kit;
    let waiving = request(kit);
    let contract =
        RegisterServiceContractUseCase::new(case.docs.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), waiving)
            .await
            .unwrap()
            .data
            .contract;
    let linked = ticket(kit);
    RegisterServiceTicketLinksUseCase::new(case.docs.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterServiceTicketLinksRequest {
                service_contract_id: contract.id(),
                ticket_ids: vec![linked.id],
            },
        )
        .await
        .unwrap();
    let purchase = case.purchase("2026-09-28").await;
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL);

    let exit = shared_kernel::events::MovementRegistered {
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
        covered_quantity: None,
        movement_id: Uuid::now_v7(),
        company_id: case.docs.company_id(),
        product_id: kit.soybean.id,
        category: "grain".to_string(),
        kind: shared_kernel::value_objects::MovementKind::Exit,
        transfer_purpose: None,
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: None,
        occurred_at: "2026-12-15T15:00:00Z".parse().unwrap(),
        changes: vec![shared_kernel::events::BalanceChange {
            company_id: case.docs.company_id(),
            product_id: kit.soybean.id,
            owner_id: Some(kit.producer),
            harvest_id: Some(kit.harvest.id),
            delta: -60_000_000,
        }],
    };
    ApplyMovementUseCase::new(case.docs.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            ApplyMovementRequest {
                movement: exit,
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .unwrap();
    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let waived_by: Option<Uuid> = sqlx::query_scalar(
        "SELECT waived_by_service_contract_id FROM finance.withdrawals WHERE company_id = $1",
    )
    .bind(case.docs.company_id())
    .fetch_one(case.pool())
    .await
    .unwrap();
    assert_eq!(waived_by, Some(contract.id()));
    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().source().as_str(), "fiscal_invoice");
    assert!(case.month("2026-09-01").await.is_none());
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
    let titles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles WHERE company_id = $1 AND origin = 'withdrawal'",
    )
    .bind(case.docs.company_id())
    .fetch_one(case.pool())
    .await
    .unwrap();
    assert_eq!(titles, 0);
}

#[path = "qa_competence_tests.rs"]
mod qa;

#[path = "due_date_tests.rs"]
mod due_date;

#[path = "waiting_for_note_tests.rs"]
mod waiting_for_note;

#[path = "withholding_guides_tests.rs"]
mod withholding_guides;

#[path = "late_note_tests.rs"]
mod late_note;
