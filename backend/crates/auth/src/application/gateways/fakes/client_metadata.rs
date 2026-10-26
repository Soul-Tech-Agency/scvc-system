use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{DomainError, UseCaseError};

use crate::application::gateways::client_metadata::{ClientMetadata, ClientMetadataGateway};

#[derive(Default)]
pub struct FakeClientMetadataGateway {
    documents: HashMap<String, ClientMetadata>,
}

impl FakeClientMetadataGateway {
    pub fn with(documents: Vec<ClientMetadata>) -> Self {
        Self {
            documents: documents
                .into_iter()
                .map(|document| (document.client_id.clone(), document))
                .collect(),
        }
    }
}

#[async_trait]
impl ClientMetadataGateway for FakeClientMetadataGateway {
    async fn fetch(&self, client_id: &str) -> Result<ClientMetadata, UseCaseError> {
        self.documents
            .get(client_id)
            .cloned()
            .ok_or_else(|| UseCaseError::Gateway {
                service: "client_metadata",
                source: Box::new(DomainError::Invalid {
                    field: "client_id",
                    message: "Documento do cliente indisponível.".to_string(),
                }),
            })
    }
}
