use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, UseCaseError};

use super::{
    TemplateDetails, WrittenDraft, by_assistant, ensure_name_free, load, on_name_conflict,
    require_manage_draft, saved, template_action, template_name, template_snapshot,
    wait_for_the_design, without_the_holder,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::entities::template::{Template, TemplateVersion};
use crate::enterprise::services::document_validation::KIND_UNAVAILABLE;
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub struct CreateTemplateRequest {
    pub name: String,
    pub kind: TemplateKind,
}

#[derive(Debug)]
pub struct CreateTemplateResponse {
    pub data: TemplateDetails,
    pub written: WrittenDraft,
}

pub struct CreateTemplateUseCase {
    template_repository: Arc<dyn TemplateRepository>,
    designed_format: bool,
}

impl CreateTemplateUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>, designed_format: bool) -> Self {
        Self {
            template_repository,
            designed_format,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CreateTemplateRequest,
    ) -> Result<CreateTemplateResponse, UseCaseError> {
        require_manage_draft(actor)?;
        wait_for_the_design(actor, self.designed_format)?;
        if request.kind == TemplateKind::Form {
            return Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "invalid",
                KIND_UNAVAILABLE,
            )
            .with_field("kind")
            .with_details(vec![PathMessage::new("kind", KIND_UNAVAILABLE)])
            .into());
        }
        let name = template_name(&request.name)?;
        let repository = self.template_repository.as_ref();
        ensure_name_free(repository, actor.company_id(), &name, None)
            .await
            .map_err(|error| without_the_holder(actor, error))?;
        let user = actor.caller().require_user()?;
        let now = shared_kernel::now();
        let template = Template::new(actor.company_id(), request.kind, name, None, user, now);
        let definition = if by_assistant(actor) {
            DocumentDefinition::empty().into_designed()
        } else {
            DocumentDefinition::empty()
        };
        let draft = TemplateVersion::draft(1, definition, user, now);
        let action =
            template_action(actor, "create", &template).after(template_snapshot(&template));
        match repository.create(&template, &draft, &action).await {
            Ok(written) => saved(written)?,
            Err(error) => {
                let refused =
                    on_name_conflict(repository, error, actor.company_id(), template.name(), None)
                        .await;
                return Err(without_the_holder(actor, refused));
            }
        }
        let state = load(repository, actor, template.id()).await?;
        Ok(CreateTemplateResponse {
            written: WrittenDraft::of(template.id(), &draft),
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
    use super::*;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;

    fn usecase(repository: &Arc<FakeTemplateRepository>) -> CreateTemplateUseCase {
        CreateTemplateUseCase::new(repository.clone(), true)
    }

    fn request(name: &str) -> CreateTemplateRequest {
        CreateTemplateRequest {
            name: name.to_string(),
            kind: TemplateKind::Document,
        }
    }

    #[tokio::test]
    async fn creates_a_document_with_the_empty_draft_one_and_audits_its_kind() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let created = usecase(&repository)
            .handle(&manager(), request("  Contrato de compra "))
            .await
            .unwrap()
            .data;
        assert_eq!(created.state.template.name().as_str(), "Contrato de compra");
        assert_eq!(created.state.template.kind(), TemplateKind::Document);
        let draft = created.state.draft.unwrap();
        assert_eq!((draft.number, draft.row_version), (1, 1));
        assert_eq!(draft.definition, DocumentDefinition::empty());
        assert!(created.state.published.is_none());
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        let envelope = serde_json::to_value(actions[0].envelope()).unwrap();
        assert!(
            envelope
                .to_string()
                .contains("printable_forms.template.create")
        );
        assert!(envelope.to_string().contains("\"kind\":\"document\""));
    }

    #[tokio::test]
    async fn refuses_a_form_until_slice_three() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let error = usecase(&repository)
            .handle(
                &manager(),
                CreateTemplateRequest {
                    name: "Ficha".to_string(),
                    kind: TemplateKind::Form,
                },
            )
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(
            (
                detailed.code,
                detailed.field.as_deref(),
                detailed.message.as_str()
            ),
            ("invalid", Some("kind"), KIND_UNAVAILABLE)
        );
    }

    #[tokio::test]
    async fn refuses_a_name_an_active_template_holds_naming_it() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let holder = seed(
            &repository,
            company(),
            "Contrato",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        let error = usecase(&repository)
            .handle(&manager(), request("CONTRATO"))
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(detailed.code, "template_name_in_use");
        assert_eq!(detailed.conflicting_template_id, Some(holder));
        let error = usecase(&repository)
            .handle(&assistant(), request("CONTRATO"))
            .await
            .unwrap_err();
        let UseCaseError::Detailed(detailed) = error else {
            panic!("detailed");
        };
        assert_eq!(detailed.code, "template_name_in_use");
        assert_eq!(detailed.conflicting_template_id, None);
    }

    #[tokio::test]
    async fn an_archived_or_another_companys_name_is_free() {
        let repository = Arc::new(FakeTemplateRepository::default());
        seed(&repository, company(), "Contrato", Vec::new(), true);
        seed(&repository, other_company(), "Ficha", Vec::new(), false);
        assert!(
            usecase(&repository)
                .handle(&manager(), request("Contrato"))
                .await
                .is_ok()
        );
        assert!(
            usecase(&repository)
                .handle(&manager(), request("Ficha"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_blank_or_long_name_on_the_name_field() {
        let repository = Arc::new(FakeTemplateRepository::default());
        for name in ["  ", &"a".repeat(61)] {
            let error = usecase(&repository)
                .handle(&manager(), request(name))
                .await
                .unwrap_err();
            let UseCaseError::Detailed(detailed) = error else {
                panic!("detailed");
            };
            assert_eq!(
                (detailed.code, detailed.field.as_deref()),
                ("invalid", Some("name"))
            );
        }
    }

    #[tokio::test]
    async fn an_assistant_starts_in_the_designed_format_once_it_is_on() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let created = usecase(&repository)
            .handle(&assistant(), request("Contrato"))
            .await
            .unwrap()
            .data;
        let draft = created.state.draft.unwrap();
        assert_eq!(
            draft.definition,
            DocumentDefinition::empty().into_designed()
        );
        assert!(!draft.edited_by_assistant);
        let early = CreateTemplateUseCase::new(repository, false)
            .handle(&assistant(), request("Outro"))
            .await
            .unwrap_err();
        assert_eq!(code(&early), "forbidden");
    }

    #[tokio::test]
    async fn needs_manage_and_refuses_a_reading_assistant_and_keys() {
        let repository = Arc::new(FakeTemplateRepository::default());
        for actor in [issuer(), reader()] {
            let error = usecase(&repository)
                .handle(&actor, request("A"))
                .await
                .unwrap_err();
            assert_eq!(code(&error), "forbidden");
        }
        assert_forbidden_to_assistants_and_keys([
            usecase(&repository)
                .handle(&reading_assistant(), request("A"))
                .await
                .map(|_| ()),
            usecase(&repository)
                .handle(&integration(), request("A"))
                .await
                .map(|_| ()),
        ]);
        assert!(
            usecase(&repository)
                .handle(&owner(), request("A"))
                .await
                .is_ok()
        );
    }
}
