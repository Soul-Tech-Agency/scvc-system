use std::sync::Arc;

use shared_kernel::{Actor, PathMessage, UseCaseError};
use uuid::Uuid;

use super::{
    TemplateDetails, draft_changed, load, not_found, on_draft_conflict, on_read_error, pages_error,
    require_manage, template_action,
};
use crate::application::definition::check::{
    DefinitionRoute, check_any_level_one, invalid_definition, publish_problems,
};
use crate::application::definition::json::document_definition_json;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::repositories::template_repository::{Publication, TemplateRepository};
use crate::application::usecases::image::draw::{DocumentImages, LoadedImages};
use crate::application::usecases::template::save_draft::not_a_document;
use crate::enterprise::services::document_validation::{TOO_MANY_PAGES_ON_PUBLISH, narrow_columns};
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub struct PublishTemplateRequest {
    pub id: Uuid,
    pub row_version: i64,
}

#[derive(Debug)]
pub struct PublishTemplateResponse {
    pub data: TemplateDetails,
}

pub struct PublishTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
    company_directory: Arc<dyn CompanyDirectory>,
    font_coverage: Arc<dyn FontCoverage>,
    document_pages: Arc<dyn DocumentPages>,
    images: DocumentImages,
}

fn add_too_long(details: &mut Vec<PathMessage>) {
    if !details
        .iter()
        .any(|detail| detail.path == "body" && detail.message == TOO_MANY_PAGES_ON_PUBLISH)
    {
        details.push(PathMessage::new("body", TOO_MANY_PAGES_ON_PUBLISH));
    }
}

