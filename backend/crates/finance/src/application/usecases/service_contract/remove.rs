use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::attachment::removal_action;
use super::{DELETE, ServiceContractView, ServiceFigures, audited, find_contract, in_use};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::contract_attachment::{
    delete_objects, only_the_owner, remover, removes_from_closed,
};

pub struct RemoveServiceContractRequest {
    pub id: Uuid,
}

pub struct RemoveServiceContractResponse {
    pub data: ServiceContractView,
}

pub struct RemoveServiceContractUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveServiceContractUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveServiceContractRequest,
    ) -> Result<RemoveServiceContractResponse, UseCaseError> {
        actor.require(DELETE)?;
        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let usage = self
            .repositories
            .service_contracts
            .usage(actor.company_id(), stored.id())
            .await?;
        if usage.links > 0 || usage.statements > 0 {
            return Err(in_use());
        }
        let attachments = self
            .repositories
            .service_contract_attachments
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let mut contract = stored.clone();
        contract.remove();
        let mut changes = Changes::audited(audited(
            actor,
            "finance.service_contract.remove",
            Some(&stored),
            &contract,
        ));
        let kept: Vec<_> = attachments
            .iter()
            .filter(|attachment| !attachment.is_removed())
            .cloned()
            .collect();
        if !kept.is_empty() {
            if !stored.is_open() && !removes_from_closed(actor) {
                return Err(only_the_owner(
                    "Este contrato está encerrado e tem via assinada, que seria apagada de vez. Só o dono pode removê-lo, pela tela do contrato.",
                ));
            }
            let removed_by = remover(actor)?;
            for attachment in &kept {
                let mut removed = attachment.clone();
                removed.remove(removed_by);
                changes.actions.push(removal_action(
                    actor,
                    &stored,
                    &attachments,
                    attachment,
                    &removed,
                ));
                changes.service.removed_attachments.push(removed);
            }
        }
        changes
            .service
            .contracts
            .push(Stored::Changed(contract.clone()));
        self.repositories.unit_of_work.commit(changes).await?;
        for attachment in &kept {
            delete_objects(&*self.file_storage, attachment).await;
        }
        Ok(RemoveServiceContractResponse {
            data: ServiceContractView {
                contract,
                figures: ServiceFigures::default(),
                signed: false,
                attachments: None,
                flagged: None,
                waiver: None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, stored, ticket,
    };

    fn usecase(kit: &Kit) -> RemoveServiceContractUseCase {
        RemoveServiceContractUseCase::new(kit.repositories.clone(), kit.storage.clone())
    }

    #[tokio::test]
    async fn removes_a_contract_without_links_or_statements_and_audits() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        let removed = usecase(&kit)
            .handle(
                &kit.member(&["service_contract:delete"]),
                RemoveServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data
            .contract;

        assert!(removed.is_removed());
        assert!(stored(&kit, contract.id()).is_removed());
        assert_eq!(
            kit.store.actions().pop().unwrap().action,
            "finance.service_contract.remove"
        );
    }

    #[tokio::test]
    async fn a_contract_with_a_link_is_in_use() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        linked(&kit, &contract, &ticket(&kit));

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        RemoveServiceContractRequest { id: contract.id() }
                    )
                    .await
            ),
            "service_contract_in_use"
        );
        assert!(!stored(&kit, contract.id()).is_removed());
    }

    #[tokio::test]
    async fn needs_service_contract_delete_not_update() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_contract:update", "contract:delete"]),
                        RemoveServiceContractRequest { id: contract.id() }
                    )
                    .await
            ),
            "forbidden:service_contract:delete"
        );
    }
}
