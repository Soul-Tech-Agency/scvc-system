use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::salary_ledger_repository::load_history;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{
    SalaryTerms, SalaryTermsRecord, first_due_month, last_due_month, worked_days,
};

/// Which partners `find_employee_people` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmployeePartners<'a> {
    /// Every partner with an employee record in the company.
    All,
    /// Only these partners; ids without a record in the company are left out.
    Only(&'a [Uuid]),
}

/// A person who has, or had, an employee record in the company (ADR 0021, Decision 3).
///
/// Carries the identity only: no name (that is `party`'s), no CPF, phone, function, or dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeePerson {
    pub partner_id: Uuid,
    /// Has a current record on `today`: not removed, admitted on or before it, and not
    /// terminated before it.
    pub current: bool,
    /// The account linked to the current record; `None` when there is no current record,
    /// whatever older or future records hold.
    pub user_id: Option<Uuid>,
}

pub async fn find_employee_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT partner_id FROM staff.employees WHERE company_id = $1 ORDER BY partner_id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?)
}

/// Whether the employee is linked to this account and still works on `today`: not removed, and not
/// terminated before it. An admission still to come counts.
pub async fn is_employee_linked(
    pool: &PgPool,
    company_id: Uuid,
    employee_id: Uuid,
    user_id: Uuid,
    today: NaiveDate,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM staff.employees
           WHERE company_id = $1 AND id = $2 AND user_id = $3 AND deleted_at IS NULL
             AND (terminated_on IS NULL OR terminated_on >= $4))",
    )
    .bind(company_id)
    .bind(employee_id)
    .bind(user_id)
    .bind(today)
    .fetch_one(pool)
    .await?)
}

/// The ids among `ids` of employees of the company that have salary terms (ADR 0015,
/// Erratum 3: the assistant gate refuses writes on them).
pub async fn find_employee_salary_flags(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar(
        "SELECT employee_id FROM staff.employee_salaries
         WHERE company_id = $1 AND employee_id = ANY($2) ORDER BY employee_id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

#[derive(sqlx::FromRow)]
struct SalariedRow {
    employee_id: Uuid,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    amount: i64,
    due_rule: String,
    pay_day: Option<i16>,
    category_id: Uuid,
    starts_month: NaiveDate,
}

/// The record of this partner whose schedule launches the salary of the reference month.
async fn launching(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    month: Month,
) -> Result<Option<SalariedRow>, RepositoryError> {
    let salaries: Vec<SalariedRow> = sqlx::query_as(
        "SELECT e.id AS employee_id, e.admitted_on, e.terminated_on, s.amount, s.due_rule,
                s.pay_day, s.category_id, s.starts_month
         FROM staff.employees e
         JOIN staff.employee_salaries s ON s.employee_id = e.id AND s.company_id = e.company_id
         WHERE e.company_id = $1 AND e.partner_id = $2 AND e.deleted_at IS NULL
           AND NOT EXISTS (
             SELECT 1 FROM staff.salary_stops p
             WHERE p.employee_id = e.id AND p.first_month <= $3
               AND (p.last_month IS NULL OR p.last_month >= $3))
         ORDER BY e.admitted_on DESC, e.id",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(month.first_day())
    .fetch_all(pool)
    .await?;
    let due_month = month.next();
    Ok(salaries.into_iter().find(|row| {
        due_month >= first_due_month(Month::of(row.starts_month), row.admitted_on)
            && row
                .terminated_on
                .is_none_or(|day| due_month <= last_due_month(day))
    }))
}

/// Whether the salary of `month`, a reference month, is one of those launched by themselves for this
/// partner. A Salário typed by hand, which keeps its month from being launched, is `finance`'s to know.
pub async fn will_launch_salary(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    month: NaiveDate,
) -> Result<bool, RepositoryError> {
    Ok(launching(pool, company_id, partner_id, Month::of(month))
        .await?
        .is_some())
}

/// What `finance` will be asked to launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SalaryToLaunch {
    pub amount: i64,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
}

/// The salary of `month`, a reference month, still to be launched for this partner, as the ledger
/// would ask it now. `None` when none will be, or when the month was launched already, even if its
/// payment was canceled since.
pub async fn salary_to_launch(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    month: NaiveDate,
) -> Result<Option<SalaryToLaunch>, RepositoryError> {
    let month = Month::of(month);
    let Some(row) = launching(pool, company_id, partner_id, month).await? else {
        return Ok(None);
    };
    let done: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM staff.salary_launches
           WHERE company_id = $1 AND employee_id = $2 AND reference_month = $3
             AND (status IN ('launched', 'withdrawing', 'kept')
                  OR (status = 'requested' AND withdrawal_requested_at IS NOT NULL)))",
    )
    .bind(company_id)
    .bind(row.employee_id)
    .bind(month.first_day())
    .fetch_one(pool)
    .await?;
    if done {
        return Ok(None);
    }
    let mut conn = pool.acquire().await?;
    let history = load_history(&mut conn, company_id, row.employee_id).await?;
    let days = worked_days(month, row.admitted_on, row.terminated_on);
    let terms = SalaryTerms::restore(SalaryTermsRecord {
        amount: row.amount,
        due_rule: row.due_rule,
        pay_day: row.pay_day,
        category_id: row.category_id,
        starts_month: row.starts_month,
        informed_paid_month: None,
    })
    .map_err(corrupt)?
    .of_month(&history, month, Some(days));
    Ok(Some(SalaryToLaunch {
        amount: terms.amount(),
        due_on: terms.due_rule().due_on(month.next()).map_err(corrupt)?,
        category_id: terms.category_id(),
    }))
}

