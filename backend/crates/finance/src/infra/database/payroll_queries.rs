use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PayrollTitle {
    pub id: Uuid,
    pub total: i64,
    pub category_is_payroll: bool,
    pub payee_partner_id: Option<Uuid>,
    pub due_on: NaiveDate,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PayrollEmployeePayment {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub kind: String,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub paid: i64,
    pub due_on: Option<NaiveDate>,
    pub canceled: bool,
    pub origin: String,
    pub origin_id: Option<Uuid>,
}

const FIND_PAYROLL_TITLES: &str = "SELECT t.id,
            (SUM(i.amount) - COALESCE((
               SELECT SUM(r.amount) FROM finance.settlements s
               JOIN finance.expense_refunds r ON r.origin = 'settlement' AND r.origin_id = s.id
                    AND r.company_id = $1 AND r.reversed_at IS NULL
               WHERE s.title_id = t.id), 0))::bigint AS total, c.is_payroll AS category_is_payroll,
            t.partner_id AS payee_partner_id, MIN(i.due_on) AS due_on,
            t.deleted_at IS NOT NULL AS removed
     FROM finance.titles t
     JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
     JOIN finance.installments i ON i.title_id = t.id
     WHERE t.company_id = $1 AND t.id = ANY($2)
     GROUP BY t.id, c.is_payroll
     ORDER BY t.id";

const FIND_PAYROLL_EMPLOYEE_PAYMENTS: &str =
    "SELECT p.id, p.employee_id AS partner_id, p.kind, p.reference_month, p.amount,
            CASE WHEN p.status = 'canceled' THEN 0
                 ELSE COALESCE(SUM(i.settled), 0) END::bigint AS paid,
            CASE WHEN p.status = 'canceled' THEN NULL ELSE MIN(i.due_on) END AS due_on,
            p.status = 'canceled' AS canceled, p.origin, p.origin_id
     FROM finance.employee_payments p
     LEFT JOIN finance.titles t ON t.company_id = p.company_id
          AND t.origin = 'employee_payment' AND t.origin_id = p.id AND t.deleted_at IS NULL
     LEFT JOIN finance.installments i ON i.title_id = t.id
     WHERE p.company_id = $1 AND p.employee_id = ANY($2)
       AND p.reference_month BETWEEN $3 AND $4
     GROUP BY p.id
     ORDER BY p.reference_month, p.id";

const FIND_UNLINKED_PAYROLL_TITLES: &str = "SELECT t.id,
            (SUM(i.amount) - COALESCE((
               SELECT SUM(r.amount) FROM finance.settlements s
               JOIN finance.expense_refunds r ON r.origin = 'settlement' AND r.origin_id = s.id
                    AND r.company_id = $1 AND r.reversed_at IS NULL
               WHERE s.title_id = t.id), 0))::bigint AS total, c.is_payroll AS category_is_payroll,
            t.partner_id AS payee_partner_id, MIN(i.due_on) AS due_on,
            t.deleted_at IS NOT NULL AS removed
     FROM finance.titles t
     JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
     JOIN finance.installments i ON i.title_id = t.id
     WHERE t.company_id = $1 AND t.kind = 'payable' AND t.origin = 'manual'
       AND t.deleted_at IS NULL AND c.is_payroll AND t.partner_id = ANY($2)
     GROUP BY t.id, c.is_payroll
     HAVING bool_or(i.due_on BETWEEN $3 AND $4)
     ORDER BY MIN(i.due_on), t.id";

pub async fn find_payroll_titles(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PayrollTitle>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(FIND_PAYROLL_TITLES)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?)
}

pub async fn find_payroll_employee_payments(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
    from_month: NaiveDate,
    to_month: NaiveDate,
) -> Result<Vec<PayrollEmployeePayment>, RepositoryError> {
    if partner_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(FIND_PAYROLL_EMPLOYEE_PAYMENTS)
        .bind(company_id)
        .bind(partner_ids)
        .bind(from_month)
        .bind(to_month)
        .fetch_all(pool)
        .await?)
}

