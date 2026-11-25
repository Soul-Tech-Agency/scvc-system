use std::sync::Arc;

use shared_kernel::events::WithholdingCompetenceStale;
use shared_kernel::{Actor, RepositoryError, UseCaseError};

use crate::application::repositories::traits::competence_mover::{
    CompetenceMover, RefreshRequest, Refreshed,
};
use crate::application::usecases::{Repositories, invalid, require_system, system_category};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::system_category::SystemCategory;

/// `finance.WithholdingCompetenceStale` (ADR 0028 Delta 2 §2): resolves the purchases a live
/// trigger could not, under lock 1 shared. A busy lock fails at once so the outbox retries it
/// with its backoff; resolving again gives the same result.
pub struct RefreshCompetenceUseCase {
    repositories: Repositories,
    mover: Arc<dyn CompetenceMover>,
}

impl RefreshCompetenceUseCase {
    pub fn new(repositories: Repositories, mover: Arc<dyn CompetenceMover>) -> Self {
        Self {
            repositories,
            mover,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        event: &WithholdingCompetenceStale,
    ) -> Result<(), UseCaseError> {
        require_system(actor)?;
        if event.company_id != actor.company_id() {
            return Err(invalid("company_id", "Companhia inválida."));
        }
        if event.purchase_ids.is_empty() {
            return Ok(());
        }
        let category = system_category(&self.repositories, actor, SystemCategory::WithheldTax).await?;
        match self
            .mover
            .refresh(&RefreshRequest {
                actor: actor.clone(),
                purchase_ids: event.purchase_ids.clone(),
                replay: event.replay,
                requested_by: event.requested_by,
                category_id: category.id(),
                today: today(),
            })
            .await?
        {
            Refreshed::Done => Ok(()),
            Refreshed::Busy => Err(RepositoryError::Conflict(
                "finance.withholding_competence".to_string(),
            )
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::competence_mover::FakeCompetenceMover;
    use crate::application::usecases::fixtures::Kit;

    fn event(kit: &Kit, replay: bool) -> WithholdingCompetenceStale {
        WithholdingCompetenceStale {
            company_id: kit.company_id,
            purchase_ids: vec![Uuid::now_v7()],
            cause: "document".to_string(),
            requested_by: None,
            request_id: None,
            replay,
        }
    }

    #[tokio::test]
    async fn refreshes_the_purchases_as_the_system_with_the_replay_flag() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::default());
        let usecase = RefreshCompetenceUseCase::new(kit.repositories.clone(), mover.clone());

        usecase
            .handle(&Actor::system(None, kit.company_id), &event(&kit, true))
            .await
            .unwrap();

        let refreshed = mover.refreshed();
        assert_eq!(refreshed.len(), 1);
        assert!(refreshed[0].1);
    }

    #[tokio::test]
    async fn a_busy_lock_fails_so_the_outbox_retries() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::busy());
        let usecase = RefreshCompetenceUseCase::new(kit.repositories.clone(), mover);

        let error = usecase
            .handle(&Actor::system(None, kit.company_id), &event(&kit, false))
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Repository(RepositoryError::Conflict(_))
        ));
    }

    #[tokio::test]
    async fn only_the_system_of_the_same_company_refreshes() {
        let kit = Kit::new();
        let usecase = RefreshCompetenceUseCase::new(
            kit.repositories.clone(),
            Arc::new(FakeCompetenceMover::default()),
        );

        assert!(matches!(
            usecase.handle(&kit.owner(), &event(&kit, false)).await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(
            usecase
                .handle(&Actor::system(None, Uuid::now_v7()), &event(&kit, false))
                .await
                .is_err()
        );
    }
}
