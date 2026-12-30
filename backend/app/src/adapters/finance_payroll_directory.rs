use std::collections::HashSet;
use std::future::Future;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinancePayrollDirectory {
    pool: PgPool,
}

impl FinancePayrollDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

const PAYROLL_ADJUSTMENT: &str = "payroll_adjustment";
const MAX_TITLE_IDS: usize = 1000;
const MAX_PARTNER_IDS: usize = 500;

fn title(title: finance::PayrollTitle) -> payroll::FinanceTitle {
    payroll::FinanceTitle {
        id: title.id,
        total: title.total,
        category_is_payroll: title.category_is_payroll,
        payee_partner_id: title.payee_partner_id,
        due_on: title.due_on,
        removed: title.removed,
    }
}

/// Runs `query` once per chunk of at most `size` ids and concatenates the answers in order
/// (DBA C1b: bounded arrays).
async fn chunked<T, F, Fut>(ids: &[Uuid], size: usize, mut query: F) -> Result<Vec<T>, UseCaseError>
where
    F: FnMut(Vec<Uuid>) -> Fut,
    Fut: Future<Output = Result<Vec<T>, UseCaseError>>,
{
    let mut found = Vec::new();
    for chunk in ids.chunks(size.max(1)) {
        found.extend(query(chunk.to_vec()).await?);
    }
    Ok(found)
}

fn payment(payment: finance::PayrollEmployeePayment) -> payroll::FinancePayment {
    payroll::FinancePayment {
        id: payment.id,
        partner_id: payment.partner_id,
        kind: kind(&payment.kind),
        reference_month: payment.reference_month,
        amount: payment.amount,
        paid: payment.paid,
        // finance answers no due date for a canceled payment and for one without a live
        // payable; the port's `due_on` is required, so the reference month stands in. Payroll
        // drops canceled payments before use (reconciliation); whether a live payment can lack
        // its payable is finance's invariant, raised to the Architect (CR L-2).
        due_on: payment.due_on.unwrap_or(payment.reference_month),
        canceled: payment.canceled,
        adjustment_of: (payment.origin == PAYROLL_ADJUSTMENT)
            .then_some(payment.origin_id)
            .flatten(),
    }
}

fn kind(kind: &str) -> payroll::PaymentKind {
    match kind {
        "salary" => payroll::PaymentKind::Salary,
        "thirteenth_salary" => payroll::PaymentKind::ThirteenthSalary,
        _ => payroll::PaymentKind::Other,
    }
}

#[async_trait]
impl payroll::FinanceDirectory for FinancePayrollDirectory {
    async fn titles_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<payroll::FinanceTitle>, UseCaseError> {
        let titles = chunked(ids, MAX_TITLE_IDS, |chunk| async move {
            Ok(finance::find_payroll_titles(&self.pool, company_id, &chunk).await?)
        })
        .await?;
        Ok(titles.into_iter().map(title).collect())
    }

