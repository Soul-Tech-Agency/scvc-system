use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Repositories, require_system};

/// ADR 0048 D9.1: a partner who asks to be forgotten keeps his encontros, without the texts.
pub struct ForgetEncontroReasonsUseCase {
    repositories: Repositories,
}

impl ForgetEncontroReasonsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        partner_id: Uuid,
        inbox: InboxEntry,
    ) -> Result<(), UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let action = ActionPerformed::new(actor, "finance.partner_purged", "partner", partner_id)
            .subject_ids(Some(partner_id));
        let mut changes = Changes::audited(action);
        changes.inbox = Some(inbox);
        changes.forgotten_encontros = Some((company_id, partner_id));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }
}
