use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, PathMessage, UseCaseError};
use uuid::Uuid;

use super::IssueSources;
use crate::application::ports::clock::Clock;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::usecases::template::{ISSUE, guard, pages_error};
use crate::enterprise::format::brasilia_date;
use crate::enterprise::services::document_snapshot::missing_labels;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_render_tree};
use crate::enterprise::value_objects::template_limits::TemplateLimits;

pub struct PreviewIssueRequest {
    pub template_id: Uuid,
    pub template_version: i32,
    pub record_id: Option<Uuid>,
    pub free_values: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentIssuePreview {
    pub template_version: i32,
    pub pages: Vec<String>,
    pub page_count: Option<usize>,
    pub too_long: bool,
    pub record_label: Option<String>,
    pub missing: Vec<String>,
    pub invalid: Vec<PathMessage>,
}

#[derive(Debug)]
pub struct PreviewIssueResponse {
    pub data: DocumentIssuePreview,
}

pub struct PreviewIssueUseCase {
    sources: IssueSources,
    pages: Arc<dyn DocumentPages>,
    clock: Arc<dyn Clock>,
}

impl PreviewIssueUseCase {
    pub fn new(
        sources: IssueSources,
        pages: Arc<dyn DocumentPages>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            sources,
            pages,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewIssueRequest,
    ) -> Result<PreviewIssueResponse, UseCaseError> {
        guard(actor)?;
        actor.require(ISSUE)?;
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
        let values = prepared.values(
            brasilia_date(self.clock.now()),
            None,
            self.sources.fonts.as_ref(),
        )?;
        let limits = TemplateLimits::CURRENT.document;
        let bounded = build_render_tree(
            &prepared.version.definition,
            RenderValues::Resolved(&values),
            &limits,
        );
        let cut = bounded.cut_reason().is_some();
        let pages = self
            .pages
            .preview(actor.company_id(), bounded.tree())
            .await
            .map_err(|failure| pages_error(actor.company_id(), failure))?;
        Ok(PreviewIssueResponse {
            data: DocumentIssuePreview {
                template_version: prepared.version.number,
                pages: pages.pages,
                page_count: (!cut).then_some(pages.page_count),
                too_long: cut || pages.page_count > limits.pages as usize,
                record_label: values.record.as_ref().map(|record| record.label.clone()),
                missing: missing_labels(&prepared.version.definition, &values.variables),
                invalid: prepared.free.required_missing.clone(),
            },
        })
    }
}
