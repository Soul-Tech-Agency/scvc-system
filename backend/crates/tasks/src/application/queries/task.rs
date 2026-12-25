use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSummary {
    pub id: Uuid,
    pub number: i64,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskResponsible {
    Member { task_id: Uuid, user_id: Uuid },
    Employee { task_id: Uuid, partner_id: Uuid },
}
