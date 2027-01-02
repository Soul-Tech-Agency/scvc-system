//! #155 against Postgres, parts 4 and 5 and the way back (AC-48): the migration that only adds, and
//! each guide of a month read and written by itself. No version writes a second guide or a guide's
//! reversal yet: both are made here.
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest};

use super::*;
use crate::application::repositories::traits::cash_forecast_reader::CashForecastReader;
use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, GuideFilter, PurchaseWithholdingFilter, WithheldEntry,
};
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleUseCase, ReversedPurchase,
};
use crate::application::usecases::withholding_tax::update::{
    UpdateWithholdingTaxRequest, UpdateWithholdingTaxUseCase,
};
use crate::enterprise::entities::offset::{Offset, OffsetRecord};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;
use crate::infra::database::cash_forecast_reader::PgCashForecastReader;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::dashboard_queries::find_title_totals;
use crate::infra::database::queries::find_category_expenses;
use crate::infra::database::testing::{reapply_after, revert_after};

const BEFORE_GUIDES: &str = "20270308100000";
const GUIDES_DOWN: &str =
    include_str!("../../../migrations/20270309100000_add_withholding_guides.down.sql");

impl Case {
    async fn save_guide(&self, fill: impl FnOnce(&mut Changes)) {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ));
        fill(&mut changes);
        assert!(
            self.docs
                .repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    /// The next guide of the month `first` is of.
    async fn guide_after(&self, first: &Title, last: i16, amount: i64) -> Title {
        let mut title = Title::new(TitleDraft {
            company_id: first.company_id(),
            kind: first.kind(),
            partner_id: first.partner_id(),
            description: &format!("{} (guia {})", first.description(), last + 1),
            category_id: first.category_id(),
            origin: first.origin(),
            installments: vec![InstallmentDraft {
                due_on: first.installments()[0].due_on(),
                amount,
            }],
        })
        .unwrap();
        title.number_after(last).unwrap();
        self.save_guide(|changes| changes.titles.push(Stored::New(title.clone())))
            .await;
        title
    }

    async fn reverse_guide(&self, guide: &Title, amount: i64, left: Option<&Purchase>) {
        let offset = Offset::restore(OffsetRecord {
            id: Uuid::now_v7(),
            company_id: guide.company_id(),
            purpose: OffsetPurpose::Reversal,
            contract_id: None,
            sale_id: None,
            amount,
            settled_on: today(),
            created_at: Utc::now(),
            deleted_at: None,
            reason: Some(ReversalReason::WithholdingLeftMonth.reason(None)),
            created_by: None,
            reversed_by: None,
            reversal_reason: None,
            intercompany_settlement_id: None,
            reason_code: Some(ReversalReason::WithholdingLeftMonth),
            purchase_id: left.map(Purchase::id),
        })
        .unwrap();
        let taken = Settlement::offset(
            guide.company_id(),
            offset.id(),
            guide.id(),
            1,
            amount,
            today(),
        )
        .unwrap();
        let mut reduced = self
            .docs
            .repositories
            .titles
            .find(guide.company_id(), guide.id())
            .await
            .unwrap()
            .unwrap();
        reduced.settle(1, amount).unwrap();
        self.save_guide(|changes| {
            changes.titles.push(Stored::Changed(reduced));
            changes.offsets.push(Stored::New(offset));
            changes.settlements.push(Stored::New(taken));
        })
        .await;
    }

    async fn put_on(&self, purchase: &Purchase, guide: &Title) {
        sqlx::query(
            "UPDATE finance.purchase_withholdings SET guide_title_id = $2 WHERE purchase_id = $1",
        )
        .bind(purchase.id())
        .bind(guide.id())
        .execute(self.pool())
        .await
        .unwrap();
    }

    async fn guide_kept(&self, purchase: &Purchase) -> Option<Uuid> {
        sqlx::query_scalar(
            "SELECT guide_title_id FROM finance.purchase_withholdings WHERE purchase_id = $1",
        )
        .bind(purchase.id())
        .fetch_one(self.pool())
        .await
        .unwrap()
    }

    async fn undo_purchase(&self, purchase: &Purchase) {
        RejectPurchaseUseCase::new(self.docs.repositories.clone())
            .handle(
                &Actor::system(None, self.docs.company_id()),
                RejectPurchaseRequest {
                    purchase_id: purchase.id(),
                    code: "insufficient_stock".to_string(),
                    inbox: inbox("finance.PurchaseRejected"),
                },
            )
            .await
            .unwrap();
    }

    /// 09/2026 with its only guide emptied by a reversal.
    async fn reversed_month(&self) -> Title {
        let left = self.purchase("2026-09-05").await;
        let guide = self.month("2026-09-01").await.unwrap();
        self.reverse_guide(&guide, FUNRURAL, Some(&left)).await;
        sqlx::raw_sql(
            "UPDATE finance.purchase_withholdings SET status = 'canceled';
             UPDATE finance.titles t SET reversed_by_offset_id = o.id
             FROM finance.settlements s
             JOIN finance.offsets o ON o.id = s.offset_id AND o.purpose = 'reversal'
             WHERE s.title_id = t.id",
        )
        .execute(self.pool())
        .await
        .unwrap();
        guide
    }

    /// 09/2026 with its first guide paid, the first purchase on it, and a second one with the other
    /// purchase and a part reversed.
    async fn month_of_two_guides(&self) -> ([Purchase; 2], [Title; 2]) {
        let paid = self.purchase("2026-09-05").await;
        self.settle_month("2026-09-01", FUNRURAL).await;
        let open = self.purchase("2026-09-06").await;
        sqlx::raw_sql("UPDATE finance.installments SET amount = settled WHERE settled > 0")
            .execute(self.pool())
            .await
            .unwrap();
        let first = self.month("2026-09-01").await.unwrap();
        let second = self.guide_after(&first, 1, 2 * FUNRURAL).await;
        self.reverse_guide(&second, FUNRURAL, None).await;
        self.put_on(&open, &second).await;
        ([paid, open], [first, second])
    }

    async fn figures(&self) -> Vec<Figures> {
        self.guides(self.docs.company_id(), GuideFilter::default())
            .await
            .iter()
            .map(figures)
            .collect()
    }

    async fn guides(&self, company_id: Uuid, filter: GuideFilter) -> Vec<Guide> {
        self.docs
            .repositories
            .purchase_withholdings
            .guides(company_id, &filter)
            .await
            .unwrap()
    }

    async fn withheld_rows(&self, period: DatePeriod) -> (i64, Vec<WithheldEntry>) {
        let page = self
            .docs
            .repositories
            .purchase_withholdings
            .list(
                self.docs.company_id(),
                &PurchaseWithholdingFilter {
                    period,
                    by_competence: true,
                    ..PurchaseWithholdingFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        (page.total, page.items)
    }
}

fn period(from: &str, to: &str) -> DatePeriod {
    DatePeriod::new(Some(date(from)), Some(date(to))).unwrap()
}

/// `[amount, settled, reversed, difference]`.
type Figures = (Uuid, i64, [i64; 4], &'static str);

fn figures(guide: &Guide) -> Figures {
    (
        guide.title_id,
        guide.number,
        [
            guide.amount,
            guide.settled,
            guide.reversed,
            guide.difference,
        ],
        guide.status(),
    )
}

#[sqlx::test(migrations = false)]
async fn each_guide_of_a_month_reads_only_what_is_on_it(pool: PgPool) {
    let case = Case::new(&pool).await;
    let paid = case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    case.settle_month("2026-09-01", 2 * FUNRURAL).await;
    case.undo_purchase(&left).await;
    let first = case.month("2026-09-01").await.unwrap();
    let open = case.purchase("2026-09-07").await;
    let october = case.purchase("2026-10-05").await;
    sqlx::raw_sql("UPDATE finance.installments SET amount = settled WHERE settled > 0")
        .execute(&pool)
        .await
        .unwrap();
    let second = case.guide_after(&first, 1, FUNRURAL).await;
    case.reverse_guide(&second, FUNRURAL, None).await;
    let third = case.guide_after(&first, 2, 2 * FUNRURAL).await;
    case.reverse_guide(&third, FUNRURAL, None).await;
    case.put_on(&open, &third).await;

    let company_id = case.docs.company_id();
    let september = period("2026-09-10", "2026-09-20");
    let of_september = GuideFilter {
        period: september,
        ..GuideFilter::default()
    };
    let listed = case.guides(company_id, of_september.clone()).await;

    assert_eq!(
        listed.iter().map(figures).collect::<Vec<_>>(),
        [
            (
                first.id(),
                1,
                [2 * FUNRURAL, 2 * FUNRURAL, 0, FUNRURAL],
                "settled"
            ),
            (
                second.id(),
                2,
                [FUNRURAL, FUNRURAL, FUNRURAL, 0],
                "reversed"
            ),
            (third.id(), 3, [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open"),
        ]
    );
    assert_eq!(listed[2].description, "Funrural retido em 09/2026 (guia 3)");
    assert_eq!(listed[2].tax_name, "Funrural");
    assert_eq!(listed[2].month, month("2026-09-01"));
    assert_eq!(listed[2].due_on, date("2026-10-20"));

    let (total, rows) = case.withheld_rows(september).await;
    assert_eq!(total, 3);
    let own: Vec<_> = rows
        .iter()
        .map(|row| (row.purchase_id, row.status, row.guide.as_ref().unwrap()))
        .collect();
    assert_eq!(
        own,
        [
            (open.id(), WithholdingStatus::Withheld, &listed[2]),
            (left.id(), WithholdingStatus::Reverted, &listed[0]),
            (paid.id(), WithholdingStatus::Withheld, &listed[0]),
        ]
    );
    let repository = &case.docs.repositories.purchase_withholdings;
    for (guide, purchase) in [(&first, &paid), (&third, &open)] {
        let waiting = repository
            .guides_waiting_for_note(company_id, Some(guide.id()))
            .await
            .unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].purchase_ids, [purchase.id()]);
        assert_eq!(waiting[0].amount, FUNRURAL);
    }

    let whole_year = case.guides(company_id, GuideFilter::default()).await;
    assert_eq!(whole_year[..3], listed);
    let next = &whole_year[3];
    assert_eq!((next.month, next.number), (month("2026-10-01"), 1));
    assert_eq!(next.amount, october.withheld_value().unwrap());
    let named = GuideFilter::named(vec![third.id()]);
    assert_eq!(case.guides(company_id, named).await, listed[2..]);
    for tax_id in [case.funrural.id(), Uuid::now_v7()] {
        let of_the_tax = GuideFilter {
            tax_id: Some(tax_id),
            ..of_september.clone()
        };
        let found = case.guides(company_id, of_the_tax).await.len();
        assert_eq!(found, if tax_id == case.funrural.id() { 3 } else { 0 });
    }
    let stranger = Uuid::now_v7();
    assert!(case.guides(stranger, of_september).await.is_empty());
    let foreign = GuideFilter::named(vec![third.id()]);
    assert!(case.guides(stranger, foreign).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_purchase_saved_again_keeps_the_guide_its_tax_is_on(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-05").await;
    let guide = case.month("2026-09-01").await.unwrap();
    assert_eq!(case.guide_kept(&purchase).await, None);
    case.put_on(&purchase, &guide).await;

    let stored = case.stored(&purchase).await;
    case.save_guide(|changes| changes.purchases.push(Stored::Changed(stored)))
        .await;

    assert_eq!(case.guide_kept(&purchase).await, Some(guide.id()));
}

#[sqlx::test(migrations = false)]
async fn a_guides_reversal_is_read_with_the_purchase_it_came_from(pool: PgPool) {
    let case = Case::new(&pool).await;
    let left = case.purchase("2026-09-05").await;
    let guide = case.month("2026-09-01").await.unwrap();
    case.reverse_guide(&guide, FUNRURAL, Some(&left)).await;

    let shown = GetTitleUseCase::new(case.docs.repositories.clone(), case.docs.kit.ports.clone())
        .handle(&case.docs.owner(), GetTitleRequest { id: guide.id() })
        .await
        .unwrap();

    let read: Vec<_> = shown
        .reversals
        .iter()
        .map(|reversal| (reversal.offset.amount(), reversal.purchase.clone()))
        .collect();
    assert_eq!(
        read,
        [(
            FUNRURAL,
            Some(ReversedPurchase {
                id: left.id(),
                purchased_on: date("2026-09-05"),
                product_name: Some("Soja".to_string()),
            })
        )]
    );
    let purchases = &case.docs.repositories.purchases;
    let named = [left.id()];
    assert_eq!(
        purchases
            .find_many(case.docs.company_id(), &named)
            .await
            .unwrap(),
        [case.stored(&left).await]
    );
    assert!(
        purchases
            .find_many(Uuid::now_v7(), &named)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn what_a_guide_lost_is_in_no_total_to_pay(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap();
    assert_eq!(guide.amount(), 2 * FUNRURAL);
    let company_id = case.docs.company_id();
    let due_on = date("2026-10-20");
    let to_pay = async || {
        let mut conn = pool.acquire().await.unwrap();
        find_title_totals(&mut conn, company_id, None, today())
            .await
            .unwrap()
            .payable
            .open_amount
    };
    let forecast = async || {
        PgCashForecastReader::new(pool.clone())
            .read(
                company_id,
                date("2026-10-01"),
                date("2026-10-31"),
                true,
                false,
            )
            .await
            .unwrap()
    };
    let (owed, balance) = (to_pay().await, forecast().await.balance);

    case.reverse_guide(&guide, FUNRURAL, Some(&left)).await;

    assert_eq!(to_pay().await, owed - FUNRURAL);
    let expected = forecast().await;
    assert_eq!(expected.due[&due_on].payable, FUNRURAL);
    assert_eq!(expected.balance, balance);
    let listed = case
        .docs
        .repositories
        .titles
        .list(
            company_id,
            &TitleFilter {
                origin: Some(TitleOriginKind::MonthlyWithholding),
                ..TitleFilter::default()
            },
            today(),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!((listed.total, listed.open_amount), (1, FUNRURAL));
    let report = case
        .docs
        .repositories
        .categories
        .report(company_id, due_on, today())
        .await
        .unwrap();
    let taxes = report
        .iter()
        .find(|line| line.category_id == guide.category_id())
        .unwrap();
    assert_eq!(
        (taxes.due, taxes.done, taxes.reversed),
        (FUNRURAL, 0, FUNRURAL)
    );
    let costs = find_category_expenses(&pool, company_id, &[guide.category_id()], due_on, today())
        .await
        .unwrap();
    assert_eq!(
        costs.iter().map(|cost| cost.amount).collect::<Vec<_>>(),
        [FUNRURAL]
    );
}

#[sqlx::test(migrations = false)]
async fn turning_the_switches_off_keeps_the_guides_already_written(pool: PgPool) {
    let case = Case::new(&pool).await;
    let ([paid, _], [first, second]) = case.month_of_two_guides().await;
    let on_first = (first.id(), 1, [FUNRURAL, FUNRURAL, 0, 0], "settled");
    let on_second = (
        second.id(),
        2,
        [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0],
        "open",
    );
    assert_eq!(case.figures().await, [on_first, on_second]);

    let entered = case.purchase("2026-09-07").await;

    let grown = [3 * FUNRURAL, FUNRURAL, FUNRURAL, 0];
    assert_eq!(
        case.figures().await,
        [on_first, (second.id(), 2, grown, "open")]
    );
    assert_eq!(case.guide_kept(&entered).await, Some(second.id()));

    case.undo_purchase(&entered).await;

    let reversed = [3 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0];
    let on_second = (second.id(), 2, reversed, "open");
    assert_eq!(case.figures().await, [on_first, on_second]);

    case.undo_purchase(&paid).await;

    let difference = [FUNRURAL, FUNRURAL, 0, FUNRURAL];
    let on_first = (first.id(), 1, difference, "settled");
    assert_eq!(case.figures().await, [on_first, on_second]);
    assert_eq!(
        case.stored(&paid).await.withholdings()[0].status(),
        WithholdingStatus::Reverted
    );

    case.docs.settle(&second, FUNRURAL, 0, 0).await;
    let after_both_paid = case.purchase("2026-09-08").await;

    let owing = [4 * FUNRURAL, 3 * FUNRURAL, 2 * FUNRURAL, 0];
    assert_eq!(
        case.figures().await,
        [on_first, (second.id(), 2, owing, "partial")]
    );
    assert_eq!(case.guide_kept(&after_both_paid).await, Some(second.id()));
    let titles = &case.docs.repositories.titles;
    assert_eq!(
        titles
            .find(case.docs.company_id(), first.id())
            .await
            .unwrap(),
        Some(first)
    );
}

#[sqlx::test(migrations = false)]
async fn a_month_with_only_a_reversed_guide_opens_the_next_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let first = case.reversed_month().await;
    let reversed = [FUNRURAL, FUNRURAL, FUNRURAL, 0];
    let on_first = (first.id(), 1, reversed, "reversed");

    let entered = [
        case.purchase("2026-09-06").await,
        case.purchase("2026-09-07").await,
    ];

    let guides = case
        .guides(case.docs.company_id(), GuideFilter::default())
        .await;
    let second = guides.last().unwrap();
    assert_eq!(second.description, "Funrural retido em 09/2026 (guia 2)");
    assert_eq!(second.due_on, date("2026-10-20"));
    assert_eq!(
        guides.iter().map(figures).collect::<Vec<_>>(),
        [
            on_first,
            (second.title_id, 2, [2 * FUNRURAL, 0, 0, 0], "open")
        ]
    );
    for purchase in &entered {
        assert_eq!(case.guide_kept(purchase).await, Some(second.title_id));
        case.undo_purchase(purchase).await;
    }
    assert_eq!(case.figures().await, [on_first]);
}

#[sqlx::test(migrations = false)]
async fn a_reversed_guide_does_not_hold_the_due_day_of_its_tax(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.reversed_month().await;
    case.purchase("2026-10-05").await;

    let changed = UpdateWithholdingTaxUseCase::new(
        case.docs.repositories.clone(),
        case.docs.kit.ports.clone(),
    )
    .handle(
        &case.docs.owner(),
        UpdateWithholdingTaxRequest {
            id: case.funrural.id(),
            due_day_adjustment: Some("previous_business_day".to_string()),
            ..UpdateWithholdingTaxRequest::default()
        },
    )
    .await
    .unwrap();

    assert_eq!((changed.months_recalculated, changed.months_kept), (1, 0));
    let october = case.month("2026-10-01").await.unwrap();
    assert_eq!(october.installments()[0].due_on(), date("2026-11-19"));
}

#[sqlx::test(migrations = false)]
async fn a_note_moves_an_amount_between_the_unpaid_guides_only(pool: PgPool) {
    let case = Case::new(&pool).await;
    let ([paid, open], [first, second]) = case.month_of_two_guides().await;
    let on_first = (first.id(), 1, [FUNRURAL, FUNRURAL, 0, 0], "settled");

    case.note(&paid, Some("2026-10-02"), 1, false).await;
    case.note(&open, Some("2026-10-02"), 1, false).await;

    let held = case.stored(&paid).await;
    assert_eq!(held.competence().month(), month("2026-09-01"));
    assert_eq!(
        held.competence().pending().unwrap().reason().as_str(),
        "held_leaving_settled"
    );
    let october = case.month("2026-10-01").await.unwrap();
    let emptied = [2 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0];
    assert_eq!(
        case.figures().await,
        [
            on_first,
            (second.id(), 2, emptied, "reversed"),
            (october.id(), 1, [FUNRURAL, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.guide_kept(&open).await, None);

    let back = case.purchase("2026-10-06").await;
    case.note(&back, Some("2026-09-20"), 1, false).await;

    assert_eq!(
        case.figures().await,
        [
            on_first,
            (second.id(), 2, emptied, "reversed"),
            (october.id(), 1, [2 * FUNRURAL, 0, 0, 0], "open")
        ]
    );
    let waiting = case.stored(&back).await;
    assert_eq!(
        waiting.competence().pending().unwrap().reason().as_str(),
        "held_entering_settled"
    );
}

#[path = "guide_reversal_tests.rs"]
mod reversal;

async fn rows_kept(pool: &PgPool) -> Vec<String> {
    let mut rows = Vec::new();
    for table in [
        "titles",
        "installments",
        "settlements",
        "offsets",
        "purchases",
        "purchase_withholdings",
        "monthly_withholdings",
    ] {
        let found: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT jsonb_strip_nulls(to_jsonb(r))::text FROM finance.{table} r ORDER BY 1"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        assert!(!found.is_empty() || table == "offsets", "{table}");
        rows.extend(found);
    }
    rows
}

#[sqlx::test(migrations = false)]
async fn the_guides_migration_changes_no_existing_row(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-10-05").await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", 1_000).await;
    case.purchase("2026-08-05").await;
    case.settle_month("2026-08-01", FUNRURAL).await;
    case.purchase("2026-07-06").await;
    case.settle_month("2026-07-01", FUNRURAL).await;
    case.purchase("2026-07-07").await;
    let removed = case.purchase("2026-06-05").await;
    case.undo_purchase(&removed).await;
    assert!(case.month("2026-06-01").await.is_none());
    let year = period("2026-06-01", "2026-10-31");
    let company_id = case.docs.company_id();
    let read = async || {
        (
            case.guides(company_id, GuideFilter::default()).await,
            case.withheld_rows(year).await,
        )
    };
    let (rows, answers) = (rows_kept(&pool).await, read().await);
    assert_eq!(answers.0.len(), 4);

    revert_after(&pool, BEFORE_GUIDES).await;
    assert_eq!(rows_kept(&pool).await, rows);
    reapply_after(&pool, BEFORE_GUIDES).await;

    assert_eq!(rows_kept(&pool).await, rows);
    assert_eq!(read().await, answers);
}

#[sqlx::test(migrations = false)]
async fn a_guide_named_by_an_amount_holds_the_down_and_not_the_company_purge(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-05").await;
    let guide = case.month("2026-09-01").await.unwrap();
    case.put_on(&purchase, &guide).await;

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(GUIDES_DOWN))
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("would be lost"), "{refused}");
    assert_eq!(case.guide_kept(&purchase).await, Some(guide.id()));
    case.reverse_guide(&guide, FUNRURAL, Some(&purchase)).await;

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        case.docs.repositories.unit_of_work.clone(),
        case.docs.kit.storage.clone(),
    )
    .handle(
        &Actor::system(None, case.docs.company_id()),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.purchase_withholdings")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
