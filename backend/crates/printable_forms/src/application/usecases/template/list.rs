use std::sync::Arc;

use shared_kernel::{
    Actor, Detailed, DetailedStatus, PageMeta, PageRequest, PathMessage, UseCaseError,
};

pub const SEARCH_MAX_CHARS: usize = 200;
pub const SEARCH_TOO_LONG: &str = "A busca pode ter no máximo 200 caracteres.";

use super::{ISSUE, MANAGE, READ, by_assistant, hide_forms, require_any};
use crate::application::repositories::template_repository::{
    StatusFilter, TemplateFilter, TemplateRepository, TemplateSummary,
};
use crate::enterprise::services::record_permissions::required_for;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub fn check_search(search: Option<&str>) -> Result<(), UseCaseError> {
    if search.is_some_and(|search| search.chars().count() > SEARCH_MAX_CHARS) {
        return Err(Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "invalid",
            SEARCH_TOO_LONG,
        )
        .with_field("search")
        .with_details(vec![PathMessage::new("search", SEARCH_TOO_LONG)])
        .into());
    }
    Ok(())
}

pub struct ListTemplatesRequest {
    pub status: Option<StatusFilter>,
    pub kind: Option<TemplateKind>,
    pub data_source: Option<DataSource>,
    pub usable: bool,
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTemplate {
    pub summary: TemplateSummary,
    pub issued_count: Option<i64>,
    pub required_permissions: Vec<&'static str>,
}

#[derive(Debug)]
pub struct ListTemplatesResponse {
    pub data: Vec<ListedTemplate>,
    pub meta: PageMeta,
}

pub struct ListTemplatesUseCase {
    template_repository: Arc<dyn TemplateRepository>,
}

impl ListTemplatesUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTemplatesRequest,
    ) -> Result<ListTemplatesResponse, UseCaseError> {
        require_any(actor, &[MANAGE, ISSUE, READ])?;
        if let Some(kind) = request.kind {
            hide_forms(actor, kind)?;
        }
        check_search(request.search.as_deref())?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let manages = actor.has(MANAGE);
        let sees_count = !by_assistant(actor) && (manages || actor.has(READ));
        let filter = TemplateFilter {
            status: if manages { request.status } else { None },
            kind: if by_assistant(actor) {
                Some(TemplateKind::Document)
            } else {
                request.kind
            },
            data_source: request.data_source,
            usable_only: request.usable || !manages,
            search: request
                .search
                .map(|search| search.trim().to_string())
                .filter(|search| !search.is_empty()),
        };
        let found = self
            .template_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let data = found
            .items
            .into_iter()
            .map(|summary| ListedTemplate {
                required_permissions: summary
                    .published_data_source
                    .map(|source| required_for(source, summary.prints_partner_beyond_name))
                    .unwrap_or_default(),
                issued_count: sees_count.then_some(summary.issued_count),
                summary,
            })
            .collect();
        Ok(ListTemplatesResponse {
            data,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::fixtures::ac_71;
    use crate::enterprise::value_objects::document_definition::DocumentDefinition;

    fn request() -> ListTemplatesRequest {
        ListTemplatesRequest {
            status: None,
            kind: None,
            data_source: None,
            usable: false,
            search: None,
            page: None,
            per_page: None,
        }
    }

    fn names(response: &ListTemplatesResponse) -> Vec<String> {
        response
            .data
            .iter()
            .map(|item| item.summary.name.clone())
            .collect()
    }

    fn world() -> Arc<FakeTemplateRepository> {
        let repository = Arc::new(FakeTemplateRepository::default());
        seed(
            &repository,
            company(),
            "Rascunho",
            vec![draft(1, DocumentDefinition::empty())],
            false,
        );
        seed(
            &repository,
            company(),
            "Contrato",
            vec![published(1, ac_71(DataSource::PurchaseContract))],
            false,
        );
        seed(
            &repository,
            company(),
            "Arquivado",
            vec![published(1, DocumentDefinition::empty())],
            true,
        );
        seed(
            &repository,
            other_company(),
            "Alheio",
            vec![published(1, DocumentDefinition::empty())],
            false,
        );
        repository
    }

    #[tokio::test]
    async fn a_manager_sees_every_template_of_the_company_by_name() {
        let repository = world();
        let listed = ListTemplatesUseCase::new(repository)
            .handle(&manager(), request())
            .await
            .unwrap();
        assert_eq!(names(&listed), ["Arquivado", "Contrato", "Rascunho"]);
        assert_eq!(listed.meta.total, 3);
    }

    #[tokio::test]
    async fn a_manager_filters_by_status() {
        let repository = world();
        let usecase = ListTemplatesUseCase::new(repository);
        for (status, expected) in [
            (StatusFilter::Draft, "Rascunho"),
            (StatusFilter::Published, "Contrato"),
            (StatusFilter::Archived, "Arquivado"),
        ] {
            let listed = usecase
                .handle(
                    &manager(),
                    ListTemplatesRequest {
                        status: Some(status),
                        ..request()
                    },
                )
                .await
                .unwrap();
            assert_eq!(names(&listed), [expected]);
        }
    }

    #[tokio::test]
    async fn readers_and_issuers_see_only_usable_templates_whatever_the_status() {
        let repository = world();
        let usecase = ListTemplatesUseCase::new(repository);
        for actor in [reader(), issuer()] {
            let listed = usecase
                .handle(
                    &actor,
                    ListTemplatesRequest {
                        status: Some(StatusFilter::Archived),
                        ..request()
                    },
                )
                .await
                .unwrap();
            assert_eq!(names(&listed), ["Contrato"]);
        }
    }

    #[tokio::test]
    async fn only_managers_and_readers_get_the_company_wide_issued_count() {
        let usecase = ListTemplatesUseCase::new(world());
        for (actor, expected) in [
            (manager(), Some(0)),
            (reader(), Some(0)),
            (issuer(), None),
            (actor(&[ISSUE, READ]), Some(0)),
            (assistant(), None),
        ] {
            let listed = usecase.handle(&actor, request()).await.unwrap();
            assert!(!listed.data.is_empty());
            assert!(listed.data.iter().all(|item| item.issued_count == expected));
        }
    }

    #[tokio::test]
    async fn imprimir_contrato_filters_usable_documents_by_data_source() {
        let repository = world();
        let listed = ListTemplatesUseCase::new(repository)
            .handle(
                &manager(),
                ListTemplatesRequest {
                    kind: Some(TemplateKind::Document),
                    data_source: Some(DataSource::PurchaseContract),
                    usable: true,
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(names(&listed), ["Contrato"]);
        assert_eq!(
            listed.data[0].required_permissions,
            ["contract:read", "partner:read"]
        );
        assert_eq!(
            listed.data[0].summary.data_source,
            Some(DataSource::PurchaseContract)
        );
    }

    #[tokio::test]
    async fn refuses_a_search_over_two_hundred_characters() {
        let repository = world();
        let usecase = ListTemplatesUseCase::new(repository);
        let error = usecase
            .handle(
                &manager(),
                ListTemplatesRequest {
                    search: Some("a".repeat(201)),
                    ..request()
                },
            )
            .await
            .unwrap_err();
        assert_eq!(code(&error), "invalid");
        assert!(
            usecase
                .handle(
                    &manager(),
                    ListTemplatesRequest {
                        search: Some("a".repeat(200)),
                        ..request()
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn searches_ignoring_case_and_accents() {
        let repository = world();
        let listed = ListTemplatesUseCase::new(repository)
            .handle(
                &manager(),
                ListTemplatesRequest {
                    search: Some("CONTRÁTO".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(names(&listed), ["Contrato"]);
    }

    #[tokio::test]
    async fn an_assistant_lists_documents_and_never_a_form() {
        let repository = world();
        seed_form(
            &repository,
            "Formulário",
            vec![draft(1, DocumentDefinition::empty())],
        );
        let usecase = ListTemplatesUseCase::new(repository);
        let listed = usecase.handle(&assistant(), request()).await.unwrap();
        assert_eq!(names(&listed), ["Arquivado", "Contrato", "Rascunho"]);
        let forms = ListTemplatesRequest {
            kind: Some(TemplateKind::Form),
            ..request()
        };
        let hidden = usecase.handle(&assistant(), forms).await.unwrap_err();
        assert_eq!(code(&hidden), "not_found");
    }

    #[tokio::test]
    async fn refuses_a_caller_without_any_of_the_three_and_an_assistant_that_only_reads() {
        let repository = world();
        let usecase = ListTemplatesUseCase::new(repository);
        assert_eq!(
            code(
                &usecase
                    .handle(&actor(&["partner:read"]), request())
                    .await
                    .unwrap_err()
            ),
            "forbidden"
        );
        assert_forbidden_to_assistants_and_keys([
            usecase
                .handle(&reading_assistant(), request())
                .await
                .map(|_| ()),
            usecase.handle(&integration(), request()).await.map(|_| ()),
        ]);
    }
}
