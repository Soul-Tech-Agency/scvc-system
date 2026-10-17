use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;

use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;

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

#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub areas: Vec<Stored<Area>>,
    pub sectors: Vec<Stored<Sector>>,
    pub observations: Vec<Stored<Observation>>,
    pub tasks: Vec<Stored<Task>>,
    pub actions: Vec<ActionPerformed>,
}

#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError>;
}
