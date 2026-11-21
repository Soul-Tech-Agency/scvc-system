use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{key_json, name_conflict, name_in_use, parse_permissions, require_grantable};
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct UpdateIntegrationKeyRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
}

pub struct UpdateIntegrationKeyResponse {
    pub data: IntegrationKey,
}

pub struct UpdateIntegrationKeyUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
    permission_catalog: Arc<[&'static str]>,
}

impl UpdateIntegrationKeyUseCase {
    pub fn new(
        integration_key_repository: Arc<dyn IntegrationKeyRepository>,
        permission_catalog: Arc<[&'static str]>,
    ) -> Self {
        Self {
            integration_key_repository,
            permission_catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateIntegrationKeyRequest,
    ) -> Result<UpdateIntegrationKeyResponse, UseCaseError> {
        actor.require("integration_key:update")?;

        let mut key = self
            .integration_key_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("integration_key"))?;
        require_grantable(actor, key.permissions())?;
        let before = key_json(&key);

        if let Some(permissions) = &request.permissions {
            key.change_permissions(parse_permissions(permissions, &self.permission_catalog)?)?;
            require_grantable(actor, key.permissions())?;
        }
        if let Some(name) = &request.name {
            key.rename(name)?;
            if self
                .integration_key_repository
                .exists_name(actor.company_id(), key.name(), Some(key.id()))
                .await?
            {
                return Err(name_in_use());
            }
        }

        let action = ActionPerformed::new(
            actor,
            "auth.integration_key.update",
            "integration_key",
            key.id(),
        )
        .before(before)
        .after(key_json(&key));
        if !self
            .integration_key_repository
            .update(&key, &action)
            .await
            .map_err(name_conflict)?
        {
            return Err(UseCaseError::NotFound("integration_key"));
        }

        Ok(UpdateIntegrationKeyResponse { data: key })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::integration_key::test_support::{
        catalog, key, owner, restricted,
    };

    fn setup() -> (
        Arc<FakeIntegrationKeyRepository>,
        UpdateIntegrationKeyUseCase,
    ) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (
            keys.clone(),
            UpdateIntegrationKeyUseCase::new(keys, catalog()),
        )
    }

    fn request(
        id: Uuid,
        name: Option<&str>,
        permissions: Option<&[&str]>,
    ) -> UpdateIntegrationKeyRequest {
        UpdateIntegrationKeyRequest {
            id,
            name: name.map(str::to_string),
            permissions: permissions
                .map(|values| values.iter().map(|value| value.to_string()).collect()),
        }
    }

    #[tokio::test]
    async fn changes_the_name_and_the_permissions() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        let response = usecase
            .handle(
                &owner(company_id),
                request(stored.id(), Some("Balança 2"), Some(&["partner:read"])),
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Balança 2");
        assert_eq!(response.data.permissions()[0].as_str(), "partner:read");
        assert_eq!(response.data.secret_hash(), stored.secret_hash());
        assert_eq!(keys.all()[0], response.data);
        let actions = keys.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.integration_key.update");
        assert!(actions[0].before.is_some());
    }

    #[tokio::test]
    async fn keeps_its_own_name_without_conflict() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        assert!(
            usecase
                .handle(
                    &owner(company_id),
                    request(stored.id(), Some("Balança"), None)
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_a_name_in_use() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());
        keys.insert(key(company_id, "Outra", &["ticket:create"]));

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    request(stored.id(), Some("Outra"), None)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "name_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_grant_a_permission_they_lack() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());
        let actor = restricted(company_id, &["integration_key:update", "ticket:create"]);

        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    request(stored.id(), None, Some(&["partner:create"]))
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert_eq!(keys.all()[0], stored);
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_update_a_key_with_permissions_they_lack() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "partner:create"]);
        keys.insert(stored.clone());
        let actor = restricted(company_id, &["integration_key:update", "ticket:create"]);

        assert!(matches!(
            usecase
                .handle(&actor, request(stored.id(), Some("Nova"), None))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn rejects_integration_key_permissions() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    request(stored.id(), None, Some(&["integration_key:delete"]))
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn does_not_find_a_key_of_another_company() {
        let (keys, usecase) = setup();
        let stored = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        keys.insert(stored.clone());

        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    request(stored.id(), Some("X"), None)
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
    }

    #[tokio::test]
    async fn requires_the_update_permission() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(Uuid::now_v7(), &["integration_key:read"]),
                    request(Uuid::now_v7(), Some("X"), None)
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:update"))
        ));
    }

    #[tokio::test]
    async fn a_name_taken_by_a_concurrent_update_is_a_name_in_use() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        keys.insert(stored.clone());
        *keys.conflict_on_write.lock().unwrap() = Some("integration_keys_name_key".into());

        assert!(matches!(
            usecase
                .handle(
                    &owner(company_id),
                    request(stored.id(), Some("Outra"), None)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "name_in_use",
                ..
            }))
        ));
    }
}
