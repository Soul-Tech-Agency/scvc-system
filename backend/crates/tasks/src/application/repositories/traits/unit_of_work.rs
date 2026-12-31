use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{self, Attempt};
use uuid::Uuid;

use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::routine::Routine;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::{Task, UnnumberedTask};
use crate::enterprise::entities::task_event::TaskEvent;

/// The `Conflict` of a new routine in a company that already has `MAX_ACTIVE_ROUTINES`.
pub const ROUTINE_LIMIT_CONFLICT: &str = "routine_limit";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored<T> {
    New(T),
    Changed(T),
}

impl<T> Stored<T> {
    pub fn entity(&self) -> &T {
        match self {
            Stored::New(entity) | Stored::Changed(entity) => entity,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaskToNumber {
    pub task: UnnumberedTask,
    pub action: ActionPerformed,
    pub state: fn(&Task) -> serde_json::Value,
}

impl TaskToNumber {
    pub fn numbered(self, number: i64) -> (Task, ActionPerformed) {
        let task = self.task.numbered(number);
        let action = self.action.after((self.state)(&task));
        (task, action)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub areas: Vec<Stored<Area>>,
    pub sectors: Vec<Stored<Sector>>,
    pub observations: Vec<Stored<Observation>>,
    pub new_tasks: Vec<TaskToNumber>,
    pub tasks: Vec<Task>,
    /// Who adds people to `tasks`; `None` for an integration key.
    pub assigned_by: Option<Uuid>,
    /// The members (user ids) stored on `tasks` who are now employees (partner ids).
    pub linked: Vec<(Uuid, Uuid)>,
    /// The employees (partner ids) in `new_tasks` and `tasks` without login: never told of them.
    pub without_login: Vec<Uuid>,
    /// The changes of status of `tasks`; a new task's creation is written with it.
    pub task_events: Vec<TaskEvent>,
    pub routines: Vec<Stored<Routine>>,
    /// Written after `routines`; a day already made and a removed routine are left as they are.
    pub new_runs: Vec<RoutineRun>,
    /// The runs concluded now.
    pub runs: Vec<RoutineRun>,
    pub actions: Vec<ActionPerformed>,
    /// Claimed first, for the record of this id.
    pub attempt: Option<(Attempt, Uuid)>,
}

#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn saved_by(
        &self,
        attempt: &Attempt,
    ) -> Result<Option<idempotency::Stored>, RepositoryError>;

    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError>;
}
