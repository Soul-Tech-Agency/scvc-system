//! `POST /documents/{id}/replace`: a new current version, the previous one kept as a prior
//! version for the owner (AC-28). An XML re-reads the fields.
use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::ByteStream;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::create::saved_error;
use super::upload::{Content, Unsaved, incoming, store, xml_only_as_invoice};
use super::{
    DocumentAnswer, Documents, answers, audited, document_json, idempotency_key_reused,
    read_invoice_xml, replayed_file, request_hash, require_manage, require_payroll, seen_view,
};
use crate::application::repositories::traits::document_repository::{
    DocumentView, Idempotency, IdempotencyCaller, Saved,
};
use crate::application::usecases::refund_proof;
use crate::enterprise::entities::document::{DocumentVersion, Satellite, VersionUpload};
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::document_media::DocumentMedia;
use shared_kernel::storage::OriginalName;

pub struct ReplaceInput {
    pub view: DocumentView,
    pub version: DocumentVersion,
    pub satellite: Option<Satellite>,
    pub idempotency: Option<Idempotency>,
    /// `verified_xml` for the M8 upgrade.
    pub reason: Option<&'static str>,
    /// `None`: the version read with the view.
    pub expected_version: Option<i64>,
}

/// Saves a new current version over a document read before, with its audit record.
pub async fn replace_with(
    documents: &Documents,
    actor: &Actor,
    input: ReplaceInput,
) -> Result<Saved, UseCaseError> {
    let before = &input.view;
    let document = before.document.clone().touched();
    let partners = partners_of_view(documents, actor, before).await?;
    let mut after = document_json(&document, input.satellite.as_ref(), &input.version);
    if let Some(reason) = input.reason {
        after["reason"] = json!(reason);
    }
    let action = audited(
        ActionPerformed::new(actor, "finance.document.replace", "document", document.id())
            .before(document_json(
                &before.document,
                before.satellite.as_ref(),
                &before.current,
            ))
            .after(after),
        &[],
        &partners,
        before.restricted,
    );
    let saved = documents
        .repositories
        .documents
        .replace(
            &document,
            input.expected_version.unwrap_or(before.document.version()),
            &input.version,
            input.satellite.as_ref(),
            input.idempotency.as_ref(),
            vec![action],
        )
        .await?;
    match saved {
        Saved::Created | Saved::Replayed(_) => Ok(saved),
        other => Err(saved_error(&other)),
    }
}

/// The partners of the titles a document is visibly linked to, for `subject_ids`.
pub async fn partners_of_view(
    documents: &Documents,
    actor: &Actor,
    view: &DocumentView,
) -> Result<Vec<Uuid>, UseCaseError> {
    let targets: Vec<_> = view.visible_links().map(|link| link.link.target).collect();
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let infos = documents
        .repositories
        .documents
        .targets(actor.company_id(), &targets)
        .await?;
    Ok(super::partners_of(&infos))
}

fn replace_hash(document_id: Uuid, sha256: &str) -> String {
    request_hash(&json!({
        "replace": document_id,
        "sha256": sha256,
    }))
}

pub struct ReplaceForm {
    pub captured_at: Option<DateTime<Utc>>,
    pub original_name: Option<OriginalName>,
    pub idempotency_key: Uuid,
    pub confirm_unverified_signature: bool,
}

pub struct ReplacePermit {
    view: DocumentView,
    user_id: Uuid,
    caller: IdempotencyCaller,
}

pub struct ReplaceDocumentUseCase {
    documents: Documents,
}

