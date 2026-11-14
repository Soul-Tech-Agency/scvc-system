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
        let mut titles = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(MAX_TITLE_IDS) {
            titles.extend(
                finance::find_payroll_titles(&self.pool, company_id, chunk)
                    .await?
                    .into_iter()
                    .map(title),
            );
        }
        Ok(titles)
    }

    async fn employee_payments(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<payroll::FinancePayment>, UseCaseError> {
        let mut payments = Vec::new();
        for chunk in partner_ids.chunks(MAX_PARTNER_IDS) {
            payments.extend(
                finance::find_payroll_employee_payments(
                    &self.pool, company_id, chunk, from_month, to_month,
                )
                .await?,
            );
        }
        Ok(payments
            .into_iter()
            .map(|payment| payroll::FinancePayment {
                id: payment.id,
                partner_id: payment.partner_id,
                kind: kind(&payment.kind),
                reference_month: payment.reference_month,
                amount: payment.amount,
                paid: payment.paid,
                due_on: payment.due_on.unwrap_or(payment.reference_month),
                canceled: payment.canceled,
                adjustment_of: (payment.origin == PAYROLL_ADJUSTMENT)
                    .then_some(payment.origin_id)
                    .flatten(),
            })
            .collect())
    }

    async fn unlinked_payroll_titles(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<payroll::FinanceTitle>, UseCaseError> {
        let mut titles = Vec::new();
        for chunk in partner_ids.chunks(MAX_PARTNER_IDS) {
            titles.extend(
                finance::find_unlinked_payroll_titles(&self.pool, company_id, chunk, from, to)
                    .await?
                    .into_iter()
                    .map(title),
            );
        }
        Ok(titles)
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
    }
}
