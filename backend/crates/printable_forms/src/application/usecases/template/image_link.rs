use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::{load, not_found, require_manage_draft};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub const ARCHIVED: &str = "Este modelo está arquivado. Reative-o para editar.";

pub struct GetImageLinkRequest {
    pub id: Uuid,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GetImageLinkResponse {
    /// `None` when the server doesn't know the address of the screens.
    pub url: Option<String>,
}

pub struct GetImageLinkUseCase {
    template_repository: Arc<dyn TemplateRepository>,
    app_url: Option<String>,
}

impl GetImageLinkUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>, app_url: Option<String>) -> Self {
        Self {
            template_repository,
            app_url,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetImageLinkRequest,
    ) -> Result<GetImageLinkResponse, UseCaseError> {
        require_manage_draft(actor)?;
        let state = load(self.template_repository.as_ref(), actor, request.id).await?;
        if state.template.kind() != TemplateKind::Document {
            return Err(not_found());
        }
        if state.template.is_archived() {
            return Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "template_archived",
                ARCHIVED,
            )
            .into());
        }
        let url = self.app_url.as_deref().map(|base| {
            format!(
                "{}/formularios/modelos/{}/imagens/enviar?empresa={}",
                base.trim_end_matches('/'),
                request.id,
                actor.company_id()
            )
        });
        Ok(GetImageLinkResponse { url })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::fixtures::ac_72;

    fn usecase(
        repository: &Arc<FakeTemplateRepository>,
        app_url: Option<&str>,
    ) -> GetImageLinkUseCase {
        GetImageLinkUseCase::new(repository.clone(), app_url.map(str::to_string))
    }

    #[tokio::test]
    async fn the_link_holds_only_the_ids_of_the_template_and_of_the_company() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = vec![draft(1, ac_72())];
        let id = seed(&repository, company(), "Contrato", versions, false);
        for actor in [assistant(), manager()] {
            let link = usecase(&repository, Some("https://app.example.com/"))
                .handle(&actor, GetImageLinkRequest { id })
                .await
                .unwrap();
            assert_eq!(
                link.url,
                Some(format!(
                    "https://app.example.com/formularios/modelos/{id}/imagens/enviar?empresa={}",
                    company()
                ))
            );
        }
        let unknown = usecase(&repository, None)
            .handle(&assistant(), GetImageLinkRequest { id })
            .await
            .unwrap();
        assert_eq!(unknown.url, None);
    }

    #[tokio::test]
    async fn only_an_active_document_of_the_company_gets_a_link() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = || vec![published(1, ac_72())];
        let foreign = seed(&repository, other_company(), "Ficha", versions(), false);
        let archived = seed(&repository, company(), "Antiga", versions(), true);
        let form = seed_form(&repository, "Formulário", versions());
        let usecase = usecase(&repository, Some("https://app.example.com"));
        for (id, expected) in [
            (foreign, "not_found"),
            (form, "not_found"),
            (Uuid::now_v7(), "not_found"),
            (archived, "template_archived"),
        ] {
            let error = usecase
                .handle(&assistant(), GetImageLinkRequest { id })
                .await
                .unwrap_err();
            assert_eq!(code(&error), expected);
        }
        for actor in [issuer(), reader(), reading_assistant(), integration()] {
            let error = usecase
                .handle(&actor, GetImageLinkRequest { id: archived })
                .await
                .unwrap_err();
            assert_eq!(code(&error), "forbidden");
        }
    }
}
