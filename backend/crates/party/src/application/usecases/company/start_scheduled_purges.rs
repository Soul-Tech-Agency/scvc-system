use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    ActionPerformed, CompanyExportRequested, CompanyPurgeCanceled, CompanyRemoved, EventEnvelope,
};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError, root_cause};
use uuid::Uuid;

use super::{purge_request_json, purge_request_subjects};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::company::{Company, PurgeStart};
use crate::enterprise::entities::company_purge_request::CompanyPurgeRequest;

pub struct StartScheduledCompanyPurgesRequest;

pub struct StartScheduledCompanyPurgesResponse {
    pub data: Vec<CompanyPurgeRequest>,
}

pub struct StartScheduledCompanyPurgesUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl StartScheduledCompanyPurgesUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: StartScheduledCompanyPurgesRequest,
    ) -> Result<StartScheduledCompanyPurgesResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let mut handled = Vec::new();
        for company_id in self
            .company_repository
            .list_due_purge_company_ids(now)
            .await?
        {
            match self.start(caller, company_id, now).await {
                Ok(Some(request)) => handled.push(request),
                Ok(None) | Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => {}
                Err(error) => {
                    tracing::error!(
                        company_id = %company_id,
                        error = %root_cause(&error),
                        "the scheduled company purge could not start"
                    );
                }
            }
        }

        Ok(StartScheduledCompanyPurgesResponse { data: handled })
    }

    async fn start(
        &self,
        caller: &Caller,
        company_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<CompanyPurgeRequest>, UseCaseError> {
        let Some(mut company) = self.company_repository.find_any(company_id).await? else {
            return Ok(None);
        };
        let Some(before) = company.purge_request().map(purge_request_json) else {
            return Ok(None);
        };
        let Some(start) = company.start_purge(now) else {
            return Ok(None);
        };
        let Some(request) = company.purge_request().cloned() else {
            return Ok(None);
        };

        let actor = Actor::system(caller.request_id(), company.id());
        let (action, events) = match start {
            PurgeStart::Canceled => (
                "party.company_purge_request.cancel",
                vec![EventEnvelope::new(
                    &actor,
                    &CompanyPurgeCanceled {
                        company_id: company.id(),
                        company_name: company.name().to_string(),
                        canceled_by: None,
                    },
                )],
            ),
            PurgeStart::Started { removed_now } => (
                "party.company_purge_request.start",
                started_events(&actor, &company, &request, removed_now),
            ),
        };
        let action = ActionPerformed::new(&actor, action, "company_purge_request", request.id())
            .before(before)
            .after(purge_request_json(&request))
            .subject_ids(purge_request_subjects(&request));

        self.company_repository
            .save(&company, &action, &events)
            .await?;
        Ok(Some(request))
    }
}

