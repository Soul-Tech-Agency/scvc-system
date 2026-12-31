use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::old_exits::{OldExit, Places};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OldExitStock {
    /// The oldest first. One posting of a ticket out of several harvests is no old exit: only
    /// today's rule (ADR 0055) splits a load.
    pub exits: Vec<OldExit>,
    /// Only the holdings with grain somewhere before their last harvest.
    pub places: Places,
}

#[async_trait]
pub trait OldExitRepository: Send + Sync {
    /// The company's grain in every harvest not removed, and the tickets that took it out and were
    /// not undone, as of one moment.
    async fn stock(&self, company_id: Uuid) -> Result<OldExitStock, RepositoryError>;
}
