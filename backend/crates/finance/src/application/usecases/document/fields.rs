//! `PATCH /documents/{id}`: the typed fields and the description, under `version` (Decision 4,
//! "Field edit").
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::create::{restricted_note, saved_error};
use super::replace::partners_of_view;
use super::{
    DocumentAnswer, Documents, answers, audited, document_json, require_manage, require_payroll,
    seen_view, visibility,
};
use crate::application::repositories::traits::document_repository::Saved;
use crate::application::usecases::conflict;
use crate::application::usecases::refund_proof;
use crate::enterprise::entities::document::{FieldInput, Satellite, description};
use crate::enterprise::value_objects::calendar::today;

pub struct UpdateDocumentRequest {
    pub id: Uuid,
    pub fields: FieldInput,
    /// `Some(None)` clears it.
    pub description: Option<Option<String>>,
    pub version: Option<i64>,
}

pub struct UpdateDocumentUseCase {
    documents: Documents,
}

fn key_in_use() -> UseCaseError {
    conflict(
        "access_key_in_use",
        "Esta chave já está em outra nota anexada; vincule aquela nota a esta conta.",
    )
}

impl UpdateDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDocumentRequest,
    ) -> Result<DocumentAnswer, UseCaseError> {
        require_manage(actor)?;
        let company_id = actor.company_id();
        let view = seen_view(&self.documents, actor, request.id).await?;
        refund_proof::refuse_kept(&view, None)?;
        let targets: Vec<_> = view.visible_links().map(|link| link.link.target).collect();
        let infos = self
            .documents
            .repositories
            .documents
            .targets(company_id, &targets)
            .await?;
        let payroll = view.restricted || infos.iter().any(|target| target.payroll);
        if payroll {
            require_payroll(actor)?;
        }
        if let Some(expected) = request.version
            && expected != view.document.version()
        {
            return Err(saved_error(&Saved::VersionChanged));
        }
        let doc_type = view.document.doc_type();
        let satellite = if request.fields.is_empty() {
            view.satellite.clone()
        } else {
            let mut satellite =
                Satellite::typed(doc_type, &request.fields, view.satellite.as_ref(), today())?;
            if let (Some(fields), Some(base)) = (
                satellite.as_mut().and_then(Satellite::invoice_mut),
                view.satellite.as_ref().and_then(Satellite::invoice),
            ) && fields.access_key == base.access_key
            {
                fields.fiscal_invoice_id = base.fiscal_invoice_id;
            }
            satellite
        };
        let mut document = view.document.clone();
        if let Some(text) = &request.description {
            document.set_description(description(doc_type, text.as_deref())?);
        }
        if satellite == view.satellite && document.description() == view.document.description() {
            return self.answer(actor, request.id).await;
        }
        let new_key = satellite
            .as_ref()
            .and_then(Satellite::access_key)
            .filter(|key| Some(*key) != view.satellite.as_ref().and_then(Satellite::access_key));
        if let Some(key) = new_key
            && let Some(holder) = self
                .documents
                .repositories
                .documents
                .by_access_key(company_id, key.as_str())
                .await?
            && holder.document_id != view.document.id()
        {
            return Err(if holder.restricted && !visibility(actor).payroll {
                restricted_note()
            } else {
                key_in_use()
            });
        }
        let document = document.touched();
        let partners = partners_of_view(&self.documents, actor, &view).await?;
        let action = audited(
            ActionPerformed::new(actor, "finance.document.update", "document", document.id())
                .before(document_json(
                    &view.document,
                    view.satellite.as_ref(),
                    &view.current,
                ))
                .after(document_json(&document, satellite.as_ref(), &view.current)),
            &[],
            &partners,
            payroll,
        );
        match self
            .documents
            .repositories
            .documents
            .update(
                &document,
                view.document.version(),
                satellite.as_ref(),
                action,
            )
            .await?
        {
            Saved::Created => self.answer(actor, request.id).await,
            Saved::KeyTaken => Err(key_in_use()),
            other => Err(saved_error(&other)),
        }
    }

    async fn answer(&self, actor: &Actor, id: Uuid) -> Result<DocumentAnswer, UseCaseError> {
        let views = self
            .documents
            .repositories
            .documents
            .views(actor.company_id(), &[id])
            .await?;
        answers(&self.documents, actor, views, true)
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))
    }
}
