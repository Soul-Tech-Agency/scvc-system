use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{key_json, name_in_use, permissions_from, require_held};
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

pub struct UpdateIntegrationKeyRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
    pub current_name: Option<String>,
    pub current_permissions: Option<Vec<String>>,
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
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("integration_key"))?;
        if changed_since(&key, &request) {
            return Err(RepositoryError::Conflict("auth.integration_keys".to_string()).into());
        }
        let previous = key.clone();
        let before = key_json(&key);

        if let Some(name) = &request.name {
            key.rename(name)?;
        }
        if let Some(permissions) = &request.permissions {
            key.change_permissions(permissions_from(permissions, &self.permission_catalog)?)?;
        }

        let after = key_json(&key);
        if before == after {
            return Ok(UpdateIntegrationKeyResponse { data: key });
        }
        require_held(actor, Some(&previous), &key)?;

        if key.name() != previous.name()
            && self
                .integration_key_repository
                .name_taken(actor.company_id(), key.name(), Some(key.id()))
                .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(
            actor,
            "auth.integration_key.update",
            "integration_key",
            key.id(),
        )
        .before(before)
        .after(after);
        self.integration_key_repository
            .update(&previous, &key, &action)
            .await?;

        Ok(UpdateIntegrationKeyResponse { data: key })
    }
}

