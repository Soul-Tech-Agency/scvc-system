use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct ListIntegrationKeysRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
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
        let page = PageRequest::new(request.page, request.per_page)?;

        let keys = self
            .integration_key_repository
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListIntegrationKeysResponse {
            data: keys.items,
            meta: PageMeta::new(&page, keys.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::{key, owner, restricted};

    fn request() -> ListIntegrationKeysRequest {
        ListIntegrationKeysRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_company_keys_not_revoked_newest_first() {
        let company_id = Uuid::now_v7();
        let older = key(company_id, "Balança", &["ticket:create"]);
        let newer = key(company_id, "ERP", &["partner:read"]);
        let mut revoked = key(company_id, "Antiga", &["ticket:create"]);
        revoked.revoke(Utc::now());
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            older.clone(),
            newer.clone(),
            revoked,
            key(Uuid::now_v7(), "Outra", &["ticket:create"]),
        ]));

        let response = ListIntegrationKeysUseCase::new(repository)
            .handle(&owner(company_id), request())
            .await
            .unwrap();

        assert_eq!(response.data, vec![newer, older]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn paginates() {
        let company_id = Uuid::now_v7();
        let keys: Vec<_> = ["A", "B", "C"]
            .iter()
            .map(|name| key(company_id, name, &["ticket:create"]))
            .collect();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(keys.clone()));

        let response = ListIntegrationKeysUseCase::new(repository)
            .handle(
                &owner(company_id),
                ListIntegrationKeysRequest {
                    page: Some(2),
                    per_page: Some(2),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, vec![keys[0].clone()]);
        assert_eq!(response.meta.page, 2);
        assert_eq!(response.meta.per_page, 2);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn needs_integration_key_read() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        assert!(matches!(
            ListIntegrationKeysUseCase::new(repository)
                .handle(&restricted(company_id, &["partner:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("integration_key:read"))
        ));
    }
}
