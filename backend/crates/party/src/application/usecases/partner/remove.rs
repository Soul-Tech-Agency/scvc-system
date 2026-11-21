use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::PartnerRepository;
use crate::enterprise::entities::Partner;

pub(crate) struct RemovePartnerRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemovePartnerResponse {
    pub(crate) data: Partner,
}

pub(crate) struct RemovePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RemovePartnerUseCase {
    pub(crate) fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub(crate) async fn handle(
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
        let before = snapshot(&partner);
        partner.remove(Utc::now());

        let action = ActionPerformed::new(actor, "party.partner.remove", "partner", partner.id())
            .before(before)
            .after(snapshot(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository.update(&partner, &action).await?;

        Ok(RemovePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, is_not_found, restricted};
    use crate::enterprise::entities::partner::tests::fields;

    #[tokio::test]
    async fn sets_deleted_at() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = RemovePartnerUseCase::new(fake.clone());

        let removed = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &["partner:delete"]),
                RemovePartnerRequest { id: partner.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert!(fake.partner(partner.id()).unwrap().deleted_at().is_some());
        assert_eq!(fake.actions()[0].action, "party.partner.remove");
    }

    #[tokio::test]
    async fn requires_partner_delete() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = RemovePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &["partner:update"]),
                RemovePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = RemovePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(Uuid::now_v7(), Uuid::now_v7(), &["partner:delete"]),
                RemovePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_not_found(&result));
    }
}
