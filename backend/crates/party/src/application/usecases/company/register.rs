use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Caller, DomainError, RepositoryError, UseCaseError};

use super::{PERSONAL_FIELDS, company_json};
use crate::application::repositories::traits::company_repository::{
    COMPANIES_A_DAY_CONFLICT, COMPANIES_IN_ALL_CONFLICT, COMPANY_DOCUMENT_CONFLICT,
    CompanyRepository,
};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::conflict;
use crate::application::usecases::member::member_json;
use crate::enterprise::entities::company::{COMPANIES_A_DAY, COMPANIES_IN_ALL, Company};

pub struct RegisterCompanyRequest {
    pub name: String,
    pub document: String,
    pub kind: CompanyKind,
}

pub struct RegisterCompanyResponse {
    pub data: Company,
}

pub struct RegisterCompanyUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

fn refusal(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(limit) if limit == COMPANIES_A_DAY_CONFLICT => {
            UseCaseError::RateLimited {
                code: "company_day_limit",
                message: format!(
                    "Cada pessoa cria no máximo {COMPANIES_A_DAY} companhias em 24 horas. Tente de novo mais tarde."
                ),
            }
        }
        RepositoryError::Conflict(limit) if limit == COMPANIES_IN_ALL_CONFLICT => {
            DomainError::Rule {
                code: "company_limit",
                message: format!(
                    "Cada pessoa cria no máximo {COMPANIES_IN_ALL} companhias, sem contar as removidas. Remova uma que não usa mais para criar outra."
                ),
            }
            .into()
        }
        RepositoryError::Conflict(index) if index == COMPANY_DOCUMENT_CONFLICT => conflict(
            "company_document_in_use",
            "Já existe uma companhia com este CPF ou CNPJ.",
        ),
        error => error.into(),
    }
}

