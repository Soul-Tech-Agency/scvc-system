use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_history::EmployeeHistory;
use crate::application::repositories::traits::partner_document_repository::{
    DocumentSummary, PartnerDocumentRepository,
};
use crate::application::repositories::traits::partner_repository::{
    PartnerFilter, PartnerRepository, PartnerSearch,
};
use crate::enterprise::entities::partner::Partner;

pub struct ListPartnersRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub partner_type: Option<PartnerType>,
    pub search: Option<String>,
    pub incomplete: Option<bool>,
}

pub struct ListPartnersResponse {
    pub data: Vec<Partner>,
    pub documents: HashMap<Uuid, DocumentSummary>,
    pub meta: PageMeta,
}

pub struct ListPartnersUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
    employee_history: Arc<dyn EmployeeHistory>,
}

impl ListPartnersUseCase {
    pub fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        document_repository: Arc<dyn PartnerDocumentRepository>,
        employee_history: Arc<dyn EmployeeHistory>,
    ) -> Self {
        Self {
            partner_repository,
            document_repository,
            employee_history,
        }
    }

    /// An assistant caller gets no employee, in the data nor in the total (#111, AC-8c).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPartnersRequest,
    ) -> Result<ListPartnersResponse, UseCaseError> {
        actor.require("partner:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let without_employees = match actor.caller().assistant_connection_id() {
            Some(_) => Some(
                self.employee_history
                    .partner_ids(actor.company_id())
                    .await?,
            ),
            None => None,
        };
        let filter = PartnerFilter {
            partner_type: request.partner_type,
            search: request.search.as_deref().and_then(PartnerSearch::new),
            incomplete: request.incomplete,
            without_employees,
        };

        let partners = self
            .partner_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let ids: Vec<Uuid> = partners.items.iter().map(Partner::id).collect();
        let prefix = filter
            .search
            .as_ref()
            .and_then(|search| search.document.as_deref());
        let documents = self
            .document_repository
            .summaries(actor.company_id(), &ids, prefix)
            .await?;

        Ok(ListPartnersResponse {
            data: partners.items,
            documents,
            meta: PageMeta::new(&page, partners.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::employee_history::{FakeEmployeeHistory, no_employees};
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::no_documents;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};
    use crate::enterprise::entities::company::Company;

    fn request(partner_type: Option<PartnerType>, search: Option<&str>) -> ListPartnersRequest {
        ListPartnersRequest {
            page: None,
            per_page: None,
            partner_type,
            search: search.map(str::to_string),
            incomplete: None,
        }
    }

    fn actor(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner:read"])
    }

    async fn names(
        repository: Arc<FakePartnerRepository>,
        actor: &Actor,
        request: ListPartnersRequest,
    ) -> Vec<String> {
        ListPartnersUseCase::new(repository, no_documents(), no_employees())
            .handle(actor, request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|partner| partner.name().to_string())
            .collect()
    }

    #[tokio::test]
    async fn lists_the_active_partners_of_the_company_newest_first() {
        let company = company_owned_by(Uuid::now_v7());
        let first = partner(company.id(), "Primeiro", "52998224725");
        let second = partner(company.id(), "Segundo", "11144477735");
        let mut removed = partner(company.id(), "Removido", "12345678909");
        removed.remove();
        let elsewhere = partner(Uuid::now_v7(), "Outra", "39053344705");
        let repository = Arc::new(FakePartnerRepository::with(vec![
            first, second, removed, elsewhere,
        ]));

        let response = ListPartnersUseCase::new(repository, no_documents(), no_employees())
            .handle(&actor(&company), request(None, None))
            .await
            .unwrap();

        let names: Vec<&str> = response.data.iter().map(Partner::name).collect();
        assert_eq!(names, ["Segundo", "Primeiro"]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn filters_by_type() {
        let company = company_owned_by(Uuid::now_v7());
        let producer = partner(company.id(), "Produtor", "52998224725");
        let mut carrier = partner(company.id(), "Transportadora", "11144477735");
        carrier.change_types(vec![PartnerType::Carrier]).unwrap();
        let repository = Arc::new(FakePartnerRepository::with(vec![producer, carrier]));

        assert_eq!(
            names(
                repository,
                &actor(&company),
                request(Some(PartnerType::Carrier), None)
            )
            .await,
            ["Transportadora"]
        );
    }

    #[tokio::test]
    async fn searches_the_name_without_accents_or_case() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "JOÃO da Silva", "52998224725");
        let maria = partner(company.id(), "Maria", "11144477735");
        let repository = Arc::new(FakePartnerRepository::with(vec![joao, maria]));

        assert_eq!(
            names(repository, &actor(&company), request(None, Some("joao"))).await,
            ["JOÃO da Silva"]
        );
    }

    #[tokio::test]
    async fn searches_the_start_of_the_document_with_or_without_punctuation() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let maria = partner(company.id(), "Maria", "11144477735");
        let repository = Arc::new(FakePartnerRepository::with(vec![joao, maria]));

        assert_eq!(
            names(
                repository.clone(),
                &actor(&company),
                request(None, Some("529.982"))
            )
            .await,
            ["João"]
        );
        assert_eq!(
            names(repository, &actor(&company), request(None, Some("529982"))).await,
            ["João"]
        );
    }

    #[tokio::test]
    async fn requires_partner_read() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakePartnerRepository::default());

        assert!(matches!(
            ListPartnersUseCase::new(repository, no_documents(), no_employees())
                .handle(
                    &restricted_in(&company, Uuid::now_v7(), &[]),
                    request(None, None)
                )
                .await,
            Err(UseCaseError::Forbidden("partner:read"))
        ));
    }

    fn paged(page: Option<u32>, per_page: Option<u32>) -> ListPartnersRequest {
        ListPartnersRequest {
            page,
            per_page,
            partner_type: None,
            search: None,
            incomplete: None,
        }
    }

    fn five_partners(company: &Company) -> Arc<FakePartnerRepository> {
        let documents = [
            "52998224725",
            "11144477735",
            "12345678909",
            "39053344705",
            "11222333000181",
        ];
        let partners = documents
            .iter()
            .enumerate()
            .map(|(index, document)| partner(company.id(), &format!("Parceiro {index}"), document))
            .collect();
        Arc::new(FakePartnerRepository::with(partners))
    }

    #[tokio::test]
    async fn paginates_newest_first_without_repeating_or_losing_rows() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = five_partners(&company);
        let usecase = ListPartnersUseCase::new(repository, no_documents(), no_employees());
        let mut seen = Vec::new();

        for page in 1..=3 {
            let response = usecase
                .handle(&actor(&company), paged(Some(page), Some(2)))
                .await
                .unwrap();
            assert_eq!(response.meta.total, 5);
            assert_eq!(response.meta.page, page);
            seen.extend(
                response
                    .data
                    .iter()
                    .map(|partner| partner.name().to_string()),
            );
        }

        assert_eq!(
            seen,
            [
                "Parceiro 4",
                "Parceiro 3",
                "Parceiro 2",
                "Parceiro 1",
                "Parceiro 0"
            ]
        );
    }

    #[tokio::test]
    async fn rejects_page_zero_and_per_page_out_of_bounds() {
        let company = company_owned_by(Uuid::now_v7());
        let usecase =
            ListPartnersUseCase::new(five_partners(&company), no_documents(), no_employees());

        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            match usecase
                .handle(&actor(&company), paged(page, per_page))
                .await
            {
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                    field: found,
                    ..
                })) => assert_eq!(found, field),
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn accepts_the_largest_page_size() {
        let company = company_owned_by(Uuid::now_v7());
        let usecase =
            ListPartnersUseCase::new(five_partners(&company), no_documents(), no_employees());

        let response = usecase
            .handle(&actor(&company), paged(Some(1), Some(100)))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 5);
        assert_eq!(response.meta.per_page, 100);
    }

    #[tokio::test]
    async fn a_blank_search_lists_everyone() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = five_partners(&company);

        assert_eq!(
            names(repository, &actor(&company), request(None, Some("  . ")))
                .await
                .len(),
            5
        );
    }

    #[tokio::test]
    async fn the_name_search_matches_inside_the_name_not_only_at_the_start() {
        let company = company_owned_by(Uuid::now_v7());
        let silva = partner(company.id(), "Maria da Silva", "52998224725");
        let souza = partner(company.id(), "Pedro Souza", "11144477735");
        let repository = Arc::new(FakePartnerRepository::with(vec![silva, souza]));

        assert_eq!(
            names(repository, &actor(&company), request(None, Some("SILVA"))).await,
            ["Maria da Silva"]
        );
    }

    #[tokio::test]
    async fn the_document_search_matches_the_start_and_not_the_middle() {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![joao]));

        assert_eq!(
            names(
                repository.clone(),
                &actor(&company),
                request(None, Some("529.982.247-25"))
            )
            .await,
            ["João"]
        );
        assert!(
            names(repository, &actor(&company), request(None, Some("98224")))
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_cnpj_typed_with_punctuation_finds_the_partner() {
        let company = company_owned_by(Uuid::now_v7());
        let transportes = partner(company.id(), "Transportes", "11222333000181");
        let repository = Arc::new(FakePartnerRepository::with(vec![transportes]));

        assert_eq!(
            names(
                repository,
                &actor(&company),
                request(None, Some("11.222.333/0001"))
            )
            .await,
            ["Transportes"]
        );
    }

    #[tokio::test]
    async fn the_type_and_the_search_combine() {
        let company = company_owned_by(Uuid::now_v7());
        let producer = partner(company.id(), "Maria Produtora", "52998224725");
        let mut carrier = partner(company.id(), "Maria Transportes", "11144477735");
        carrier.change_types(vec![PartnerType::Carrier]).unwrap();
        let repository = Arc::new(FakePartnerRepository::with(vec![producer, carrier]));

        assert_eq!(
            names(
                repository,
                &actor(&company),
                request(Some(PartnerType::Carrier), Some("maria"))
            )
            .await,
            ["Maria Transportes"]
        );
    }

    #[tokio::test]
    async fn a_partner_with_several_types_appears_under_each() {
        let company = company_owned_by(Uuid::now_v7());
        let mut both = partner(company.id(), "Duplo", "52998224725");
        both.change_types(vec![PartnerType::Producer, PartnerType::Driver])
            .unwrap();
        let repository = Arc::new(FakePartnerRepository::with(vec![both]));

        for partner_type in [PartnerType::Producer, PartnerType::Driver] {
            assert_eq!(
                names(
                    repository.clone(),
                    &actor(&company),
                    request(Some(partner_type), None)
                )
                .await,
                ["Duplo"]
            );
        }
    }

    #[tokio::test]
    async fn filters_the_incomplete_or_the_complete_partners_with_type_and_search() {
        use crate::enterprise::value_objects::partner::phones::PartnerPhones;

        let company = company_owned_by(Uuid::now_v7());
        let complete = partner(company.id(), "Maria Completa", "52998224725");
        let mut no_document = partner(company.id(), "Maria Sem Documento", "11144477735");
        no_document.change_document(None, None).unwrap();
        let mut no_phone = partner(company.id(), "João Sem Telefone", "12345678909");
        no_phone.change_phones(PartnerPhones::empty());
        no_phone.change_types(vec![PartnerType::Carrier]).unwrap();
        let elsewhere = {
            let mut other = partner(Uuid::now_v7(), "Maria de Fora", "39053344705");
            other.change_document(None, None).unwrap();
            other
        };
        let repository = Arc::new(FakePartnerRepository::with(vec![
            complete,
            no_document,
            no_phone,
            elsewhere,
        ]));
        let filtered = |incomplete, partner_type, search: Option<&str>| ListPartnersRequest {
            page: None,
            per_page: None,
            partner_type,
            search: search.map(str::to_string),
            incomplete,
        };

        assert_eq!(
            names(
                repository.clone(),
                &actor(&company),
                filtered(Some(true), None, None)
            )
            .await,
            ["João Sem Telefone", "Maria Sem Documento"]
        );
        assert_eq!(
            names(
                repository.clone(),
                &actor(&company),
                filtered(Some(false), None, None)
            )
            .await,
            ["Maria Completa"]
        );
        assert_eq!(
            names(
                repository.clone(),
                &actor(&company),
                filtered(Some(true), None, Some("maria"))
            )
            .await,
            ["Maria Sem Documento"]
        );
        assert_eq!(
            names(
                repository,
                &actor(&company),
                filtered(Some(true), Some(PartnerType::Carrier), None)
            )
            .await,
            ["João Sem Telefone"]
        );
    }

    #[tokio::test]
    async fn answers_the_document_count_and_the_document_the_search_matched() {
        let company = company_owned_by(Uuid::now_v7());
        let frangos = partner(company.id(), "Frangos", "11444777000161");
        let document = |value: &str| {
            crate::enterprise::entities::partner_document::PartnerDocument::new(
                company.id(),
                frangos.id(),
                crate::enterprise::entities::partner_document::DocumentFields {
                    unit_name: None,
                    document: shared_kernel::value_objects::Document::new(value).unwrap(),
                    state_registration: None,
                    address: None,
                },
            )
        };
        let matched = document("11444777000161");
        let documents = Arc::new(
            crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository::with(
                vec![matched.clone(), document("11444777000242")],
            ),
        );
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        let response = ListPartnersUseCase::new(
            Arc::new(FakePartnerRepository::with(vec![frangos.clone()])),
            documents,
            no_employees(),
        )
        .handle(
            &actor,
            ListPartnersRequest {
                page: None,
                per_page: None,
                partner_type: None,
                search: Some("11.444.777/0001".to_string()),
                incomplete: None,
            },
        )
        .await
        .unwrap();

        let summary = &response.documents[&frangos.id()];
        assert_eq!(summary.count, 2);
        assert_eq!(summary.matched, Some(matched));
    }

    #[tokio::test]
    async fn an_assistant_caller_gets_and_counts_no_employee() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = five_partners(&company);
        let everyone = ListPartnersUseCase::new(repository.clone(), no_documents(), no_employees())
            .handle(&actor(&company), paged(None, None))
            .await
            .unwrap();
        let former = everyone.data[1].id();
        let history = Arc::new(FakeEmployeeHistory(vec![former]));
        let usecase = ListPartnersUseCase::new(repository, no_documents(), history);

        let assistant = actor(&company).with_assistant_connection(Uuid::now_v7());
        let response = usecase.handle(&assistant, paged(None, None)).await.unwrap();
        let person = usecase
            .handle(&actor(&company), paged(None, None))
            .await
            .unwrap();

        assert_eq!(response.meta.total, 4);
        assert_eq!(response.data.len(), 4);
        assert!(response.data.iter().all(|partner| partner.id() != former));
        assert_eq!(person.meta.total, 5);
    }
}
