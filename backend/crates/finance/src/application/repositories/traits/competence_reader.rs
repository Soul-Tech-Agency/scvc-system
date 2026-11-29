use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Resolved;

/// ADR 0028 Delta 2 §1: resolves a purchase's competence without locks, for register and
/// pricing, with the same resolver and bounds as the moves.
#[async_trait]
pub trait CompetenceReader: Send + Sync {
    async fn resolve(
        &self,
        company_id: Uuid,
        purchase_id: Uuid,
        today: NaiveDate,
    ) -> Result<Resolved, RepositoryError>;
}
