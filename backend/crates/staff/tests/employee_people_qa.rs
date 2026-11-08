//! Independent QA of `find_employee_people` (ADR 0021 E1, AC-12): black-box through the public API.

#![allow(clippy::unwrap_used)] // test support: helpers outside #[test] fns
use chrono::{NaiveDate, Utc};
use sqlx::PgPool;
use staff::{EmployeePartners, EmployeePerson, find_employee_people};
use uuid::Uuid;

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn today() -> NaiveDate {
    d("2026-11-07")
}

async fn insert(
    pool: &PgPool,
    company: Uuid,
    partner: Uuid,
    user: Option<Uuid>,
    admitted: &str,
    terminated: Option<&str>,
    removed: bool,
) {
    sqlx::query(
        "INSERT INTO staff.employees
           (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
            version, created_at, deleted_at)
         VALUES ($1, $2, $3, 'registered', $4, 'Operador', $5::date, $6::date, 1, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(company)
    .bind(partner)
    .bind(user)
    .bind(admitted)
    .bind(terminated)
    .bind(Utc::now())
    .bind(removed.then(Utc::now))
    .execute(pool)
    .await
    .unwrap();
}

async fn setup(pool: &PgPool) {
    staff::migrate(pool).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn day_before_admission_is_not_current_and_hides_the_login(pool: PgPool) {
    setup(&pool).await;
    let (c, p, u) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(&pool, c, p, Some(u), "2026-11-08", None, false).await;

    let got = find_employee_people(&pool, c, EmployeePartners::All, today())
        .await
        .unwrap();

    assert_eq!(
        got,
        vec![EmployeePerson {
            partner_id: p,
            current: false,
            user_id: None
        }]
    );
}

#[sqlx::test(migrations = false)]
async fn future_termination_is_still_current(pool: PgPool) {
    setup(&pool).await;
    let (c, p, u) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(
        &pool,
        c,
        p,
        Some(u),
        "2025-01-01",
        Some("2026-12-31"),
        false,
    )
    .await;

    let got = find_employee_people(&pool, c, EmployeePartners::All, today())
        .await
        .unwrap();

    assert!(got[0].current);
    assert_eq!(got[0].user_id, Some(u));
}

#[sqlx::test(migrations = false)]
async fn today_decides_not_the_wall_clock(pool: PgPool) {
    setup(&pool).await;
    let (c, p, u) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(
        &pool,
        c,
        p,
        Some(u),
        "2025-01-01",
        Some("2025-12-31"),
        false,
    )
    .await;

    let past = find_employee_people(&pool, c, EmployeePartners::All, d("2025-06-01"))
        .await
        .unwrap();
    let after = find_employee_people(&pool, c, EmployeePartners::All, d("2026-01-01"))
        .await
        .unwrap();
    let before_all = find_employee_people(&pool, c, EmployeePartners::All, d("2024-12-31"))
        .await
        .unwrap();

    assert_eq!((past[0].current, past[0].user_id), (true, Some(u)));
    assert_eq!((after[0].current, after[0].user_id), (false, None));
    assert_eq!(
        (before_all[0].current, before_all[0].user_id),
        (false, None)
    );
}

#[sqlx::test(migrations = false)]
async fn removed_record_with_login_gives_no_access_but_the_person_is_listed(pool: PgPool) {
    setup(&pool).await;
    let (c, p, u) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(&pool, c, p, Some(u), "2025-01-01", None, true).await;

    let got = find_employee_people(&pool, c, EmployeePartners::All, today())
        .await
        .unwrap();

    assert_eq!(
        got,
        vec![EmployeePerson {
            partner_id: p,
            current: false,
            user_id: None
        }]
    );
}

#[sqlx::test(migrations = false)]
async fn removed_older_record_does_not_leak_into_a_current_one_without_login(pool: PgPool) {
    setup(&pool).await;
    let (c, p, old_user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(
        &pool,
        c,
        p,
        Some(old_user),
        "2020-01-01",
        Some("2021-01-01"),
        false,
    )
    .await;
    insert(&pool, c, p, Some(old_user), "2019-01-01", None, true).await;
    insert(&pool, c, p, None, "2024-01-01", None, false).await;

    let got = find_employee_people(&pool, c, EmployeePartners::All, today())
        .await
        .unwrap();

    assert_eq!(got.len(), 1);
    assert_eq!((got[0].current, got[0].user_id), (true, None));
}

#[sqlx::test(migrations = false)]
async fn two_overlapping_current_records_pick_the_latest_admission_deterministically(pool: PgPool) {
    // The DB allows it (both have a termination date); the query must still be stable.
    setup(&pool).await;
    let (c, p) = (Uuid::now_v7(), Uuid::now_v7());
    let (older, newer) = (Uuid::now_v7(), Uuid::now_v7());
    insert(
        &pool,
        c,
        p,
        Some(older),
        "2025-01-01",
        Some("2026-12-01"),
        false,
    )
    .await;
    insert(
        &pool,
        c,
        p,
        Some(newer),
        "2026-06-01",
        Some("2026-12-31"),
        false,
    )
    .await;

    for _ in 0..3 {
        let got = find_employee_people(&pool, c, EmployeePartners::All, today())
            .await
            .unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].user_id, Some(newer));
    }
}

#[sqlx::test(migrations = false)]
async fn company_isolation_all_only_and_shared_partner_and_account(pool: PgPool) {
    setup(&pool).await;
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    let (shared, only_b) = (Uuid::now_v7(), Uuid::now_v7());
    let account = Uuid::now_v7();
    // The same partner id and the same account are employees of both companies.
    insert(&pool, a, shared, Some(account), "2025-01-01", None, false).await;
    insert(&pool, b, shared, Some(account), "2025-01-01", None, false).await;
    insert(
        &pool,
        b,
        only_b,
        Some(Uuid::now_v7()),
        "2025-01-01",
        None,
        false,
    )
    .await;

    let all_a = find_employee_people(&pool, a, EmployeePartners::All, today())
        .await
        .unwrap();
    let asked_b_in_a = find_employee_people(&pool, a, EmployeePartners::Only(&[only_b]), today())
        .await
        .unwrap();
    let nobody = find_employee_people(&pool, Uuid::now_v7(), EmployeePartners::All, today())
        .await
        .unwrap();
    let removed_company_b_view = find_employee_people(&pool, b, EmployeePartners::All, today())
        .await
        .unwrap();

    assert_eq!(all_a.len(), 1);
    assert_eq!(all_a[0].partner_id, shared);
    assert!(
        asked_b_in_a.is_empty(),
        "other company's employee must never be returned"
    );
    assert!(nobody.is_empty());
    assert_eq!(removed_company_b_view.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_terminated_in_company_a_stays_current_in_company_b(pool: PgPool) {
    setup(&pool).await;
    let (a, b, p) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert(&pool, a, p, None, "2020-01-01", Some("2021-01-01"), false).await;
    insert(&pool, b, p, None, "2024-01-01", None, false).await;

    let in_a = find_employee_people(&pool, a, EmployeePartners::All, today())
        .await
        .unwrap();
    let in_b = find_employee_people(&pool, b, EmployeePartners::All, today())
        .await
        .unwrap();

    assert!(!in_a[0].current);
    assert!(in_b[0].current);
}

#[sqlx::test(migrations = false)]
async fn many_records_are_ordered_unique_and_only_dedupes_the_filter(pool: PgPool) {
    setup(&pool).await;
    let c = Uuid::now_v7();
    let mut ids: Vec<Uuid> = (0..250).map(|_| Uuid::now_v7()).collect();
    for (i, id) in ids.iter().enumerate() {
        // Two records for every third partner: one closed, one open.
        if i % 3 == 0 {
            insert(&pool, c, *id, None, "2020-01-01", Some("2021-01-01"), false).await;
        }
        insert(&pool, c, *id, None, "2024-01-01", None, false).await;
    }
    ids.sort();

    let all = find_employee_people(&pool, c, EmployeePartners::All, today())
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|p| p.partner_id).collect::<Vec<_>>(),
        ids,
        "one row per partner, ordered by partner_id"
    );
    assert!(all.iter().all(|p| p.current));

    let dup = vec![ids[5], ids[5], ids[1], Uuid::now_v7()];
    let only = find_employee_people(&pool, c, EmployeePartners::Only(&dup), today())
        .await
        .unwrap();
    let mut want = vec![ids[1], ids[5]];
    want.sort();
    assert_eq!(only.iter().map(|p| p.partner_id).collect::<Vec<_>>(), want);

    let only_all_ids = find_employee_people(&pool, c, EmployeePartners::Only(&ids), today())
        .await
        .unwrap();
    assert_eq!(only_all_ids, all);
}

#[sqlx::test(migrations = false)]
async fn only_empty_returns_empty_even_with_records(pool: PgPool) {
    setup(&pool).await;
    let c = Uuid::now_v7();
    insert(&pool, c, Uuid::now_v7(), None, "2024-01-01", None, false).await;

    let got = find_employee_people(&pool, c, EmployeePartners::Only(&[]), today())
        .await
        .unwrap();

    assert!(got.is_empty());
}

/// Exhaustive destructuring: fails to compile if a field such as name, CPF, phone, role or dates
/// is ever added to `EmployeePerson` (ADR 0021 Delta 2 M2: name + access only).
#[test]
fn employee_person_carries_only_identity_and_access() {
    let EmployeePerson {
        partner_id: _,
        current: _,
        user_id: _,
    } = EmployeePerson {
        partner_id: Uuid::nil(),
        current: false,
        user_id: None,
    };
}
