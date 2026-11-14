use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// `staff`'s window onto `finance`: the categories a salary can be launched under and the
/// payments/payables the scheduled launches became (ADR 0015).
pub struct FinanceSalaryDirectory {
    pool: PgPool,
}

impl FinanceSalaryDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl staff::FinanceDirectory for FinanceSalaryDirectory {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, staff::DirectoryCategory>, UseCaseError> {
        Ok(finance::find_categories(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .filter_map(|category| {
                let kind = match category.kind.as_str() {
                    "expense" => staff::DirectoryCategoryKind::Expense,
                    "income" => staff::DirectoryCategoryKind::Income,
                    _ => return None,
                };
                Some((
                    category.id,
                    staff::DirectoryCategory {
                        name: category.name,
                        kind,
                    },
                ))
            })
            .collect())
    }

    async fn salary_payments_since(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        from_reference_month: NaiveDate,
    ) -> Result<Vec<staff::DirectoryPaidSalary>, UseCaseError> {
        Ok(finance::find_salary_payments_since(
            &self.pool,
            company_id,
            partner_id,
            from_reference_month,
        )
        .await?
        .into_iter()
        .map(|payment| staff::DirectoryPaidSalary {
            reference_month: payment.reference_month,
            origin: payment.origin,
            amount: payment.amount,
            has_settlement: payment.has_settlement,
        })
        .collect())
    }

    async fn salary_payment_months(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        months: &[NaiveDate],
    ) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError> {
        Ok(
            finance::find_salary_payment_months(&self.pool, company_id, partner_ids, months)
                .await?,
        )
    }

    async fn salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, staff::DirectorySalaryPayment>, UseCaseError> {
        let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
        Ok(
            finance::find_scheduled_salary_payment_states(
                &self.pool, company_id, launch_ids, today,
            )
            .await?
            .into_iter()
            .map(|payment| {
                (
                    payment.launch_id,
                    staff::DirectorySalaryPayment {
                        employee_payment_id: payment.payment_id,
                        payment_status: payment.payment_status,
                        title_id: payment.title_id,
                        title_status: payment.title_status,
                        open_amount: payment.open_amount,
                        title_next_due_on: payment.next_due_on,
                        title_overdue: payment.overdue,
                    },
                )
            })
            .collect(),
        )
    }
}