    async fn employee_payments(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<payroll::FinancePayment>, UseCaseError> {
        let payments = chunked(partner_ids, MAX_PARTNER_IDS, |chunk| async move {
            Ok(finance::find_payroll_employee_payments(
                &self.pool, company_id, &chunk, from_month, to_month,
            )
            .await?)
        })
        .await?;
        Ok(payments.into_iter().map(payment).collect())
    }

    async fn unlinked_payroll_titles(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<payroll::FinanceTitle>, UseCaseError> {
        let titles = chunked(partner_ids, MAX_PARTNER_IDS, |chunk| async move {
            Ok(
                finance::find_unlinked_payroll_titles(&self.pool, company_id, &chunk, from, to)
                    .await?,
            )
        })
        .await?;
        Ok(titles.into_iter().map(title).collect())
    }

    async fn payroll_payables(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<payroll::FinanceTitle>, UseCaseError> {
        // shortcut: reads every payroll title of the company to keep a few months; replace with
        // a windowed query in finance once a company has some thousands of them.
        let mut ids = finance::find_payroll_record_ids(&self.pool, company_id).await?;
        ids.sort();
        ids.dedup();
        let employees: HashSet<Uuid> =
            finance::find_employee_payment_partner_ids(&self.pool, company_id)
                .await?
                .into_iter()
                .collect();
        let titles = self.titles_by_ids(company_id, &ids).await?;
        Ok(titles
            .into_iter()
            .filter(|title| {
                title.category_is_payroll
                    && !title.removed
                    && title.due_on >= from
                    && title.due_on <= to
                    && title
                        .payee_partner_id
                        .is_none_or(|payee| !employees.contains(&payee))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use payroll::FinanceDirectory;

    use super::*;

    #[test]
    fn maps_the_finance_kinds_to_the_payroll_ones() {
        assert_eq!(kind("salary"), payroll::PaymentKind::Salary);
        assert_eq!(
            kind("thirteenth_salary"),
            payroll::PaymentKind::ThirteenthSalary
        );
        assert_eq!(kind("vacation"), payroll::PaymentKind::Other);
    }

    #[tokio::test]
    async fn chunked_splits_at_the_size_and_concatenates_in_order() {
        let ids: Vec<Uuid> = (0..5).map(|_| Uuid::now_v7()).collect();
        let mut sizes = Vec::new();

        let found = chunked(&ids, 2, |chunk| {
            sizes.push(chunk.len());
            async move { Ok::<_, UseCaseError>(chunk) }
        })
        .await
        .unwrap();

        assert_eq!(found, ids);
        assert_eq!(sizes, [2, 2, 1]);
        assert!(
            chunked(&[], 2, |chunk| async move { Ok::<_, UseCaseError>(chunk) })
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn maps_a_payment_with_its_adjustment_link_and_due_date_fallback() {
        let month: NaiveDate = "2026-10-01".parse().unwrap();
        let origin_id = Uuid::now_v7();
        let row = |origin: &str, due_on: Option<NaiveDate>| finance::PayrollEmployeePayment {
            id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            kind: "salary".to_string(),
            reference_month: month,
            amount: 300_000,
            paid: 100_000,
            due_on,
            canceled: false,
            origin: origin.to_string(),
            origin_id: Some(origin_id),
        };
        let due: NaiveDate = "2026-11-06".parse().unwrap();

        let adjustment = payment(row(PAYROLL_ADJUSTMENT, Some(due)));
        assert_eq!(adjustment.adjustment_of, Some(origin_id));
        assert_eq!(adjustment.due_on, due);
        assert_eq!(adjustment.kind, payroll::PaymentKind::Salary);
        assert_eq!((adjustment.amount, adjustment.paid), (300_000, 100_000));

        let manual = payment(row("manual", None));
        assert_eq!(manual.adjustment_of, None);
        assert_eq!(manual.due_on, month);
    }

    #[sqlx::test]
    async fn answers_nothing_for_another_company_s_ids_and_empty_inputs(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let directory = FinancePayrollDirectory::new(pool);
        let month: NaiveDate = "2026-10-01".parse().unwrap();

        assert!(
            directory
                .titles_by_ids(Uuid::now_v7(), &[Uuid::now_v7()])
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .employee_payments(Uuid::now_v7(), &[], month, month)
                .await
                .unwrap()
                .is_empty()
        );
        let many: Vec<Uuid> = (0..MAX_TITLE_IDS + 1).map(|_| Uuid::now_v7()).collect();
        assert!(
            directory
                .titles_by_ids(Uuid::now_v7(), &many)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .employee_payments(Uuid::now_v7(), &many[..MAX_PARTNER_IDS + 1], month, month)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .unlinked_payroll_titles(Uuid::now_v7(), &[Uuid::now_v7()], month, month)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            directory
                .payroll_payables(Uuid::now_v7(), month, month)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
