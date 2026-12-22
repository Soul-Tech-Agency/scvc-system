use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::member_names::MemberNames;
use crate::application::repositories::issued_form_repository::{IssuedForm, IssuedFormRepository};
use crate::application::usecases::template::{READ, guard};

pub struct GetIssuedFormRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct GetIssuedFormResponse {
    pub data: IssuedForm,
    pub issued_by_name: Option<String>,
}

pub struct GetIssuedFormUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
    members: Arc<dyn MemberNames>,
}

impl GetIssuedFormUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>, members: Arc<dyn MemberNames>) -> Self {
        Self {
            issued_forms,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetIssuedFormRequest,
    ) -> Result<GetIssuedFormResponse, UseCaseError> {
        guard(actor)?;
        actor.require(READ)?;
        let form = self
            .issued_forms
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("issued_form"))?;
        let issued_by_name = self
            .members
            .names(actor.company_id(), &[form.issued_by])
            .await?
            .remove(&form.issued_by);
        Ok(GetIssuedFormResponse {
            data: form,
            issued_by_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::member_names::FakeMemberNames;
    use crate::application::repositories::fakes::issued_form_repository::{
        FakeIssuedFormRepository, issued_form,
    };
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::issue::testing::issuing;
    use crate::application::usecases::template::testing::{assistant, issuer};

    fn usecase(form: &IssuedForm, names: FakeMemberNames) -> GetIssuedFormUseCase {
        let issued = Arc::new(FakeIssuedFormRepository::new(Arc::new(
            FakeTemplateRepository::default(),
        )));
        issued.seed(form.clone());
        GetIssuedFormUseCase::new(issued, Arc::new(names))
    }

    #[tokio::test]
    async fn names_the_issuer_when_a_member_of_the_company() {
        let actor = issuing(&[]);
        let form = issued_form(actor.company_id());
        let usecase = usecase(
            &form,
            FakeMemberNames::default().with(actor.company_id(), form.issued_by, "Ana"),
        );

        let found = usecase
            .handle(&actor, GetIssuedFormRequest { id: form.id })
            .await
            .unwrap();

        assert_eq!(found.issued_by_name.as_deref(), Some("Ana"));
        assert_eq!(found.data.file_size, 2048);
    }

    #[tokio::test]
    async fn an_issuer_who_is_not_a_member_of_the_company_has_no_name() {
        let actor = issuing(&[]);
        let form = issued_form(actor.company_id());
        let usecase = usecase(
            &form,
            FakeMemberNames::default().with(Uuid::now_v7(), form.issued_by, "Ana"),
        );

        let found = usecase
            .handle(&actor, GetIssuedFormRequest { id: form.id })
            .await
            .unwrap();

        assert_eq!(found.issued_by_name, None);
    }

    #[tokio::test]
    async fn another_companys_form_is_not_found() {
        let actor = issuing(&[]);
        let form = issued_form(Uuid::now_v7());
        let usecase = usecase(&form, FakeMemberNames::default());

        assert!(matches!(
            usecase
                .handle(&actor, GetIssuedFormRequest { id: form.id })
                .await,
            Err(UseCaseError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn issue_implies_read_and_an_assistant_is_refused() {
        let form = issued_form(issuer().company_id());
        let usecase = usecase(&form, FakeMemberNames::default());

        assert!(
            usecase
                .handle(&issuer(), GetIssuedFormRequest { id: form.id })
                .await
                .is_ok()
        );
        assert!(matches!(
            usecase
                .handle(&assistant(), GetIssuedFormRequest { id: form.id })
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