fn started_events(
    actor: &Actor,
    company: &Company,
    request: &CompanyPurgeRequest,
    removed_now: bool,
) -> Vec<EventEnvelope> {
    let removed = removed_now.then(|| {
        EventEnvelope::new(
            actor,
            &CompanyRemoved {
                company_id: company.id(),
            },
        )
    });
    let owner_ids = if request.owner_ids().is_empty() {
        company.owner_ids()
    } else {
        request.owner_ids().to_vec()
    };
    let export = EventEnvelope::new(
        actor,
        &CompanyExportRequested {
            purge_request_id: request.id(),
            company_id: company.id(),
            company_name: company.name().to_string(),
            requested_by: request.requested_by(),
            owner_ids,
        },
    );
    removed.into_iter().chain([export]).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{DateTime, TimeDelta};
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::{Channel, CompanyKind, Document};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{company_owned_by, decode, user_caller};
    use crate::enterprise::entities::company::CompanyRecord;
    use crate::enterprise::entities::company_purge_request::CompanyPurgeRequestRecord;
    use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;
    use crate::enterprise::value_objects::member::role::Role;

    fn scheduled_at(mut company: Company, owner_id: Uuid, confirmed_at: DateTime<Utc>) -> Company {
        let request_id = company
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        company
            .confirm_purge(request_id, owner_id, confirmed_at)
            .unwrap();
        company
    }

    fn due(owner_id: Uuid) -> Company {
        scheduled_at(
            company_owned_by(owner_id),
            owner_id,
            Utc::now() - TimeDelta::hours(25),
        )
    }

    fn system() -> Caller {
        Caller::system(Some(Uuid::now_v7()))
    }

    #[tokio::test]
    async fn ac9_a_due_purge_removes_the_company_and_asks_for_the_export() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let company = scheduled_at(company, owner_id, Utc::now() - TimeDelta::hours(25));
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let started = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(started.len(), 1);
        assert_eq!(started[0].status(), CompanyPurgeStatus::Exporting);
        let stored = repository.stored(company.id()).unwrap();
        assert!(stored.deleted_at().is_some());
        assert!(stored.is_exporting());
        let events = repository.events();
        assert_eq!(
            decode::<CompanyRemoved>(&events[0]),
            CompanyRemoved {
                company_id: company.id()
            }
        );
        assert_eq!(
            decode::<CompanyExportRequested>(&events[1]),
            CompanyExportRequested {
                purge_request_id: started[0].id(),
                company_id: company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                requested_by: owner_id,
                owner_ids: vec![owner_id, other_owner],
            }
        );
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.start");
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.after.as_ref().unwrap()["status"], "exporting");
    }

    #[tokio::test]
    async fn the_export_goes_to_the_owners_of_the_request_not_to_those_of_the_start() {
        let (owner_id, removed_later) = (Uuid::now_v7(), Uuid::now_v7());
        let mut company = company_owned_by(owner_id);
        company
            .add_member(removed_later, Role::Owner, BTreeSet::new())
            .unwrap();
        let mut company = scheduled_at(company, owner_id, Utc::now() - TimeDelta::hours(25));
        company.remove_member_of(removed_later).unwrap();
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        let requested = decode::<CompanyExportRequested>(&repository.events()[1]);
        assert_eq!(requested.owner_ids, [owner_id, removed_later]);
    }

    #[tokio::test]
    async fn a_request_from_before_the_rule_takes_the_owners_of_the_start() {
        let (owner_id, other_owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut current = company_owned_by(owner_id);
        current
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let company = Company::restore(CompanyRecord {
            id: current.id(),
            name: current.name().to_string(),
            document: current.document().clone(),
            kind: current.kind(),
            assistant_enabled: current.assistant_enabled(),
            version: current.version(),
            created_at: current.created_at(),
            deleted_at: None,
            members: current.members().to_vec(),
            purge_request: Some(
                CompanyPurgeRequest::restore(CompanyPurgeRequestRecord {
                    id: Uuid::now_v7(),
                    company_id: current.id(),
                    requested_by: owner_id,
                    requested_by_name: None,
                    channel: Channel::Email,
                    status: CompanyPurgeStatus::Scheduled,
                    purge_at: Some(Utc::now() - TimeDelta::hours(1)),
                    canceled_by: None,
                    owner_ids: Vec::new(),
                    created_at: Utc::now() - TimeDelta::hours(25),
                })
                .unwrap(),
            ),
        })
        .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        let requested = decode::<CompanyExportRequested>(&repository.events()[1]);
        assert_eq!(requested.owner_ids, [owner_id, other_owner]);
    }

    #[tokio::test]
    async fn a_removed_company_only_asks_for_the_export() {
        let owner_id = Uuid::now_v7();
        let mut company = due(owner_id);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        let types: Vec<String> = repository
            .events()
            .iter()
            .map(|event| event.event_type.clone())
            .collect();
        assert_eq!(types, ["CompanyExportRequested"]);
    }

    #[tokio::test]
    async fn ac8_cancels_when_whoever_asked_is_no_longer_an_owner() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = due(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company
            .change_member_access(asked, Role::Restricted, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled[0].status(), CompanyPurgeStatus::Canceled);
        assert!(handled[0].canceled_by().is_none());
        assert_eq!(
            decode::<CompanyPurgeCanceled>(&repository.events()[0]),
            CompanyPurgeCanceled {
                company_id: company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                canceled_by: None,
            }
        );
        assert_eq!(repository.events().len(), 1);
        assert_eq!(
            repository.actions()[0].action,
            "party.company_purge_request.cancel"
        );
        let stored = repository.stored(company.id()).unwrap();
        assert!(stored.deleted_at().is_none());
        assert!(stored.purge_request().is_none());
    }

    #[tokio::test]
    async fn a_purge_not_yet_due_is_left_alone() {
        let owner_id = Uuid::now_v7();
        let company = scheduled_at(
            company_owned_by(owner_id),
            owner_id,
            Utc::now() - TimeDelta::hours(23),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert!(handled.is_empty());
        assert!(repository.events().is_empty());
        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .deleted_at()
                .is_none()
        );
    }

    #[tokio::test]
    async fn handles_every_due_purge_once() {
        let first_owner = Uuid::now_v7();
        let second_owner = Uuid::now_v7();
        let first = due(first_owner);
        let second = scheduled_at(
            Company::new(
                "Fazenda",
                Document::new("11444777000161").unwrap(),
                CompanyKind::Farm,
                second_owner,
            )
            .unwrap(),
            second_owner,
            Utc::now() - TimeDelta::hours(30),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![first, second]));
        let usecase = StartScheduledCompanyPurgesUseCase::new(repository.clone());

        let handled = usecase
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;
        let again = usecase
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled.len(), 2);
        assert!(again.is_empty());
        assert_eq!(repository.events().len(), 4);
    }

    #[tokio::test]
    async fn audits_the_start_with_the_request_before_and_after() {
        let owner_id = Uuid::now_v7();
        let company = due(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let started = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.start");
        assert_eq!(action.entity, "company_purge_request");
        assert_eq!(action.entity_id, started[0].id());
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.before.as_ref().unwrap()["status"], "scheduled");
        assert_eq!(action.after.as_ref().unwrap()["status"], "exporting");
        assert_eq!(
            action.before.as_ref().unwrap()["purge_at"],
            action.after.as_ref().unwrap()["purge_at"]
        );
        assert!(action.personal_fields.is_empty());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn audits_the_cancel_by_the_system_without_who_canceled() {
        let owner_id = Uuid::now_v7();
        let mut company = due(owner_id);
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company.remove_member(asked).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company_purge_request.cancel");
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.before.as_ref().unwrap()["status"], "scheduled");
        assert_eq!(action.after.as_ref().unwrap()["status"], "canceled");
        assert!(action.after.as_ref().unwrap()["canceled_by"].is_null());
    }

    #[tokio::test]
    async fn a_request_whose_owners_were_all_purged_is_canceled_without_an_export() {
        let (owner_id, other_owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut company = company_owned_by(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let mut company = scheduled_at(company, owner_id, Utc::now() - TimeDelta::hours(25));
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();
        for user_id in [owner_id, other_owner] {
            company.purge_members_of(user_id).unwrap();
        }
        assert!(company.purge_request().unwrap().owner_ids().is_empty());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company]));

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled[0].status(), CompanyPurgeStatus::Canceled);
        let types: Vec<String> = repository
            .events()
            .iter()
            .map(|event| event.event_type.clone())
            .collect();
        assert_eq!(types, ["CompanyPurgeCanceled"]);
    }

    #[tokio::test]
    async fn a_removed_company_whose_requester_left_is_canceled_and_stays_removed() {
        let owner_id = Uuid::now_v7();
        let mut company = due(owner_id);
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();
        company.remove();
        let removed_at = company.deleted_at();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company.remove_member(asked).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled[0].status(), CompanyPurgeStatus::Canceled);
        let types: Vec<String> = repository
            .events()
            .iter()
            .map(|event| event.event_type.clone())
            .collect();
        assert_eq!(types, ["CompanyPurgeCanceled"]);
        assert_eq!(
            repository.stored(company.id()).unwrap().deleted_at(),
            removed_at
        );
    }

    #[tokio::test]
    async fn a_conflict_on_one_company_leaves_it_for_the_next_run_and_does_not_stop_the_others() {
        let first_owner = Uuid::now_v7();
        let second_owner = Uuid::now_v7();
        let first = due(first_owner);
        let second = scheduled_at(
            Company::new(
                "Fazenda",
                Document::new("11444777000161").unwrap(),
                CompanyKind::Farm,
                second_owner,
            )
            .unwrap(),
            second_owner,
            Utc::now() - TimeDelta::hours(30),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));
        repository.make_stale(first.id());

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled.len(), 1);
        assert_eq!(handled[0].company_id(), second.id());
        let untouched = repository.stored(first.id()).unwrap();
        assert!(untouched.deleted_at().is_none());
        assert_eq!(
            untouched.purge_request().unwrap().status(),
            CompanyPurgeStatus::Scheduled
        );
        assert!(
            repository
                .actions()
                .iter()
                .all(|action| action.company_id == Some(second.id()))
        );
        assert!(repository.stored(second.id()).unwrap().is_exporting());
    }

    #[tokio::test]
    async fn a_company_that_fails_to_load_is_skipped_and_the_others_still_start() {
        let first_owner = Uuid::now_v7();
        let second_owner = Uuid::now_v7();
        let first = due(first_owner);
        let second = scheduled_at(
            Company::new(
                "Fazenda",
                Document::new("11444777000161").unwrap(),
                CompanyKind::Farm,
                second_owner,
            )
            .unwrap(),
            second_owner,
            Utc::now() - TimeDelta::hours(30),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));
        repository.make_corrupt(first.id());

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled.len(), 1);
        assert_eq!(handled[0].company_id(), second.id());
        assert!(repository.stored(second.id()).unwrap().is_exporting());
        let untouched = repository.stored(first.id()).unwrap();
        assert!(untouched.deleted_at().is_none());
        assert_eq!(
            untouched.purge_request().unwrap().status(),
            CompanyPurgeStatus::Scheduled
        );
    }

    #[tokio::test]
    async fn the_start_and_the_cancel_have_whoever_asked_as_subject() {
        let started_owner = Uuid::now_v7();
        let started = due(started_owner);
        let left_owner = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut left = scheduled_at(
            Company::new(
                "Fazenda",
                Document::new("11444777000161").unwrap(),
                CompanyKind::Farm,
                left_owner,
            )
            .unwrap(),
            left_owner,
            Utc::now() - TimeDelta::hours(30),
        );
        left.add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = left.active_member_of(left_owner).unwrap().id();
        left.remove_member(asked).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            started.clone(),
            left.clone(),
        ]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        let actions = repository.actions();
        let subjects_of = |company_id: Uuid| {
            actions
                .iter()
                .find(|action| action.company_id == Some(company_id))
                .unwrap()
                .subject_ids
                .clone()
        };
        assert_eq!(subjects_of(started.id()), [started_owner]);
        assert_eq!(subjects_of(left.id()), [left_owner]);
    }

    #[tokio::test]
    async fn only_the_due_purge_is_touched() {
        let due_owner = Uuid::now_v7();
        let waiting_owner = Uuid::now_v7();
        let asking_owner = Uuid::now_v7();
        let plain_owner = Uuid::now_v7();
        let due_company = due(due_owner);
        let farm = |document: &str, owner: Uuid| {
            Company::new(
                "Fazenda",
                Document::new(document).unwrap(),
                CompanyKind::Farm,
                owner,
            )
            .unwrap()
        };
        let waiting = scheduled_at(
            farm("11444777000161", waiting_owner),
            waiting_owner,
            Utc::now() - TimeDelta::hours(1),
        );
        let mut asking = farm("52998224725", asking_owner);
        asking.request_purge(asking_owner, Channel::Email).unwrap();
        let plain = farm("12345678909", plain_owner);
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            due_company.clone(),
            waiting.clone(),
            asking.clone(),
            plain.clone(),
        ]));

        let handled = StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(handled.len(), 1);
        assert_eq!(handled[0].company_id(), due_company.id());
        for untouched in [waiting, asking, plain] {
            assert_eq!(repository.stored(untouched.id()).unwrap(), untouched);
        }
    }

    #[tokio::test]
    async fn starting_keeps_every_member_for_the_export() {
        let owner_id = Uuid::now_v7();
        let mut company = due(owner_id);
        company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        StartScheduledCompanyPurgesUseCase::new(repository.clone())
            .handle(&system(), StartScheduledCompanyPurgesRequest)
            .await
            .unwrap();

        assert_eq!(
            repository.stored(company.id()).unwrap().members(),
            company.members()
        );
    }

    #[tokio::test]
    async fn only_the_system_starts_purges() {
        let owner_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyRepository::with(vec![due(owner_id)]));

        assert!(matches!(
            StartScheduledCompanyPurgesUseCase::new(repository.clone())
                .handle(&user_caller(owner_id), StartScheduledCompanyPurgesRequest)
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(repository.events().is_empty());
    }
}
