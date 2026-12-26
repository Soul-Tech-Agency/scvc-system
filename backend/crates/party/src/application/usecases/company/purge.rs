use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, CompanyPurged, EventEnvelope, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, company_json};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_logo;

pub struct PurgeCompanyRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyResponse {
    pub data: Option<Company>,
}

pub struct PurgeCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyUseCase {
    pub fn new(
        company_repository: Arc<dyn CompanyRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_repository,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyRequest,
    ) -> Result<PurgeCompanyResponse, UseCaseError> {
        require_system(actor.caller())?;

        let company = self
            .company_repository
            .find_any(actor.company_id())
            .await?
            .filter(Company::is_exporting);
        let Some(company) = company else {
            self.company_repository.record_inbox(&request.inbox).await?;
            return Ok(PurgeCompanyResponse { data: None });
        };

        self.file_storage
            .delete_prefix(&company_logo::folder(company.id()))
            .await?;

        let action = ActionPerformed::new(actor, "party.company.purge", "company", company.id())
            .before(company_json(&company))
            .personal_fields(PERSONAL_FIELDS);
        let event = EventEnvelope::new(
            actor,
            &CompanyPurged {
                company_id: company.id(),
            },
        );
        let purged = self
            .company_repository
            .purge(&company, &action, &[event], &request.inbox)
            .await?;

        Ok(PurgeCompanyResponse {
            data: purged.then_some(company),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        company_logo, company_owned_by, decode, no_files, owner_of,
    };

    fn exporting(owner_id: Uuid) -> Company {
        let mut company = company_owned_by(owner_id);
        let request_id = company
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        let confirmed_at = Utc::now() - TimeDelta::hours(25);
        company
            .confirm_purge(request_id, owner_id, confirmed_at)
            .unwrap();
        company.start_purge(Utc::now()).unwrap();
        company
    }

    fn ready(company: &Company) -> (Actor, PurgeCompanyRequest) {
        (
            Actor::system(Some(Uuid::now_v7()), company.id()),
            PurgeCompanyRequest {
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "party.CompanyExportReady",
                },
            },
        )
    }

    #[tokio::test]
    async fn ac10_the_saved_export_purges_the_company_and_publishes_company_purged() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let (actor, request) = ready(&company);
        let inbox = request.inbox;

        let purged = PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(purged.id(), company.id());
        assert!(repository.stored(company.id()).is_none());
        assert_eq!(
            decode::<CompanyPurged>(&repository.events()[0]),
            CompanyPurged {
                company_id: company.id()
            }
        );
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn audits_the_purge_with_the_company_before_and_no_after() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let (actor, request) = ready(&company);

        PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company.purge");
        assert_eq!(action.entity, "company");
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(
            action.before.as_ref().unwrap()["document"],
            "11222333000181"
        );
        assert!(action.after.is_none());
        assert_eq!(action.personal_fields, ["/document"]);
    }

