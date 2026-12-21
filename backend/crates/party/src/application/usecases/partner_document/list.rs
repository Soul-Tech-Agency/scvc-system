use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner_document::PartnerDocument;

pub struct ListPartnerDocumentsRequest {
    pub partner_id: Uuid,
    pub include_removed: bool,
}

pub struct ListPartnerDocumentsResponse {
    pub data: Vec<PartnerDocument>,
}

pub struct ListPartnerDocumentsUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
}

impl ListPartnerDocumentsUseCase {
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
        request: ListPartnerDocumentsRequest,
    ) -> Result<ListPartnerDocumentsResponse, UseCaseError> {
        actor.require("partner:read")?;

        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let data = self
            .document_repository
            .list_by_partner(actor.company_id(), partner.id(), request.include_removed)
            .await?;

        Ok(ListPartnerDocumentsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::partner_document::testing::{clerk, setup, stored};

    #[tokio::test]
    async fn lists_the_active_documents_and_the_removed_ones_on_request() {
        let mut removed = None;
        let setup = setup(|joao| {
            let mut gone = stored(joao, "11444777000242", None);
            gone.remove();
            removed = Some(gone.clone());
            vec![stored(joao, "11444777000161", None), gone]
        });
        let usecase =
            ListPartnerDocumentsUseCase::new(setup.partners.clone(), setup.documents.clone());
        let actor = clerk(&setup.company, &["partner:read"]);

        let active = usecase
            .handle(
                &actor,
                ListPartnerDocumentsRequest {
                    partner_id: setup.joao.id(),
                    include_removed: false,
                },
            )
            .await
            .unwrap()
            .data;
        let all = usecase
            .handle(
                &actor,
                ListPartnerDocumentsRequest {
                    partner_id: setup.joao.id(),
                    include_removed: true,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(active.len(), 1);
        assert!(all.contains(&removed.unwrap()));
    }

    #[tokio::test]
    async fn needs_partner_read() {
        let setup = setup(|_| Vec::new());
        let usecase =
            ListPartnerDocumentsUseCase::new(setup.partners.clone(), setup.documents.clone());

        let result = usecase
            .handle(
                &clerk(&setup.company, &[]),
                ListPartnerDocumentsRequest {
                    partner_id: setup.joao.id(),
                    include_removed: false,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("partner:read"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let setup = setup(|_| Vec::new());
        let other = crate::application::usecases::fixtures::company_owned_by(Uuid::now_v7());
        let usecase =
            ListPartnerDocumentsUseCase::new(setup.partners.clone(), setup.documents.clone());

        let result = usecase
            .handle(
                &clerk(&other, &["partner:read"]),
                ListPartnerDocumentsRequest {
                    partner_id: setup.joao.id(),
                    include_removed: false,
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
    }
}
