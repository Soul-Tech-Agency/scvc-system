//! QA [Backend]: the three finance payroll queries (ADR 0017 Amendments 6 and 9) on real
//! PostgreSQL: DBA C3, Code Review F-L2 and the Amendment 6 gate list. Each negative control
//! runs the production statement (its text is cut out of `payroll_queries.rs`) with ONE predicate
//! or expression removed, on the same seed, and must return what the real statement hides.

use chrono::{NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::payroll_queries::{
    PayrollEmployeePayment, PayrollTitle, find_payroll_employee_payments, find_payroll_titles,
    find_unlinked_payroll_titles,
};
use super::testing::migrate;

const SOURCE: &str = include_str!("payroll_queries.rs");

/// The production constant `name`, with the first `remove` replaced by `with`.
fn mutated(name: &str, remove: &str, with: &str) -> String {
    let code = SOURCE.split("#[cfg(test)]").next().unwrap();
    let at = code.find(&format!("const {name}: &str =")).unwrap();
    let start = at + code[at..].find('"').unwrap() + 1;
    let end = start + code[start..].find("\";").unwrap();
    let statement = &code[start..end];
    assert!(statement.contains(remove), "{remove} not in {statement}");
    statement.replacen(remove, with, 1)
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

async fn category(pool: &PgPool, company_id: Uuid, is_payroll: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
         VALUES ($1, $2, $3, 'expense', $4, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(format!("Categoria {id}"))
    .bind(is_payroll)
    .execute(pool)
    .await
    .unwrap();
    id
}

struct Title<'a> {
    company_id: Uuid,
    category_id: Uuid,
    partner_id: Option<Uuid>,
    kind: &'a str,
    origin: &'a str,
    origin_id: Option<Uuid>,
    removed: bool,
    /// (due_on, amount, settled)
    installments: &'a [(&'a str, i64, i64)],
}

fn manual<'a>(
    company_id: Uuid,
    category_id: Uuid,
    partner_id: Option<Uuid>,
    installments: &'a [(&'a str, i64, i64)],
) -> Title<'a> {
    Title {
        company_id,
        category_id,
        partner_id,
        kind: "payable",
        origin: "manual",
        origin_id: None,
        removed: false,
        installments,
    }
}

async fn title(pool: &PgPool, title: Title<'_>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
            created_at, deleted_at)
         VALUES ($1, $2, $3, $4, 'Conta', $5, $6, $7, now(), $8)",
    )
    .bind(id)
    .bind(title.company_id)
    .bind(title.kind)
    .bind(title.partner_id)
    .bind(title.category_id)
    .bind(title.origin)
    .bind(title.origin_id)
    .bind(title.removed.then(Utc::now))
    .execute(pool)
    .await
    .unwrap();
    for (number, (due_on, amount, settled)) in title.installments.iter().enumerate() {
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(title.company_id)
        .bind(number as i16 + 1)
        .bind(date(due_on))
        .bind(amount)
        .bind(settled)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

struct Payment<'a> {
    company_id: Uuid,
    partner_id: Uuid,
    kind: &'a str,
    month: &'a str,
    canceled: bool,
    origin: &'a str,
    origin_id: Option<Uuid>,
    /// the payable's installments; `None` = no payable at all
    installments: Option<&'a [(&'a str, i64, i64)]>,
    /// the payable is removed even if the payment is not canceled
    payable_removed: bool,
}

fn payment_of<'a>(
    company_id: Uuid,
    partner_id: Uuid,
    month: &'a str,
    installments: &'a [(&'a str, i64, i64)],
) -> Payment<'a> {
    Payment {
        company_id,
        partner_id,
        kind: "salary",
        month,
        canceled: false,
        origin: "manual",
        origin_id: None,
        installments: Some(installments),
        payable_removed: false,
    }
}