impl PublishTemplateUseCase {
    pub fn new(
        template_repository: Arc<dyn TemplateRepository>,
        company_directory: Arc<dyn CompanyDirectory>,
        font_coverage: Arc<dyn FontCoverage>,
        document_pages: Arc<dyn DocumentPages>,
        images: DocumentImages,
    ) -> Self {
        Self {
            template_repository,
            company_directory,
            font_coverage,
            document_pages,
            images,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PublishTemplateRequest,
    ) -> Result<PublishTemplateResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        if state.template.kind() != TemplateKind::Document {
            return Err(not_a_document());
        }
        let draft = state.draft.ok_or_else(not_found)?;
        if draft.row_version != request.row_version {
            return Err(draft_changed());
        }
        let company_kind = self
            .company_directory
            .kind(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        let definition = check_any_level_one(
            &document_definition_json(&draft.definition),
            company_kind,
            DefinitionRoute::Publish,
            self.font_coverage.as_ref(),
        )?;
        let LoadedImages {
            pages: images,
            turn,
        } = self
            .images
            .for_template(actor.company_id(), &definition, DefinitionRoute::Publish)
            .await?;
        let published = repository
            .published_definitions(actor.company_id(), request.id)
            .await
            .map_err(on_read_error)?;
        let mut details = publish_problems(&definition, &published);
        let revision = LayoutRevision::of(&definition);
        match build_document_tree(&definition, RenderValues::Bracketed).into_whole() {
            Err(_) => add_too_long(&mut details),
            Ok(tree) => {
                let pages = self
                    .document_pages
                    .preview(actor.company_id(), &tree.with_images(images), turn)
                    .await
                    .map_err(|failure| pages_error(actor.company_id(), failure))?;
                if pages.page_count > revision.limits().pages as usize {
                    add_too_long(&mut details);
                }
                details.extend(narrow_columns(&definition, &pages.narrow_columns));
            }
        }
        if !details.is_empty() {
            return Err(invalid_definition(details, DefinitionRoute::Publish));
        }
        let user = actor.caller().require_user()?;
        let publication = Publication {
            number: draft.number,
            expected_row_version: request.row_version,
            expected_hash: draft.definition_hash,
            layout_revision: revision.number(),
            published_by: user,
            published_at: shared_kernel::now(),
        };
        let action = template_action(actor, "publish", &state.template).after(serde_json::json!({
            "number": draft.number,
            "layout_revision": revision.number(),
            "data_source": definition.data_source.as_str(),
        }));
        repository
            .publish(actor.company_id(), request.id, &publication, &action)
            .await
            .map_err(on_draft_conflict)?;
        let state = load(repository, actor, request.id).await?;
        Ok(PublishTemplateResponse {
            data: TemplateDetails {
                draft_unreadable: false,
                state,
                show_draft: true,
                show_issued_count: true,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::print_image::ImagePurpose;
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::definition::check::PUBLISH_INCOMPLETE;
    use crate::application::ports::document_pages::{ImagesTurn, PagesFailure, PreviewPages};
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::document_pages::FakeDocumentPages;
    use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::image::testing::Library;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::entities::template::Template;
    use crate::enterprise::services::document_validation::{
        EMPTY_BODY, FREE_FIELD_REMOVED, FREE_FIELD_TYPE_CHANGED, IMAGE_NOT_FOUND,
    };
    use crate::enterprise::services::fixtures::{
        ac_71, ac_72, designed, paragraph, t, with_company_logo,
    };
    use crate::enterprise::value_objects::designed_tree::DocumentTree;
    use crate::enterprise::value_objects::document_definition::{
        BodyBlock, DataSource, DocumentDefinition, FreeFieldType,
    };

    fn usecase(
        repository: &Arc<FakeTemplateRepository>,
        pages: FakeDocumentPages,
        kind: CompanyKind,
    ) -> (PublishTemplateUseCase, Arc<FakeDocumentPages>) {
        with_library(repository, pages, kind, &Library::default())
    }

    fn with_library(
        repository: &Arc<FakeTemplateRepository>,
        pages: FakeDocumentPages,
        kind: CompanyKind,
        library: &Library,
    ) -> (PublishTemplateUseCase, Arc<FakeDocumentPages>) {
        let pages = Arc::new(pages);
        (
            PublishTemplateUseCase::new(
                repository.clone(),
                Arc::new(FakeCompanyDirectory::default().with(company(), kind)),
                Arc::new(FakeFontCoverage::default()),
                pages.clone(),
                library.document_images(),
            ),
            pages,
        )
    }

    fn refusal(result: Result<PublishTemplateResponse, UseCaseError>) -> Vec<(String, String)> {
        match result {
            Err(UseCaseError::Detailed(detailed)) => {
                assert_eq!(
                    (detailed.code, detailed.message.as_str()),
                    ("invalid", PUBLISH_INCOMPLETE)
                );
                detailed
                    .details
                    .into_iter()
                    .map(|detail| (detail.path, detail.message))
                    .collect()
            }
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("published"),
        }
    }

    #[tokio::test]
    async fn publishes_the_draft_in_place_with_layout_revision_one() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        let published = match usecase
            .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
            .await
        {
            Ok(response) => response.data,
            Err(error) => panic!("{error:?}"),
        };
        let version = published.state.published.unwrap();
        assert_eq!((version.number, version.layout_revision), (1, Some(1)));
        assert!(published.state.draft.is_none());
        assert_eq!(repository.actions().len(), 1);
    }

    struct SwappingPages {
        repository: Arc<FakeTemplateRepository>,
        template: Template,
    }

    #[async_trait::async_trait]
    impl DocumentPages for SwappingPages {
        async fn preview(
            &self,
            company_id: Uuid,
            tree: &DocumentTree,
            turn: ImagesTurn,
        ) -> Result<PreviewPages, PagesFailure> {
            let versions = vec![draft(1, DocumentDefinition::empty())];
            self.repository.seed(self.template.clone(), versions, 0);
            FakeDocumentPages::with_pages(1)
                .preview(company_id, tree, turn)
                .await
        }
    }

    #[tokio::test]
    async fn a_draft_replaced_during_the_render_is_a_conflict_even_with_the_same_row_version() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = vec![draft(1, ac_72())];
        let id = seed(&repository, company(), "Ficha", versions, false);
        let usecase = PublishTemplateUseCase::new(
            repository.clone(),
            Arc::new(FakeCompanyDirectory::default().with(company(), CompanyKind::Farm)),
            Arc::new(FakeFontCoverage::default()),
            Arc::new(SwappingPages {
                repository: repository.clone(),
                template: repository.state(id).unwrap().template,
            }),
            Library::default().document_images(),
        );
        let result = usecase
            .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
            .await;
        assert_eq!(code(&result.err().unwrap()), "conflict");
        assert!(repository.state(id).unwrap().published.is_none());
    }

    #[tokio::test]
    async fn a_column_too_narrow_for_its_field_is_answered_with_the_field_name() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_columns(&["body.3.content.1"], &[]),
            CompanyKind::Farm,
        );
        let details = refusal(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
        );
        assert_eq!(
            details,
            [(
                "body.3.content.1".to_string(),
                "Coluna estreita demais para Produto. Aumente a largura.".to_string()
            )]
        );
        assert!(repository.state(id).unwrap().published.is_none());
    }

    #[tokio::test]
    async fn publishes_with_the_companys_images_and_refuses_another_companys() {
        for (owner, published) in [(company(), true), (other_company(), false)] {
            let library = Library::default();
            library.add(owner, 11, ImagePurpose::Image).await;
            library.add(owner, 12, ImagePurpose::Logo).await;
            let repository = Arc::new(FakeTemplateRepository::default());
            let id = seed(
                &repository,
                company(),
                "Contrato",
                vec![draft(1, designed())],
                false,
            );
            let (usecase, pages) = with_library(
                &repository,
                FakeDocumentPages::with_pages(1),
                CompanyKind::GrainMerchant,
                &library,
            );
            let answer = usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await;
            if published {
                assert!(answer.is_ok(), "{answer:?}");
                assert_eq!(pages.files(), 2);
            } else {
                assert_eq!(
                    refusal(answer),
                    ["header.logo.logo_id", "body.0.image_id"]
                        .map(|path| (path.to_string(), IMAGE_NOT_FOUND.to_string()))
                );
                assert_eq!(pages.files(), 0);
            }
            assert_eq!(repository.state(id).unwrap().published.is_some(), published);
        }
    }

    #[tokio::test]
    async fn publishes_with_the_logo_of_a_company_that_has_none() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, with_company_logo())],
            false,
        );
        let (usecase, _) = usecase(&repository, FakeDocumentPages::default(), CompanyKind::Farm);
        let answer = usecase
            .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
            .await;
        assert!(answer.is_ok(), "{answer:?}");
    }

    #[tokio::test]
    async fn answers_every_incomplete_item_at_once_and_still_compiles() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let mut definition = ac_72();
        definition
            .free_fields
            .retain(|field| field.id.as_str() != "f_produtox");
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, definition)],
            false,
        );
        let (usecase, pages) = usecase(
            &repository,
            FakeDocumentPages::with_pages(11),
            CompanyKind::Farm,
        );
        let details = refusal(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
        );
        assert_eq!(
            details,
            [
                (
                    "body.3.content.1".to_string(),
                    FREE_FIELD_REMOVED.to_string()
                ),
                ("body".to_string(), TOO_MANY_PAGES_ON_PUBLISH.to_string()),
            ]
        );
        assert_eq!(pages.rendered().len(), 1);
        assert!(repository.state(id).unwrap().published.is_none());
    }

    #[tokio::test]
    async fn ten_page_breaks_refuse_without_a_compile() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let mut body = vec![paragraph(vec![t("a")])];
        body.extend((0..10).map(|_| BodyBlock::PageBreak));
        let id = seed(
            &repository,
            company(),
            "Longo",
            vec![draft(
                1,
                DocumentDefinition {
                    body,
                    ..DocumentDefinition::empty()
                },
            )],
            false,
        );
        let (usecase, pages) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        let details = refusal(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
        );
        assert_eq!(
            details,
            [("body".to_string(), TOO_MANY_PAGES_ON_PUBLISH.to_string())]
        );
        assert!(pages.rendered().is_empty());
    }

    #[tokio::test]
    async fn an_empty_body_and_a_field_published_with_another_type_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let mut changed = ac_72();
        changed.free_fields[0].field_type = FreeFieldType::Money;
        changed.body.clear();
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![published(1, ac_72()), draft(2, changed)],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        let details = refusal(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
        );
        assert!(details.contains(&("body".to_string(), EMPTY_BODY.to_string())));
        assert!(details.contains(&(
            "free_fields.f_produtox".to_string(),
            FREE_FIELD_TYPE_CHANGED.to_string()
        )));
    }

    #[tokio::test]
    async fn a_stale_row_version_is_a_conflict() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        assert!(matches!(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 2 })
                .await,
            Err(UseCaseError::Conflict {
                code: "conflict",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_purchase_contract_on_a_farm_is_not_found() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Contrato",
            vec![draft(1, ac_71(DataSource::PurchaseContract))],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        assert!(matches!(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
            Err(UseCaseError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn a_busy_engine_is_render_busy_and_nothing_is_published() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::failing(PagesFailure::Busy),
            CompanyKind::Farm,
        );
        assert!(matches!(
            usecase
                .handle(&manager(), PublishTemplateRequest { id, row_version: 1 })
                .await,
            Err(UseCaseError::Detailed(detailed)) if detailed.code == "render_busy"
        ));
        assert!(repository.state(id).unwrap().published.is_none());
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_issuers_are_refused() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let foreign = seed(
            &repository,
            other_company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let (usecase, _) = usecase(
            &repository,
            FakeDocumentPages::with_pages(1),
            CompanyKind::Farm,
        );
        assert!(matches!(
            usecase
                .handle(
                    &manager(),
                    PublishTemplateRequest {
                        id: foreign,
                        row_version: 1
                    }
                )
                .await,
            Err(UseCaseError::NotFound(_))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &issuer(),
                    PublishTemplateRequest {
                        id: foreign,
                        row_version: 1
                    }
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
