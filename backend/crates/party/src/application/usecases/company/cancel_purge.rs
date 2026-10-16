use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, CompanyPurgeCanceled, EventEnvelope};
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use super::{purge_request_json, purge_request_subjects, removed_company_owned_by};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_purge_request::CompanyPurgeRequest;
use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;

pub struct CancelCompanyPurgeRequest;

pub struct CancelRemovedCompanyPurgeRequest {
    pub company_id: Uuid,
}

pub struct CancelCompanyPurgeResponse {
    pub data: CompanyPurgeRequest,
}

pub struct CancelCompanyPurgeUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl CancelCompanyPurgeUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: CancelCompanyPurgeRequest,
    ) -> Result<CancelCompanyPurgeResponse, UseCaseError> {
        actor.require_owner()?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;

        self.cancel(actor, user_id, company).await
    }

    pub async fn handle_removed(
        &self,
        caller: &Caller,
        request: CancelRemovedCompanyPurgeRequest,
    ) -> Result<CancelCompanyPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let (actor, company) =
            removed_company_owned_by(self.company_repository.as_ref(), caller, request.company_id)
                .await?;

        self.cancel(&actor, user_id, company).await
    }

    async fn cancel(
        &self,
        actor: &Actor,
        user_id: Uuid,
        mut company: Company,
    ) -> Result<CancelCompanyPurgeResponse, UseCaseError> {
        let not_found = || UseCaseError::NotFound("company_purge_request");
        let before = company
            .purge_request()
            .map(purge_request_json)
            .ok_or_else(not_found)?;
        let previous = company.cancel_purge(user_id)?.ok_or_else(not_found)?;
        let canceled = company.purge_request().cloned().ok_or_else(not_found)?;

        let action = ActionPerformed::new(
            actor,
            "party.company_purge_request.cancel",
            "company_purge_request",
            canceled.id(),
        )
        .before(before)
        .after(purge_request_json(&canceled))
        .subject_ids(purge_request_subjects(&canceled));
        let events: Vec<EventEnvelope> = if previous == CompanyPurgeStatus::Scheduled {
            vec![EventEnvelope::new(
                actor,
                &CompanyPurgeCanceled {
                    company_id: company.id(),
                    company_name: company.name().to_string(),
                    canceled_by: Some(user_id),
                },
            )]
        } else {
            Vec::new()
        };
        self.company_repository
            .save(&company, &action, &events)
            .await?;

        Ok(CancelCompanyPurgeResponse { data: canceled })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{TimeDelta, Utc};
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, owner_of, restricted_in, user_caller,
    };
    use crate::enterprise::value_objects::member::role::Role;

    struct Owners {
        asked: Uuid,
        other: Uuid,
    }

    fn owners() -> Owners {
        Owners {
            asked: Uuid::now_v7(),
            other: Uuid::now_v7(),
        }
    }

    fn requested(owners: &Owners) -> Company {
        let mut company = company_owned_by(owners.asked);
        company
            .add_member(owners.other, Role::Owner, BTreeSet::new())
            .unwrap();
        company.request_purge(owners.asked, Channel::Email).unwrap();
        company
    }

    fn scheduled(owners: &Owners) -> Company {
        let mut company = requested(owners);
        let request_id = company.purge_request().unwrap().id();
        company
            .confirm_purge(request_id, owners.asked, Utc::now())
            .unwrap();
        company
    }

    #[tokio::test]
    async fn ac6_any_owner_cancels_a_scheduled_purge_and_the_owners_are_told() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let canceled = CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.other), CancelCompanyPurgeRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), CompanyPurgeStatus::Canceled);
        assert_eq!(canceled.canceled_by(), Some(owners.other));
        assert_eq!(
            decode::<CompanyPurgeCanceled>(&repository.events()[0]),
            CompanyPurgeCanceled {
                company_id: company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                canceled_by: Some(owners.other),
            }
        );
        let stored = repository.stored(company.id()).unwrap();
        assert!(stored.deleted_at().is_none());
        assert!(stored.purge_request().is_none());
        assert_eq!(stored.members(), company.members());
    }

    #[tokio::test]
    async fn audits_the_cancel_with_the_request_before_and_after() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.asked), CancelCompanyPurgeRequest)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.cancel");
        assert_eq!(action.entity, "company_purge_request");
        assert_eq!(action.before.as_ref().unwrap()["status"], "scheduled");
        assert_eq!(action.after.as_ref().unwrap()["status"], "canceled");
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn the_cancel_has_whoever_asked_and_whoever_canceled_as_subjects() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.other), CancelCompanyPurgeRequest)
            .await
            .unwrap();

        assert_eq!(
            repository.actions()[0].subject_ids,
            [owners.asked, owners.other]
        );
    }

    #[tokio::test]
    async fn a_request_awaiting_its_code_is_canceled_without_a_message() {
        let owners = owners();
        let company = requested(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let canceled = CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.other), CancelCompanyPurgeRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), CompanyPurgeStatus::Canceled);
        assert_eq!(canceled.canceled_by(), Some(owners.other));
        assert!(repository.events().is_empty());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_a_request_there_is_nothing_to_cancel() {
        let owner = Uuid::now_v7();
        let company = company_owned_by(owner);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle(&owner_of(&company, owner), CancelCompanyPurgeRequest)
                .await,
            Err(UseCaseError::NotFound("company_purge_request"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_started_purge_answers_purge_not_cancelable() {
        let owners = owners();
        let mut company = scheduled(&owners);
        company
            .start_purge(Utc::now() + TimeDelta::hours(25))
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        match CancelCompanyPurgeUseCase::new(repository.clone())
            .handle_removed(
                &user_caller(owners.other),
                CancelRemovedCompanyPurgeRequest {
                    company_id: company.id(),
                },
            )
            .await
        {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, message })) => {
                assert_eq!(code, "purge_not_cancelable");
                assert_eq!(
                    message,
                    "A exportação da companhia já começou e o pedido não pode mais ser cancelado."
                );
            }
            other => panic!("expected purge_not_cancelable, got {:?}", other.err()),
        }
        assert!(repository.stored(company.id()).unwrap().is_exporting());
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_cancel() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["company:update"]);

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle(&actor, CancelCompanyPurgeRequest)
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn any_owner_cancels_the_purge_of_a_removed_company() {
        let owners = owners();
        let mut company = scheduled(&owners);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let canceled = CancelCompanyPurgeUseCase::new(repository.clone())
            .handle_removed(
                &user_caller(owners.other),
                CancelRemovedCompanyPurgeRequest {
                    company_id: company.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.canceled_by(), Some(owners.other));
        assert_eq!(
            decode::<CompanyPurgeCanceled>(&repository.events()[0]).canceled_by,
            Some(owners.other)
        );
        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .deleted_at()
                .is_some()
        );
        assert_eq!(repository.actions()[0].company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn an_integration_key_and_the_system_cannot_cancel() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = CancelCompanyPurgeUseCase::new(repository.clone());
        let key = Actor::integration(None, Uuid::now_v7(), company.id(), BTreeSet::new());
        let system = Actor::system(None, company.id());

        assert!(matches!(
            usecase.handle(&key, CancelCompanyPurgeRequest).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase.handle(&system, CancelCompanyPurgeRequest).await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_of_a_removed_company_cannot_cancel() {
        let owners = owners();
        let member = Uuid::now_v7();
        let mut company = scheduled(&owners);
        company
            .add_member(member, Role::Restricted, BTreeSet::new())
            .unwrap();
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle_removed(
                    &user_caller(member),
                    CancelRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(repository.events().is_empty());
        assert_eq!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .unwrap()
                .status(),
            CompanyPurgeStatus::Scheduled
        );
    }

    #[tokio::test]
    async fn the_removed_route_does_not_serve_an_active_company() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle_removed(
                    &user_caller(owners.asked),
                    CancelRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn the_removed_route_needs_a_logged_in_user() {
        let owners = owners();
        let mut company = scheduled(&owners);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle_removed(
                    &crate::application::usecases::fixtures::anonymous(),
                    CancelRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                    },
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn canceling_changes_only_the_company_of_the_actor() {
        let owners = owners();
        let company = scheduled(&owners);
        let other_owners = Owners {
            asked: Uuid::now_v7(),
            other: Uuid::now_v7(),
        };
        let mut other = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            other_owners.asked,
        )
        .unwrap();
        other
            .request_purge(other_owners.asked, Channel::Email)
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            company.clone(),
            other.clone(),
        ]));

        CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.other), CancelCompanyPurgeRequest)
            .await
            .unwrap();

        assert_eq!(repository.stored(other.id()).unwrap(), other);
        assert_eq!(repository.actions()[0].company_id, Some(company.id()));
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn a_cancel_at_the_same_time_as_another_change_is_a_conflict_that_writes_nothing() {
        let owners = owners();
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        repository.make_stale(company.id());

        let result = CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.other), CancelCompanyPurgeRequest)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert_eq!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .unwrap()
                .status(),
            CompanyPurgeStatus::Scheduled
        );
    }

    #[tokio::test]
    async fn audits_the_cancel_of_a_request_awaiting_its_code_without_a_message() {
        let owners = owners();
        let company = requested(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&owner_of(&company, owners.asked), CancelCompanyPurgeRequest)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.cancel");
        assert_eq!(action.before.as_ref().unwrap()["status"], "awaiting_code");
        assert_eq!(action.after.as_ref().unwrap()["status"], "canceled");
        assert_eq!(
            action.after.as_ref().unwrap()["canceled_by"],
            serde_json::json!(owners.asked)
        );
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_new_request_is_accepted_after_the_cancel() {
        use crate::application::repositories::fakes::user_repository::FakeUserRepository;
        use crate::application::usecases::company::request_purge::{
            RequestCompanyPurgeRequest, RequestCompanyPurgeUseCase,
        };
        use crate::application::usecases::fixtures::ana;

        let asking = ana();
        let owners = Owners {
            asked: asking.id(),
            other: Uuid::now_v7(),
        };
        let company = scheduled(&owners);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let users = Arc::new(FakeUserRepository::with(vec![asking]));
        let actor = owner_of(&company, owners.asked);
        CancelCompanyPurgeUseCase::new(repository.clone())
            .handle(&actor, CancelCompanyPurgeRequest)
            .await
            .unwrap();

        let again = RequestCompanyPurgeUseCase::new(users, repository.clone())
            .handle(
                &actor,
                RequestCompanyPurgeRequest {
                    channel: Channel::Email,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(again.status(), CompanyPurgeStatus::AwaitingCode);
        assert_eq!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .map(CompanyPurgeRequest::id),
            Some(again.id())
        );
    }

    #[tokio::test]
    async fn the_removed_route_does_not_cancel_for_a_stranger() {
        let owners = owners();
        let mut company = scheduled(&owners);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            CancelCompanyPurgeUseCase::new(repository.clone())
                .handle_removed(
                    &user_caller(Uuid::now_v7()),
                    CancelRemovedCompanyPurgeRequest {
                        company_id: company.id(),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert!(repository.events().is_empty());
    }
}
