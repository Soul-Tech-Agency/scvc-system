use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_document::PartnerDocument;

pub struct GetPartnerRequest {
    pub id: Uuid,
}

pub struct GetPartnerResponse {
    pub data: Partner,
    pub documents: Vec<PartnerDocument>,
}

pub struct GetPartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
}

impl GetPartnerUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
    ) -> Self {
        Self {
            partner_repository,
            document_repository,
        }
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
        let documents = self
            .document_repository
            .list_by_partner(actor.company_id(), partner.id(), false)
            .await?;

        Ok(GetPartnerResponse {
            data: partner,
            documents,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::no_documents;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};

    #[tokio::test]
    async fn returns_a_partner_of_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![expected.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        let response = GetPartnerUseCase::new(repository, no_documents())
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
            GetPartnerUseCase::new(repository, no_documents())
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
            GetPartnerUseCase::new(repository, no_documents())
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
            GetPartnerUseCase::new(repository, no_documents())
                .handle(&actor, GetPartnerRequest { id: expected.id() })
                .await,
            Err(UseCaseError::Forbidden("partner:read"))
        ));
    }

    #[tokio::test]
    async fn answers_the_active_documents_of_the_partner() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = partner(company.id(), "Frangos", "11444777000161");
        let document = |value: &str| {
            crate::enterprise::entities::partner_document::PartnerDocument::new(
                company.id(),
                expected.id(),
                crate::enterprise::entities::partner_document::DocumentFields {
                    unit_name: None,
                    document: shared_kernel::value_objects::Document::new(value).unwrap(),
                    state_registration: None,
                    address: None,
                },
            )
        };
        let active = document("11444777000161");
        let mut removed = document("11444777000242");
        removed.remove();
        let documents = Arc::new(
            crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository::with(
                vec![active.clone(), removed],
            ),
        );
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        let response = GetPartnerUseCase::new(
            Arc::new(FakePartnerRepository::with(vec![expected.clone()])),
            documents,
        )
        .handle(&actor, GetPartnerRequest { id: expected.id() })
        .await
        .unwrap();

        assert_eq!(response.documents, [active]);
    }
}
