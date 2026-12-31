use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{READ, UPDATE, find_contract};
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, ContractAttachmentRepository,
};
use crate::application::usecases::contract_attachment::get_file::{
    AttachmentView, GetContractAttachmentFileResponse,
};
use crate::application::usecases::contract_attachment::parent::{
    AttachmentParent, ParentAttachmentAdded, SendAttachmentRequest, SendAttachmentUseCase,
    ensure_room,
};
use crate::application::usecases::contract_attachment::send::{FileNameCell, SavedProbe};
use crate::application::usecases::contract_attachment::{
    attachment_state, check_removed, delete_objects, removes_from_closed,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::contract_attachment::{ContractAttachment, position_of};
use crate::enterprise::entities::service_contract::ServiceContract;

pub fn system_name(
    contract: &ServiceContract,
    all: &[ContractAttachment],
    attachment: &ContractAttachment,
) -> String {
    attachment.file_name(Some(contract.number()), position_of(all, attachment.id()))
}

fn state_of(
    contract: &ServiceContract,
    all: &[ContractAttachment],
    attachment: &ContractAttachment,
) -> serde_json::Value {
    let mut state = attachment_state(attachment, &system_name(contract, all, attachment));
    if let Some(object) = state.as_object_mut() {
        object.remove("contract_id");
        object.insert(
            "service_contract_id".to_string(),
            serde_json::json!(contract.id()),
        );
    }
    state
}

pub fn removal_action(
    actor: &Actor,
    contract: &ServiceContract,
    all: &[ContractAttachment],
    before: &ContractAttachment,
    after: &ContractAttachment,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "finance.service_contract_attachment.remove",
        "service_contract_attachment",
        after.id(),
    )
    .before(state_of(contract, all, before))
    .after(state_of(contract, all, after))
    .personal_fields(["/original_name"])
    .subject_ids([contract.partner_id()])
}

async fn view(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: &ServiceContract,
    attachment: ContractAttachment,
) -> Result<AttachmentView, UseCaseError> {
    let all = repositories
        .service_contract_attachments
        .of_contracts(company_id, &[contract.id()])
        .await?;
    let file_name = system_name(contract, &all, &attachment);
    let mut user_ids = vec![attachment.uploaded_by()];
    user_ids.extend(attachment.removal().map(|removal| removal.removed_by));
    let names = ports.members.names(company_id, &user_ids).await?;
    Ok(AttachmentView {
        attachment,
        file_name,
        names,
    })
}

struct ServiceProbe(Arc<dyn ContractAttachmentRepository>);

#[async_trait]
impl SavedProbe for ServiceProbe {
    async fn is_saved(
        &self,
        company_id: Uuid,
        parent_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        self.0.is_saved(company_id, parent_id, id).await
    }
}

struct ServiceParent<'a> {
    contract: &'a ServiceContract,
    attachments: &'a Arc<dyn ContractAttachmentRepository>,
}

#[async_trait]
impl AttachmentParent for ServiceParent<'_> {
    type Attachment = ContractAttachment;

    fn id(&self) -> Uuid {
        self.contract.id()
    }

    fn not_found(&self) -> UseCaseError {
        UseCaseError::NotFound("service_contract")
    }

    fn probe(&self) -> Arc<dyn SavedProbe> {
        Arc::new(ServiceProbe(self.attachments.clone()))
    }

    fn is_removed(attachment: &ContractAttachment) -> bool {
        attachment.is_removed()
    }

    fn attachment(&self, file: ContractAttachment) -> ContractAttachment {
        file
    }

    async fn attachments(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        self.attachments
            .of_contracts(company_id, &[self.contract.id()])
            .await
    }

    fn created(
        &self,
        actor: &Actor,
        all: &[ContractAttachment],
        attachment: &ContractAttachment,
    ) -> ActionPerformed {
        ActionPerformed::new(
            actor,
            "finance.service_contract_attachment.create",
            "service_contract_attachment",
            attachment.id(),
        )
        .after(state_of(self.contract, all, attachment))
        .personal_fields(["/original_name"])
        .subject_ids([self.contract.partner_id()])
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<ParentAttachmentAdded<ContractAttachment>, RepositoryError> {
        Ok(match self.attachments.add(attachment, action).await? {
            AttachmentAdded::Added => ParentAttachmentAdded::Added,
            AttachmentAdded::Existing(existing) => ParentAttachmentAdded::Existing(existing),
            AttachmentAdded::LimitReached => ParentAttachmentAdded::LimitReached,
            AttachmentAdded::ContractGone => ParentAttachmentAdded::ParentGone,
        })
    }
}

pub struct SendServiceAttachmentPermit {
    contract: ServiceContract,
    uploaded_by: Uuid,
}

pub struct SendServiceAttachmentRequest {
    pub permit: SendServiceAttachmentPermit,
    pub body: ByteStream,
    pub original_name: FileNameCell,
}

pub struct SendServiceAttachmentResponse {
    pub data: AttachmentView,
    pub created: bool,
}

pub struct SendServiceAttachmentUseCase {
    repositories: Repositories,
    ports: Ports,
    file_storage: Arc<dyn FileStorage>,
}

