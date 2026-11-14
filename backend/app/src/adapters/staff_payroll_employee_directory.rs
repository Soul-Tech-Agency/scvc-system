use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct StaffPayrollEmployeeDirectory {
    pool: PgPool,
}

impl StaffPayrollEmployeeDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        ids: Option<&[Uuid]>,
    ) -> Result<Vec<payroll::DirectoryEmployee>, UseCaseError> {
        Ok(staff::find_payroll_employees(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|employee| payroll::DirectoryEmployee {
                id: employee.id,
                partner_id: employee.partner_id,
                registered: employee.kind == "registered",
                job_title: employee.job_title,
                admitted_on: employee.admitted_on,
                terminated_on: employee.terminated_on,
                cost_center_id: None,
            })
            .collect())
    }
}

#[async_trait]
impl payroll::EmployeeDirectory for StaffPayrollEmployeeDirectory {
    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<payroll::DirectoryEmployee>, UseCaseError> {
        self.find(company_id, Some(ids)).await
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<payroll::DirectoryEmployee>, UseCaseError> {
        self.find(company_id, None).await
    }

    async fn count_with_cost_center(
        &self,
        _company_id: Uuid,
        _cost_center_id: Uuid,
    ) -> Result<i64, UseCaseError> {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use payroll::EmployeeDirectory;

    use super::*;

    async fn employee(pool: &PgPool, company_id: Uuid, kind: &str, removed: bool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, version, created_at,
                deleted_at)
             VALUES ($1, $2, $3, $4, 'Tratorista', '2025-03-01', 1, now(),
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(kind)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn maps_the_staff_records_and_never_another_company_s(pool: PgPool) {
        staff::migrate(&pool).await.unwrap();
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let registered = employee(&pool, company, "registered", false).await;
        let laborer = employee(&pool, company, "day_laborer", false).await;
        let removed = employee(&pool, company, "registered", true).await;
        let theirs = employee(&pool, elsewhere, "registered", false).await;
        let directory = StaffPayrollEmployeeDirectory::new(pool);

        let all = directory.all(company).await.unwrap();
        let found = directory
            .find_many(company, &[removed, theirs])
            .await
            .unwrap();

        assert_eq!(all.len(), 2);
        let first = all.iter().find(|e| e.id == registered).unwrap();
        assert!(first.registered && first.cost_center_id.is_none());
        assert!(!all.iter().find(|e| e.id == laborer).unwrap().registered);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, removed);
        assert_eq!(
            directory
                .count_with_cost_center(company, Uuid::now_v7())
                .await
                .unwrap(),
            0
        );
    }
}
