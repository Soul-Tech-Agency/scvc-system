use std::collections::HashSet;

use async_trait::async_trait;
use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use procurement::TaskSummary;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use tasks::{EmployeeDirectory, TaskResponsible};
use uuid::Uuid;

use super::StaffEmployeeDirectory;

pub struct TasksTaskDirectory {
    pool: PgPool,
}

impl TasksTaskDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl procurement::TaskDirectory for TasksTaskDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<Vec<TaskSummary>, UseCaseError> {
        let found = tasks::find_task_summaries(&self.pool, company_id, task_ids).await?;
        Ok(found
            .into_iter()
            .map(|task| TaskSummary {
                id: task.id,
                number: task.number,
                title: task.title,
            })
            .collect())
    }

    async fn responsible_for(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let stored = tasks::find_task_responsibles(&self.pool, company_id, task_ids).await?;
        let names_an_employee = stored
            .iter()
            .any(|responsible| matches!(responsible, TaskResponsible::Employee { .. }));
        let own_partner = if names_an_employee {
            let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
            StaffEmployeeDirectory::new(self.pool.clone())
                .partners_of_users(company_id, &[user_id], today)
                .await?
                .get(&user_id)
                .copied()
        } else {
            None
        };
        Ok(stored
            .into_iter()
            .filter_map(|responsible| match responsible {
                TaskResponsible::Member {
                    task_id,
                    user_id: member,
                } => (member == user_id).then_some(task_id),
                TaskResponsible::Employee {
                    task_id,
                    partner_id,
                } => (Some(partner_id) == own_partner).then_some(task_id),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use procurement::TaskDirectory;

    use super::*;

    async fn task(
        pool: &PgPool,
        company_id: Uuid,
        user_id: Option<Uuid>,
        partner_id: Option<Uuid>,
    ) -> Uuid {
        let (area_id, task_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO tasks.areas (id, company_id, name, created_at)
             VALUES ($1, $2, $1::text, now())",
        )
        .bind(area_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO tasks.tasks
               (id, company_id, number, title, area_id, requester_id, priority, status, origin,
                version, created_at)
             VALUES ($1, $2, (SELECT count(*) + 1 FROM tasks.tasks WHERE company_id = $2),
                     'Cotação das câmeras', $3, $4, 'medium', 'to_do', 'manual', 0, now())",
        )
        .bind(task_id)
        .bind(company_id)
        .bind(area_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO tasks.task_responsibles (task_id, user_id, partner_id, position)
             VALUES ($1, $2, $3, 0)",
        )
        .bind(task_id)
        .bind(user_id)
        .bind(partner_id)
        .execute(pool)
        .await
        .unwrap();
        task_id
    }

    async fn employee(
        pool: &PgPool,
        company_id: Uuid,
        partner_id: Uuid,
        user_id: Option<Uuid>,
        terminated_on: Option<&str>,
    ) {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                version, created_at)
             VALUES ($1, $2, $3, 'registered', $4, 'Operador', '2025-01-01', $5::date, 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(partner_id)
        .bind(user_id)
        .bind(terminated_on)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn a_responsible_is_a_member_or_the_current_employee_linked_to_the_account(pool: PgPool) {
        tasks::migrate(&pool).await.unwrap();
        staff::migrate(&pool).await.unwrap();
        party::migrate(&pool).await.unwrap();
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (joao, bia) = (Uuid::now_v7(), Uuid::now_v7());
        let (luiz, gone) = (Uuid::now_v7(), Uuid::now_v7());
        employee(&pool, company, luiz, Some(joao), None).await;
        employee(&pool, company, gone, Some(bia), Some("2025-06-01")).await;
        let as_member = task(&pool, company, Some(joao), None).await;
        let as_employee = task(&pool, company, None, Some(luiz)).await;
        let of_the_gone = task(&pool, company, None, Some(gone)).await;
        let elsewhere = task(&pool, other, Some(joao), None).await;
        let ids = [as_member, as_employee, of_the_gone, elsewhere];
        let directory = TasksTaskDirectory::new(pool.clone());

        let of_joao = directory
            .responsible_for(company, joao, &ids)
            .await
            .unwrap();
        let of_bia = directory.responsible_for(company, bia, &ids).await.unwrap();
        let found = directory.find(company, &ids).await.unwrap();

        assert_eq!(of_joao, HashSet::from([as_member, as_employee]));
        assert!(of_bia.is_empty());
        assert_eq!(
            found.iter().map(|task| task.id).collect::<Vec<_>>(),
            [as_member, as_employee, of_the_gone]
        );
        assert_eq!(found[0].number, 1);
        assert_eq!(found[0].title, "Cotação das câmeras");

        sqlx::query("UPDATE staff.employees SET user_id = NULL WHERE partner_id = $1")
            .bind(luiz)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            directory
                .responsible_for(company, joao, &ids)
                .await
                .unwrap(),
            HashSet::from([as_member])
        );
    }
}