async fn payment(pool: &PgPool, p: Payment<'_>) -> Uuid {
    let id = Uuid::now_v7();
    let category_id = category(pool, p.company_id, false).await;
    let amount: i64 = p
        .installments
        .map(|rows| rows.iter().map(|(_, amount, _)| amount).sum())
        .unwrap_or(100);
    sqlx::query(
        "INSERT INTO finance.employee_payments
           (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
            status, origin, origin_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now())",
    )
    .bind(id)
    .bind(p.company_id)
    .bind(p.partner_id)
    .bind(p.kind)
    .bind(date(p.month))
    .bind(amount)
    .bind(date("2026-11-07"))
    .bind(category_id)
    .bind(if p.canceled { "canceled" } else { "registered" })
    .bind(p.origin)
    .bind(p.origin_id)
    .execute(pool)
    .await
    .unwrap();
    if let Some(installments) = p.installments {
        title(
            pool,
            Title {
                company_id: p.company_id,
                category_id,
                partner_id: Some(p.partner_id),
                kind: "payable",
                origin: "employee_payment",
                origin_id: Some(id),
                removed: p.payable_removed,
                installments,
            },
        )
        .await;
    }
    id
}

fn by_id<T, F: Fn(&T) -> Uuid>(mut rows: Vec<T>, id: F) -> Vec<T> {
    rows.sort_by_key(|row| id(row));
    rows
}

// =============================================================================================
// find_payroll_titles
// =============================================================================================

struct TitleWorld {
    company: Uuid,
    elsewhere: Uuid,
    partner: Uuid,
    guide: Uuid,
    removed: Uuid,
    payee_less: Uuid,
    receivable: Uuid,
    employee_payment_title: Uuid,
    theirs: Uuid,
}

