use async_trait::async_trait;
use shared_kernel::UseCaseError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientMetadata {
    pub client_id: String,
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
}

#[async_trait]
pub trait ClientMetadataGateway: Send + Sync {
    async fn fetch(&self, client_id: &str) -> Result<ClientMetadata, UseCaseError>;
}
