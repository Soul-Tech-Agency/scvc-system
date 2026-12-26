use shared_kernel::{Actor, UseCaseError};

use super::{ISSUE, MANAGE, READ, require_any};
use crate::enterprise::value_objects::document_catalog::DocumentCatalog;

pub struct GetDocumentCatalogRequest;

#[derive(Debug)]
pub struct GetDocumentCatalogResponse {
    pub data: DocumentCatalog,
}

#[derive(Default)]
pub struct GetDocumentCatalogUseCase;

impl GetDocumentCatalogUseCase {
    pub fn new() -> Self {
        Self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetDocumentCatalogRequest,
    ) -> Result<GetDocumentCatalogResponse, UseCaseError> {
        require_any(actor, &[MANAGE, ISSUE, READ])?;
        Ok(GetDocumentCatalogResponse {
            data: DocumentCatalog::CURRENT,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::template::testing::*;

    #[tokio::test]
    async fn any_of_the_three_reads_the_catalog_and_assistants_are_refused() {
        for actor in [manager(), issuer(), reader()] {
            let catalog = GetDocumentCatalogUseCase::new()
                .handle(&actor, GetDocumentCatalogRequest)
                .await
                .unwrap();
            assert_eq!(catalog.data, DocumentCatalog::CURRENT);
        }
        assert_forbidden_to_assistants_and_keys([
            GetDocumentCatalogUseCase::new()
                .handle(&reading_assistant(), GetDocumentCatalogRequest)
                .await
                .map(|_| ()),
            GetDocumentCatalogUseCase::new()
                .handle(&integration(), GetDocumentCatalogRequest)
                .await
                .map(|_| ()),
        ]);
    }
}
