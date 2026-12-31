//! Files sent in parts (ADR 0029): the key that binds a staged file to its record, computed the
//! same way by the target route and by its precheck, and the prechecks `app` runs when an upload
//! is opened.
use async_trait::async_trait;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{UploadPrecheck, UploadPurpose, UploadTargetKey, upload_member};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::contract_attachment::send::SendContractAttachmentUseCase;
use super::document::create::checked_targets;
use super::document::replace::ReplaceDocumentUseCase;
use super::document::{Documents, acting_user};
use super::invalid;
use super::partner_contract::attachment::send::SendPartnerAttachmentUseCase;
use super::service_contract::attachment::SendServiceAttachmentUseCase;
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};

fn key_of(purpose: UploadPurpose, target: &Value) -> UploadTargetKey {
    let canonical = json!([purpose.as_str(), target]).to_string();
    UploadTargetKey(Sha256::digest(canonical.as_bytes()).into())
}

/// The key of `POST /documents`: the type and the targets, in any order.
pub fn document_key(doc_type: DocType, links: &[LinkTarget]) -> UploadTargetKey {
    let mut targets: Vec<(&str, Uuid)> = links
        .iter()
        .map(|link| (link.kind().as_str(), link.id()))
        .collect();
    targets.sort_unstable();
    key_of(
        UploadPurpose::FinanceDocument,
        &json!([doc_type.as_str(), targets]),
    )
}

/// The key of a route whose target is the one record in its path.
pub fn record_key(purpose: UploadPurpose, id: Uuid) -> UploadTargetKey {
    key_of(purpose, &json!(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkInput {
    target: String,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentInput {
    #[serde(rename = "type")]
    doc_type: String,
    links: Vec<LinkInput>,
    #[serde(default)]
    refund: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplaceInput {
    document_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContractInput {
    contract_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartnerContractInput {
    partner_contract_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceContractInput {
    service_contract_id: Uuid,
}

fn parsed<T: DeserializeOwned>(target: &Value) -> Result<T, UseCaseError> {
    T::deserialize(target).map_err(|_| {
        invalid(
            "target",
            "Não foi possível enviar o arquivo. Selecione o arquivo de novo.",
        )
    })
}

#[derive(Debug, Clone, Copy)]
pub enum StagedRoute {
    Document,
    DocumentReplace,
    ContractAttachment,
    PartnerContractAttachment,
    ServiceContractAttachment,
}

impl StagedRoute {
    pub const ALL: [Self; 5] = [
        Self::Document,
        Self::DocumentReplace,
        Self::ContractAttachment,
        Self::PartnerContractAttachment,
        Self::ServiceContractAttachment,
    ];

    pub fn purpose(self) -> UploadPurpose {
        match self {
            Self::Document => UploadPurpose::FinanceDocument,
            Self::DocumentReplace => UploadPurpose::FinanceDocumentReplace,
            Self::ContractAttachment => UploadPurpose::FinanceContractAttachment,
            Self::PartnerContractAttachment => UploadPurpose::FinancePartnerContractAttachment,
            Self::ServiceContractAttachment => UploadPurpose::FinanceServiceContractAttachment,
        }
    }
}

/// One route's checks before its body, run when an upload for it is opened. It calls the route's
/// own `authorize`, so both answer the same.
pub struct RoutePrecheck {
    route: StagedRoute,
    documents: Documents,
}

impl RoutePrecheck {
    pub fn new(route: StagedRoute, documents: Documents) -> Self {
        Self { route, documents }
    }

    async fn document(
        &self,
        actor: &Actor,
        input: DocumentInput,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let doc_type: DocType = input.doc_type.parse()?;
        let links = input
            .links
            .into_iter()
            .map(|link| Ok(LinkTarget::new(link.target.parse::<TargetKind>()?, link.id)))
            .collect::<Result<Vec<_>, UseCaseError>>()?;
        acting_user(actor)?;
        checked_targets(&self.documents, actor, doc_type, &links, input.refund).await?;
        Ok(document_key(doc_type, &links))
    }
}

#[async_trait]
impl UploadPrecheck for RoutePrecheck {
    async fn check(
        &self,
        actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        upload_member(actor)?;
        let documents = self.documents.clone();
        let purpose = self.route.purpose();
        let key = match self.route {
            StagedRoute::Document => self.document(actor, parsed(target)?).await?,
            StagedRoute::DocumentReplace => {
                let ReplaceInput { document_id } = parsed(target)?;
                ReplaceDocumentUseCase::new(documents)
                    .authorize(actor, document_id)
                    .await?;
                record_key(purpose, document_id)
            }
            StagedRoute::ContractAttachment => {
                let ContractInput { contract_id } = parsed(target)?;
                SendContractAttachmentUseCase::new(
                    documents.repositories,
                    documents.ports,
                    documents.file_storage,
                )
                .authorize(actor, contract_id)
                .await?;
                record_key(purpose, contract_id)
            }
            StagedRoute::PartnerContractAttachment => {
                let PartnerContractInput {
                    partner_contract_id,
                } = parsed(target)?;
                SendPartnerAttachmentUseCase::new(
                    documents.repositories,
                    documents.ports,
                    documents.file_storage,
                )
                .authorize(actor, partner_contract_id)
                .await?;
                record_key(purpose, partner_contract_id)
            }
            StagedRoute::ServiceContractAttachment => {
                let ServiceContractInput {
                    service_contract_id,
                } = parsed(target)?;
                SendServiceAttachmentUseCase::new(
                    documents.repositories,
                    documents.ports,
                    documents.file_storage,
                )
                .authorize(actor, service_contract_id)
                .await?;
                record_key(purpose, service_contract_id)
            }
        };
        purpose.check_declared_size(size_bytes)?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::contract_attachment;
    use crate::enterprise::value_objects::document_media;

    #[test]
    fn a_document_key_ignores_the_order_of_its_targets_and_nothing_else() {
        let (title, other) = (
            LinkTarget::Title(Uuid::now_v7()),
            LinkTarget::Title(Uuid::now_v7()),
        );
        let key = document_key(DocType::Boleto, &[title, other]);

        assert_eq!(key, document_key(DocType::Boleto, &[other, title]));
        assert_ne!(key, document_key(DocType::Boleto, &[title]));
        assert_ne!(key, document_key(DocType::Outro, &[title, other]));
        assert_ne!(
            document_key(DocType::Boleto, &[title]),
            document_key(DocType::Boleto, &[LinkTarget::Settlement(title.id())])
        );
    }

    #[test]
    fn the_same_id_on_two_routes_gives_two_keys() {
        let id = Uuid::now_v7();
        let keys: std::collections::HashSet<_> = StagedRoute::ALL
            .iter()
            .map(|route| record_key(route.purpose(), id))
            .collect();

        assert_eq!(keys.len(), StagedRoute::ALL.len());
    }

    #[test]
    fn the_purposes_refuse_a_type_with_the_routes_own_text() {
        for route in StagedRoute::ALL {
            let expected = match route {
                StagedRoute::Document | StagedRoute::DocumentReplace => {
                    document_media::REFUSED_TYPE
                }
                _ => contract_attachment::REFUSED_TYPE,
            };
            assert_eq!(route.purpose().refused_message(), expected);
        }
    }
}
