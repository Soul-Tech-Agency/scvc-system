use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, CompanyPurgeScheduled, EventEnvelope, InboxEntry};
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use super::{purge_request_json, purge_request_subjects};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::company_purge_request::CompanyPurgeRequest;

pub struct ConfirmCompanyPurgeRequest {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
    pub confirmed_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct ConfirmCompanyPurgeResponse {
    pub data: Option<CompanyPurgeRequest>,
}

pub struct ConfirmCompanyPurgeUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl ConfirmCompanyPurgeUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmCompanyPurgeRequest,
    ) -> Result<ConfirmCompanyPurgeResponse, UseCaseError> {
        require_system(caller)?;

        let Some(mut company) = self
            .company_repository
            .find_by_purge_request(request.purge_request_id)
            .await?
        else {
            return self.skip(&request.inbox).await;
        };
        let Some(before) = company
            .purge_request()
            .filter(|pending| pending.id() == request.purge_request_id)
            .map(purge_request_json)
        else {
            return self.skip(&request.inbox).await;
        };
        let Some(scheduled) = company
            .confirm_purge(
                request.purge_request_id,
                request.user_id,
                request.confirmed_at,
            )
            .cloned()
        else {
            return self.skip(&request.inbox).await;
        };
        let Some(purge_at) = scheduled.purge_at() else {
            return self.skip(&request.inbox).await;
        };

        let actor = Actor::system(caller.request_id(), company.id());
        let action = ActionPerformed::new(
            &actor,
            "party.company_purge_request.confirm",
            "company_purge_request",
            scheduled.id(),
        )
        .before(before)
        .after(purge_request_json(&scheduled))
        .subject_ids(purge_request_subjects(&scheduled));
        let event = EventEnvelope::new(
            &actor,
            &CompanyPurgeScheduled {
                company_id: company.id(),
                company_name: company.name().to_string(),
                requested_by: scheduled.requested_by(),
                purge_at,
            },
        );
        let saved = self
            .company_repository
            .save_with_inbox(&company, &action, &[event], &request.inbox)
            .await?;

        Ok(ConfirmCompanyPurgeResponse {
            data: saved.then_some(scheduled),
        })
    }

    async fn skip(&self, inbox: &InboxEntry) -> Result<ConfirmCompanyPurgeResponse, UseCaseError> {
        self.company_repository.record_inbox(inbox).await?;
        Ok(ConfirmCompanyPurgeResponse { data: None })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::TimeDelta;
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{company_owned_by, decode, user_caller};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;
    use crate::enterprise::value_objects::member::role::Role;

    fn requested(owner_id: Uuid) -> Company {
        let mut company = company_owned_by(owner_id);
        company.request_purge(owner_id, Channel::Email).unwrap();
        company
    }

    fn confirmed(company: &Company, user_id: Uuid) -> ConfirmCompanyPurgeRequest {
        ConfirmCompanyPurgeRequest {
            purge_request_id: company.purge_request().unwrap().id(),
            user_id,
            confirmed_at: Utc::now(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.CompanyPurgeConfirmed",
            },
        }
    }

    fn system() -> Caller {
        Caller::system(Some(Uuid::now_v7()))
    }

    #[tokio::test]
    async fn ac3_the_code_schedules_the_purge_24_hours_after_the_confirmation_and_the_owners_are_told()
     {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let confirmed_at = Utc::now() - TimeDelta::minutes(30);
        let request = ConfirmCompanyPurgeRequest {
            confirmed_at,
            ..confirmed(&company, owner_id)
        };
        let inbox = request.inbox;

        let scheduled = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(scheduled.status(), CompanyPurgeStatus::Scheduled);
        let purge_at = scheduled.purge_at().unwrap();
        assert_eq!(purge_at, confirmed_at + TimeDelta::hours(24));
        assert_eq!(
            decode::<CompanyPurgeScheduled>(&repository.events()[0]),
            CompanyPurgeScheduled {
                company_id: company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                requested_by: owner_id,
                purge_at,
            }
        );
        assert_eq!(repository.inbox(), [inbox]);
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
    async fn audits_the_confirmation_as_the_system_in_the_company() {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.confirm");
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.before.as_ref().unwrap()["status"], "awaiting_code");
        assert_eq!(action.after.as_ref().unwrap()["status"], "scheduled");
    }

    #[tokio::test]
    async fn the_confirmation_has_whoever_asked_as_subject() {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert_eq!(repository.actions()[0].subject_ids, [owner_id]);
    }

    #[tokio::test]
    async fn an_unknown_or_replaced_request_records_only_the_inbox_entry() {
        let owner_id = Uuid::now_v7();
        let mut company = requested(owner_id);
        let old = confirmed(&company, owner_id);
        company.request_purge(owner_id, Channel::WhatsApp).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let inbox = old.inbox;

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), old)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn a_code_of_another_user_schedules_nothing() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = requested(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, other_owner))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
        assert_eq!(repository.inbox().len(), 1);
    }

    #[tokio::test]
    async fn whoever_asked_must_still_be_an_owner() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = requested(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company
            .change_member_access(asked, Role::Restricted, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_company_is_scheduled_too() {
        let owner_id = Uuid::now_v7();
        let mut company = requested(owner_id);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert!(response.data.is_some());
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_schedules_once() {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = ConfirmCompanyPurgeUseCase::new(repository.clone());
        let request = confirmed(&company, owner_id);
        let again = ConfirmCompanyPurgeRequest {
            purge_request_id: request.purge_request_id,
            user_id: request.user_id,
            confirmed_at: request.confirmed_at,
            inbox: request.inbox,
        };

        usecase.handle(&system(), request).await.unwrap();
        let second = usecase.handle(&system(), again).await.unwrap();

        assert!(second.data.is_none());
        assert_eq!(repository.events().len(), 1);
        assert_eq!(repository.inbox().len(), 1);
    }

    fn another_event(request: &ConfirmCompanyPurgeRequest) -> ConfirmCompanyPurgeRequest {
        ConfirmCompanyPurgeRequest {
            purge_request_id: request.purge_request_id,
            user_id: request.user_id,
            confirmed_at: request.confirmed_at + TimeDelta::hours(1),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.CompanyPurgeConfirmed",
            },
        }
    }

    #[tokio::test]
    async fn another_confirmation_of_a_scheduled_request_changes_nothing() {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = ConfirmCompanyPurgeUseCase::new(repository.clone());
        let first = confirmed(&company, owner_id);
        let second = another_event(&first);
        let (first_inbox, second_inbox) = (first.inbox, second.inbox);
        let purge_at = first.confirmed_at + TimeDelta::hours(24);

        usecase.handle(&system(), first).await.unwrap();
        let again = usecase.handle(&system(), second).await.unwrap();

        assert!(again.data.is_none());
        assert_eq!(repository.events().len(), 1);
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .unwrap()
                .purge_at(),
            Some(purge_at)
        );
        assert_eq!(repository.inbox(), [first_inbox, second_inbox]);
    }

    #[tokio::test]
    async fn a_confirmation_after_the_request_was_canceled_schedules_nothing() {
        let owner_id = Uuid::now_v7();
        let mut company = requested(owner_id);
        let late = confirmed(&company, owner_id);
        company.cancel_purge(owner_id).unwrap().unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        repository
            .save(
                &company,
                &ActionPerformed::new(
                    &Actor::system(None, company.id()),
                    "party.test",
                    "company",
                    company.id(),
                ),
                &[],
            )
            .await
            .unwrap();
        let inbox = late.inbox;

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), late)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .is_none()
        );
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn an_exporting_request_is_not_scheduled_again() {
        let owner_id = Uuid::now_v7();
        let mut company = requested(owner_id);
        let request_id = company.purge_request().unwrap().id();
        let confirmed_at = Utc::now() - TimeDelta::hours(25);
        company
            .confirm_purge(request_id, owner_id, confirmed_at)
            .unwrap();
        company.start_purge(Utc::now()).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
        assert!(repository.stored(company.id()).unwrap().is_exporting());
    }

    #[tokio::test]
    async fn the_confirmation_leaves_the_company_and_its_members_as_they_were() {
        let owner_id = Uuid::now_v7();
        let mut company = requested(owner_id);
        company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        let stored = repository.stored(company.id()).unwrap();
        assert_eq!(stored.members(), company.members());
        assert_eq!(stored.name(), company.name());
        assert!(stored.deleted_at().is_none());
    }

    #[tokio::test]
    async fn a_member_who_left_cannot_confirm() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = requested(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company.remove_member(asked).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.events().is_empty());
        assert_eq!(repository.inbox().len(), 1);
    }

    #[tokio::test]
    async fn a_confirmation_at_the_same_time_as_another_change_is_a_conflict_that_records_nothing()
    {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        repository.make_stale(company.id());

        let result = ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox().is_empty());
    }

    #[tokio::test]
    async fn confirming_schedules_only_the_company_of_the_request() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let company = requested(owner_id);
        let mut other = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            other_owner,
        )
        .unwrap();
        other.request_purge(other_owner, Channel::Email).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            company.clone(),
            other.clone(),
        ]));

        ConfirmCompanyPurgeUseCase::new(repository.clone())
            .handle(&system(), confirmed(&company, owner_id))
            .await
            .unwrap();

        assert_eq!(repository.stored(other.id()).unwrap(), other);
        assert_eq!(repository.actions()[0].company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn only_the_system_confirms() {
        let owner_id = Uuid::now_v7();
        let company = requested(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            ConfirmCompanyPurgeUseCase::new(repository.clone())
                .handle(&user_caller(owner_id), confirmed(&company, owner_id))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(repository.inbox().is_empty());
    }
}
