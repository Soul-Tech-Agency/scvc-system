use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::grain_debt_repository::GrainDebtRepository;
use crate::application::usecases::require_system;

pub struct ForgetWaiverReasonsRequest {
    pub partner_id: Uuid,
    pub inbox: InboxEntry,
}

/// ADR 0046 R11.4 (K-14): a partner purged at his request keeps his "Não cobrar", without the texts.
pub struct ForgetWaiverReasonsUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
}

impl ForgetWaiverReasonsUseCase {
    pub fn new(grain_debt_repository: Arc<dyn GrainDebtRepository>) -> Self {
        Self {
            grain_debt_repository,
        }
    }

    /// How many waivers changed; `None` when the event was already handled.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ForgetWaiverReasonsRequest,
    ) -> Result<Option<u64>, UseCaseError> {
        require_system(actor)?;
        let record = |waivers: u64| {
            ActionPerformed::new(
                actor,
                "inventory.partner_purged",
                "partner",
                request.partner_id,
            )
            .after(json!({ "grain_debt_waivers": waivers }))
            .subject_ids([request.partner_id])
        };
        Ok(self
            .grain_debt_repository
            .forget_waiver_reasons(
                actor.company_id(),
                request.partner_id,
                &request.inbox,
                &record,
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::usecases::fixtures::{inbox, owner, system};
    use crate::enterprise::entities::grain_debt_action::{
        BoardPriceReference, GrainDebtAction, WaiveDraft,
    };

    fn waiver(owner_id: Uuid) -> GrainDebtAction {
        GrainDebtAction::waive(
            WaiveDraft {
                id: Uuid::now_v7(),
                owner_id,
                product_id: Uuid::now_v7(),
                harvest_id: None,
                quantity: 60_000,
                reason: "Acordo com o produtor".to_string(),
                reference: BoardPriceReference::default(),
                movement_id: Uuid::now_v7(),
                created_by: Uuid::now_v7(),
            },
            Utc::now(),
        )
        .unwrap()
    }

    fn request(partner_id: Uuid) -> ForgetWaiverReasonsRequest {
        ForgetWaiverReasonsRequest {
            partner_id,
            inbox: inbox("inventory.PartnerPurged"),
        }
    }

    #[tokio::test]
    async fn the_record_names_the_partner_and_holds_only_a_count() {
        let (company_id, ana, bruno) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(
            FakeGrainDebtRepository::default()
                .with_action(company_id, waiver(ana))
                .with_action(company_id, waiver(ana))
                .with_action(company_id, waiver(bruno))
                .with_action(Uuid::now_v7(), waiver(ana)),
        );

        let changed = ForgetWaiverReasonsUseCase::new(repository.clone())
            .handle(&system(company_id), request(ana))
            .await
            .unwrap();

        assert_eq!(changed, Some(2));
        let records = repository.records();
        let action = &records[0].actions[0];
        assert_eq!(action.action, "inventory.partner_purged");
        assert_eq!(action.entity, "partner");
        assert_eq!(action.entity_id, ana);
        assert_eq!(action.subject_ids, [ana]);
        assert!(action.before.is_none());
        assert_eq!(
            action.after.as_ref().unwrap(),
            &json!({ "grain_debt_waivers": 2 })
        );
    }

    #[tokio::test]
    async fn a_person_never_runs_it() {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let repository =
            Arc::new(FakeGrainDebtRepository::default().with_action(company_id, waiver(ana)));

        let refused = ForgetWaiverReasonsUseCase::new(repository.clone())
            .handle(&owner(company_id), request(ana))
            .await;

        assert!(refused.is_err());
        assert!(repository.records().is_empty());
    }
}
