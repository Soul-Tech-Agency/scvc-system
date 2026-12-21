use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    IssueSources, document_too_long, fix_fields, not_found_template, template_archived,
    version_changed,
};
use crate::application::definition::values_json::document_values_json;
use crate::application::ports::clock::Clock;
use crate::application::ports::document_issuer::{DocumentIssuer, IssuedPages};
use crate::application::ports::pdf_store::{PdfStore, pdf_key};
use crate::application::repositories::issued_form_repository::{
    IssuedForm, IssuedFormRepository, REQUEST_REPEATED,
};
use crate::application::usecases::template::{ISSUE, guard, pages_error, render_busy};
use crate::enterprise::format::{brasilia_date, document_number};
use crate::enterprise::services::document_snapshot::search_text;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_render_tree};
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::enterprise::value_objects::template_limits::TemplateLimits;

const STORAGE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct IssueDocumentRequest {
    pub request_id: Uuid,
    pub template_id: Uuid,
    pub template_version: i32,
    pub record_id: Option<Uuid>,
    pub free_values: Value,
}

#[derive(Debug)]
pub struct IssueDocumentResponse {
    pub data: IssuedForm,
    pub replayed: bool,
}

pub struct IssueDocumentUseCase {
    sources: IssueSources,
    issued_forms: Arc<dyn IssuedFormRepository>,
    issuer: Arc<dyn DocumentIssuer>,
    pdfs: Arc<dyn PdfStore>,
    clock: Arc<dyn Clock>,
}

impl IssueDocumentUseCase {
    pub fn new(
        sources: IssueSources,
        issued_forms: Arc<dyn IssuedFormRepository>,
        issuer: Arc<dyn DocumentIssuer>,
        pdfs: Arc<dyn PdfStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            sources,
            issued_forms,
            issuer,
            pdfs,
            clock,
        }
    }

    async fn replay(&self, actor: &Actor, request_id: Uuid) -> Result<Option<IssueDocumentResponse>, UseCaseError> {
        Ok(self
            .issued_forms
            .find_by_request(actor.company_id(), request_id)
            .await?
            .map(|form| IssueDocumentResponse {
                data: form,
                replayed: true,
            }))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: IssueDocumentRequest,
    ) -> Result<IssueDocumentResponse, UseCaseError> {
        guard(actor)?;
        actor.require(ISSUE)?;
        if let Some(replayed) = self.replay(actor, request.request_id).await? {
            return Ok(replayed);
        }
        let prepared = self
            .sources
            .prepare(
                actor,
                request.template_id,
                request.template_version,
                request.record_id,
                &request.free_values,
            )
            .await?;
        if !prepared.free.required_missing.is_empty() {
            return Err(fix_fields(prepared.free.required_missing.clone()));
        }
        let limits = TemplateLimits::CURRENT.document;
        let fonts = self.sources.fonts.as_ref();
        let checked = prepared.values(brasilia_date(self.clock.now()), None, fonts)?;
        build_render_tree(&prepared.version.definition, RenderValues::Resolved(&checked), &limits)
            .into_whole()
            .map_err(|_| document_too_long(None))?;

        let company_id = actor.company_id();
        let permit = self
            .issuer
            .permit(company_id)
            .await
            .map_err(|failure| pages_error(company_id, failure))?;
        let mut session = self
            .issued_forms
            .begin_issue(company_id, request.template_id)
            .await?;
        let locked = session.lock_template().await?.ok_or_else(not_found_template)?;
        if locked.archived {
            return Err(template_archived());
        }
        if locked.newest_published != Some(request.template_version) {
            return Err(version_changed());
        }
        let number = session.next_number().await?;
        let issued_at = self.clock.now();
        let values = prepared.values(brasilia_date(issued_at), Some(number), fonts)?;
        let tree =
            build_render_tree(&prepared.version.definition, RenderValues::Resolved(&values), &limits)
                .into_whole()
                .map_err(|_| document_too_long(None))?;
        let id = Uuid::now_v7();
        let number_text = document_number(Some(number));
        let rendered = self
            .issuer
            .render(permit, &tree, &number_text, id, issued_at)
            .await
            .map_err(|failure| pages_error(company_id, failure))?;
        let (pdf, page_count) = match rendered {
            IssuedPages::Pdf { pdf, page_count } => (pdf, page_count),
            IssuedPages::TooLong { page_count } => return Err(document_too_long(Some(page_count))),
        };
        let file_id = Uuid::now_v7();
        let stored = match tokio::time::timeout(
            STORAGE_TIMEOUT,
            self.pdfs.put(&pdf_key(company_id, file_id), pdf),
        )
        .await
        {
            Ok(Ok(stored)) => stored,
            _ => {
                tracing::warn!(%company_id, template_id = %request.template_id, "issued document not stored");
                return Err(render_busy());
            }
        };
        let data_source = prepared.version.definition.data_source;
        let form = IssuedForm {
            id,
            company_id,
            template_id: request.template_id,
            template_version: request.template_version,
            kind: TemplateKind::Document,
            data_source: Some(data_source),
            record_id: request.record_id,
            number,
            template_name: locked.name,
            field_values: document_values_json(&values),
            search_text: search_text(&prepared.record, &values),
            file_id,
            file_sha256: stored.sha256,
            file_size: stored.size,
            page_count: i32::try_from(page_count).unwrap_or(i32::MAX),
            request_id: request.request_id,
            issued_by: actor.caller().require_user()?,
            issued_at,
        };
        let action = ActionPerformed::new(actor, "printable_forms.form.issue", "issued_form", id)
            .after(json!({
                "template_id": form.template_id,
                "template_version": form.template_version,
                "template_name": form.template_name,
                "number": form.number,
                "data_source": data_source.as_str(),
                "record_id": form.record_id,
            }))
            .personal_fields(["/template_name"])
            .subject_ids(prepared.subject_ids());
        match session.insert(&form, &action).await {
            Ok(()) => Ok(IssueDocumentResponse {
                data: form,
                replayed: false,
            }),
            Err(RepositoryError::Conflict(what)) if what == REQUEST_REPEATED => self
                .replay(actor, request.request_id)
                .await?
                .ok_or_else(not_found_template),
            Err(error) => Err(error.into()),
        }
    }
}
