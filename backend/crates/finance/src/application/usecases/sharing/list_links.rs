use shared_kernel::{Actor, UseCaseError};

use super::{Sharing, SharingLinkView, views};

pub struct ListSharingLinksUseCase {
    sharing: Sharing,
}

impl ListSharingLinksUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// Owners only (AC-29): the active company's live links with the other company's name, the
    /// accounts each side offers by name, and `shared_owner` (D1.1). Without a shared owner the
    /// accounts offered to the active company are not answered (`offered_to_us: []`, Delta 6).
    pub async fn handle(&self, actor: &Actor) -> Result<Vec<SharingLinkView>, UseCaseError> {
        actor.require_owner()?;
        let links = self
            .sharing
            .repositories
            .sharing
            .links(actor.company_id())
            .await?;
        views(&self.sharing, actor.company_id(), links).await
    }
}
