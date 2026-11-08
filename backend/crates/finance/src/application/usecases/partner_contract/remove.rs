use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::attachment::{delete_objects, removal_action};
use super::{
    UPDATE, changed, check_version, find_contract, has_loads, is_conflict_on, require_member,
};
use crate::application::usecases::Repositories;
use crate::enterprise::entities::partner_contract::PartnerContract;

pub struct RemovePartnerContractRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RemovePartnerContractResponse {
    pub data: PartnerContract,
}

pub struct RemovePartnerContractUseCase {
    repositories: Repositories,
    file_storage: Option<Arc<dyn FileStorage>>,
}

impl RemovePartnerContractUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            file_storage: None,
        }
    }

    /// The bucket the removed attachments' files are deleted from, after the commit. Without it
    /// the rows are still marked removed and the company purge clears the files.
    pub fn with_files(mut self, file_storage: Arc<dyn FileStorage>) -> Self {
        self.file_storage = Some(file_storage);
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePartnerContractRequest,
    ) -> Result<RemovePartnerContractResponse, UseCaseError> {
        require_member(actor, UPDATE)?;
        let by = actor.caller().require_user()?;

        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let delivered = self
            .repositories
            .partner_contracts
            .loads(actor.company_id(), stored.id())
            .await?;
        if !delivered.is_empty() {
            return Err(has_loads());
        }
        let mut contract = stored.clone();
        contract.remove(by);
        let mut changes = changed(actor, "finance.partner_contract.remove", &stored, &contract);
        let attachments = self
            .repositories
            .partner_contract_attachments
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let mut removed = Vec::new();
        for kept in attachments.iter().filter(|kept| !kept.is_removed()) {
            let mut attachment = kept.clone();
            attachment.remove(by);
            changes.actions.push(removal_action(
                actor,
                &stored,
                &attachments,
                kept,
                &attachment,
            ));
            removed.push(attachment);
        }
        changes.removed_partner_attachments = removed.clone();
        match self.repositories.unit_of_work.commit(changes).await {
            Err(error) if is_conflict_on(&error, "partner_contracts_loads") => Err(has_loads()),
            Err(error) => Err(error.into()),
            Ok(_) => {
                if let Some(file_storage) = &self.file_storage {
                    for attachment in &removed {
                        delete_objects(&**file_storage, attachment).await;
                    }
                }
                Ok(RemovePartnerContractResponse { data: contract })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::fixtures::{
        link, ready, registered, stored,
    };

    fn usecase(kit: &Kit) -> RemovePartnerContractUseCase {
        RemovePartnerContractUseCase::new(kit.repositories.clone())
    }

    #[tokio::test]
    async fn removes_a_contract_without_loads_softly_and_audits_it() {
        let kit = ready();
        let contract = registered(&kit).await;

        usecase(&kit)
            .handle(
                &kit.member(&["partner_contract:update"]),
                RemovePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();

        assert!(stored(&kit, contract.id()).is_removed());
        assert_eq!(
            kit.store.action_names().last().unwrap(),
            "finance.partner_contract.remove"
        );
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    RemovePartnerContractRequest {
                        id: contract.id(),
                        version: 1,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner_contract"))
        ));
    }

    #[tokio::test]
    async fn a_contract_with_a_linked_load_is_closed_not_removed() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(100, "2026-03-10T12:00:00Z");
        link(&kit, &withdrawal, &contract);

        let refused = usecase(&kit)
            .handle(
                &kit.owner(),
                RemovePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await;

        match refused {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "partner_contract_has_loads");
                assert_eq!(
                    message,
                    "Este contrato tem cargas ligadas. Encerre o contrato em vez de remover."
                );
            }
            other => panic!("expected has loads, got {:?}", other.err()),
        }
        assert!(!stored(&kit, contract.id()).is_removed());
    }

    #[tokio::test]
    async fn removal_follows_update_not_a_delete_permission() {
        let kit = ready();
        let contract = registered(&kit).await;

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["contract:delete", "partner_contract:create"]),
                    RemovePartnerContractRequest {
                        id: contract.id(),
                        version: 0,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:update"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_cannot_remove_even_with_the_permission() {
        let kit = ready();
        let contract = registered(&kit).await;
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:update"],
        );

        let refused = usecase(&kit)
            .handle(
                &key,
                RemovePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
        assert!(!stored(&kit, contract.id()).is_removed());
    }
}
