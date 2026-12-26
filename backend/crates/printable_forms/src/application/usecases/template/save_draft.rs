use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use super::{TemplateDetails, load, not_found, on_draft_conflict, require_manage, saved};
use crate::application::definition::check::{DefinitionRoute, check_accepted_level_one};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::TemplateVersion;
use crate::enterprise::services::document_validation::KIND_UNAVAILABLE;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub struct SaveTemplateDraftRequest {
    pub id: Uuid,
    pub definition: Value,
    pub row_version: i64,
}

#[derive(Debug)]
pub struct SaveTemplateDraftResponse {
    pub data: TemplateDetails,
}

pub struct SaveTemplateDraftUseCase {
    template_repository: Arc<dyn TemplateRepository>,
    company_directory: Arc<dyn CompanyDirectory>,
    font_coverage: Arc<dyn FontCoverage>,
    designed_format: bool,
}

pub fn not_a_document() -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invalid",
        KIND_UNAVAILABLE,
    )
    .with_field("kind")
    .with_details(vec![PathMessage::new("kind", KIND_UNAVAILABLE)])
    .into()
}

impl SaveTemplateDraftUseCase {
    pub fn new(
        template_repository: Arc<dyn TemplateRepository>,
        company_directory: Arc<dyn CompanyDirectory>,
        font_coverage: Arc<dyn FontCoverage>,
        designed_format: bool,
    ) -> Self {
        Self {
            template_repository,
            company_directory,
            font_coverage,
            designed_format,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SaveTemplateDraftRequest,
    ) -> Result<SaveTemplateDraftResponse, UseCaseError> {
        require_manage(actor)?;
        let repository = self.template_repository.as_ref();
        let state = load(repository, actor, request.id).await?;
        if state.template.kind() != TemplateKind::Document {
            return Err(not_a_document());
        }
        let stored = state.draft.ok_or_else(not_found)?;
        let company_kind = self
            .company_directory
            .kind(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        let definition = check_accepted_level_one(
            &request.definition,
            company_kind,
            DefinitionRoute::DraftSave {
                stored: Some(&stored.definition),
            },
            self.font_coverage.as_ref(),
            self.designed_format,
        )?;
        let user = actor.caller().require_user()?;
        let version = TemplateVersion {
            definition,
            updated_at: shared_kernel::now(),
            updated_by: user,
            ..stored
        };
        let written = repository
            .save_draft(
                actor.company_id(),
                request.id,
                &version,
                request.row_version,
            )
            .await
            .map_err(on_draft_conflict)?;
        saved(written)?;
        let state = load(repository, actor, request.id).await?;
        Ok(SaveTemplateDraftResponse {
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
    use serde_json::json;
    use shared_kernel::print_image::ImagePurpose;
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::definition::json::document_definition_json;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::document_validation::{FREE_FIELD_IN_TEXT, IMAGE_NOT_FOUND};
    use crate::enterprise::services::fixtures::{ac_71, ac_72, designed};
    use crate::enterprise::value_objects::document_definition::{DataSource, DocumentDefinition};

    fn usecase(
        repository: &Arc<FakeTemplateRepository>,
        kind: CompanyKind,
    ) -> SaveTemplateDraftUseCase {
        accepting(repository, kind, true)
    }

    fn accepting(
        repository: &Arc<FakeTemplateRepository>,
        kind: CompanyKind,
        designed_format: bool,
    ) -> SaveTemplateDraftUseCase {
        SaveTemplateDraftUseCase::new(
            repository.clone(),
            Arc::new(FakeCompanyDirectory::default().with(company(), kind)),
            Arc::new(FakeFontCoverage::missing(&['😀'])),
            designed_format,
        )
    }

    fn save(
        id: Uuid,
        definition: &DocumentDefinition,
        row_version: i64,
    ) -> SaveTemplateDraftRequest {
        SaveTemplateDraftRequest {
            id,
            definition: document_definition_json(definition),
            row_version,
        }
    }

    #[tokio::test]
    async fn saves_an_incomplete_draft_and_moves_its_row_version() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let mut incomplete = ac_72();
        incomplete.free_fields.clear();
        let saved = usecase(&repository, CompanyKind::Farm)
            .handle(&manager(), save(id, &incomplete, 1))
            .await
            .unwrap()
            .data;
        let draft = saved.state.draft.unwrap();
        assert_eq!(draft.definition, incomplete);
        assert_eq!(draft.row_version, 2);
    }

    #[tokio::test]
    async fn the_designed_format_is_saved_only_when_it_is_accepted() {
        let designed = ac_72().into_designed();
        for (accepted, expected) in [
            (true, designed.clone()),
            (false, DocumentDefinition::empty()),
        ] {
            let repository = Arc::new(FakeTemplateRepository::default());
            let id = seed(
                &repository,
                company(),
                "Ficha",
                vec![draft(1, DocumentDefinition::empty())],
                false,
            );
            let result = accepting(&repository, CompanyKind::Farm, accepted)
                .handle(&manager(), save(id, &designed, 1))
                .await;
            match result {
                Ok(_) => assert!(accepted),
                Err(error) => {
                    assert!(!accepted, "{error:?}");
                    assert_eq!(code(&error), "invalid");
                }
            }
            let stored = repository.find(company(), id).await.unwrap().unwrap();
            assert_eq!(stored.draft.unwrap().definition, expected);
        }
    }

    #[tokio::test]
    async fn an_image_the_company_does_not_have_is_refused_with_its_path() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Contrato",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let (image, logo) = (Uuid::from_u128(11), Uuid::from_u128(12));
        repository.seed_image(company(), image, ImagePurpose::Image);
        repository.seed_image(other_company(), logo, ImagePurpose::Logo);
        let usecase = usecase(&repository, CompanyKind::GrainMerchant);

        let refused = usecase
            .handle(&manager(), save(id, &designed(), 1))
            .await
            .unwrap_err();
        repository.seed_image(company(), logo, ImagePurpose::Logo);
        let saved = usecase.handle(&manager(), save(id, &designed(), 1)).await;

        let UseCaseError::Detailed(refused) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(
            (refused.code, refused.message.as_str()),
            ("invalid", IMAGE_NOT_FOUND)
        );
        assert_eq!(refused.details[0].path, "header.logo.logo_id");
        assert_eq!(refused.details.len(), 1);
        assert!(saved.is_ok());
    }

    #[tokio::test]
    async fn a_stale_row_version_is_a_conflict() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let usecase = usecase(&repository, CompanyKind::Farm);
        usecase
            .handle(&manager(), save(id, &ac_72(), 1))
            .await
            .unwrap();
        let error = usecase
            .handle(&manager(), save(id, &ac_72(), 1))
            .await
            .unwrap_err();
        assert_eq!(code(&error), "conflict");
    }

    #[tokio::test]
    async fn runs_the_removal_guard_against_the_stored_draft() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, ac_72())],
            false,
        );
        let mut dropped = ac_72();
        dropped
            .free_fields
            .retain(|field| field.id.as_str() != "f_produtox");
        let error = usecase(&repository, CompanyKind::Farm)
            .handle(&manager(), save(id, &dropped, 1))
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(
            detailed.details,
            [PathMessage::new(
                "free_fields.f_produtox",
                FREE_FIELD_IN_TEXT
            )]
        );
    }

    #[tokio::test]
    async fn a_purchase_contract_on_a_farm_is_not_found_and_passes_on_a_grain_merchant() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Contrato",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let contract = ac_71(DataSource::PurchaseContract);
        let error = usecase(&repository, CompanyKind::Farm)
            .handle(&manager(), save(id, &contract, 1))
            .await
            .unwrap_err();
        assert_eq!(code(&error), "not_found");
        assert!(
            usecase(&repository, CompanyKind::GrainMerchant)
                .handle(&manager(), save(id, &contract, 1))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_shape_error_and_an_unprintable_character_before_saving() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let usecase = usecase(&repository, CompanyKind::Farm);
        let mut value = document_definition_json(&DocumentDefinition::empty());
        value["body"] = json!([{ "type": "table" }]);
        let error = usecase
            .handle(
                &manager(),
                SaveTemplateDraftRequest {
                    id,
                    definition: value,
                    row_version: 1,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(code(&error), "invalid");
        let mut value = document_definition_json(&DocumentDefinition::empty());
        value["body"] = json!([{ "type": "paragraph", "align": "left", "content": [{ "type": "text", "text": "a😀" }] }]);
        let error = usecase
            .handle(
                &manager(),
                SaveTemplateDraftRequest {
                    id,
                    definition: value,
                    row_version: 1,
                },
            )
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(detailed.details[0].offset, Some(1));
        assert_eq!(repository.state(id).unwrap().draft.unwrap().row_version, 1);
    }

    #[tokio::test]
    async fn without_a_draft_or_in_another_company_it_is_not_found() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let published_only = seed(
            &repository,
            company(),
            "A",
            vec![published(1, ac_72())],
            false,
        );
        let foreign = seed(
            &repository,
            other_company(),
            "B",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let usecase = usecase(&repository, CompanyKind::Farm);
        for id in [published_only, foreign] {
            let error = usecase
                .handle(&manager(), save(id, &ac_72(), 1))
                .await
                .unwrap_err();
            assert_eq!(code(&error), "not_found");
        }
    }

    #[tokio::test]
    async fn needs_manage_and_is_not_audited() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let id = seed(
            &repository,
            company(),
            "Ficha",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let usecase = usecase(&repository, CompanyKind::Farm);
        let error = usecase
            .handle(&issuer(), save(id, &ac_72(), 1))
            .await
            .unwrap_err();
        assert_eq!(code(&error), "forbidden");
        assert_forbidden_to_assistants_and_keys([
            usecase
                .handle(&assistant(), save(id, &ac_72(), 1))
                .await
                .map(|_| ()),
            usecase
                .handle(&integration(), save(id, &ac_72(), 1))
                .await
                .map(|_| ()),
        ]);
        usecase
            .handle(&manager(), save(id, &ac_72(), 1))
            .await
            .unwrap();
        assert!(repository.actions().is_empty());
    }
}
