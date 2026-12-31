use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};

use super::{key_json, name_in_use, permissions_from, require_held};
use crate::application::repositories::traits::integration_key_repository::{
    IntegrationKeyRepository, KEYS_OF_A_COMPANY_CONFLICT,
};
use crate::application::usecases::random_secret;
use crate::enterprise::entities::integration_key::{IntegrationKey, KEYS_OF_A_COMPANY};

pub struct RegisterIntegrationKeyRequest {
    pub name: String,
    pub permissions: Vec<String>,
}

pub struct RegisterIntegrationKeyResponse {
    pub data: IntegrationKey,
    pub key: String,
}

pub struct RegisterIntegrationKeyUseCase {
    integration_key_repository: Arc<dyn IntegrationKeyRepository>,
    permission_catalog: Arc<[&'static str]>,
}

fn refusal(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(limit) if limit == KEYS_OF_A_COMPANY_CONFLICT => {
            DomainError::Rule {
                code: "integration_key_limit",
                message: format!(
                    "Esta companhia já tem {KEYS_OF_A_COMPANY} chaves de integração, o máximo. Revogue uma que não usa mais para criar outra."
                ),
            }
            .into()
        }
        error => error.into(),
    }
}

impl RegisterIntegrationKeyUseCase {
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
        request: RegisterIntegrationKeyRequest,
    ) -> Result<RegisterIntegrationKeyResponse, UseCaseError> {
        actor.require("integration_key:create")?;
        let created_by = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let permissions = permissions_from(&request.permissions, &self.permission_catalog)?;
        let secret = random_secret()?;
        let key = IntegrationKey::new(
            actor.company_id(),
            &request.name,
            permissions,
            created_by,
            &secret,
        )?;
        require_held(actor, None, &key)?;

        if self
            .integration_key_repository
            .name_taken(actor.company_id(), key.name(), None)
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
            .map_err(refusal)?;

        Ok(RegisterIntegrationKeyResponse {
            key: key.key(&secret),
            data: key,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
    use crate::application::usecases::fixtures::{
        catalog, integration, key, owner, permissions, restricted,
    };

    fn request(name: &str, granted: &[&str]) -> RegisterIntegrationKeyRequest {
        RegisterIntegrationKeyRequest {
            name: name.to_string(),
            permissions: granted.iter().map(|value| value.to_string()).collect(),
        }
    }

    fn usecase(repository: &Arc<FakeIntegrationKeyRepository>) -> RegisterIntegrationKeyUseCase {
        RegisterIntegrationKeyUseCase::new(repository.clone(), catalog())
    }

    #[tokio::test]
    async fn registers_a_key_and_shows_the_full_key_once() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = owner(company_id);

        let response = usecase(&repository)
            .handle(
                &actor,
                request("Automação da balança", &["ticket:create", "ticket:read"]),
            )
            .await
            .unwrap();

        let key = &response.data;
        assert_eq!(key.company_id(), company_id);
        assert_eq!(key.name(), "Automação da balança");
        assert_eq!(
            key.permissions(),
            &permissions(&["ticket:create", "ticket:read"])
        );
        assert_eq!(key.created_by(), actor.user_id().unwrap());
        let (id, secret) = IntegrationKey::parse(&response.key).unwrap();
        assert_eq!(id, key.id());
        assert!(key.secret_hash().matches(secret));
        assert!(response.key.ends_with(key.last_four()));
        assert_eq!(repository.stored(key.id()).as_ref(), Some(key));
    }

    #[tokio::test]
    async fn audits_without_the_secret() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        let response = usecase(&repository)
            .handle(
                &owner(Uuid::now_v7()),
                request("Balança", &["ticket:create"]),
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.integration_key.register");
        assert_eq!(action.entity_id, response.data.id());
        let after = action.after.as_ref().unwrap().to_string();
        let (_, secret) = IntegrationKey::parse(&response.key).unwrap();
        assert!(!after.contains(secret));
        assert!(!after.contains(response.data.secret_hash().as_str()));
    }

    #[tokio::test]
    async fn a_restricted_member_with_the_permission_registers_keys_with_permissions_they_hold() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = restricted(company_id, &["integration_key:create", "ticket:read"]);

        assert!(
            usecase(&repository)
                .handle(&actor, request("ERP", &["ticket:read"]))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn only_who_approves_a_manual_ticket_creates_a_key_that_sends_tickets() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let clerk = restricted(company_id, &["integration_key:create", "ticket:create"]);

        match usecase(&repository)
            .handle(&clerk, request("Balança", &["ticket:create"]))
            .await
        {
            Err(UseCaseError::ForbiddenBecause {
                permission,
                message,
            }) => {
                assert_eq!(permission, "manual_ticket:manage");
                assert_eq!(
                    message,
                    "Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão \"Criar\" em Tickets."
                );
            }
            other => panic!("expected a refusal, got {:?}", other.err()),
        }
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());

        let approver = restricted(
            company_id,
            &[
                "integration_key:create",
                "manual_ticket:manage",
                "ticket:create",
            ],
        );
        for (name, actor) in [("Balança 1", approver), ("Balança 2", owner(company_id))] {
            assert!(
                usecase(&repository)
                    .handle(&actor, request(name, &["ticket:create"]))
                    .await
                    .is_ok(),
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_give_a_permission_they_do_not_hold() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = restricted(company_id, &["integration_key:create", "ticket:create"]);

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &actor,
                    request("Balança", &["ticket:create", "ticket:read"])
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn needs_integration_key_create() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &restricted(company_id, &["ticket:create"]),
                    request("Balança", &["ticket:create"])
                )
                .await,
            Err(UseCaseError::Forbidden("integration_key:create"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_never_registers_keys() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &integration(company_id, &["ticket:create"]),
                    request("Balança", &["ticket:create"])
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_by_a_key_of_the_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![key(
            company_id,
            "Balança",
            &["ticket:read"],
        )]));

        match usecase(&repository)
            .handle(&owner(company_id), request(" Balança ", &["ticket:create"]))
            .await
        {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "integration_key_name_in_use");
                assert_eq!(
                    message,
                    "Já existe uma chave de integração com este nome nesta companhia."
                );
            }
            other => panic!("expected a conflict, got {:?}", other.err()),
        }
        assert_eq!(repository.actions().len(), 0);
    }

    #[tokio::test]
    async fn a_company_has_at_most_fifty_keys_not_revoked() {
        let company_id = Uuid::now_v7();
        let mut keys: Vec<IntegrationKey> = (1..=50)
            .map(|number| key(company_id, &format!("Chave {number}"), &["ticket:read"]))
            .collect();
        keys[0].revoke(chrono::Utc::now());
        keys.push(key(Uuid::now_v7(), "Balança", &["ticket:read"]));
        let repository = Arc::new(FakeIntegrationKeyRepository::with(keys));
        let actor = owner(company_id);

        let fiftieth = usecase(&repository)
            .handle(&actor, request("Balança", &["ticket:read"]))
            .await;
        let next = usecase(&repository)
            .handle(&actor, request("Sistema da loja", &["ticket:read"]))
            .await;

        assert!(fiftieth.is_ok());
        match next {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "integration_key_limit");
                assert_eq!(
                    message,
                    "Esta companhia já tem 50 chaves de integração, o máximo. Revogue uma que não usa mais para criar outra."
                );
            }
            other => panic!("expected the limit of keys, got {:?}", other.err()),
        }
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_name_is_free_in_another_company_and_after_a_revocation() {
        let company_id = Uuid::now_v7();
        let mut revoked = key(company_id, "Balança", &["ticket:read"]);
        revoked.revoke(chrono::Utc::now());
        let repository = Arc::new(FakeIntegrationKeyRepository::with(vec![
            revoked,
            key(Uuid::now_v7(), "Balança", &["ticket:read"]),
        ]));

        assert!(
            usecase(&repository)
                .handle(&owner(company_id), request("Balança", &["ticket:create"]))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_a_permission_outside_the_catalog_or_of_integration_keys() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = owner(Uuid::now_v7());

        assert!(matches!(
            usecase(&repository)
                .handle(&actor, request("Balança", &["boat:create"]))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permission",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&repository)
                .handle(&actor, request("Balança", &["integration_key:read"]))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&repository)
                .handle(&actor, request("Balança", &[]))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_a_partner_payment_account_write_even_for_the_owner_and_writes_nothing() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = owner(Uuid::now_v7());

        for permission in [
            "partner_payment_account:create",
            "partner_payment_account:update",
            "partner_payment_account:delete",
        ] {
            assert!(
                matches!(
                    usecase(&repository)
                        .handle(&actor, request("ERP", &["partner:read", permission]))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "permissions",
                        ..
                    }))
                ),
                "{permission}"
            );
        }
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_member_holding_a_payment_account_write_still_cannot_give_it_to_a_key() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let actor = restricted(
            company_id,
            &[
                "integration_key:create",
                "partner_payment_account:create",
                "partner_payment_account:update",
                "partner_payment_account:delete",
            ],
        );

        for permission in [
            "partner_payment_account:create",
            "partner_payment_account:update",
            "partner_payment_account:delete",
        ] {
            assert!(
                matches!(
                    usecase(&repository)
                        .handle(&actor, request("ERP", &[permission]))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "permissions",
                        ..
                    }))
                ),
                "{permission}"
            );
        }
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_camera_permission_even_for_the_owner_and_writes_nothing() {
        let catalog: Arc<[&'static str]> = [
            "partner:read",
            "camera:read",
            "camera:watch",
            "camera_recording:read",
            "cameraman:read",
        ]
        .as_slice()
        .into();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let usecase = RegisterIntegrationKeyUseCase::new(repository.clone(), catalog);

        for permission in ["camera:read", "camera:watch", "camera_recording:read"] {
            let result = usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    request("ERP", &["partner:read", permission]),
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
        assert!(repository.all().is_empty());
        assert!(repository.actions().is_empty());

        let allowed = usecase
            .handle(&owner(Uuid::now_v7()), request("ERP", &["cameraman:read"]))
            .await;
        assert!(allowed.is_ok());
    }

    #[tokio::test]
    async fn a_key_negotiates_prices_only_when_given_by_who_holds_the_permission() {
        let catalog: Arc<[&'static str]> = ["purchase:read", "price:negotiate"].as_slice().into();
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let usecase = RegisterIntegrationKeyUseCase::new(repository.clone(), catalog);
        let buyer = restricted(company_id, &["integration_key:create", "purchase:read"]);

        let refused = usecase
            .handle(
                &buyer,
                request("ERP", &["purchase:read", "price:negotiate"]),
            )
            .await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        assert!(repository.all().is_empty());

        let without = usecase
            .handle(&owner(company_id), request("ERP", &["purchase:read"]))
            .await
            .unwrap()
            .data;
        let given = usecase
            .handle(
                &owner(company_id),
                request("ERP 2", &["purchase:read", "price:negotiate"]),
            )
            .await
            .unwrap()
            .data;
        let negotiates = |key: &IntegrationKey| {
            key.permissions()
                .iter()
                .any(|permission| permission.as_str() == "price:negotiate")
        };
        assert!(!negotiates(&without));
        assert!(negotiates(&given));
    }

    #[tokio::test]
    async fn who_sees_the_bills_without_the_pay_gives_a_key_only_the_same() {
        let catalog: Arc<[&'static str]> =
            ["settlement:read", "title:read", "title_without_salary:read"]
                .as_slice()
                .into();
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeIntegrationKeyRepository::default());
        let usecase = RegisterIntegrationKeyUseCase::new(repository.clone(), catalog);
        let carla = restricted(
            company_id,
            &[
                "integration_key:create",
                "settlement:read",
                "title_without_salary:read",
            ],
        );
        let rita = restricted(company_id, &["integration_key:create", "title:read"]);

        let refused = usecase
            .handle(&carla, request("ERP", &["title:read"]))
            .await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        let another_way = usecase
            .handle(&carla, request("ERP", &["settlement:read"]))
            .await;
        assert!(matches!(
            another_way,
            Err(UseCaseError::ForbiddenBecause {
                permission: "salary:read",
                ..
            })
        ));
        assert!(repository.all().is_empty());

        for (actor, code) in [(&carla, "title_without_salary:read"), (&rita, "title:read")] {
            assert!(
                usecase.handle(actor, request(code, &[code])).await.is_ok(),
                "{code}"
            );
        }
    }

    #[tokio::test]
    async fn registers_a_key_that_reads_partner_payment_accounts() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        let response = usecase(&repository)
            .handle(
                &owner(Uuid::now_v7()),
                request("ERP", &["partner_payment_account:read"]),
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.permissions(),
            &permissions(&["partner_payment_account:read"])
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_name() {
        let repository = Arc::new(FakeIntegrationKeyRepository::default());

        assert!(matches!(
            usecase(&repository)
                .handle(
                    &owner(Uuid::now_v7()),
                    request("Bal\u{0}ança", &["ticket:create"])
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
    }
}
