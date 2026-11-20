use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::PartnerRepository;
use crate::enterprise::entities::Partner;

pub(crate) struct GetPartnerRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetPartnerResponse {
    pub(crate) data: Partner,
}

pub(crate) struct GetPartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl GetPartnerUseCase {
    pub(crate) fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetPartnerRequest,
    ) -> Result<GetPartnerResponse, UseCaseError> {
        actor.require("partner:read")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;

        Ok(GetPartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, is_not_found, restricted};
    use crate::enterprise::entities::partner::tests::fields;

    #[tokio::test]
    async fn returns_the_partner() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = GetPartnerUseCase::new(fake);

        let found = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &["partner:read"]),
                GetPartnerRequest { id: partner.id() },
            )
            .await
            .unwrap();

        assert_eq!(found.data, partner);
    }

    #[tokio::test]
    async fn requires_partner_read() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = GetPartnerUseCase::new(fake);

        let result = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &[]),
                GetPartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = GetPartnerUseCase::new(fake);

        let result = usecase
            .handle(
                &restricted(Uuid::now_v7(), Uuid::now_v7(), &["partner:read"]),
                GetPartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_found() {
        let fake = FakeParty::new();
        let mut partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        partner.remove(Utc::now());
        fake.add_partner(partner.clone());
        let usecase = GetPartnerUseCase::new(fake);

        let result = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &["partner:read"]),
                GetPartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_not_found(&result));
    }
}