    #[tokio::test]
    async fn a_company_not_exporting_is_never_purged() {
        let owner_id = Uuid::now_v7();
        let mut removed = company_owned_by(owner_id);
        removed.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![removed.clone()]));
        let (actor, request) = ready(&removed);

        let response = PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.stored(removed.id()).is_some());
        assert!(repository.events().is_empty());
        assert_eq!(repository.inbox().len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_purges_once() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = PurgeCompanyUseCase::new(repository.clone(), no_files());
        let (actor, request) = ready(&company);
        let again = PurgeCompanyRequest {
            inbox: request.inbox,
        };

        usecase.handle(&actor, request).await.unwrap();
        let second = usecase.handle(&actor, again).await.unwrap();

        assert!(second.data.is_none());
        assert_eq!(repository.events().len(), 1);
        assert_eq!(repository.inbox().len(), 1);
    }

    #[tokio::test]
    async fn a_company_with_a_scheduled_purge_that_has_not_started_is_never_purged() {
        let owner_id = Uuid::now_v7();
        let mut scheduled = company_owned_by(owner_id);
        let request_id = scheduled
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        scheduled
            .confirm_purge(request_id, owner_id, Utc::now())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![scheduled.clone()]));
        let (actor, request) = ready(&scheduled);

        let response = PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.stored(scheduled.id()).is_some());
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert_eq!(repository.inbox().len(), 1);
    }

    #[tokio::test]
    async fn another_event_after_the_purge_records_only_its_inbox_entry() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = PurgeCompanyUseCase::new(repository.clone(), no_files());
        let (actor, first) = ready(&company);
        let (_, second) = ready(&company);

        usecase.handle(&actor, first).await.unwrap();
        let again = usecase.handle(&actor, second).await.unwrap();

        assert!(again.data.is_none());
        assert_eq!(repository.events().len(), 1);
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(repository.inbox().len(), 2);
    }

    #[tokio::test]
    async fn purging_a_company_leaves_the_other_exporting_companies() {
        let company = exporting(Uuid::now_v7());
        let other = {
            let owner_id = Uuid::now_v7();
            let mut other = Company::new(
                "Fazenda",
                shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
                shared_kernel::value_objects::CompanyKind::Farm,
                owner_id,
            )
            .unwrap();
            let request_id = other.request_purge(owner_id, Channel::Email).unwrap().id();
            other
                .confirm_purge(request_id, owner_id, Utc::now() - TimeDelta::hours(25))
                .unwrap();
            other.start_purge(Utc::now()).unwrap();
            other
        };
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            company.clone(),
            other.clone(),
        ]));
        let (actor, request) = ready(&company);

        PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap();

        assert!(repository.stored(company.id()).is_none());
        assert_eq!(repository.stored(other.id()).unwrap(), other);
        assert_eq!(repository.actions()[0].company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn a_purge_at_the_same_time_as_another_change_is_a_conflict_that_deletes_nothing() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        repository.make_stale(company.id());
        let (actor, request) = ready(&company);

        let result = PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(repository.stored(company.id()).is_some());
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
        assert!(repository.inbox().is_empty());
    }

    #[tokio::test]
    async fn the_purge_is_recorded_as_the_system_in_the_purged_company() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let (actor, request) = ready(&company);

        PurgeCompanyUseCase::new(repository.clone(), no_files())
            .handle(&actor, request)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::System);
        assert_eq!(action.entity_id, company.id());
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(
            repository.events()[0].actor,
            shared_kernel::CallerKind::System
        );
        assert_eq!(
            decode::<CompanyPurged>(&repository.events()[0]).company_id,
            company.id()
        );
    }

    #[tokio::test]
    async fn only_the_system_purges_a_company() {
        let owner_id = Uuid::now_v7();
        let company = exporting(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let (_, request) = ready(&company);

        assert!(matches!(
            PurgeCompanyUseCase::new(repository.clone(), no_files())
                .handle(&owner_of(&company, owner_id), request)
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(repository.stored(company.id()).is_some());
    }

    #[tokio::test]
    async fn the_files_of_the_company_go_before_its_rows_and_only_its_own() {
        let company = exporting(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let storage = no_files();
        let other = company_logo(Uuid::now_v7(), 1);
        for logo in [&company_logo(company.id(), 1), &other] {
            for key in logo.keys() {
                storage.insert(&key, b"logo");
            }
        }
        let usecase = PurgeCompanyUseCase::new(repository.clone(), storage.clone());
        let (actor, request) = ready(&company);
        let again = PurgeCompanyRequest {
            inbox: request.inbox,
        };
        storage.fail_deletes(true);

        assert!(usecase.handle(&actor, request).await.is_err());
        assert!(repository.stored(company.id()).is_some());
        assert!(repository.inbox().is_empty());

        storage.fail_deletes(false);
        usecase.handle(&actor, again).await.unwrap();
        assert!(repository.stored(company.id()).is_none());
        assert_eq!(storage.keys(), other.keys());
    }
}