impl ReplaceDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn authorize(
        &self,
        actor: &Actor,
        document_id: Uuid,
    ) -> Result<ReplacePermit, UseCaseError> {
        let user_id = super::acting_user(actor)?;
        let caller = super::idempotency_caller(actor)?;
        require_manage(actor)?;
        let view = seen_view(&self.documents, actor, document_id).await?;
        refund_proof::refuse_kept(&view, None)?;
        let targets: Vec<_> = view.visible_links().map(|link| link.link.target).collect();
        let payroll = view.restricted
            || self
                .documents
                .repositories
                .documents
                .targets(actor.company_id(), &targets)
                .await?
                .iter()
                .any(|target| target.payroll);
        if payroll {
            require_payroll(actor)?;
        }
        Ok(ReplacePermit {
            view,
            user_id,
            caller,
        })
    }

    async fn answer(
        &self,
        actor: &Actor,
        document_id: Uuid,
    ) -> Result<DocumentAnswer, UseCaseError> {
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

    /// As `CreateDocumentUseCase::replay`.
    pub async fn replay(
        &self,
        actor: &Actor,
        permit: &ReplacePermit,
        key: Uuid,
    ) -> Result<Option<DocumentAnswer>, UseCaseError> {
        let Some((stored, sha256)) =
            replayed_file(&self.documents, actor, permit.caller, key).await?
        else {
            return Ok(None);
        };
        if stored.request_hash != replace_hash(permit.view.document.id(), &sha256) {
            return Err(idempotency_key_reused());
        }
        self.answer(actor, stored.document_id).await.map(Some)
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        permit: ReplacePermit,
        form: ReplaceForm,
        body: ByteStream,
    ) -> Result<DocumentAnswer, UseCaseError> {
        let company_id = actor.company_id();
        let view = permit.view;
        let incoming = incoming(body).await?;
        let media = incoming.media;
        let (content, satellite) = if media == DocumentMedia::Xml {
            if view.document.doc_type() != DocType::NotaFiscal {
                return Err(xml_only_as_invoice().into());
            }
            let bytes = incoming.whole().await?;
            let mut satellite =
                read_invoice_xml(&self.documents, &bytes, form.confirm_unverified_signature)
                    .await?;
            let same_key =
                view.satellite.as_ref().and_then(Satellite::access_key) == satellite.access_key();
            if same_key
                && let (Some(fields), Some(old)) = (
                    satellite.invoice_mut(),
                    view.satellite.as_ref().and_then(Satellite::invoice),
                )
            {
                fields.fiscal_invoice_id = old.fiscal_invoice_id;
            }
            (Content::Whole(media, bytes), Some(satellite))
        } else {
            (Content::Stream(incoming), view.satellite.clone())
        };
        let upload = VersionUpload::new(company_id, media);
        let mut unsaved = Unsaved::new(
            self.documents.file_storage.clone(),
            self.documents.repositories.documents.clone(),
            &upload,
        );
        let stored = match store(&*self.documents.file_storage, &upload, content).await {
            Ok(stored) => stored,
            Err(error) => {
                unsaved.discard().await;
                return Err(error);
            }
        };
        let hash = replace_hash(view.document.id(), &stored.sha256);
        let result: Result<(Uuid, bool), UseCaseError> = async {
            if let Some(found) = self
                .documents
                .repositories
                .documents
                .idempotency(company_id, permit.caller, form.idempotency_key)
                .await?
            {
                if found.request_hash != hash {
                    return Err(idempotency_key_reused());
                }
                return Ok((found.document_id, false));
            }
            let version = upload.stored(
                view.document.id(),
                view.current.number + 1,
                stored.size_bytes,
                stored.sha256.clone(),
                permit.user_id,
                form.original_name.clone(),
                form.captured_at,
            )?;
            let idempotency = Idempotency {
                company_id,
                caller: permit.caller,
                key: form.idempotency_key,
                request_hash: hash.clone(),
                document_id: view.document.id(),
                version_id: version.id,
            };
            let document_id = view.document.id();
            match replace_with(
                &self.documents,
                actor,
                ReplaceInput {
                    view: view.clone(),
                    version,
                    satellite,
                    idempotency: Some(idempotency),
                    reason: None,
                    expected_version: None,
                },
            )
            .await?
            {
                Saved::Replayed(found) if found.request_hash != hash => {
                    Err(idempotency_key_reused())
                }
                Saved::Replayed(found) => Ok((found.document_id, false)),
                _ => Ok((document_id, true)),
            }
        }
        .await;
        let document_id = match result {
            Ok((document_id, true)) => {
                unsaved.mark_saved();
                document_id
            }
            Ok((document_id, false)) => {
                unsaved.discard().await;
                document_id
            }
            Err(error) => {
                unsaved.discard_unless_saved().await;
                return Err(error);
            }
        };
        self.answer(actor, document_id).await
    }
}
