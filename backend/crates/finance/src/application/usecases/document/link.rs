//! `POST /documents/{id}/links` ("Ligar a mais contas") and
//! `DELETE /documents/{id}/links/{link_id}` (user Q-3), Decision 4.
use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::create::{CreateOutcome, checked_targets, saved_error};
use super::replace::partners_of_view;
use super::{
    DocumentAnswer, Documents, acting_user, answers, audited, delete_version_objects,
    duplicate_report, link_action, require_manage, require_payroll, seen_view, visibility,
};
use shared_kernel::storage::FileStorage;

use crate::application::repositories::traits::document_repository::{
    DocumentRepository, DuplicateMatch, DuplicateReason, Saved,
};
use crate::application::usecases::refund_proof;
use crate::enterprise::entities::document::{Document, DocumentLink, DocumentVersion, LinkTarget};

pub struct LinkDocumentUseCase {
    documents: Documents,
}

impl LinkDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    /// Links, but warns first, as the upload does, when it would make one proof of a refund prove
    /// one more payment.
    pub async fn handle_unless_repeated(
        &self,
        actor: &Actor,
        document_id: Uuid,
        targets: Vec<LinkTarget>,
        confirmed: bool,
    ) -> Result<CreateOutcome, UseCaseError> {
        if !confirmed {
            require_manage(actor)?;
            let view = seen_view(&self.documents, actor, document_id).await?;
            let one_more = targets
                .iter()
                .any(|target| !view.visible_links().any(|link| link.link.target == *target));
            if view.document.is_refund() && one_more {
                let same = DuplicateMatch {
                    document_id,
                    reason: DuplicateReason::SameFile,
                };
                let (duplicates, restricted_count) = duplicate_report(
                    &self.documents,
                    actor.company_id(),
                    visibility(actor),
                    &[same],
                )
                .await?;
                return Ok(CreateOutcome::PossibleDuplicate {
                    duplicates,
                    restricted_count,
                });
            }
        }
        let answer = self.handle(actor, document_id, targets).await?;
        Ok(CreateOutcome::Saved {
            answer: Box::new(answer),
            created: false,
            linked_existing: false,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        document_id: Uuid,
        targets: Vec<LinkTarget>,
    ) -> Result<DocumentAnswer, UseCaseError> {
        let user_id = acting_user(actor)?;
        require_manage(actor)?;
        let view = seen_view(&self.documents, actor, document_id).await?;
        if view.restricted {
            require_payroll(actor)?;
        }
        let infos = checked_targets(
            &self.documents,
            actor,
            view.document.doc_type(),
            &targets,
            view.document.is_refund(),
        )
        .await?;
        let links: Vec<DocumentLink> = targets
            .iter()
            .filter(|target| {
                !view
                    .visible_links()
                    .any(|link| link.link.target == **target)
            })
            .map(|target| DocumentLink::new(&view.document, *target, user_id))
            .collect();
        if !links.is_empty() {
            let payroll = view.restricted || infos.iter().any(|target| target.payroll);
            let partners = super::partners_of(&infos);
            let actions = links
                .iter()
                .map(|link| link_action(actor, link, &partners, payroll, false))
                .collect();
            match self
                .documents
                .repositories
                .documents
                .link(actor.company_id(), document_id, &links, actions)
                .await?
            {
                Saved::Created => {}
                other => return Err(saved_error(&other)),
            }
        }
        let views = self
            .documents
            .repositories
            .documents
            .views(actor.company_id(), &[document_id])
            .await?;
        answers(&self.documents, actor, views, true)
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnlinkOutcome {
    /// Other visible links remain.
    Kept,
    /// The last visible link went: the document enters legal retention.
    Retained,
    /// The last visible link of an `outro` went: purged right away.
    Purged,
}

impl UnlinkOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Retained => "retained",
            Self::Purged => "purged",
        }
    }
}

pub struct UnlinkResponse {
    pub last_link: bool,
    pub outcome: UnlinkOutcome,
}

/// `finance.document.purge` (Decision 7): no `after` satellite.
pub fn purge_action(
    actor: &Actor,
    document: &Document,
    versions: &[DocumentVersion],
    payroll: bool,
) -> ActionPerformed {
    ActionPerformed::new(actor, "finance.document.purge", "document", document.id())
        .after(serde_json::json!({
            "id": document.id(),
            "type": document.doc_type().as_str(),
            "versions": versions.iter().map(|version| serde_json::json!({
                "id": version.id,
                "number": version.number,
                "sha256": version.sha256,
            })).collect::<Vec<_>>(),
        }))
        .read_permission(if payroll {
            shared_kernel::value_objects::PAYROLL_READ
        } else {
            "title:read"
        })
}

/// After the purge committed: deletes the objects, and stamps the versions whose objects all
/// went (a failure stays for the job's retry pass, H2).
pub async fn delete_purged_objects(
    repository: &dyn DocumentRepository,
    file_storage: &dyn FileStorage,
    versions: &[DocumentVersion],
) {
    let mut deleted = Vec::new();
    for version in versions {
        if delete_version_objects(file_storage, version).await {
            deleted.push(version.id);
        }
    }
    if !deleted.is_empty() && repository.objects_deleted(&deleted).await.is_err() {
        tracing::warn!("could not stamp the deleted objects of purged document versions");
    }
}

pub struct UnlinkDocumentUseCase {
    documents: Documents,
}

impl UnlinkDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        document_id: Uuid,
        link_id: Uuid,
    ) -> Result<UnlinkResponse, UseCaseError> {
        let user_id = acting_user(actor)?;
        require_manage(actor)?;
        let view = seen_view(&self.documents, actor, document_id).await?;
        let seen = super::visibility(actor);
        let link = view
            .visible_links()
            .filter(|link| super::link_seen(seen, link.link.target))
            .find(|link| link.link.id == link_id)
            .cloned()
            .ok_or(UseCaseError::NotFound("document_link"))?;
        refund_proof::refuse_kept(&view, Some(link_id))?;
        let infos = self
            .documents
            .repositories
            .documents
            .targets(actor.company_id(), &[link.link.target])
            .await?;
        let payroll = view.restricted || infos.iter().any(|target| target.payroll);
        if payroll {
            require_payroll(actor)?;
        }
        let partners = partners_of_view(&self.documents, actor, &view).await?;
        let now = Utc::now();
        let mut unlinked = link.link.clone();
        unlinked.unlinked_by = Some(user_id);
        unlinked.unlinked_at = Some(now);
        let action = link_action(actor, &unlinked, &partners, payroll, true);
        let purge = |document: &Document, versions: &[DocumentVersion], restricted: bool| {
            audited(
                purge_action(actor, document, versions, payroll || restricted),
                &[],
                &partners,
                payroll || restricted,
            )
        };
        let result = self
            .documents
            .repositories
            .documents
            .unlink(
                actor.company_id(),
                document_id,
                link_id,
                user_id,
                now,
                action,
                &purge,
            )
            .await?
            .ok_or(UseCaseError::NotFound("document_link"))?;
        let outcome = if !result.last_link {
            UnlinkOutcome::Kept
        } else if result.purged_versions.is_empty() {
            UnlinkOutcome::Retained
        } else {
            delete_purged_objects(
                &*self.documents.repositories.documents,
                &*self.documents.file_storage,
                &result.purged_versions,
            )
            .await;
            UnlinkOutcome::Purged
        };
        Ok(UnlinkResponse {
            last_link: result.last_link,
            outcome,
        })
    }
}
