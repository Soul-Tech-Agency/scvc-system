use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct ListIntegrationKeysRequest {
    pub page: PageRequest,
}

pub struct ListIntegrationKeysResponse {
    pub data: Vec<IntegrationKey>,
    pub meta: PageMeta,
}

pub struct ListIntegrationKeysUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
}

impl ListIntegrationKeysUseCase {
    pub fn new(integration_key_repository: Arc<dyn IntegrationKeyRepository>) -> Self {
        Self {
            integration_key_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListIntegrationKeysRequest,
    ) -> Result<ListIntegrationKeysResponse, UseCaseError> {
        actor.require("integration_key:read")?;

        let page = self
            .integration_key_repository
            .list(actor.company_id(), &request.page)
            .await?;

        Ok(ListIntegrationKeysResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::integration_key::test_support::{key, owner, restricted};

    fn setup() -> (
        Arc<FakeIntegrationKeyRepository>,
        ListIntegrationKeysUseCase,
    ) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (keys.clone(), ListIntegrationKeysUseCase::new(keys))
    }

    fn first_page() -> ListIntegrationKeysRequest {
        ListIntegrationKeysRequest {
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_the_active_keys_of_the_company() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let active = key(company_id, "Balança", &["ticket:create"]);
        let mut revoked = key(company_id, "Antiga", &["ticket:create"]);
        revoked.revoke(Utc::now());
        keys.insert(active.clone());
        keys.insert(revoked);
        keys.insert(key(Uuid::now_v7(), "Outra", &["ticket:create"]));

        let response = usecase
            .handle(&owner(company_id), first_page())
            .await
            .unwrap();

        assert_eq!(response.data, vec![active]);
        assert_eq!(response.meta.total, 1);
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(Uuid::now_v7(), &["integration_key:create"]),
                    first_page()
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:read"))
        ));
    }
}
