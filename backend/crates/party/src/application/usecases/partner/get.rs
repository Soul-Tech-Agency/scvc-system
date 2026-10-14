use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner::Partner;

pub struct GetPartnerRequest {
    pub id: Uuid,
}

pub struct GetPartnerResponse {
    pub data: Partner,
}

pub struct GetPartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl GetPartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub async fn handle(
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
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};

    #[tokio::test]
    async fn returns_a_partner_of_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![expected.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        let response = GetPartnerUseCase::new(repository)
            .handle(&actor, GetPartnerRequest { id: expected.id() })
            .await
            .unwrap();

        assert_eq!(response.data, expected);
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            GetPartnerUseCase::new(repository)
                .handle(&actor, GetPartnerRequest { id: removed.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let stranger = partner(Uuid::now_v7(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![stranger.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            GetPartnerUseCase::new(repository)
                .handle(&actor, GetPartnerRequest { id: stranger.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn requires_partner_read() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![expected.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &[]);

        assert!(matches!(
            GetPartnerUseCase::new(repository)
                .handle(&actor, GetPartnerRequest { id: expected.id() })
                .await,
            Err(UseCaseError::Forbidden("partner:read"))
        ));
    }
}
