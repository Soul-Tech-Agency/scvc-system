use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::queries::task::{TaskResponsible, TaskSummary};
use crate::enterprise::value_objects::person_ref::PersonRef;

pub async fn find_task_summaries(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TaskSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT id, number, title FROM tasks.tasks
         WHERE company_id = $1 AND id = ANY($2)
         ORDER BY number",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, number, title)| TaskSummary { id, number, title })
        .collect())
}

pub async fn find_task_responsibles(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TaskResponsible>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT r.task_id, r.user_id, r.partner_id
         FROM tasks.tasks t
         JOIN tasks.task_responsibles r ON r.task_id = t.id
         WHERE t.company_id = $1 AND t.id = ANY($2)
         ORDER BY t.number, r.position",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|(task_id, user_id, partner_id)| {
            Ok(
                match PersonRef::restore(user_id, partner_id).map_err(corrupt)? {
                    PersonRef::Member(user_id) => TaskResponsible::Member { task_id, user_id },
                    PersonRef::Employee(partner_id) => TaskResponsible::Employee {
                        task_id,
                        partner_id,
                    },
                },
            )
        })
        .collect()
}
