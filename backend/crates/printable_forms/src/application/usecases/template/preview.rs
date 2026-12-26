use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, PathMessage, UseCaseError};

use super::{not_found, pages_error, require_manage};
use crate::application::definition::check::{
    DefinitionRoute, builder_preview_warnings, check_any_level_one,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::ports::font_coverage::FontCoverage;
use crate::enterprise::services::document_validation::{narrow_columns, tight_columns};
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::render_tree::CutReason;

pub struct PreviewDocumentRequest {
    pub definition: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBuilderPreview {
    pub pages: Vec<String>,
    pub page_count: Option<usize>,
    pub too_long: bool,
    pub details: Vec<PathMessage>,
    pub warnings: Vec<PathMessage>,
    pub page_starts: Vec<Option<String>>,
}

#[derive(Debug)]
pub struct PreviewDocumentResponse {
    pub data: DocumentBuilderPreview,
}

pub struct PreviewDocumentUseCase {
    company_directory: Arc<dyn CompanyDirectory>,
    font_coverage: Arc<dyn FontCoverage>,
    document_pages: Arc<dyn DocumentPages>,
}

impl PreviewDocumentUseCase {
    pub fn new(
        company_directory: Arc<dyn CompanyDirectory>,
        font_coverage: Arc<dyn FontCoverage>,
        document_pages: Arc<dyn DocumentPages>,
    ) -> Self {
        Self {
            company_directory,
            font_coverage,
            document_pages,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewDocumentRequest,
    ) -> Result<PreviewDocumentResponse, UseCaseError> {
        require_manage(actor)?;
        let company_kind = self
            .company_directory
            .kind(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        let definition = check_any_level_one(
            &request.definition,
            company_kind,
            DefinitionRoute::BuilderPreview,
            self.font_coverage.as_ref(),
            &HashMap::new(),
        )?;
        let limits = LayoutRevision::of(&definition).limits();
        let bounded = build_document_tree(&definition, RenderValues::Bracketed);
        let cut = bounded
            .cut_reason()
            .is_some_and(|reason| reason != CutReason::NotDrawnYet);
        let pages = self
            .document_pages
            .preview(actor.company_id(), bounded.tree())
            .await
            .map_err(|failure| pages_error(actor.company_id(), failure))?;
        let page_count = (!cut).then_some(pages.page_count);
        let mut details = builder_preview_warnings(&definition);
        details.extend(narrow_columns(&definition, &pages.narrow_columns));
        let mut tight = pages.tight_columns;
        tight.retain(|path| !pages.narrow_columns.contains(path));
        Ok(PreviewDocumentResponse {
            data: DocumentBuilderPreview {
                pages: pages.pages,
                page_count,
                too_long: cut || pages.page_count > limits.pages as usize,
                details,
                warnings: tight_columns(&definition, &tight),
                page_starts: pages.page_starts,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::definition::json::document_definition_json;
    use crate::application::ports::document_pages::PagesFailure;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::document_pages::FakeDocumentPages;
    use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::document_validation::{
        COMPANY_LOGO_UNAVAILABLE, FREE_FIELD_REMOVED,
    };
    use crate::enterprise::services::fixtures::{ac_71, ac_72, paragraph, t, with_company_logo};
    use crate::enterprise::value_objects::document_definition::{
        BodyBlock, DataSource, DocumentDefinition,
    };
    use crate::enterprise::value_objects::render_tree::{RenderBlock, Run};

    fn usecase(
        pages: FakeDocumentPages,
        kind: CompanyKind,
    ) -> (PreviewDocumentUseCase, Arc<FakeDocumentPages>) {
        let pages = Arc::new(pages);
        (
            PreviewDocumentUseCase::new(
                Arc::new(FakeCompanyDirectory::default().with(company(), kind)),
                Arc::new(FakeFontCoverage::default()),
                pages.clone(),
            ),
            pages,
        )
    }

    fn request(definition: &DocumentDefinition) -> PreviewDocumentRequest {
        PreviewDocumentRequest {
            definition: document_definition_json(definition),
        }
    }

    fn data(result: Result<PreviewDocumentResponse, UseCaseError>) -> DocumentBuilderPreview {
        match result {
            Ok(response) => response.data,
            Err(error) => panic!("{error:?}"),
        }
    }

    #[tokio::test]
    async fn renders_chips_as_bracketed_names_and_reads_no_record() {
        let (usecase, pages) = usecase(FakeDocumentPages::with_pages(2), CompanyKind::Farm);
        let preview = data(usecase.handle(&manager(), request(&ac_72())).await);
        assert_eq!(
            (preview.page_count, preview.too_long, preview.pages.len()),
            (Some(2), false, 2)
        );
        assert!(preview.details.is_empty());
        let rendered = pages.rendered();
        let RenderBlock::Paragraph { runs, .. } = &rendered[0].blocks()[1] else {
            panic!("paragraph");
        };
        assert!(
            matches!(&runs[1], Run::Text { text, highlight: true, .. } if text == "[Produtor › Nome]")
        );
    }

    #[tokio::test]
    async fn warns_of_incomplete_items_without_refusing() {
        let mut definition = ac_72();
        definition.free_fields.clear();
        let (usecase, _) = usecase(FakeDocumentPages::with_pages(1), CompanyKind::Farm);
        let preview = data(usecase.handle(&manager(), request(&definition)).await);
        assert!(
            preview
                .details
                .iter()
                .all(|detail| detail.message == FREE_FIELD_REMOVED)
        );
        assert!(!preview.details.is_empty());
    }

    #[tokio::test]
    async fn a_narrow_column_is_a_detail_and_a_tight_one_only_a_warning() {
        let definition = ac_72().into_designed();
        let paths: Vec<String> = definition
            .chips()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let (narrow, tight) = (paths[0].as_str(), paths[1].as_str());
        let pages = FakeDocumentPages::with_columns(&[narrow], &[narrow, tight]);
        let (usecase, _) = usecase(pages, CompanyKind::Farm);
        let preview = data(usecase.handle(&manager(), request(&definition)).await);
        let found = |messages: &[PathMessage]| -> Vec<String> {
            messages
                .iter()
                .map(|message| message.path.clone())
                .collect()
        };
        assert_eq!(found(&preview.details), [narrow]);
        assert_eq!(found(&preview.warnings), [tight]);
        assert_eq!(preview.page_starts, [None]);
    }

    #[tokio::test]
    async fn the_company_logo_is_a_detail_and_not_a_long_document() {
        let (usecase, _) = usecase(FakeDocumentPages::with_pages(2), CompanyKind::Farm);
        let preview = data(
            usecase
                .handle(&manager(), request(&with_company_logo()))
                .await,
        );
        assert_eq!((preview.page_count, preview.too_long), (Some(2), false));
        assert_eq!(
            preview.details,
            [PathMessage::new("header.logo", COMPANY_LOGO_UNAVAILABLE)]
        );
    }

    #[tokio::test]
    async fn more_than_ten_pages_is_too_long_with_its_count() {
        let (usecase, _) = usecase(FakeDocumentPages::with_pages(12), CompanyKind::Farm);
        let preview = data(usecase.handle(&manager(), request(&ac_72())).await);
        assert_eq!(
            (preview.page_count, preview.too_long, preview.pages.len()),
            (Some(12), true, 10)
        );
    }

    #[tokio::test]
    async fn ten_page_breaks_compile_only_the_first_ten_pages_with_an_unknown_count() {
        let mut body = vec![paragraph(vec![t("a")])];
        body.extend((0..10).map(|_| BodyBlock::PageBreak));
        let definition = DocumentDefinition {
            body,
            ..DocumentDefinition::empty()
        };
        let (usecase, pages) = usecase(FakeDocumentPages::with_pages(10), CompanyKind::Farm);
        let preview = data(usecase.handle(&manager(), request(&definition)).await);
        assert_eq!((preview.page_count, preview.too_long), (None, true));
        assert_eq!(pages.rendered()[0].blocks().len(), 10);
    }

    #[tokio::test]
    async fn a_busy_engine_is_render_busy() {
        let (usecase, _) = usecase(
            FakeDocumentPages::failing(PagesFailure::Busy),
            CompanyKind::Farm,
        );
        assert!(matches!(
            usecase.handle(&manager(), request(&ac_72())).await,
            Err(UseCaseError::Detailed(detailed)) if detailed.code == "render_busy"
        ));
    }

    #[tokio::test]
    async fn a_purchase_contract_on_a_farm_is_not_found() {
        let (usecase, pages) = usecase(FakeDocumentPages::with_pages(1), CompanyKind::Farm);
        let result = usecase
            .handle(&manager(), request(&ac_71(DataSource::PurchaseContract)))
            .await;
        assert!(matches!(result, Err(UseCaseError::NotFound(_))));
        assert!(pages.rendered().is_empty());
    }

    #[tokio::test]
    async fn needs_manage_and_refuses_assistants() {
        let (usecase, _) = usecase(FakeDocumentPages::with_pages(1), CompanyKind::Farm);
        for actor in [issuer(), reader(), assistant(), integration()] {
            assert!(matches!(
                usecase.handle(&actor, request(&ac_72())).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }
}
