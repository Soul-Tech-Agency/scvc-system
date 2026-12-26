use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, PathMessage, UseCaseError};
use uuid::Uuid;

use super::IssueSources;
use crate::application::ports::clock::Clock;
use crate::application::ports::company_logo_source::ImageFile;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::usecases::image::draw::LoadedImages;
use crate::application::usecases::template::{ISSUE, check_preview_size, guard, pages_error};
use crate::enterprise::format::brasilia_date;
use crate::enterprise::services::document_snapshot::missing_labels;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::layout_revision::LayoutRevision;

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
    pub page_starts: Vec<Option<String>>,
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
        let LoadedImages {
            pages: images,
            turn,
        } = self
            .sources
            .images
            .for_version(
                actor.company_id(),
                &prepared.version.definition,
                ImageFile::Preview,
            )
            .await?;
        let limits = LayoutRevision::of(&prepared.version.definition).limits();
        let bounded = build_document_tree(
            &prepared.version.definition,
            RenderValues::Resolved(&values),
        )
        .map(|tree| tree.with_images(images));
        let cut = bounded.cut_reason().is_some();
        let pages = self
            .pages
            .preview(actor.company_id(), bounded.tree(), turn)
            .await
            .map_err(|failure| pages_error(actor.company_id(), failure))?;
        check_preview_size(bounded.tree(), &pages.pages)?;
        Ok(PreviewIssueResponse {
            data: DocumentIssuePreview {
                template_version: prepared.version.number,
                pages: pages.pages,
                page_count: (!cut).then_some(pages.page_count),
                too_long: cut || pages.page_count > limits.pages as usize,
                record_label: values.record.as_ref().map(|record| record.label.clone()),
                missing: missing_labels(&prepared.version.definition, &values.variables),
                invalid: prepared.free.required_missing.clone(),
                page_starts: pages.page_starts,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::fakes::clock::FakeClock;
    use crate::application::ports::fakes::document_pages::FakeDocumentPages;
    use crate::application::usecases::issue::testing::*;
    use crate::application::usecases::template::testing::{company, other_company};
    use crate::enterprise::services::fixtures::{ac_72, contract_004};

    #[tokio::test]
    async fn draws_the_images_of_the_company_and_refuses_another_companys() {
        for (owner, drawn) in [(company(), 2), (other_company(), 0)] {
            let world = World::new();
            let id = world.designed_template(owner).await;
            let pages = Arc::new(FakeDocumentPages::with_pages(1));
            let clock = Arc::new(FakeClock::at(noon()));
            let answer = PreviewIssueUseCase::new(world.sources(), pages.clone(), clock)
                .handle(
                    &issuing(&["contract:read", "partner:read"]),
                    PreviewIssueRequest {
                        template_id: id,
                        template_version: 1,
                        record_id: Some(contract_004().id),
                        free_values: json!({}),
                    },
                )
                .await;
            assert_eq!(answer.is_ok(), drawn > 0);
            assert_eq!(pages.files(), drawn);
        }
    }

    #[tokio::test]
    async fn lists_the_blanks_and_the_empty_required_fields_without_refusing() {
        let world = World::new();
        let id = world.template("Ficha", ac_72(), false);
        let usecase = PreviewIssueUseCase::new(
            world.sources(),
            Arc::new(FakeDocumentPages::with_pages(1)),
            Arc::new(FakeClock::at(noon())),
        );
        let preview = usecase
            .handle(
                &issuing(&["partner:read"]),
                PreviewIssueRequest {
                    template_id: id,
                    template_version: 1,
                    record_id: Some(Uuid::from_u128(0x3A)),
                    free_values: json!({ "f_qtdsacas": "350.5" }),
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(preview.missing, ["Produtor › Telefone"]);
        assert_eq!(preview.record_label.as_deref(), Some("Maria Souza"));
        assert_eq!(preview.invalid.len(), 1);
        assert_eq!(preview.invalid[0].message, "Preencha Produto.");
        assert_eq!((preview.page_count, preview.too_long), (Some(1), false));
        assert_eq!(world.issued.forms().len(), 0);
    }

    #[tokio::test]
    async fn without_the_record_permission_nothing_is_read() {
        let world = World::new();
        let id = world.template("Ficha", ac_72(), false);
        let usecase = PreviewIssueUseCase::new(
            world.sources(),
            Arc::new(FakeDocumentPages::with_pages(1)),
            Arc::new(FakeClock::at(noon())),
        );
        let error = usecase
            .handle(
                &issuing(&[]),
                PreviewIssueRequest {
                    template_id: id,
                    template_version: 1,
                    record_id: Some(Uuid::from_u128(0x3A)),
                    free_values: json!({}),
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            UseCaseError::ForbiddenBecause {
                permission: "partner:read",
                ..
            }
        ));
        assert_eq!(world.prints.record_reads(), 0);
    }

    #[tokio::test]
    async fn a_version_whose_stored_revision_is_not_its_format_s_is_an_internal_error() {
        let world = World::new();
        let id = world.template("Ficha", ac_72().into_designed(), false);
        let pages = Arc::new(FakeDocumentPages::with_pages(1));
        let usecase = PreviewIssueUseCase::new(
            world.sources(),
            pages.clone(),
            Arc::new(FakeClock::at(noon())),
        );
        let error = usecase
            .handle(
                &issuing(&["partner:read"]),
                PreviewIssueRequest {
                    template_id: id,
                    template_version: 1,
                    record_id: Some(Uuid::from_u128(0x3A)),
                    free_values: json!({}),
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(error, UseCaseError::Repository(_)));
        assert!(pages.rendered().is_empty());
    }
}