async fn title_world(pool: &PgPool) -> TitleWorld {
    migrate(pool).await;
    let (company, elsewhere, partner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let payroll = category(pool, company, true).await;
    let plain = category(pool, company, false).await;
    // installments inserted out of due-date order: MIN(due_on), SUM(amount) are the query's
    let guide = title(
        pool,
        manual(
            company,
            payroll,
            Some(partner),
            &[
                ("2026-12-20", 60_000, 10_000),
                ("2026-11-10", 40_000, 40_000),
                ("2027-01-05", 5, 0),
            ],
        ),
    )
    .await;
    let removed = title(
        pool,
        Title {
            removed: true,
            ..manual(company, plain, Some(partner), &[("2026-11-20", 1_000, 0)])
        },
    )
    .await;
    let payee_less = title(
        pool,
        manual(company, payroll, None, &[("2026-11-25", 7_000, 0)]),
    )
    .await;
    let receivable = title(
        pool,
        Title {
            kind: "receivable",
            ..manual(company, plain, Some(partner), &[("2026-11-30", 9_000, 0)])
        },
    )
    .await;
    let employee_payment_title = title(
        pool,
        Title {
            origin: "employee_payment",
            origin_id: Some(Uuid::now_v7()),
            ..manual(
                company,
                payroll,
                Some(partner),
                &[("2026-11-07", 250_000, 250_000)],
            )
        },
    )
    .await;
    let their_category = category(pool, elsewhere, true).await;
    let theirs = title(
        pool,
        manual(
            elsewhere,
            their_category,
            Some(partner),
            &[("2026-11-20", 5_000, 0)],
        ),
    )
    .await;
    TitleWorld {
        company,
        elsewhere,
        partner,
        guide,
        removed,
        payee_less,
        receivable,
        employee_payment_title,
        theirs,
    }
}

#[sqlx::test(migrations = false)]
async fn titles_of_any_origin_and_kind_come_with_total_first_due_flag_and_payee(pool: PgPool) {
    let w = title_world(&pool).await;
    let all = [
        w.guide,
        w.removed,
        w.payee_less,
        w.receivable,
        w.employee_payment_title,
        w.theirs,
        Uuid::now_v7(),
    ];

    let found = by_id(
        find_payroll_titles(&pool, w.company, &all).await.unwrap(),
        |t| t.id,
    );

    let expect = |id, total, payroll, payee, due: &str, removed| PayrollTitle {
        id,
        total,
        category_is_payroll: payroll,
        payee_partner_id: payee,
        due_on: date(due),
        removed,
    };
    let expected = by_id(
        vec![
            expect(w.guide, 100_005, true, Some(w.partner), "2026-11-10", false),
            expect(w.removed, 1_000, false, Some(w.partner), "2026-11-20", true),
            // F-L2: a payee-less title answers `payee_partner_id: None`
            expect(w.payee_less, 7_000, true, None, "2026-11-25", false),
            // F-L2: the kind is not filtered (a receivable is a title too), origin neither
            expect(
                w.receivable,
                9_000,
                false,
                Some(w.partner),
                "2026-11-30",
                false,
            ),
            expect(
                w.employee_payment_title,
                250_000,
                true,
                Some(w.partner),
                "2026-11-07",
                false,
            ),
        ],
        |t| t.id,
    );
    assert_eq!(found, expected);
    assert!(
        !found.iter().any(|t| t.id == w.theirs),
        "another company's title"
    );
}

#[sqlx::test(migrations = false)]
async fn titles_of_another_company_and_empty_inputs_answer_nothing(pool: PgPool) {
    let w = title_world(&pool).await;

    assert!(
        find_payroll_titles(&pool, w.company, &[w.theirs])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_payroll_titles(&pool, w.elsewhere, &[w.guide, w.removed])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_payroll_titles(&pool, w.company, &[])
            .await
            .unwrap()
            .is_empty()
    );
    // the same id twice comes back once
    let twice = find_payroll_titles(&pool, w.company, &[w.guide, w.guide])
        .await
        .unwrap();
    assert_eq!(twice.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn control_titles_without_the_company_predicate_the_seed_shows_the_foreign_title(
    pool: PgPool,
) {
    let w = title_world(&pool).await;
    let statement = mutated(
        "FIND_PAYROLL_TITLES",
        "t.company_id = $1 AND t.id = ANY($2)",
        "$1::uuid IS NOT NULL AND t.id = ANY($2)",
    );

    let found: Vec<PayrollTitle> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(w.company)
        .bind(vec![w.theirs])
        .fetch_all(&pool)
        .await
        .unwrap();

    assert_eq!(found.iter().map(|t| t.id).collect::<Vec<_>>(), [w.theirs]);
}

// =============================================================================================
// find_payroll_employee_payments
// =============================================================================================

struct PaymentWorld {
    company: Uuid,
    elsewhere: Uuid,
    ana: Uuid,
    rui: Uuid,
    open: Uuid,
    partial: Uuid,
    two_installments: Uuid,
    canceled: Uuid,
    scheduled: Uuid,
    month_start: Uuid,
    month_end: Uuid,
    before: Uuid,
    after: Uuid,
    theirs_same_partner: Uuid,
    foreign_employee: Uuid,
    thirteenth: Uuid,
}

async fn payment_world(pool: &PgPool) -> PaymentWorld {
    migrate(pool).await;
    let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
    let (ana, rui, foreign) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let open = payment(
        pool,
        payment_of(company, ana, "2026-10-01", &[("2026-11-07", 250_000, 0)]),
    )
    .await;
    let partial = payment(
        pool,
        payment_of(
            company,
            rui,
            "2026-10-01",
            &[("2026-11-07", 300_000, 120_000)],
        ),
    )
    .await;
    // DBA C3: two installments, both partly settled: paid is SUM(settled), due MIN(due_on)
    let two_installments = payment(
        pool,
        payment_of(
            company,
            ana,
            "2026-09-01",
            &[
                ("2026-10-30", 100_000, 40_000),
                ("2026-10-07", 100_000, 25_000),
            ],
        ),
    )
    .await;
    // DBA C3: canceled -> paid 0 and due_on NULL even if (corrupt/legacy data) the payable is
    // still live with a settled amount: the CASE, not the join, is what is under test
    let canceled = payment(
        pool,
        Payment {
            canceled: true,
            ..payment_of(
                company,
                ana,
                "2026-08-01",
                &[("2026-09-07", 90_000, 55_000)],
            )
        },
    )
    .await;
    // a canceled payment whose payable was removed (the real shape)
    payment(
        pool,
        Payment {
            canceled: true,
            payable_removed: true,
            ..payment_of(company, rui, "2026-08-01", &[("2026-09-07", 10_000, 0)])
        },
    )
    .await;
    // F-L2: origin and origin_id other than manual/None
    let launch = Uuid::now_v7();
    let scheduled = payment(
        pool,
        Payment {
            origin: "scheduled_salary",
            origin_id: Some(launch),
            ..payment_of(company, rui, "2026-11-01", &[("2026-12-07", 280_000, 0)])
        },
    )
    .await;
    let thirteenth = payment(
        pool,
        Payment {
            kind: "thirteenth_salary",
            ..payment_of(
                company,
                rui,
                "2026-11-01",
                &[("2026-11-30", 150_000, 150_000)],
            )
        },
    )
    .await;
    // the window edges: from = 2026-08-01 .. to = 2026-11-01 are inclusive
    let month_start = canceled; // 2026-08-01 is the lower edge
    let month_end = scheduled; // 2026-11-01 is the upper edge
    let before = payment(
        pool,
        payment_of(company, ana, "2026-07-01", &[("2026-08-07", 1, 0)]),
    )
    .await;
    let after = payment(
        pool,
        payment_of(company, ana, "2026-12-01", &[("2027-01-07", 1, 0)]),
    )
    .await;
    // the same partner id in ANOTHER company, and another company's employee
    let theirs_same_partner = payment(
        pool,
        payment_of(elsewhere, ana, "2026-10-01", &[("2026-11-07", 777, 0)]),
    )
    .await;
    let foreign_employee = payment(
        pool,
        payment_of(elsewhere, foreign, "2026-10-01", &[("2026-11-07", 888, 0)]),
    )
    .await;
    PaymentWorld {
        company,
        elsewhere,
        ana,
        rui,
        open,
        partial,
        two_installments,
        canceled,
        scheduled,
        month_start,
        month_end,
        before,
        after,
        theirs_same_partner,
        foreign_employee,
        thirteenth,
    }
}

fn window() -> (NaiveDate, NaiveDate) {
    (date("2026-08-01"), date("2026-11-01"))
}

fn row(rows: &[PayrollEmployeePayment], id: Uuid) -> &PayrollEmployeePayment {
    rows.iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("{id} absent"))
}

#[sqlx::test(migrations = false)]
async fn payments_carry_paid_as_the_sum_of_settled_and_the_first_due(pool: PgPool) {
    let w = payment_world(&pool).await;
    let (from, to) = window();

    let rows = find_payroll_employee_payments(&pool, w.company, &[w.ana, w.rui], from, to)
        .await
        .unwrap();

    let open = row(&rows, w.open);
    assert_eq!(
        (open.paid, open.due_on, open.canceled, open.amount),
        (0, Some(date("2026-11-07")), false, 250_000)
    );
    assert_eq!(open.partner_id, w.ana);
    assert_eq!(open.kind, "salary");
    assert_eq!(open.reference_month, date("2026-10-01"));
    assert_eq!((open.origin.as_str(), open.origin_id), ("manual", None));
    let partial = row(&rows, w.partial);
    assert_eq!((partial.paid, partial.amount), (120_000, 300_000));
    // two partly settled installments: SUM(settled) = 65_000, MIN(due_on) = the earlier one
    let two = row(&rows, w.two_installments);
    assert_eq!(two.paid, 65_000);
    assert_eq!(two.due_on, Some(date("2026-10-07")));
    assert_eq!(two.amount, 200_000);
    // every kind is returned (the use case filters)
    let thirteenth = row(&rows, w.thirteenth);
    assert_eq!(
        (thirteenth.kind.as_str(), thirteenth.paid),
        ("thirteenth_salary", 150_000)
    );
    // F-L2: scheduled origin and its launch id are carried
    let scheduled = row(&rows, w.scheduled);
    assert_eq!(scheduled.origin, "scheduled_salary");
    assert!(scheduled.origin_id.is_some());
}

#[sqlx::test(migrations = false)]
async fn a_canceled_payment_is_flagged_with_paid_zero_and_no_due_date(pool: PgPool) {
    let w = payment_world(&pool).await;
    let (from, to) = window();

    let rows = find_payroll_employee_payments(&pool, w.company, &[w.ana, w.rui], from, to)
        .await
        .unwrap();

    let canceled = row(&rows, w.canceled);
    assert!(canceled.canceled);
    assert_eq!(
        canceled.paid, 0,
        "a live payable with settled 55_000 must not leak into paid"
    );
    assert_eq!(canceled.due_on, None);
    assert_eq!(canceled.amount, 90_000, "the amount stays");
    // the real shape (payable removed) answers the same
    let removed_payable: Vec<_> = rows
        .iter()
        .filter(|r| r.canceled && r.partner_id == w.rui)
        .collect();
    assert_eq!(removed_payable.len(), 1);
    assert_eq!(
        (removed_payable[0].paid, removed_payable[0].due_on),
        (0, None)
    );
}

#[sqlx::test(migrations = false)]
async fn the_window_is_inclusive_and_other_companies_and_employees_are_absent(pool: PgPool) {
    let w = payment_world(&pool).await;
    let (from, to) = window();

    let rows = find_payroll_employee_payments(&pool, w.company, &[w.ana, w.rui], from, to)
        .await
        .unwrap();
    let found: Vec<Uuid> = rows.iter().map(|r| r.id).collect();

    assert!(
        found.contains(&w.month_start) && found.contains(&w.month_end),
        "inclusive edges"
    );
    assert!(
        !found.contains(&w.before) && !found.contains(&w.after),
        "outside the window"
    );
    // ordered by reference_month then id
    let order: Vec<(NaiveDate, Uuid)> = rows.iter().map(|r| (r.reference_month, r.id)).collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
    // DBA C3: payments of another company's employee are absent, even asking for the id
    for other in [w.theirs_same_partner, w.foreign_employee] {
        assert!(!found.contains(&other));
    }
    let foreign_partner: Uuid =
        sqlx::query_scalar("SELECT employee_id FROM finance.employee_payments WHERE id = $1")
            .bind(w.foreign_employee)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        find_payroll_employee_payments(&pool, w.company, &[foreign_partner], from, to)
            .await
            .unwrap()
            .is_empty()
    );
    // the other company sees only its own two
    let theirs =
        find_payroll_employee_payments(&pool, w.elsewhere, &[w.ana, foreign_partner], from, to)
            .await
            .unwrap();
    assert_eq!(
        by_id(theirs, |r| r.id)
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>(),
        {
            let mut v = vec![w.theirs_same_partner, w.foreign_employee];
            v.sort();
            v
        }
    );
    assert!(
        find_payroll_employee_payments(&pool, w.company, &[], from, to)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn control_payments_without_the_company_predicate_the_seed_shows_the_foreign_payment(
    pool: PgPool,
) {
    let w = payment_world(&pool).await;
    let (from, to) = window();
    let statement = mutated(
        "FIND_PAYROLL_EMPLOYEE_PAYMENTS",
        "p.company_id = $1 AND p.employee_id",
        "$1::uuid IS NOT NULL AND p.employee_id",
    );

    let found: Vec<PayrollEmployeePayment> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(w.company)
        .bind(vec![w.ana])
        .bind(from)
        .bind(to)
        .fetch_all(&pool)
        .await
        .unwrap();

    assert!(found.iter().any(|r| r.id == w.theirs_same_partner));
}

#[sqlx::test(migrations = false)]
async fn control_payments_without_the_canceled_case_the_seed_shows_the_leaked_paid(pool: PgPool) {
    let w = payment_world(&pool).await;
    let (from, to) = window();
    let statement = mutated(
        "FIND_PAYROLL_EMPLOYEE_PAYMENTS",
        "WHEN p.status = 'canceled' THEN 0",
        "WHEN false THEN 0",
    );

    let found: Vec<PayrollEmployeePayment> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(w.company)
        .bind(vec![w.ana])
        .bind(from)
        .bind(to)
        .fetch_all(&pool)
        .await
        .unwrap();

    assert_eq!(
        found.iter().find(|r| r.id == w.canceled).unwrap().paid,
        55_000
    );
}

#[sqlx::test(migrations = false)]
async fn control_payments_summing_the_wrong_column_the_two_installment_seed_notices(pool: PgPool) {
    let w = payment_world(&pool).await;
    let (from, to) = window();
    let statement = mutated(
        "FIND_PAYROLL_EMPLOYEE_PAYMENTS",
        "SUM(i.settled)",
        "SUM(i.amount)",
    );

    let found: Vec<PayrollEmployeePayment> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(w.company)
        .bind(vec![w.ana])
        .bind(from)
        .bind(to)
        .fetch_all(&pool)
        .await
        .unwrap();

    assert_ne!(
        found
            .iter()
            .find(|r| r.id == w.two_installments)
            .unwrap()
            .paid,
        65_000
    );
}

// =============================================================================================
// find_unlinked_payroll_titles
// =============================================================================================

struct UnlinkedWorld {
    company: Uuid,
    elsewhere: Uuid,
    ana: Uuid,
    rui: Uuid,
    linked_shape: Uuid,
    straddling: Uuid,
    edge_low: Uuid,
    edge_high: Uuid,
    early: Uuid,
    late: Uuid,
    employee_payment_title: Uuid,
    receivable: Uuid,
    removed: Uuid,
    not_payroll: Uuid,
    payee_less: Uuid,
    other_partner: Uuid,
    theirs: Uuid,
}

async fn unlinked_world(pool: &PgPool) -> UnlinkedWorld {
    migrate(pool).await;
    let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
    let (ana, rui, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let payroll = category(pool, company, true).await;
    let plain = category(pool, company, false).await;
    let linked_shape = title(
        pool,
        manual(company, payroll, Some(ana), &[("2026-11-10", 100_000, 0)]),
    )
    .await;
    // one installment inside the window, others outside: included, total and due are the whole title's
    let straddling = title(
        pool,
        manual(
            company,
            payroll,
            Some(rui),
            &[
                ("2026-09-01", 10, 0),
                ("2026-11-15", 20, 0),
                ("2027-02-01", 30, 0),
            ],
        ),
    )
    .await;
    let edge_low = title(
        pool,
        manual(company, payroll, Some(ana), &[("2026-11-01", 5, 0)]),
    )
    .await;
    let edge_high = title(
        pool,
        manual(company, payroll, Some(ana), &[("2026-11-30", 6, 0)]),
    )
    .await;
    let early = title(
        pool,
        manual(company, payroll, Some(ana), &[("2026-10-31", 7, 0)]),
    )
    .await;
    let late = title(
        pool,
        manual(company, payroll, Some(ana), &[("2026-12-01", 8, 0)]),
    )
    .await;
    let employee_payment_title = title(
        pool,
        Title {
            origin: "employee_payment",
            origin_id: Some(Uuid::now_v7()),
            ..manual(company, payroll, Some(ana), &[("2026-11-07", 250_000, 0)])
        },
    )
    .await;
    let receivable = title(
        pool,
        Title {
            kind: "receivable",
            ..manual(company, payroll, Some(ana), &[("2026-11-12", 9, 0)])
        },
    )
    .await;
    let removed = title(
        pool,
        Title {
            removed: true,
            ..manual(company, payroll, Some(ana), &[("2026-11-12", 11, 0)])
        },
    )
    .await;
    let not_payroll = title(
        pool,
        manual(company, plain, Some(ana), &[("2026-11-12", 12, 0)]),
    )
    .await;
    let payee_less = title(
        pool,
        manual(company, payroll, None, &[("2026-11-12", 13, 0)]),
    )
    .await;
    let other_partner = title(
        pool,
        manual(company, payroll, Some(stranger), &[("2026-11-12", 14, 0)]),
    )
    .await;
    let their_category = category(pool, elsewhere, true).await;
    let theirs = title(
        pool,
        manual(
            elsewhere,
            their_category,
            Some(ana),
            &[("2026-11-12", 15, 0)],
        ),
    )
    .await;
    UnlinkedWorld {
        company,
        elsewhere,
        ana,
        rui,
        linked_shape,
        straddling,
        edge_low,
        edge_high,
        early,
        late,
        employee_payment_title,
        receivable,
        removed,
        not_payroll,
        payee_less,
        other_partner,
        theirs,
    }
}

#[sqlx::test(migrations = false)]
async fn unlinked_are_manual_payroll_payables_of_the_partners_with_an_installment_in_the_window(
    pool: PgPool,
) {
    let w = unlinked_world(&pool).await;

    let rows = find_unlinked_payroll_titles(
        &pool,
        w.company,
        &[w.ana, w.rui],
        date("2026-11-01"),
        date("2026-11-30"),
    )
    .await
    .unwrap();

    let found: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut expected = vec![w.linked_shape, w.straddling, w.edge_low, w.edge_high];
    expected.sort();
    let mut sorted_found = found.clone();
    sorted_found.sort();
    assert_eq!(sorted_found, expected, "{found:?}");
    for excluded in [
        (w.early, "due the day before the window"),
        (w.late, "due the day after the window"),
        (w.employee_payment_title, "origin employee_payment"),
        (w.receivable, "kind receivable"),
        (w.removed, "removed"),
        (w.not_payroll, "category without is_payroll"),
        (w.payee_less, "no payee"),
        (w.other_partner, "partner not asked for"),
        (w.theirs, "another company"),
    ] {
        assert!(!found.contains(&excluded.0), "{}", excluded.1);
    }
    // the row shape: the straddling title keeps its whole total and first due date
    let straddling = rows.iter().find(|r| r.id == w.straddling).unwrap();
    assert_eq!(straddling.total, 60);
    assert_eq!(straddling.due_on, date("2026-09-01"));
    assert!(straddling.category_is_payroll && !straddling.removed);
    assert_eq!(straddling.payee_partner_id, Some(w.rui));
    // ordered by first due date, then id
    let order: Vec<(NaiveDate, Uuid)> = rows.iter().map(|r| (r.due_on, r.id)).collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
    // the other company asks with the same partner and gets only its own
    let theirs = find_unlinked_payroll_titles(
        &pool,
        w.elsewhere,
        &[w.ana],
        date("2026-11-01"),
        date("2026-11-30"),
    )
    .await
    .unwrap();
    assert_eq!(theirs.iter().map(|r| r.id).collect::<Vec<_>>(), [w.theirs]);
    assert!(
        find_unlinked_payroll_titles(
            &pool,
            w.company,
            &[],
            date("2026-11-01"),
            date("2026-11-30")
        )
        .await
        .unwrap()
        .is_empty()
    );
}

async fn unlinked_with(pool: &PgPool, w: &UnlinkedWorld, remove: &str, with: &str) -> Vec<Uuid> {
    let rows: Vec<PayrollTitle> = sqlx::query_as(sqlx::AssertSqlSafe(mutated(
        "FIND_UNLINKED_PAYROLL_TITLES",
        remove,
        with,
    )))
    .bind(w.company)
    .bind(vec![w.ana, w.rui])
    .bind(date("2026-11-01"))
    .bind(date("2026-11-30"))
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter().map(|r| r.id).collect()
}

#[sqlx::test(migrations = false)]
async fn control_unlinked_without_the_origin_predicate_the_seed_shows_the_employee_payment_title(
    pool: PgPool,
) {
    let w = unlinked_world(&pool).await;
    let found = unlinked_with(&pool, &w, "AND t.origin = 'manual'", "").await;
    assert!(found.contains(&w.employee_payment_title));
}

#[sqlx::test(migrations = false)]
async fn control_unlinked_without_the_kind_predicate_the_seed_shows_the_receivable(pool: PgPool) {
    let w = unlinked_world(&pool).await;
    let found = unlinked_with(&pool, &w, "t.kind = 'payable' AND ", "").await;
    assert!(found.contains(&w.receivable));
}

#[sqlx::test(migrations = false)]
async fn control_unlinked_without_the_removed_and_payroll_predicates_the_seed_shows_both(
    pool: PgPool,
) {
    let w = unlinked_world(&pool).await;
    assert!(
        unlinked_with(&pool, &w, "AND t.deleted_at IS NULL", "")
            .await
            .contains(&w.removed)
    );
    assert!(
        unlinked_with(&pool, &w, "AND c.is_payroll AND", "AND")
            .await
            .contains(&w.not_payroll)
    );
}

#[sqlx::test(migrations = false)]
async fn control_unlinked_without_the_window_and_company_predicates_the_seed_shows_both(
    pool: PgPool,
) {
    let w = unlinked_world(&pool).await;
    let no_window = unlinked_with(
        &pool,
        &w,
        "HAVING bool_or(i.due_on BETWEEN $3 AND $4)",
        "HAVING $3::date IS NOT NULL AND $4::date IS NOT NULL",
    )
    .await;
    assert!(no_window.contains(&w.early) && no_window.contains(&w.late));
    let no_company = unlinked_with(
        &pool,
        &w,
        "t.company_id = $1 AND",
        "$1::uuid IS NOT NULL AND",
    )
    .await;
    assert!(no_company.contains(&w.theirs));
}