impl RegisterCompanyUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterCompanyRequest,
    ) -> Result<RegisterCompanyResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        if !user.is_confirmed() {
            return Err(UseCaseError::Forbidden("user"));
        }

        let document = Document::new(&request.document)?;
        let company = Company::new(&request.name, document, request.kind, user_id)?;

        let mut after = company_json(&company);
        after["members"] = company.members().iter().map(member_json).collect();
        let mut action =
            ActionPerformed::new(caller, "party.company.register", "company", company.id())
                .after(after)
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids([user_id]);
        action.company_id = Some(company.id());
        self.company_repository
            .register(&company, &action)
            .await
            .map_err(refusal)?;

        Ok(RegisterCompanyResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, unconfirmed_user, user_caller,
    };
    use crate::enterprise::entities::company::CompanyRecord;
    use crate::enterprise::entities::user::User;

    fn created_by(user_id: uuid::Uuid, hours_ago: i64, removed: bool) -> Company {
        let company = company_owned_by(user_id);
        let created_at = company.created_at() - TimeDelta::hours(hours_ago);
        Company::restore(CompanyRecord {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().clone(),
            kind: company.kind(),
            assistant_enabled: false,
            version: 1,
            created_at,
            deleted_at: removed.then_some(created_at),
            members: company.members().to_vec(),
            purge_request: None,
        })
        .unwrap()
    }

    fn request(document: &str) -> RegisterCompanyRequest {
        RegisterCompanyRequest {
            name: "Fazenda Santa Rita".to_string(),
            document: document.to_string(),
            kind: CompanyKind::Farm,
        }
    }

    fn setup(
        users: Vec<User>,
        companies: Vec<Company>,
    ) -> (Arc<FakeCompanyRepository>, RegisterCompanyUseCase) {
        let company_repository = Arc::new(FakeCompanyRepository::with(companies));
        let usecase = RegisterCompanyUseCase::new(
            Arc::new(FakeUserRepository::with(users)),
            company_repository.clone(),
        );
        (company_repository, usecase)
    }

    #[tokio::test]
    async fn creates_the_company_with_the_caller_as_its_owner() {
        let ana = ana();
        let (repository, usecase) = setup(vec![ana.clone()], vec![]);

        let company = usecase
            .handle(&user_caller(ana.id()), request("11.444.777/0001-61"))
            .await
            .unwrap()
            .data;

        assert_eq!(company.name(), "Fazenda Santa Rita");
        assert_eq!(company.document().as_str(), "11444777000161");
        assert_eq!(company.kind(), CompanyKind::Farm);
        assert!(company.active_member_of(ana.id()).unwrap().is_owner());
        assert_eq!(repository.stored(company.id()), Some(company));
    }

    #[tokio::test]
    async fn audits_the_company_and_its_owner_member() {
        let ana = ana();
        let (repository, usecase) = setup(vec![ana.clone()], vec![]);

        let company = usecase
            .handle(&user_caller(ana.id()), request("11444777000161"))
            .await
            .unwrap()
            .data;

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company.register");
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.personal_fields, ["/document"]);
        assert_eq!(action.subject_ids, [ana.id()]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["members"][0]["user_id"], ana.id().to_string());
        assert_eq!(after["members"][0]["role"], "owner");
    }

    #[tokio::test]
    async fn rejects_a_document_already_used_by_a_company() {
        let ana = ana();
        let existing = company_owned_by(bruno().id());
        let document = existing.document().as_str().to_string();
        let (repository, usecase) = setup(vec![ana.clone()], vec![existing]);

        match usecase
            .handle(&user_caller(ana.id()), request(&document))
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => {
                assert_eq!(code, "company_document_in_use")
            }
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_document_of_a_removed_company_is_free() {
        let ana = ana();
        let mut removed = company_owned_by(bruno().id());
        removed.remove();
        let document = removed.document().as_str().to_string();
        let (_, usecase) = setup(vec![ana.clone()], vec![removed]);

        assert!(
            usecase
                .handle(&user_caller(ana.id()), request(&document))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_person_creates_at_most_five_companies_in_24_hours_the_removed_ones_included() {
        let (ana, bruno) = (ana(), bruno());
        let mut companies: Vec<Company> = [(1, false), (2, true), (3, false), (23, true)]
            .map(|(hours_ago, removed)| created_by(ana.id(), hours_ago, removed))
            .into();
        companies.extend([25, 26].map(|hours_ago| created_by(ana.id(), hours_ago, false)));
        let (repository, usecase) = setup(vec![ana.clone(), bruno.clone()], companies);

        let fifth = usecase
            .handle(&user_caller(ana.id()), request("11.444.777/0001-61"))
            .await;
        let sixth = usecase
            .handle(&user_caller(ana.id()), request("529.982.247-25"))
            .await;
        let of_bruno = usecase
            .handle(&user_caller(bruno.id()), request("529.982.247-25"))
            .await;

        assert!(fifth.is_ok());
        match sixth {
            Err(UseCaseError::RateLimited { code, message }) => {
                assert_eq!(code, "company_day_limit");
                assert_eq!(
                    message,
                    "Cada pessoa cria no máximo 5 companhias em 24 horas. Tente de novo mais tarde."
                );
            }
            other => panic!("expected the limit of a day, got {:?}", other.err()),
        }
        assert!(of_bruno.is_ok());
        assert_eq!(repository.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_limit_answers_before_the_document() {
        let ana = ana();
        let companies: Vec<Company> = [1, 2, 3, 4, 5]
            .map(|hours_ago| created_by(ana.id(), hours_ago, false))
            .into();
        let in_use = companies[0].document().as_str().to_string();
        let (_, usecase) = setup(vec![ana.clone()], companies);

        for document in [in_use.as_str(), "52998224725"] {
            assert!(matches!(
                usecase
                    .handle(&user_caller(ana.id()), request(document))
                    .await,
                Err(UseCaseError::RateLimited {
                    code: "company_day_limit",
                    ..
                })
            ));
        }
    }

    #[tokio::test]
    async fn a_person_creates_at_most_thirty_companies_the_removed_ones_left_out() {
        let ana = ana();
        let created = |kept: usize| -> Vec<Company> {
            (0..31)
                .map(|index| created_by(ana.id(), 48, index >= kept))
                .collect()
        };
        let (_, with_29) = setup(vec![ana.clone()], created(29));
        let (repository, with_30) = setup(vec![ana.clone()], created(30));
        let caller = user_caller(ana.id());

        let last = with_29.handle(&caller, request("11444777000161")).await;
        let refused = with_30.handle(&caller, request("11444777000161")).await;

        assert!(last.is_ok());
        match refused {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "company_limit");
                assert_eq!(
                    message,
                    "Cada pessoa cria no máximo 30 companhias, sem contar as removidas. Remova uma que não usa mais para criar outra."
                );
            }
            other => panic!("expected the limit in all, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_invalid_document() {
        let ana = ana();
        let (_, usecase) = setup(vec![ana.clone()], vec![]);

        assert!(matches!(
            usecase
                .handle(&user_caller(ana.id()), request("11444777000162"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "document",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_unconfirmed_user_cannot_create_a_company() {
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let (repository, usecase) = setup(vec![user.clone()], vec![]);

        assert!(matches!(
            usecase
                .handle(&user_caller(user.id()), request("11444777000161"))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let (_, usecase) = setup(vec![], vec![]);

        assert!(matches!(
            usecase
                .handle(&anonymous(), request("11444777000161"))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let ana = ana();
        let (repository, usecase) = setup(vec![ana.clone()], vec![]);
        let mut request = request("11444777000161");
        request.name = "  ".to_string();

        assert!(matches!(
            usecase.handle(&user_caller(ana.id()), request).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn keeps_the_kind_the_user_chose() {
        let ana = ana();
        let (_, usecase) = setup(vec![ana.clone()], vec![]);
        let mut request = request("11444777000161");
        request.kind = CompanyKind::GrainMerchant;

        let company = usecase
            .handle(&user_caller(ana.id()), request)
            .await
            .unwrap()
            .data;

        assert_eq!(company.kind(), CompanyKind::GrainMerchant);
    }

    #[tokio::test]
    async fn accepts_a_cpf_as_the_document() {
        let ana = ana();
        let (_, usecase) = setup(vec![ana.clone()], vec![]);

        let company = usecase
            .handle(&user_caller(ana.id()), request("111.444.777-35"))
            .await
            .unwrap()
            .data;

        assert_eq!(company.document().as_str(), "11144477735");
    }

    #[tokio::test]
    async fn a_user_that_no_longer_exists_is_not_found() {
        let ana = ana();
        let mut gone = ana.clone();
        gone.remove();
        let (repository, usecase) = setup(vec![gone], vec![]);

        assert!(matches!(
            usecase
                .handle(&user_caller(ana.id()), request("11444777000161"))
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_create_a_company() {
        let (_, usecase) = setup(vec![], vec![]);
        let key = Caller::new(
            None,
            shared_kernel::CallerKind::Integration(uuid::Uuid::now_v7()),
        );

        assert!(matches!(
            usecase.handle(&key, request("11444777000161")).await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn the_audit_record_names_the_creator_and_has_no_before() {
        let ana = ana();
        let (repository, usecase) = setup(vec![ana.clone()], vec![]);

        usecase
            .handle(&user_caller(ana.id()), request("11444777000161"))
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::User(ana.id()));
        assert_eq!(action.entity, "company");
        assert_eq!(action.before, None);
        assert_eq!(action.after.as_ref().unwrap()["kind"], "farm");
        assert!(repository.events().is_empty());
    }
}
