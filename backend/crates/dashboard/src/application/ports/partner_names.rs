use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;

#[async_trait]
pub trait PartnerNames: Send {
    /// The names of the partners not removed. A name never goes to a log or an error.
    async fn partner_names(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
