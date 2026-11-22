use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{CompanyKind, PermissionKinds};
use shared_kernel::{Actor, UseCaseError};

use super::{key_json, name_conflict, name_in_use, parse_permissions, require_grantable};
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::secrets::{generate_secret, hash_secret};
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct RegisterIntegrationKeyRequest {
    pub name: String,
    pub permissions: Vec<String>,
    pub company_kind: CompanyKind,
}

pub struct RegisterIntegrationKeyResponse {
    pub data: IntegrationKey,
    pub key: String,
}

pub struct RegisterIntegrationKeyUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
}

impl RegisterIntegrationKeyUseCase {
    pub fn new(
        integration_key_repository: Arc<dyn IntegrationKeyRepository>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
    ) -> Self {
        Self {
            integration_key_repository,
            permission_catalog,
            permission_kinds,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterIntegrationKeyRequest,
    ) -> Result<RegisterIntegrationKeyResponse, UseCaseError> {
        actor.require("integration_key:create")?;
        let user_id = actor.caller().require_user()?;

        let permissions = parse_permissions(&request.permissions, &self.permission_catalog)?;
        self.permission_kinds
            .check_new_grants(&permissions, &[], request.company_kind)?;
        let secret = generate_secret()?;
        let last_four: String = secret.chars().skip(secret.chars().count() - 4).collect();
        let key = IntegrationKey::new(
            actor.company_id(),
            &request.name,
            hash_secret(&secret),
            last_four,
            permissions,
            user_id,
            Utc::now(),
        )?;
        require_grantable(actor, key.permissions())?;
        if self
            .integration_key_repository
            .exists_name(actor.company_id(), key.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(
            actor,
            "auth.integration_key.register",
            "integration_key",
            key.id(),
        )
        .after(key_json(&key));
        self.integration_key_repository
            .register(&key, &action)
            .await
            .map_err(name_conflict)?;

        Ok(RegisterIntegrationKeyResponse {
            key: format!("{}.{}", key.id(), secret),
            data: key,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::integration_key::test_support::{
        catalog, key, kinds, owner, restricted,
    };

    fn setup() -> (
        Arc<FakeIntegrationKeyRepository>,
        RegisterIntegrationKeyUseCase,
    ) {
        let keys = Arc::new(FakeIntegrationKeyRepository::default());
        (
            keys.clone(),
            RegisterIntegrationKeyUseCase::new(keys, catalog(), kinds()),
        )
    }

    fn request(name: &str, permissions: &[&str]) -> RegisterIntegrationKeyRequest {
        RegisterIntegrationKeyRequest {
            name: name.into(),
            permissions: permissions.iter().map(|value| value.to_string()).collect(),
            company_kind: CompanyKind::GrainMerchant,
        }
    }

    #[tokio::test]
    async fn rejects_a_permission_of_another_company_kind() {
        let (keys, usecase) = setup();
        let actor = owner(Uuid::now_v7());

        let result = usecase
            .handle(
                &actor,
                RegisterIntegrationKeyRequest {
                    company_kind: CompanyKind::Farm,
                    ..request("Automação", &["partner:read", "ticket:create"])
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "permission_not_for_company_kind",
                ..
            }))
        ));
        assert!(keys.actions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn creates_a_key_and_returns_it_once() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let actor = owner(company_id);

        let response = usecase
            .handle(&actor, request("Automação da balança", &["ticket:create"]))
            .await
            .unwrap();

        let (id, secret) = response.key.split_once('.').unwrap();
        assert_eq!(id, response.data.id().to_string());
        assert_eq!(response.data.secret_hash(), hash_secret(secret));
        assert_eq!(response.data.last_four(), &secret[secret.len() - 4..]);
        assert_eq!(response.data.company_id(), company_id);
        assert_eq!(Some(response.data.created_by()), actor.user_id());
        assert_eq!(keys.all().len(), 1);
        let actions = keys.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.integration_key.register");
        let text = serde_json::to_string(&actions[0]).unwrap();
        assert!(!text.contains(secret));
        assert!(!text.contains(response.data.secret_hash()));
    }

    #[tokio::test]
    async fn requires_the_create_permission() {
        let (_, usecase) = setup();
        let actor = restricted(Uuid::now_v7(), &["integration_key:read", "ticket:create"]);

        assert!(matches!(
            usecase
                .handle(&actor, request("Balança", &["ticket:create"]))
                .await,
            Err(UseCaseError::Forbidden("integration_key:create"))
        ));
    }

    #[tokio::test]
    async fn a_restricted_member_grants_only_their_own_permissions() {
        let (keys, usecase) = setup();
        let actor = restricted(Uuid::now_v7(), &["integration_key:create", "ticket:create"]);

        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    request("Balança", &["ticket:create", "partner:create"])
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(keys.all().is_empty());
        assert!(
            usecase
                .handle(&actor, request("Balança", &["ticket:create"]))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_permissions_outside_the_catalog() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    request("Balança", &["weighing:create"])
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permission",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_integration_key_permissions_even_for_the_owner() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    request("Balança", &["integration_key:read"])
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_a_key_without_permissions_or_name() {
        let (_, usecase) = setup();
        let actor = owner(Uuid::now_v7());

        assert!(matches!(
            usecase.handle(&actor, request("Balança", &[])).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&actor, request(" ", &["ticket:create"]))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_in_the_company() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        keys.insert(key(company_id, "Balança", &["ticket:create"]));

        let result = usecase
            .handle(&owner(company_id), request(" Balança ", &["ticket:create"]))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "name_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn accepts_a_name_used_by_a_revoked_key_or_another_company() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        let mut revoked = key(company_id, "Balança", &["ticket:create"]);
        revoked.revoke(Utc::now());
        keys.insert(revoked);
        keys.insert(key(Uuid::now_v7(), "Balança", &["ticket:create"]));

        assert!(
            usecase
                .handle(&owner(company_id), request("Balança", &["ticket:create"]))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_integration_cannot_create_keys() {
        let (_, usecase) = setup();
        let actor = Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            ["integration_key:create".to_string()].into(),
        );

        assert!(matches!(
            usecase
                .handle(&actor, request("Balança", &["ticket:create"]))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn a_name_taken_by_a_concurrent_create_is_a_name_in_use() {
        let (keys, usecase) = setup();
        let company_id = Uuid::now_v7();
        *keys.conflict_on_write.lock().unwrap() = Some("integration_keys_name_key".into());

        let result = usecase
            .handle(&owner(company_id), request("Balança", &["ticket:create"]))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "name_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn another_conflict_stays_a_conflict() {
        let (keys, usecase) = setup();
        *keys.conflict_on_write.lock().unwrap() = Some("integration_keys_pkey".into());

        let result = usecase
            .handle(
                &owner(Uuid::now_v7()),
                request("Balança", &["ticket:create"]),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }
}
