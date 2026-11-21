use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot_with_members};
use crate::application::repositories::{CompanyRepository, UserRepository};
use crate::enterprise::entities::Company;

const DOCUMENT_IN_USE: &str = "Já existe uma empresa com este CPF ou CNPJ.";

pub(crate) struct RegisterCompanyRequest {
    pub(crate) name: String,
    pub(crate) document: String,
    pub(crate) kind: CompanyKind,
}

pub(crate) struct RegisterCompanyResponse {
    pub(crate) data: Company,
}

pub(crate) struct RegisterCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    user_repository: Arc<dyn UserRepository>,
}

impl RegisterCompanyUseCase {
    pub(crate) fn new(
        company_repository: Arc<dyn CompanyRepository>,
        user_repository: Arc<dyn UserRepository>,
    ) -> Self {
        Self {
            company_repository,
            user_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: RegisterCompanyRequest,
    ) -> Result<RegisterCompanyResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let confirmed = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .is_some_and(|user| user.is_confirmed());
        if !confirmed {
            return Err(UseCaseError::Forbidden("user"));
        }

        let document = Document::new(&request.document)?;
        let company = Company::new(&request.name, document, request.kind, user_id)?;
        if self
            .company_repository
            .exists_document(company.document())
            .await?
        {
            return Err(DomainError::rule("document_in_use", DOCUMENT_IN_USE).into());
        }

        let action =
            ActionPerformed::new(caller, "party.company.register", "company", company.id())
                .after(snapshot_with_members(&company))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids([user_id]);
        self.company_repository
            .register(&company, &action, &[])
            .await?;

        Ok(RegisterCompanyResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, is_forbidden, rule_code, user_caller};
    use crate::enterprise::entities::User;
    use crate::enterprise::entities::company::tests::company;
    use crate::enterprise::entities::user::tests::user;

    fn confirmed_user(fake: &FakeParty) -> User {
        let mut user = user();
        user.confirm(Utc::now());
        fake.add_user(user.clone());
        user
    }

    fn request() -> RegisterCompanyRequest {
        RegisterCompanyRequest {
            name: "Cerealista Boa Safra".into(),
            document: "12.ABC.345/01DE-35".into(),
            kind: CompanyKind::GrainMerchant,
        }
    }

    #[tokio::test]
    async fn creates_the_company_with_the_caller_as_owner() {
        let fake = FakeParty::new();
        let user = confirmed_user(&fake);
        let usecase = RegisterCompanyUseCase::new(fake.clone(), fake.clone());

        let company = usecase
            .handle(&user_caller(user.id()), request())
            .await
            .unwrap()
            .data;

        assert!(company.is_owner(user.id()));
        assert_eq!(company.kind(), CompanyKind::GrainMerchant);
        assert_eq!(company.document().as_str(), "12ABC34501DE35");
        assert!(fake.company(company.id()).is_some());
        assert_eq!(fake.actions()[0].action, "party.company.register");
    }

    #[tokio::test]
    async fn rejects_a_document_in_use() {
        let fake = FakeParty::new();
        let user = confirmed_user(&fake);
        let mut existing = company(Uuid::now_v7());
        let usecase = RegisterCompanyUseCase::new(fake.clone(), fake.clone());
        existing.rename("Outra").unwrap();
        fake.add_company(existing);

        let result = usecase
            .handle(
                &user_caller(user.id()),
                RegisterCompanyRequest {
                    document: "11.222.333/0001-81".into(),
                    ..request()
                },
            )
            .await;

        assert_eq!(rule_code(&result), Some("document_in_use"));
        let Err(UseCaseError::Domain(error)) = result else {
            panic!("expected a rule error");
        };
        assert_eq!(error.to_string(), DOCUMENT_IN_USE);
    }

    #[tokio::test]
    async fn a_removed_company_frees_the_document() {
        let fake = FakeParty::new();
        let user = confirmed_user(&fake);
        let mut existing = company(Uuid::now_v7());
        existing.remove(Utc::now());
        fake.add_company(existing);
        let usecase = RegisterCompanyUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(
                &user_caller(user.id()),
                RegisterCompanyRequest {
                    document: "11222333000181".into(),
                    ..request()
                },
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn rejects_an_unconfirmed_user() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = RegisterCompanyUseCase::new(fake.clone(), fake.clone());

        let result = usecase.handle(&user_caller(user.id()), request()).await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let usecase = RegisterCompanyUseCase::new(FakeParty::new(), FakeParty::new());

        let result = usecase.handle(&anonymous(), request()).await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }
}