impl SendServiceAttachmentUseCase {
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            repositories,
            ports,
            file_storage,
        }
    }

    fn parent<'a>(&'a self, contract: &'a ServiceContract) -> ServiceParent<'a> {
        ServiceParent {
            contract,
            attachments: &self.repositories.service_contract_attachments,
        }
    }

    /// Before the body is read: a user with `service_contract:update`, a contract of the company
    /// not removed, and room for another file (a closed contract takes files too).
    pub async fn authorize(
        &self,
        actor: &Actor,
        contract_id: Uuid,
    ) -> Result<SendServiceAttachmentPermit, UseCaseError> {
        let uploaded_by = actor.caller().require_user()?;
        actor.require(UPDATE)?;
        let contract = find_contract(&self.repositories, actor.company_id(), contract_id).await?;
        ensure_room(&self.parent(&contract), actor.company_id()).await?;
        Ok(SendServiceAttachmentPermit {
            contract,
            uploaded_by,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendServiceAttachmentRequest,
    ) -> Result<SendServiceAttachmentResponse, UseCaseError> {
        let SendServiceAttachmentPermit {
            contract,
            uploaded_by,
        } = request.permit;
        let sent = SendAttachmentUseCase::new(self.file_storage.clone())
            .handle(
                actor,
                SendAttachmentRequest {
                    parent: &self.parent(&contract),
                    uploaded_by,
                    body: request.body,
                    original_name: Some(request.original_name),
                },
            )
            .await?;
        let data = view(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            sent.data,
        )
        .await?;
        Ok(SendServiceAttachmentResponse {
            data,
            created: sent.created,
        })
    }
}

pub struct GetServiceAttachmentFileRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
    pub preview: bool,
}

pub struct GetServiceAttachmentFileUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl GetServiceAttachmentFileUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetServiceAttachmentFileRequest,
    ) -> Result<GetContractAttachmentFileResponse, UseCaseError> {
        actor.require(READ)?;
        let contract =
            find_contract(&self.repositories, actor.company_id(), request.contract_id).await?;
        let all = self
            .repositories
            .service_contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await?;
        let attachment = all
            .iter()
            .find(|attachment| attachment.id() == request.attachment_id)
            .filter(|attachment| !attachment.is_removed())
            .cloned()
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let key = if request.preview {
            attachment
                .preview_key()
                .ok_or(UseCaseError::NotFound("attachment"))?
        } else {
            attachment.key()
        };
        let file = self
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let file_name = system_name(&contract, &all, &attachment);
        Ok(GetContractAttachmentFileResponse {
            data: attachment,
            file_name,
            file,
        })
    }
}

pub struct RemoveServiceAttachmentRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
}

pub struct RemoveServiceAttachmentUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveServiceAttachmentUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveServiceAttachmentRequest,
    ) -> Result<(), UseCaseError> {
        let removed_by = actor.caller().require_user()?;
        actor.require(UPDATE)?;
        let contract = self
            .repositories
            .service_contracts
            .find(actor.company_id(), request.contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let all = self
            .repositories
            .service_contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await?;
        let stored = all
            .iter()
            .find(|attachment| attachment.id() == request.attachment_id)
            .filter(|attachment| !attachment.is_removed())
            .cloned()
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let mut attachment = stored.clone();
        attachment.remove(removed_by);
        let action = removal_action(actor, &contract, &all, &stored, &attachment);
        let outcome = self
            .repositories
            .service_contract_attachments
            .mark_removed(&attachment, action, removes_from_closed(actor))
            .await?;
        check_removed(outcome)?;
        delete_objects(&*self.file_storage, &attachment).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use futures_util::StreamExt;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{code_of, registered};
    use crate::application::usecases::service_contract::get::{
        GetServiceContractRequest, GetServiceContractUseCase,
    };
    use crate::application::usecases::service_contract::remove::{
        RemoveServiceContractRequest, RemoveServiceContractUseCase,
    };

    fn pdf() -> ByteStream {
        futures_util::stream::iter([Ok(Bytes::from_static(
            b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n",
        ))])
        .boxed()
    }

    fn sender(kit: &Kit) -> SendServiceAttachmentUseCase {
        SendServiceAttachmentUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
    }

    async fn send(
        kit: &Kit,
        actor: &Actor,
        contract: &ServiceContract,
    ) -> SendServiceAttachmentResponse {
        let usecase = sender(kit);
        let permit = usecase.authorize(actor, contract.id()).await.unwrap();
        usecase
            .handle(
                actor,
                SendServiceAttachmentRequest {
                    permit,
                    body: pdf(),
                    original_name: FileNameCell::default(),
                },
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_signed_copy_is_stored_in_its_own_table_named_by_the_number_and_marks_signed() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let member = kit.member(&["service_contract:update"]);

        let sent = send(&kit, &member, &contract).await;

        assert!(sent.created);
        assert_eq!(
            sent.data.file_name,
            format!(
                "contrato-{}-1.pdf",
                contract.number().as_str().replace('/', "-")
            )
        );
        let action = {
            let state = kit.store.state();
            assert_eq!(state.service_contract_attachments.len(), 1);
            assert!(state.contract_attachments.is_empty());
            state.actions.last().unwrap().clone()
        };
        assert_eq!(action.action, "finance.service_contract_attachment.create");
        assert_eq!(action.entity, "service_contract_attachment");
        assert_eq!(action.personal_fields, ["/original_name"]);
        assert_eq!(action.subject_ids, [kit.producer]);
        let view = GetServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                GetServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data;
        assert!(view.signed);
    }

    #[tokio::test]
    async fn read_serves_the_file_and_update_removes_it() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let sent = send(&kit, &kit.owner(), &contract).await;
        let attachment_id = sent.data.attachment.id();

        let file =
            GetServiceAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone())
                .handle(
                    &kit.member(&["service_contract:read"]),
                    GetServiceAttachmentFileRequest {
                        contract_id: contract.id(),
                        attachment_id,
                        preview: false,
                    },
                )
                .await
                .unwrap();
        assert_eq!(file.data.id(), attachment_id);
        let remover =
            RemoveServiceAttachmentUseCase::new(kit.repositories.clone(), kit.storage.clone());
        assert_eq!(
            code_of(
                remover
                    .handle(
                        &kit.member(&["service_contract:read", "contract:update"]),
                        RemoveServiceAttachmentRequest {
                            contract_id: contract.id(),
                            attachment_id,
                        }
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
        remover
            .handle(
                &kit.member(&["service_contract:update"]),
                RemoveServiceAttachmentRequest {
                    contract_id: contract.id(),
                    attachment_id,
                },
            )
            .await
            .unwrap();
        assert!(kit.store.state().service_contract_attachments[0].is_removed());
        assert_eq!(
            kit.store.actions().pop().unwrap().action,
            "finance.service_contract_attachment.remove"
        );
    }

    fn close_all(kit: &Kit) {
        kit.store.seed(|state| {
            for contract in state.service_contracts.iter_mut() {
                contract.close();
            }
        });
    }

    #[tokio::test]
    async fn only_the_owner_removes_a_copy_of_a_closed_contract() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let copy = send(&kit, &kit.owner(), &contract).await.data.attachment;
        close_all(&kit);
        let remover =
            RemoveServiceAttachmentUseCase::new(kit.repositories.clone(), kit.storage.clone());
        let request = || RemoveServiceAttachmentRequest {
            contract_id: contract.id(),
            attachment_id: copy.id(),
        };
        let editor = kit.member(&["service_contract:update", "service_contract:delete"]);
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

        let by_editor = remover.handle(&editor, request()).await;
        let by_assistant = remover.handle(&assistant, request()).await;
        let kept = kit.storage.keys();
        remover.handle(&kit.owner(), request()).await.unwrap();

        assert_eq!(code_of(by_editor), "forbidden:owner");
        assert_eq!(code_of(by_assistant), "forbidden:owner");
        assert_eq!(kept, [copy.key()]);
        assert!(kit.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_closed_contract_with_a_copy_is_removed_only_by_the_owner() {
        let kit = Kit::new();
        let signed = registered(&kit).await;
        let unsigned = registered(&kit).await;
        let copy = send(&kit, &kit.owner(), &signed).await.data.attachment;
        close_all(&kit);
        let remover =
            RemoveServiceContractUseCase::new(kit.repositories.clone(), kit.storage.clone());
        let member = kit.member(&["service_contract:delete"]);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["service_contract:delete".to_string()].into(),
        );

        let by_member = remover
            .handle(&member, RemoveServiceContractRequest { id: signed.id() })
            .await;
        let by_key = remover
            .handle(&key, RemoveServiceContractRequest { id: signed.id() })
            .await;
        let kept = kit.storage.keys();
        let without_copy = remover
            .handle(&member, RemoveServiceContractRequest { id: unsigned.id() })
            .await;
        let by_owner = remover
            .handle(
                &kit.owner(),
                RemoveServiceContractRequest { id: signed.id() },
            )
            .await;

        assert_eq!(code_of(by_member), "forbidden:owner");
        assert_eq!(code_of(by_key), "forbidden:owner");
        assert_eq!(kept, [copy.key()]);
        assert_eq!(code_of(without_copy), "ok");
        assert_eq!(code_of(by_owner), "ok");
        assert!(kit.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn sending_needs_service_contract_update_and_reading_needs_read() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        assert_eq!(
            code_of(
                sender(&kit)
                    .authorize(
                        &kit.member(&["contract:update", "service_contract:read"]),
                        contract.id()
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
        assert_eq!(
            code_of(
                GetServiceAttachmentFileUseCase::new(kit.repositories.clone(), kit.storage.clone())
                    .handle(
                        &kit.member(&["contract:read"]),
                        GetServiceAttachmentFileRequest {
                            contract_id: contract.id(),
                            attachment_id: Uuid::now_v7(),
                            preview: false,
                        }
                    )
                    .await
            ),
            "forbidden:service_contract:read"
        );
    }
}
