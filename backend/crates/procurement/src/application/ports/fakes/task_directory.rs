use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::task_directory::{TaskDirectory, TaskSummary};

#[derive(Default)]
pub struct FakeTaskDirectory {
    tasks: Mutex<Vec<(Uuid, TaskSummary)>>,
    responsibles: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl FakeTaskDirectory {
    pub fn task(&self, company_id: Uuid, title: &str) -> Uuid {
        let mut tasks = self.tasks.lock().unwrap();
        let id = Uuid::now_v7();
        let number = tasks.len() as i64 + 1;
        tasks.push((
            company_id,
            TaskSummary {
                id,
                number,
                title: title.to_string(),
            },
        ));
        id
    }

    pub fn give(&self, task_id: Uuid, user_id: Uuid) {
        self.responsibles.lock().unwrap().insert((task_id, user_id));
    }

    pub fn take(&self, task_id: Uuid, user_id: Uuid) {
        self.responsibles
            .lock()
            .unwrap()
            .remove(&(task_id, user_id));
    }
}

#[async_trait]
impl TaskDirectory for FakeTaskDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<Vec<TaskSummary>, UseCaseError> {
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, task)| *company == company_id && task_ids.contains(&task.id))
            .map(|(_, task)| task.clone())
            .collect())
    }

    async fn responsible_for(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let found = self.find(company_id, task_ids).await?;
        let responsibles = self.responsibles.lock().unwrap();
        Ok(found
            .into_iter()
            .map(|task| task.id)
            .filter(|id| responsibles.contains(&(*id, user_id)))
            .collect())
    }
}