/// The partners with an employee record in `company_id` (removed and terminated ones
/// included), each with whether he is current on `today` and the account linked to that
/// current record. Ordered by `partner_id`.
pub async fn find_employee_people(
    pool: &PgPool,
    company_id: Uuid,
    partners: EmployeePartners<'_>,
    today: NaiveDate,
) -> Result<Vec<EmployeePerson>, RepositoryError> {
    let only = match partners {
        EmployeePartners::All => None,
        EmployeePartners::Only([]) => return Ok(Vec::new()),
        EmployeePartners::Only(ids) => Some(ids),
    };
    let rows: Vec<(Uuid, bool, Option<Uuid>)> = sqlx::query_as(
        "WITH records AS (
           SELECT partner_id, user_id, admitted_on,
                  deleted_at IS NULL AND admitted_on <= $2
                    AND (terminated_on IS NULL OR terminated_on >= $2) AS current
           FROM staff.employees
           WHERE company_id = $1 AND ($3::uuid[] IS NULL OR partner_id = ANY($3))
         )
         SELECT partner_id,
                bool_or(current),
                (array_agg(user_id ORDER BY admitted_on DESC)
                   FILTER (WHERE current AND user_id IS NOT NULL))[1]
         FROM records
         GROUP BY partner_id
         ORDER BY partner_id",
    )
    .bind(company_id)
    .bind(today)
    .bind(only)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(partner_id, current, user_id)| EmployeePerson {
            partner_id,
            current,
            user_id,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::infra::database::testing::migrate;

    async fn employee(pool: &PgPool, company_id: Uuid, partner_id: Uuid, removed: bool) {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at, deleted_at)
             VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', $4, 1, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(partner_id)
        .bind(removed.then(|| chrono::NaiveDate::from_ymd_opt(2025, 6, 1).unwrap()))
        .bind(Utc::now())
        .bind(removed.then(Utc::now))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn an_employee_is_linked_until_the_last_day_and_only_to_his_account(pool: PgPool) {
        migrate(&pool).await;
        let (company, id, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let day = |day| NaiveDate::from_ymd_opt(2026, 6, day).unwrap();
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, user_id, kind, job_title, admitted_on, terminated_on,
                version, created_at)
             VALUES ($1, $2, $3, $4, 'registered', 'Operador', '2025-01-01', $5, 1, now())",
        )
        .bind(id)
        .bind(company)
        .bind(Uuid::now_v7())
        .bind(user)
        .bind(day(10))
        .execute(&pool)
        .await
        .unwrap();
        let other = Uuid::now_v7();

        for (company_id, employee_id, user_id, today, expected) in [
            (company, id, user, day(10), true),
            (company, id, user, day(11), false),
            (company, id, other, day(10), false),
            (company, other, user, day(10), false),
            (other, id, user, day(10), false),
        ] {
            let linked = is_employee_linked(&pool, company_id, employee_id, user_id, today)
                .await
                .unwrap();
            assert_eq!(linked, expected);
        }

        sqlx::query("UPDATE staff.employees SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            !is_employee_linked(&pool, company, id, user, day(10))
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn finds_every_partner_ever_employed_by_the_company_only(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (current, former, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        employee(&pool, company, current, false).await;
        employee(&pool, company, former, true).await;
        employee(&pool, company, former, true).await;
        employee(&pool, elsewhere, other, false).await;

        let mut expected = vec![current, former];
        expected.sort();

        assert_eq!(
            find_employee_partner_ids(&pool, company).await.unwrap(),
            expected
        );
    }

    #[sqlx::test]
    async fn the_salary_flags_name_only_the_employees_of_the_company_with_terms(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let (with_terms, without) = (Uuid::now_v7(), Uuid::now_v7());
        for id in [with_terms, without] {
            sqlx::query(
                "INSERT INTO staff.employees
                   (id, company_id, partner_id, kind, job_title, admitted_on, version, created_at)
                 VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', 1, $4)",
            )
            .bind(id)
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO staff.employee_salaries
               (employee_id, company_id, amount, due_rule, pay_day, category_id, starts_month, updated_at)
             VALUES ($1, $2, 100000, 'fifth_business_day', NULL, $3, '2026-11-01', $4)",
        )
        .bind(with_terms)
        .bind(company)
        .bind(Uuid::now_v7())
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();

        let flagged = find_employee_salary_flags(&pool, company, &[with_terms, without])
            .await
            .unwrap();
        let other_company = find_employee_salary_flags(&pool, Uuid::now_v7(), &[with_terms])
            .await
            .unwrap();

        assert_eq!(flagged, [with_terms]);
        assert!(other_company.is_empty());
        assert!(
            find_employee_salary_flags(&pool, company, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// An employee admitted on 2026-10-20, with a salary since 11/2026; answers his partner's id.
    async fn salaried(pool: &PgPool, company_id: Uuid, terminated_on: Option<NaiveDate>) -> Uuid {
        let (id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at)
             VALUES ($1, $2, $3, 'registered', 'Operador', '2026-10-20', $4, 1, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(partner_id)
        .bind(terminated_on)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO staff.employee_salaries
               (employee_id, company_id, amount, due_rule, pay_day, category_id, starts_month, updated_at)
             VALUES ($1, $2, 100000, 'fifth_business_day', NULL, $3, '2026-11-01', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        partner_id
    }

    async fn launched(pool: &PgPool, company_id: Uuid, partner_id: Uuid) -> Vec<u32> {
        let mut months = Vec::new();
        for month in 9..=12 {
            let day = NaiveDate::from_ymd_opt(2026, month, 1).unwrap();
            if will_launch_salary(pool, company_id, partner_id, day)
                .await
                .unwrap()
            {
                months.push(month);
            }
        }
        months
    }

    #[sqlx::test(migrations = false)]
    async fn a_salary_is_launched_from_its_first_month_to_the_one_of_the_termination(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let working = salaried(&pool, company, None).await;
        let left = salaried(&pool, company, NaiveDate::from_ymd_opt(2026, 11, 10)).await;

        assert_eq!(launched(&pool, company, working).await, [10, 11, 12]);
        assert_eq!(launched(&pool, company, left).await, [10, 11]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_stopped_month_is_not_launched(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let partner = salaried(&pool, company, None).await;
        sqlx::query(
            "INSERT INTO staff.salary_stops (employee_id, company_id, first_month, last_month, reason)
             SELECT id, company_id, '2026-11-01', '2026-11-01', 'Afastado' FROM staff.employees",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(launched(&pool, company, partner).await, [10, 12]);
    }

    async fn to_launch(
        pool: &PgPool,
        company_id: Uuid,
        partner_id: Uuid,
        month: u32,
    ) -> Option<i64> {
        let day = NaiveDate::from_ymd_opt(2026, month, 1).unwrap();
        salary_to_launch(pool, company_id, partner_id, day)
            .await
            .unwrap()
            .map(|salary| salary.amount)
    }

    #[sqlx::test(migrations = false)]
    async fn the_salary_to_launch_has_the_days_worked_and_the_amount_of_its_month(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let partner = salaried(&pool, company, None).await;
        sqlx::query(
            "INSERT INTO staff.employee_salary_history
               (employee_id, company_id, until_reference_month, amount, created_at)
             SELECT id, company_id, '2026-12-01', 80000, now() FROM staff.employees",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(to_launch(&pool, company, partner, 9).await, None);
        assert_eq!(to_launch(&pool, company, partner, 10).await, Some(30_968));
        assert_eq!(to_launch(&pool, company, partner, 11).await, Some(80_000));
        assert_eq!(to_launch(&pool, company, partner, 12).await, Some(100_000));
        assert_eq!(to_launch(&pool, Uuid::now_v7(), partner, 12).await, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_month_launched_already_is_not_to_launch_and_a_refused_one_is(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let partner = salaried(&pool, company, None).await;
        sqlx::query(
            "INSERT INTO staff.salary_launches
               (id, company_id, employee_id, due_month, reference_month, amount, due_on, category_id,
                status, employee_payment_id, title_id, last_requested_at, version, created_at)
             SELECT gen_random_uuid(), company_id, id, '2026-12-01', '2026-11-01', 100000,
                    '2026-12-05', gen_random_uuid(), 'launched', gen_random_uuid(),
                    gen_random_uuid(), now(), 1, now()
             FROM staff.employees",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(to_launch(&pool, company, partner, 11).await, None);
        assert_eq!(to_launch(&pool, company, partner, 12).await, Some(100_000));

        sqlx::query(
            "UPDATE staff.salary_launches
             SET status = 'rejected', rejection_code = 'period_closed',
                 employee_payment_id = NULL, title_id = NULL",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(to_launch(&pool, company, partner, 11).await, Some(100_000));
    }

    #[sqlx::test(migrations = false)]
    async fn nothing_is_launched_without_a_salary_for_who_was_removed_or_elsewhere(pool: PgPool) {
        migrate(&pool).await;
        let (company, without) = (Uuid::now_v7(), Uuid::now_v7());
        employee(&pool, company, without, false).await;
        let partner = salaried(&pool, company, None).await;

        assert!(launched(&pool, company, without).await.is_empty());
        assert!(launched(&pool, Uuid::now_v7(), partner).await.is_empty());

        sqlx::query("UPDATE staff.employees SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(launched(&pool, company, partner).await.is_empty());
    }

    struct Record {
        company_id: Uuid,
        partner_id: Uuid,
        user_id: Option<Uuid>,
        admitted_on: &'static str,
        terminated_on: Option<&'static str>,
        removed: bool,
    }

    impl Record {
        fn new(company_id: Uuid, partner_id: Uuid) -> Self {
            Self {
                company_id,
                partner_id,
                user_id: None,
                admitted_on: "2025-01-01",
                terminated_on: None,
                removed: false,
            }
        }

        fn user(mut self, user_id: Uuid) -> Self {
            self.user_id = Some(user_id);
            self
        }

        fn period(
            mut self,
            admitted_on: &'static str,
            terminated_on: Option<&'static str>,
        ) -> Self {
            self.admitted_on = admitted_on;
            self.terminated_on = terminated_on;
            self
        }

        fn removed(mut self) -> Self {
            self.removed = true;
            self
        }

        async fn insert(self, pool: &PgPool) {
            sqlx::query(
                "INSERT INTO staff.employees
                   (id, company_id, partner_id, kind, user_id, job_title, admitted_on,
                    terminated_on, version, created_at, deleted_at)
                 VALUES ($1, $2, $3, 'registered', $4, 'Operador', $5::date, $6::date, 1, $7, $8)",
            )
            .bind(Uuid::now_v7())
            .bind(self.company_id)
            .bind(self.partner_id)
            .bind(self.user_id)
            .bind(self.admitted_on)
            .bind(self.terminated_on)
            .bind(Utc::now())
            .bind(self.removed.then(Utc::now))
            .execute(pool)
            .await
            .unwrap();
        }
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 7).unwrap()
    }

    fn person(partner_id: Uuid, current: bool, user_id: Option<Uuid>) -> EmployeePerson {
        EmployeePerson {
            partner_id,
            current,
            user_id,
        }
    }

    fn sorted(mut people: Vec<EmployeePerson>) -> Vec<EmployeePerson> {
        people.sort_by_key(|person| person.partner_id);
        people
    }

    #[sqlx::test(migrations = false)]
    async fn reads_each_partner_once_with_the_account_of_his_current_record_only(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let ids: Vec<Uuid> = (0..9).map(|_| Uuid::now_v7()).collect();
        let users: Vec<Uuid> = (0..9).map(|_| Uuid::now_v7()).collect();
        // 0: current with login; 1: current without login.
        Record::new(company, ids[0])
            .user(users[0])
            .insert(&pool)
            .await;
        Record::new(company, ids[1]).insert(&pool).await;
        // 2: terminated yesterday, still linked (the owner with a terminated record).
        Record::new(company, ids[2])
            .user(users[2])
            .period("2025-01-01", Some("2026-11-06"))
            .insert(&pool)
            .await;
        // 3: terminated today: still current that day.
        Record::new(company, ids[3])
            .user(users[3])
            .period("2025-01-01", Some("2026-11-07"))
            .insert(&pool)
            .await;
        // 4: admitted in the future.
        Record::new(company, ids[4])
            .user(users[4])
            .period("2026-11-08", None)
            .insert(&pool)
            .await;
        // 5: admitted today.
        Record::new(company, ids[5])
            .user(users[5])
            .period("2026-11-07", None)
            .insert(&pool)
            .await;
        // 6: only record removed (D-4).
        Record::new(company, ids[6])
            .user(users[6])
            .removed()
            .insert(&pool)
            .await;
        // 7: rehired: the old record linked to another account, the current one linked.
        Record::new(company, ids[7])
            .user(users[8])
            .period("2024-01-01", Some("2024-12-31"))
            .insert(&pool)
            .await;
        Record::new(company, ids[7])
            .user(users[7])
            .period("2025-02-01", None)
            .insert(&pool)
            .await;
        // 8: rehired without login on the current record, the old one linked.
        Record::new(company, ids[8])
            .user(Uuid::now_v7())
            .period("2024-01-01", Some("2024-12-31"))
            .insert(&pool)
            .await;
        Record::new(company, ids[8])
            .period("2025-02-01", None)
            .insert(&pool)
            .await;

        let expected = sorted(vec![
            person(ids[0], true, Some(users[0])),
            person(ids[1], true, None),
            person(ids[2], false, None),
            person(ids[3], true, Some(users[3])),
            person(ids[4], false, None),
            person(ids[5], true, Some(users[5])),
            person(ids[6], false, None),
            person(ids[7], true, Some(users[7])),
            person(ids[8], true, None),
        ]);

        assert_eq!(
            find_employee_people(&pool, company, EmployeePartners::All, today())
                .await
                .unwrap(),
            expected
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_future_admission_becomes_current_on_its_day(pool: PgPool) {
        migrate(&pool).await;
        let (company, partner, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        Record::new(company, partner)
            .user(user)
            .period("2026-11-08", None)
            .insert(&pool)
            .await;
        let on = |date: NaiveDate| {
            let pool = pool.clone();
            async move {
                find_employee_people(&pool, company, EmployeePartners::Only(&[partner]), date)
                    .await
                    .unwrap()
            }
        };

        assert_eq!(on(today()).await, [person(partner, false, None)]);
        assert_eq!(
            on(today().succ_opt().unwrap()).await,
            [person(partner, true, Some(user))]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_reads_the_employees_of_another_company(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (ours, theirs, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        Record::new(company, ours).insert(&pool).await;
        // The same account is linked to a current employee of the other company only.
        Record::new(elsewhere, theirs)
            .user(user)
            .insert(&pool)
            .await;

        assert_eq!(
            find_employee_people(&pool, company, EmployeePartners::All, today())
                .await
                .unwrap(),
            [person(ours, true, None)]
        );
        assert_eq!(
            find_employee_people(&pool, company, EmployeePartners::Only(&[theirs]), today())
                .await
                .unwrap(),
            []
        );
        assert_eq!(
            find_employee_people(&pool, elsewhere, EmployeePartners::All, today())
                .await
                .unwrap(),
            [person(theirs, true, Some(user))]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_only_the_partners_asked_for(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let (first, second, unknown) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        Record::new(company, first).insert(&pool).await;
        Record::new(company, second).insert(&pool).await;

        assert_eq!(
            find_employee_people(
                &pool,
                company,
                EmployeePartners::Only(&[second, unknown]),
                today()
            )
            .await
            .unwrap(),
            [person(second, true, None)]
        );
        assert_eq!(
            find_employee_people(&pool, company, EmployeePartners::Only(&[]), today())
                .await
                .unwrap(),
            []
        );
    }
}