pub async fn find_unlinked_payroll_titles(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<PayrollTitle>, RepositoryError> {
    if partner_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(FIND_UNLINKED_PAYROLL_TITLES)
        .bind(company_id)
        .bind(partner_ids)
        .bind(from)
        .bind(to)
        .fetch_all(pool)
        .await?)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::infra::database::testing::migrate;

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
        partner_id: Uuid,
        origin: &'a str,
        origin_id: Option<Uuid>,
        removed: bool,
        installments: &'a [(&'a str, i64, i64)],
    }

    async fn title(pool: &PgPool, title: Title<'_>) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at, deleted_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, $5, $6, now(), $7)",
        )
        .bind(id)
        .bind(title.company_id)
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

    fn manual<'a>(
        company_id: Uuid,
        category_id: Uuid,
        partner_id: Uuid,
        installments: &'a [(&'a str, i64, i64)],
    ) -> Title<'a> {
        Title {
            company_id,
            category_id,
            partner_id,
            origin: "manual",
            origin_id: None,
            removed: false,
            installments,
        }
    }

    async fn payment(
        pool: &PgPool,
        company_id: Uuid,
        partner_id: Uuid,
        kind: &str,
        month: &str,
        canceled: bool,
        installments: &[(&str, i64, i64)],
    ) -> Uuid {
        let id = Uuid::now_v7();
        let category_id = category(pool, company_id, false).await;
        let amount: i64 = installments.iter().map(|(_, amount, _)| amount).sum();
        sqlx::query(
            "INSERT INTO finance.employee_payments
               (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
                status, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(partner_id)
        .bind(kind)
        .bind(date(month))
        .bind(amount)
        .bind(date(installments[0].0))
        .bind(category_id)
        .bind(if canceled { "canceled" } else { "registered" })
        .execute(pool)
        .await
        .unwrap();
        title(
            pool,
            Title {
                company_id,
                category_id,
                partner_id,
                origin: "employee_payment",
                origin_id: Some(id),
                removed: canceled,
                installments,
            },
        )
        .await;
        id
    }

    #[sqlx::test(migrations = false)]
    async fn titles_by_ids_sum_installments_flag_the_category_and_removal_of_the_company_only(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company, elsewhere, partner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let payroll = category(&pool, company, true).await;
        let other = category(&pool, company, false).await;
        let guide = title(
            &pool,
            manual(
                company,
                payroll,
                partner,
                &[("2026-11-20", 60_000, 0), ("2026-11-10", 40_000, 40_000)],
            ),
        )
        .await;
        let removed = title(
            &pool,
            Title {
                removed: true,
                ..manual(company, other, partner, &[("2026-11-20", 1_000, 0)])
            },
        )
        .await;
        let elsewhere_category = category(&pool, elsewhere, true).await;
        let theirs = title(
            &pool,
            manual(
                elsewhere,
                elsewhere_category,
                partner,
                &[("2026-11-20", 5_000, 0)],
            ),
        )
        .await;

        let mut found =
            find_payroll_titles(&pool, company, &[guide, removed, theirs, Uuid::now_v7()])
                .await
                .unwrap();
        found.sort_by_key(|title| title.id);

        assert_eq!(
            found,
            [
                PayrollTitle {
                    id: guide,
                    total: 100_000,
                    category_is_payroll: true,
                    payee_partner_id: Some(partner),
                    due_on: date("2026-11-10"),
                    removed: false,
                },
                PayrollTitle {
                    id: removed,
                    total: 1_000,
                    category_is_payroll: false,
                    payee_partner_id: Some(partner),
                    due_on: date("2026-11-20"),
                    removed: true,
                },
            ]
        );
        assert!(
            find_payroll_titles(&pool, company, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn employee_payments_carry_the_settled_amount_and_flag_the_canceled_ones(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, rui) = (Uuid::now_v7(), Uuid::now_v7());
        let partial = payment(
            &pool,
            company,
            ana,
            "salary",
            "2026-10-01",
            false,
            &[("2026-11-07", 300_000, 120_000)],
        )
        .await;
        let canceled = payment(
            &pool,
            company,
            ana,
            "thirteenth_salary",
            "2026-11-01",
            true,
            &[("2026-11-30", 150_000, 0)],
        )
        .await;
        payment(
            &pool,
            company,
            ana,
            "salary",
            "2026-12-01",
            false,
            &[("2027-01-08", 300_000, 0)],
        )
        .await;
        payment(
            &pool,
            company,
            rui,
            "salary",
            "2026-10-01",
            false,
            &[("2026-11-07", 200_000, 0)],
        )
        .await;
        payment(
            &pool,
            elsewhere,
            ana,
            "salary",
            "2026-10-01",
            false,
            &[("2026-11-07", 999_000, 0)],
        )
        .await;

        let found = find_payroll_employee_payments(
            &pool,
            company,
            &[ana],
            date("2026-10-01"),
            date("2026-11-01"),
        )
        .await
        .unwrap();

        assert_eq!(
            found,
            [
                PayrollEmployeePayment {
                    id: partial,
                    partner_id: ana,
                    kind: "salary".to_string(),
                    reference_month: date("2026-10-01"),
                    amount: 300_000,
                    paid: 120_000,
                    due_on: Some(date("2026-11-07")),
                    canceled: false,
                    origin: "manual".to_string(),
                    origin_id: None,
                },
                PayrollEmployeePayment {
                    id: canceled,
                    partner_id: ana,
                    kind: "thirteenth_salary".to_string(),
                    reference_month: date("2026-11-01"),
                    amount: 150_000,
                    paid: 0,
                    due_on: None,
                    canceled: true,
                    origin: "manual".to_string(),
                    origin_id: None,
                },
            ]
        );
        assert!(
            find_payroll_employee_payments(
                &pool,
                company,
                &[],
                date("2026-10-01"),
                date("2026-11-01")
            )
            .await
            .unwrap()
            .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_payment_in_installments_partly_settled_sums_what_was_settled(pool: PgPool) {
        migrate(&pool).await;
        let (company, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let id = payment(
            &pool,
            company,
            ana,
            "salary",
            "2026-10-01",
            false,
            &[
                ("2026-11-07", 200_000, 50_000),
                ("2026-11-20", 100_000, 30_000),
            ],
        )
        .await;

        let found = find_payroll_employee_payments(
            &pool,
            company,
            &[ana],
            date("2026-10-01"),
            date("2026-10-01"),
        )
        .await
        .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, id);
        assert_eq!(found[0].amount, 300_000);
        assert_eq!(found[0].paid, 80_000);
        assert_eq!(found[0].due_on, Some(date("2026-11-07")));
    }

    #[sqlx::test(migrations = false)]
    async fn unlinked_titles_are_manual_payroll_payables_of_the_partners_due_in_the_window(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, rui) = (Uuid::now_v7(), Uuid::now_v7());
        let payroll = category(&pool, company, true).await;
        let other = category(&pool, company, false).await;
        let inside = title(
            &pool,
            manual(
                company,
                payroll,
                ana,
                &[("2026-09-30", 10_000, 0), ("2026-11-05", 10_000, 0)],
            ),
        )
        .await;
        title(
            &pool,
            manual(company, payroll, ana, &[("2026-12-15", 10_000, 0)]),
        )
        .await;
        title(
            &pool,
            manual(company, other, ana, &[("2026-11-05", 10_000, 0)]),
        )
        .await;
        title(
            &pool,
            Title {
                removed: true,
                ..manual(company, payroll, ana, &[("2026-11-05", 10_000, 0)])
            },
        )
        .await;
        title(
            &pool,
            manual(company, payroll, rui, &[("2026-11-05", 10_000, 0)]),
        )
        .await;
        title(
            &pool,
            Title {
                origin: "employee_payment",
                origin_id: Some(Uuid::now_v7()),
                ..manual(company, payroll, ana, &[("2026-11-05", 10_000, 0)])
            },
        )
        .await;
        let elsewhere_category = category(&pool, elsewhere, true).await;
        title(
            &pool,
            manual(
                elsewhere,
                elsewhere_category,
                ana,
                &[("2026-11-05", 10_000, 0)],
            ),
        )
        .await;

        let found = find_unlinked_payroll_titles(
            &pool,
            company,
            &[ana],
            date("2026-11-01"),
            date("2026-11-30"),
        )
        .await
        .unwrap();

        assert_eq!(
            found,
            [PayrollTitle {
                id: inside,
                total: 20_000,
                category_is_payroll: true,
                payee_partner_id: Some(ana),
                due_on: date("2026-09-30"),
                removed: false,
            }]
        );
        assert!(
            find_unlinked_payroll_titles(
                &pool,
                company,
                &[],
                date("2026-11-01"),
                date("2026-11-30")
            )
            .await
            .unwrap()
            .is_empty()
        );
    }
}
