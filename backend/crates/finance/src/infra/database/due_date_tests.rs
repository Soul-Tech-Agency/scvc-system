use sqlx::Row;

use super::*;
use crate::application::repositories::traits::purchase_withholding_repository::WithheldEntry;
use crate::application::repositories::traits::unit_of_work::{
    MonthPayable, MonthlyWithholdingChange, RecalculatedTax,
};
use crate::application::usecases::purchase_withholding::list::{
    ListPurchaseWithholdingsRequest, ListPurchaseWithholdingsUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::withholding_tax::update::{
    UpdateWithholdingTaxRequest, UpdateWithholdingTaxUseCase,
};
use crate::enterprise::entities::monthly_withholding::{MonthlyWithholding, describe};
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::infra::database::testing::migrate;

const UP: &str = include_str!(
    "../../../migrations/20261127100000_add_withholding_taxes_due_day_adjustment.up.sql"
);
const DOWN: &str = include_str!(
    "../../../migrations/20261127100000_add_withholding_taxes_due_day_adjustment.down.sql"
);
const E5_QUERY: &str = include_str!("../../../docs/queries/e5-month-payables-due-date.sql");

impl Case {
    async fn rows(&self) -> Vec<WithheldEntry> {
        ListPurchaseWithholdingsUseCase::new(
            self.docs.repositories.clone(),
            self.docs.kit.ports.clone(),
        )
        .handle(
            &self.docs.owner(),
            ListPurchaseWithholdingsRequest {
                page: None,
                per_page: None,
                from: date("2026-01-01"),
                to: date("2026-12-31"),
                tax_id: None,
                producer_id: None,
                status: None,
                period: None,
            },
        )
        .await
        .unwrap()
        .data
    }

    async fn settle_installment(&self, title: &Title, number: i16, amount: i64) -> Settlement {
        RegisterSettlementUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .handle(
                &self.docs.owner(),
                RegisterSettlementRequest {
                    title_id: title.id(),
                    version: None,
                    installment_number: number,
                    account_id: self.docs.account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-11-27"),
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn installments(&self, title: &Title, dates: &[(&str, i64)]) {
        sqlx::query("DELETE FROM finance.installments WHERE title_id = $1")
            .bind(title.id())
            .execute(self.pool())
            .await
            .unwrap();
        for (number, (due_on, amount)) in dates.iter().enumerate() {
            sqlx::query(
                "INSERT INTO finance.installments (title_id, number, due_on, amount, settled, company_id)
                 VALUES ($1, $2, $3, $4, 0, $5)",
            )
            .bind(title.id())
            .bind(i16::try_from(number + 1).unwrap())
            .bind(date(due_on))
            .bind(amount)
            .bind(self.docs.company_id())
            .execute(self.pool())
            .await
            .unwrap();
        }
    }

    async fn month_due_on(&self, month: &str) -> NaiveDate {
        sqlx::query_scalar(
            "SELECT due_on FROM finance.monthly_withholdings
             WHERE company_id = $1 AND tax_id = $2 AND month = $3",
        )
        .bind(self.docs.company_id())
        .bind(self.funrural.id())
        .bind(date(month))
        .fetch_one(self.pool())
        .await
        .unwrap()
    }

    async fn installment_dates(&self, month: &str) -> Vec<NaiveDate> {
        self.month(month)
            .await
            .unwrap()
            .installments()
            .iter()
            .map(|installment| installment.due_on())
            .collect()
    }
}

use crate::enterprise::entities::settlement::Settlement;

#[sqlx::test(migrations = false)]
async fn a_tax_that_existed_before_the_release_moves_its_due_date_to_the_previous_business_day(
    pool: PgPool,
) {
    migrate(&pool).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(DOWN))
        .execute(&pool)
        .await
        .unwrap();
    let existing = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.withholding_taxes
           (id, company_id, name, rate, withheld_by_default, active, payee_id, due_day,
            created_at, deleted_at)
         VALUES ($1, $2, 'Funrural', 163, true, true, $3, 20, now(), NULL)",
    )
    .bind(existing)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();

    sqlx::raw_sql(sqlx::AssertSqlSafe(UP))
        .execute(&pool)
        .await
        .unwrap();

    let adjustment: String = sqlx::query_scalar(
        "SELECT due_day_adjustment FROM finance.withholding_taxes WHERE id = $1",
    )
    .bind(existing)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(adjustment, "previous_business_day");
    let refused = sqlx::query(
        "UPDATE finance.withholding_taxes SET due_day_adjustment = 'next_business_day'
         WHERE id = $1",
    )
    .bind(existing)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        refused
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("withholding_taxes_due_day_adjustment_check")
    );
}

#[sqlx::test(migrations = false)]
async fn a_month_past_its_due_date_with_nothing_settled_is_not_paid(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-10").await;
    assert_eq!(
        case.installment_dates("2026-09-01").await,
        [date("2026-10-20")]
    );

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().pending(), None);
    assert!(case.month("2026-09-01").await.is_none());
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn a_month_is_paid_only_when_its_guide_payable_is_settled(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-10").await;
    case.purchase_withholding("2026-09-12", 500).await;
    case.settle_month("2026-09-01", 1_000).await;

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-09-01"));
    let pending = stored.competence().pending().unwrap();
    assert_eq!(pending.month(), month("2026-10-01"));
    assert_eq!(pending.reason().as_str(), "held_leaving_settled");
    assert_eq!(case.amount("2026-09-01").await, FUNRURAL + 500);
    assert_eq!(case.amount("2026-10-01").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_month_whose_settlements_were_all_reversed_is_not_paid(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-10").await;
    let september = case.month("2026-09-01").await.unwrap();
    let settlement = case.docs.settle(&september, 1_000, 0, 0).await;
    case.docs.reverse(&settlement).await;

    case.note(&purchase, Some("2026-10-02"), 1, false).await;

    let stored = case.stored(&purchase).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(case.amount("2026-10-01").await, FUNRURAL);
}

#[sqlx::test(migrations = false)]
async fn purchase_withholdings_rows_carry_their_month_payable_due_date(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-10-10").await;
    let held = case.purchase("2026-10-12").await;
    case.settle_month("2026-10-01", 60_000).await;
    case.note(&held, Some("2026-11-02"), 1, false).await;

    let rows = case.rows().await;

    let row = rows
        .iter()
        .find(|row| row.purchase_id == purchase.id())
        .unwrap();
    assert_eq!(row.competence, month("2026-10-01"));
    assert_eq!(row.due_on, Some(date("2026-11-20")));
    assert_eq!(row.competence_pending_reason, None);
    let held_row = rows
        .iter()
        .find(|row| row.purchase_id == held.id())
        .unwrap();
    assert_eq!(held_row.competence_pending, Some(month("2026-11-01")));
    assert_eq!(
        held_row
            .competence_pending_reason
            .map(|reason| reason.as_str()),
        Some("held_leaving_settled")
    );
    assert_eq!(held_row.due_on, Some(date("2026-11-20")));
}

#[sqlx::test(migrations = false)]
async fn purchase_withholdings_due_on_is_the_earliest_open_installment_or_the_last_when_all_are_settled(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-11-10").await;
    let november = case.month("2026-11-01").await.unwrap();
    let due_on = |rows: Vec<WithheldEntry>| {
        rows.into_iter()
            .find(|row| row.purchase_id == purchase.id())
            .unwrap()
            .due_on
    };

    case.installments(&november, &[("2026-12-15", FUNRURAL)])
        .await;
    assert_eq!(due_on(case.rows().await), Some(date("2026-12-15")));

    case.installments(
        &november,
        &[("2026-12-10", 20_000), ("2026-12-18", FUNRURAL - 20_000)],
    )
    .await;
    assert_eq!(due_on(case.rows().await), Some(date("2026-12-10")));

    let november = case.month("2026-11-01").await.unwrap();
    case.settle_installment(&november, 1, 20_000).await;
    assert_eq!(due_on(case.rows().await), Some(date("2026-12-18")));

    let november = case.month("2026-11-01").await.unwrap();
    case.settle_installment(&november, 2, FUNRURAL - 20_000)
        .await;
    assert_eq!(due_on(case.rows().await), Some(date("2026-12-18")));
}

#[sqlx::test(migrations = false)]
async fn a_setting_change_rewrites_the_month_and_its_installment_in_postgres(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-10-10").await;
    case.purchase("2026-09-10").await;
    let september = case.month("2026-09-01").await.unwrap();
    let settlement = case.docs.settle(&september, 1_000, 0, 0).await;
    case.docs.reverse(&settlement).await;
    assert_eq!(case.month_due_on("2026-10-01").await, date("2026-11-20"));

    let response = UpdateWithholdingTaxUseCase::new(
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

    assert_eq!(
        response.data.due_day_adjustment(),
        DueDayAdjustment::PreviousBusinessDay
    );
    assert_eq!((response.months_recalculated, response.months_kept), (1, 0));
    assert_eq!(case.month_due_on("2026-10-01").await, date("2026-11-19"));
    assert_eq!(
        case.installment_dates("2026-10-01").await,
        [date("2026-11-19")]
    );
    assert_eq!(case.month_due_on("2026-09-01").await, date("2026-10-20"));
    assert_eq!(
        case.installment_dates("2026-09-01").await,
        [date("2026-10-20")]
    );
    assert_eq!(case.audits("finance.title.update").await, 1);
    let stored = case
        .docs
        .repositories
        .withholding_taxes
        .find(case.docs.company_id(), case.funrural.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.due_day_adjustment(),
        DueDayAdjustment::PreviousBusinessDay
    );
}

#[test]
fn the_e5_query_is_one_read_only_transaction_that_writes_nothing() {
    let statements: String = E5_QUERY
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n")
        .to_uppercase();
    assert!(statements.trim_start().starts_with("BEGIN READ ONLY;"));
    assert!(statements.contains("SET LOCAL STATEMENT_TIMEOUT = '60S';"));
    assert!(statements.contains("SET LOCAL LOCK_TIMEOUT = '5S';"));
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
async fn the_e5_query_lists_the_months_to_correct_split_and_ever_settled_apart(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-07-10").await;
    case.purchase("2026-08-10").await;
    case.purchase("2026-09-10").await;
    case.purchase("2026-10-10").await;
    case.purchase("2026-11-10").await;
    let august = case.month("2026-08-01").await.unwrap();
    case.installments(
        &august,
        &[("2026-09-10", 20_000), ("2026-09-20", FUNRURAL - 20_000)],
    )
    .await;
    let october = case.month("2026-10-01").await.unwrap();
    let settlement = case.docs.settle(&october, 1_000, 0, 0).await;
    case.docs.reverse(&settlement).await;
    let november = case.month("2026-11-01").await.unwrap();
    case.installments(&november, &[("2026-12-10", FUNRURAL)])
        .await;

    let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(E5_QUERY))
        .fetch_all(&pool)
        .await
        .unwrap();

    let found: Vec<(String, Uuid, String, NaiveDate, String, NaiveDate)> = rows
        .iter()
        .map(|row| {
            (
                row.get("part"),
                row.get("company_id"),
                row.get("tax"),
                row.get("competence"),
                row.get("current_due_on"),
                row.get("computed_on"),
            )
        })
        .collect();
    let company_id = case.docs.company_id();
    let row = |part: &str, competence: &str, current: &str, computed: &str| {
        (
            part.to_string(),
            company_id,
            "Funrural".to_string(),
            month(competence),
            current.to_string(),
            date(computed),
        )
    };
    assert_eq!(
        found,
        [
            row("to_correct", "2026-11-01", "2026-12-10", "2026-12-18"),
            row(
                "several_installments",
                "2026-08-01",
                "2026-09-10, 2026-09-20",
                "2026-09-18"
            ),
            row("ever_settled", "2026-10-01", "2026-11-20", "2026-11-19"),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_month_lookups_of_a_tax_never_cross_companies(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-10").await;
    case.purchase("2026-10-10").await;
    let september = case.month("2026-09-01").await.unwrap();
    let october = case.month("2026-10-01").await.unwrap();
    case.docs.settle(&september, 1_000, 0, 0).await;
    let months = &case.docs.repositories.monthly_withholdings;
    let company_id = case.docs.company_id();
    let other_company = Uuid::now_v7();
    let titles = [september.id(), october.id()];

    let own = months.of_tax(company_id, case.funrural.id()).await.unwrap();
    let foreign = months
        .of_tax(other_company, case.funrural.id())
        .await
        .unwrap();
    let settled_own = months
        .titles_ever_settled(company_id, &titles)
        .await
        .unwrap();
    let settled_foreign = months
        .titles_ever_settled(other_company, &titles)
        .await
        .unwrap();
    let settled_none = months.titles_ever_settled(company_id, &[]).await.unwrap();

    assert_eq!(own.len(), 2);
    assert!(foreign.is_empty());
    assert_eq!(settled_own.len(), 1);
    assert!(settled_own.contains(&september.id()));
    assert!(settled_foreign.is_empty());
    assert!(settled_none.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_month_created_while_a_tax_setting_changes_makes_the_change_a_conflict(pool: PgPool) {
    let case = Case::new(&pool).await;
    let mut changed = case.funrural.clone();
    changed.set_due_day_adjustment(DueDayAdjustment::PreviousBusinessDay);
    case.purchase("2026-10-10").await;
    let mut changes = Changes::audited(shared_kernel::events::ActionPerformed::new(
        &shared_kernel::Caller::system(None),
        "finance.withholding_tax.update",
        "withholding_tax",
        changed.id(),
    ));
    changes.withholding_taxes.push(Stored::Changed(changed));
    changes.recalculated_tax = Some(RecalculatedTax {
        company_id: case.docs.company_id(),
        tax_id: case.funrural.id(),
        month_ids: Vec::new(),
    });

    let result = case.docs.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    let stored = case
        .docs
        .repositories
        .withholding_taxes
        .find(case.docs.company_id(), case.funrural.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.due_day_adjustment(), DueDayAdjustment::None);
    assert_eq!(case.month_due_on("2026-10-01").await, date("2026-11-20"));
}

#[sqlx::test(migrations = false)]
async fn a_month_created_from_a_stale_tax_read_takes_the_setting_committed_before_it(pool: PgPool) {
    let case = Case::new(&pool).await;
    let stale = MonthlyWithholding::new(&case.funrural, date("2026-10-01"));
    assert_eq!(stale.due_on(), date("2026-11-20"));
    sqlx::query(
        "UPDATE finance.withholding_taxes SET due_day_adjustment = 'previous_business_day'
         WHERE id = $1 AND company_id = $2",
    )
    .bind(case.funrural.id())
    .bind(case.docs.company_id())
    .execute(case.pool())
    .await
    .unwrap();
    let mut changes = Changes::audited(shared_kernel::events::ActionPerformed::new(
        &shared_kernel::Caller::system(None),
        "finance.test",
        "test",
        stale.id(),
    ));
    changes.monthly_withholdings.push(MonthlyWithholdingChange {
        month: stale,
        delta: FUNRURAL,
        payable: Some(MonthPayable {
            description: describe("Funrural", stale.month()),
            category_id: case.category().await,
        }),
    });

    assert!(
        case.docs
            .repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );

    assert_eq!(case.month_due_on("2026-10-01").await, date("2026-11-19"));
}