fn changed_since(key: &IntegrationKey, request: &UpdateIntegrationKeyRequest) -> bool {
    request
        .current_name
        .as_ref()
        .is_some_and(|name| name != key.name())
        || request.current_permissions.as_ref().is_some_and(|seen| {
            let seen: BTreeSet<&str> = seen.iter().map(String::as_str).collect();
            let stored: BTreeSet<&str> = key.permissions().iter().map(|p| p.as_str()).collect();
            seen != stored
        })
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::{
        FakeIntegrationKeyRepository, FakeKeyReadBeforeItsRevocation,
    };
    use crate::application::usecases::fixtures::{catalog, key, owner, permissions, restricted};
    use crate::enterprise::entities::integration_key::IntegrationKeyRecord;

    fn usecase(repository: &Arc<FakeIntegrationKeyRepository>) -> UpdateIntegrationKeyUseCase {
        UpdateIntegrationKeyUseCase::new(repository.clone(), catalog())
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[tokio::test]
    async fn changes_the_name_and_the_permissions() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let updated = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: Some("Balança nova".to_string()),
                    permissions: Some(strings(&["ticket:create", "ticket:read"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Balança nova");
        assert_eq!(
            updated.permissions(),
            &permissions(&["ticket:create", "ticket:read"])
        );
        assert_eq!(updated.secret_hash(), stored.secret_hash());
        assert_eq!(repository.stored(stored.id()), Some(updated));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.integration_key.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Balança");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Balança nova");
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let unchanged = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: Some(" Balança ".to_string()),
                    permissions: Some(strings(&["ticket:create"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(unchanged, stored);
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_give_a_permission_they_do_not_hold() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let actor = restricted(company_id, &["integration_key:update", "ticket:create"]);

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &actor,
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: None,
                        permissions: Some(strings(&["ticket:create", "ticket:read"])),
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert_eq!(repository.stored(stored.id()), Some(stored));
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_update_a_key_with_permissions_they_do_not_hold() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let actor = restricted(company_id, &["integration_key:update", "ticket:create"]);

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &actor,
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: Some("Outro nome".to_string()),
                        permissions: None,
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn a_restricted_member_updates_a_key_whose_permissions_they_hold() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let actor = restricted(company_id, &["integration_key:update", "ticket:create"]);

        let updated = usecase(&repository)
            .handle(
                &actor,
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: None,
                    permissions: Some(strings(&["ticket:create"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.permissions(), &permissions(&["ticket:create"]));
    }

    async fn give(
        repository: &Arc<FakeIntegrationKeyRepository>,
        actor: &Actor,
        id: Uuid,
        name: Option<&str>,
        granted: Option<&[&str]>,
    ) -> Result<IntegrationKey, UseCaseError> {
        usecase(repository)
            .handle(
                actor,
                UpdateIntegrationKeyRequest {
                    id,
                    name: name.map(str::to_string),
                    permissions: granted.map(strings),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn only_who_approves_a_manual_ticket_lets_a_key_start_sending_tickets() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let clerk = restricted(
            company_id,
            &["integration_key:update", "ticket:create", "ticket:read"],
        );
        let approver = restricted(
            company_id,
            &[
                "integration_key:update",
                "manual_ticket:manage",
                "ticket:create",
                "ticket:read",
            ],
        );
        let wider = Some(&["ticket:create", "ticket:read"][..]);

        let refused = give(&repository, &clerk, stored.id(), None, wider).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::ForbiddenBecause {
                permission: "manual_ticket:manage",
                ..
            })
        ));
        assert_eq!(repository.stored(stored.id()), Some(stored.clone()));
        assert!(repository.actions().is_empty());

        let widened = give(&repository, &approver, stored.id(), None, wider)
            .await
            .unwrap();
        assert_eq!(
            widened.permissions(),
            &permissions(&["ticket:create", "ticket:read"])
        );
    }

    #[tokio::test]
    async fn who_does_not_approve_still_renames_and_narrows_a_key_that_sends_tickets() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let clerk = restricted(
            company_id,
            &["integration_key:update", "ticket:create", "ticket:read"],
        );

        let renamed = give(
            &repository,
            &clerk,
            stored.id(),
            Some("Balança velha"),
            Some(&["ticket:create"]),
        )
        .await
        .unwrap();
        assert_eq!(renamed.name(), "Balança velha");
        assert_eq!(renamed.permissions(), &permissions(&["ticket:create"]));

        let narrowed = give(
            &repository,
            &clerk,
            stored.id(),
            None,
            Some(&["ticket:read"]),
        )
        .await
        .unwrap();
        assert_eq!(narrowed.permissions(), &permissions(&["ticket:read"]));

        let back = give(
            &repository,
            &clerk,
            stored.id(),
            None,
            Some(&["ticket:create"]),
        )
        .await;
        assert!(matches!(back, Err(UseCaseError::ForbiddenBecause { .. })));
    }

    #[tokio::test]
    async fn rejects_the_name_of_another_key_of_the_company() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let other = key(company_id, "ERP", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            stored.clone(),
            other,
        ]));

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &owner(company_id),
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: Some("ERP".to_string()),
                        permissions: None,
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "integration_key_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn rejects_integration_key_permissions_and_an_empty_list() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        for granted in [&["integration_key:delete"][..], &[][..]] {
            assert!(matches!(
                usecase(&repository)
                    .handle(
                        &owner(company_id),
                        UpdateIntegrationKeyRequest {
                            id: stored.id(),
                            name: None,
                            permissions: Some(strings(granted)),
                            current_name: None,
                            current_permissions: None,
                        },
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "permissions",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn rejects_a_partner_payment_account_write_and_keeps_the_stored_key() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "ERP", &["partner:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let result = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: None,
                    permissions: Some(strings(&["partner:read", "partner_payment_account:update"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
        assert_eq!(repository.stored(stored.id()), Some(stored));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_camera_permission_and_keeps_the_stored_key() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "ERP", &["partner:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));
        let catalog: Arc<[&'static str]> = [
            "partner:read",
            "camera:read",
            "camera:watch",
            "camera_recording:read",
        ]
        .as_slice()
        .into();
        let usecase = UpdateIntegrationKeyUseCase::new(repository.clone(), catalog);

        for permission in ["camera:read", "camera:watch", "camera_recording:read"] {
            let result = usecase
                .handle(
                    &owner(company_id),
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: None,
                        permissions: Some(strings(&["partner:read", permission])),
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await;
            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "permissions",
                        ..
                    }))
                ),
                "{permission}"
            );
        }
        assert_eq!(repository.stored(stored.id()), Some(stored));
        assert!(repository.actions().is_empty());
    }

    fn holding_a_payment_account_write(company_id: Uuid) -> IntegrationKey {
        let base = key(company_id, "ERP", &["partner:read"]);
        IntegrationKey::restore(IntegrationKeyRecord {
            id: base.id(),
            company_id,
            name: base.name().to_string(),
            secret_hash: base.secret_hash().clone(),
            last_four: base.last_four().to_string(),
            permissions: permissions(&["partner:read", "partner_payment_account:create"]),
            created_by: base.created_by(),
            created_at: base.created_at(),
            revoked_at: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_rename_keeps_the_payment_account_write_a_stored_key_already_had() {
        let company_id = Uuid::now_v7();
        let stored = holding_a_payment_account_write(company_id);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let updated = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: Some("ERP novo".to_string()),
                    permissions: None,
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "ERP novo");
        assert_eq!(updated.permissions(), stored.permissions());
    }

    #[tokio::test]
    async fn leaving_the_payment_account_write_out_is_accepted_and_sending_it_again_is_refused() {
        let company_id = Uuid::now_v7();
        let stored = holding_a_payment_account_write(company_id);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let again = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: None,
                    permissions: Some(strings(&["partner:read", "partner_payment_account:create"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await;
        let without = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: None,
                    permissions: Some(strings(&["partner:read", "partner_payment_account:read"])),
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
        assert_eq!(
            without.permissions(),
            &permissions(&["partner:read", "partner_payment_account:read"])
        );
        assert_eq!(repository.stored(stored.id()), Some(without));
    }

    #[tokio::test]
    async fn a_key_of_another_company_is_not_found() {
        let stored = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: Some("Outro".to_string()),
                        permissions: None,
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("integration_key"))
        ));
    }

    #[tokio::test]
    async fn an_update_read_before_the_revocation_conflicts_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stale = key(company_id, "Balança", &["ticket:create"]);
        let mut revoked = stale.clone();
        revoked.revoke(chrono::Utc::now());
        let inner = Arc::new(FakeIntegrationKeyRepository::with(vec![revoked.clone()]));
        let repository = Arc::new(FakeKeyReadBeforeItsRevocation::new(
            stale.clone(),
            inner.clone(),
        ));

        let result = UpdateIntegrationKeyUseCase::new(repository, catalog())
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stale.id(),
                    name: Some("ERP".to_string()),
                    permissions: None,
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(inner.stored(stale.id()), Some(revoked));
        assert!(inner.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_integration_key_update() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &restricted(company_id, &["integration_key:read"]),
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: Some("Outro".to_string()),
                        permissions: None,
                        current_name: None,
                        current_permissions: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:update"))
        ));
    }

    #[tokio::test]
    async fn a_save_over_a_changed_key_conflicts_and_writes_nothing() {
        for (current_name, current_permissions) in [
            (None, Some(strings(&["ticket:create", "ticket:read"]))),
            (Some("Balança antiga".to_string()), None),
        ] {
            let company_id = Uuid::now_v7();
            let stored = key(company_id, "Balança", &["ticket:create"]);
            let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

            let result = usecase(&repository)
                .handle(
                    &owner(company_id),
                    UpdateIntegrationKeyRequest {
                        id: stored.id(),
                        name: Some("ERP".to_string()),
                        permissions: Some(strings(&["ticket:create", "ticket:read"])),
                        current_name,
                        current_permissions,
                    },
                )
                .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
            assert_eq!(repository.stored(stored.id()), Some(stored));
            assert!(repository.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn the_values_still_stored_are_accepted_in_any_order() {
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![stored.clone()]));

        let updated = usecase(&repository)
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stored.id(),
                    name: None,
                    permissions: Some(strings(&["ticket:create"])),
                    current_name: Some("Balança".to_string()),
                    current_permissions: Some(strings(&["ticket:read", "ticket:create"])),
                },
            )
            .await
            .unwrap();

        assert_eq!(updated.data.permissions(), &permissions(&["ticket:create"]));
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_update_read_before_another_update_conflicts_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stale = key(company_id, "Balança", &["ticket:create", "ticket:read"]);
        let mut changed = stale.clone();
        changed
            .change_permissions(permissions(&["ticket:create"]))
            .unwrap();
        let inner = Arc::new(FakeIntegrationKeyRepository::with(vec![changed.clone()]));
        let repository = Arc::new(FakeKeyReadBeforeItsRevocation::new(
            stale.clone(),
            inner.clone(),
        ));

        let result = UpdateIntegrationKeyUseCase::new(repository, catalog())
            .handle(
                &owner(company_id),
                UpdateIntegrationKeyRequest {
                    id: stale.id(),
                    name: Some("ERP".to_string()),
                    permissions: None,
                    current_name: None,
                    current_permissions: None,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(inner.stored(stale.id()), Some(changed));
        assert!(inner.actions().is_empty());
    }
}
