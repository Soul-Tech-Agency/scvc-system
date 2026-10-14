use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, partner_json};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner::Partner;

pub struct RemovePartnerRequest {
    pub id: Uuid,
}

pub struct RemovePartnerResponse {
    pub data: Partner,
}

pub struct RemovePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RemovePartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePartnerRequest,
    ) -> Result<RemovePartnerResponse, UseCaseError> {
        actor.require("partner:delete")?;

        let mut partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let before = partner_json(&partner);
        partner.remove();

        let action = ActionPerformed::new(actor, "party.partner.remove", "partner", partner.id())
            .before(before)
            .after(partner_json(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository.save(&partner, &action).await?;

        Ok(RemovePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};

    #[tokio::test]
    async fn removes_the_partner_and_audits() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        let removed = RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert_eq!(repository.stored(existing.id()), Some(removed));
        assert_eq!(repository.actions()[0].action, "party.partner.remove");
    }

    #[tokio::test]
    async fn requires_partner_delete() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:update"]);

        assert!(matches!(
            RemovePartnerUseCase::new(repository)
                .handle(&actor, RemovePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::Forbidden("partner:delete"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let stranger = partner(Uuid::now_v7(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![stranger.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        assert!(matches!(
            RemovePartnerUseCase::new(repository)
                .handle(&actor, RemovePartnerRequest { id: stranger.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_removed_partner_cannot_be_removed_again() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);
        let usecase = RemovePartnerUseCase::new(repository.clone());
        usecase
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(&actor, RemovePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn audits_before_and_after_and_publishes_no_event() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(action.personal_fields, ["/name", "/phone", "/document"]);
        assert_eq!(action.subject_ids, [existing.id()]);
        assert_eq!(action.company_id, Some(company.id()));
        assert!(repository.events().is_empty());
    }
}
