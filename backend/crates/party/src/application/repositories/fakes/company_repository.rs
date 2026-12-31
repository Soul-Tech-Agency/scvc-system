use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::company_repository::{
    CompanyRepository, check_created,
};
use crate::enterprise::entities::company::{Company, CompanyRecord};
use crate::enterprise::entities::member::Member;
use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;

#[derive(Default)]
pub struct FakeCompanyRepository {
    companies: Mutex<Vec<Company>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Mutex<Vec<InboxEntry>>,
    stale: Mutex<Vec<Uuid>>,
    corrupt: Mutex<Vec<Uuid>>,
    canceled: Mutex<Vec<Company>>,
}

impl FakeCompanyRepository {
    pub fn with(companies: Vec<Company>) -> Self {
        Self {
            companies: Mutex::new(companies),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<Company> {
        self.companies
            .lock()
            .unwrap()
            .iter()
            .find(|company| company.id() == id)
            .cloned()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn inbox(&self) -> Vec<InboxEntry> {
        self.inbox.lock().unwrap().clone()
    }

    pub fn make_stale(&self, company_id: Uuid) {
        self.stale.lock().unwrap().push(company_id);
    }

    pub fn make_corrupt(&self, company_id: Uuid) {
        self.corrupt.lock().unwrap().push(company_id);
    }

    fn all(&self) -> Vec<Company> {
        self.companies.lock().unwrap().clone()
    }

    fn log(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }

    fn record_entry(&self, entry: &InboxEntry) -> bool {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.contains(entry) {
            return false;
        }
        inbox.push(*entry);
        true
    }

    fn store(&self, company: &Company) -> Result<(), RepositoryError> {
        if self.stale.lock().unwrap().contains(&company.id()) {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        }
        let mut companies = self.companies.lock().unwrap();
        let Some(index) = companies.iter().position(|stored| {
            stored.id() == company.id() && stored.version() == company.version()
        }) else {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        };
        if has_a_user_twice(company) {
            return Err(RepositoryError::Conflict(
                "party.members_company_user_key".to_string(),
            ));
        }
        companies[index] = with_version(company, company.version() + 1)?;
        if company
            .purge_request()
            .is_some_and(|request| request.status() == CompanyPurgeStatus::Canceled)
        {
            self.canceled.lock().unwrap().push(company.clone());
        }
        Ok(())
    }
}

fn creator(company: &Company) -> Option<Uuid> {
    company.members().first().map(Member::user_id)
}

fn has_a_user_twice(company: &Company) -> bool {
    let mut seen = std::collections::HashSet::new();
    company
        .members()
        .iter()
        .filter(|member| member.is_active())
        .any(|member| !seen.insert(member.user_id()))
}

fn with_version(company: &Company, version: i64) -> Result<Company, RepositoryError> {
    Company::restore(CompanyRecord {
        id: company.id(),
        name: company.name().to_string(),
        document: company.document().clone(),
        kind: company.kind(),
        assistant_enabled: company.assistant_enabled(),
        version,
        created_at: company.created_at(),
        deleted_at: company.deleted_at(),
        members: company.members().to_vec(),
        purge_request: company
            .purge_request()
            .filter(|request| request.status() != CompanyPurgeStatus::Canceled)
            .cloned(),
    })
    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

#[async_trait]
impl CompanyRepository for FakeCompanyRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|company| company.id() == id && company.deleted_at().is_none()))
    }

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let mut companies: Vec<Company> = self
            .all()
            .into_iter()
            .filter(|company| {
                company.deleted_at().is_none() && company.active_member_of(user_id).is_some()
            })
            .collect();
        companies.sort_by_key(|company| std::cmp::Reverse((company.created_at(), company.id())));
        Ok(paginate(companies, page))
    }

    async fn list_with_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|company| {
                company
                    .members()
                    .iter()
                    .any(|member| member.user_id() == user_id)
            })
            .collect())
    }

    async fn document_taken(&self, document: &Document) -> Result<bool, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .any(|company| company.deleted_at().is_none() && company.document() == document))
    }

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut companies = self.companies.lock().unwrap();
        let created: Vec<&Company> = companies
            .iter()
            .filter(|stored| creator(stored) == creator(company))
            .collect();
        let since = company.created_at() - TimeDelta::hours(24);
        let last_day = created.iter().filter(|stored| stored.created_at() > since);
        let kept = created
            .iter()
            .filter(|stored| stored.deleted_at().is_none());
        check_created(last_day.count() as i64, kept.count() as i64)?;
        let taken = companies.iter().any(|stored| {
            stored.id() == company.id()
                || (stored.deleted_at().is_none()
                    && company.deleted_at().is_none()
                    && stored.document() == company.document())
        });
        if taken || has_a_user_twice(company) {
            return Err(RepositoryError::Conflict("party.companies".to_string()));
        }
        companies.push(company.clone());
        drop(companies);
        self.log(action, &[]);
        Ok(())
    }

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.store(company)?;
        self.log(action, events);
        Ok(())
    }

    async fn find_any(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        if self.corrupt.lock().unwrap().contains(&id) {
            return Err(RepositoryError::Unexpected("corrupt company row".into()));
        }
        Ok(self.stored(id))
    }

    async fn find_by_purge_request(
        &self,
        purge_request_id: Uuid,
    ) -> Result<Option<Company>, RepositoryError> {
        Ok(self.all().into_iter().find(|company| {
            company
                .purge_request()
                .is_some_and(|request| request.id() == purge_request_id)
        }))
    }

    async fn save_purge_request(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if let Some(request) = company.purge_request() {
            let since = request.created_at() - chrono::TimeDelta::hours(24);
            let others = self
                .all()
                .iter()
                .filter(|stored| stored.id() != company.id())
                .chain(self.canceled.lock().unwrap().iter())
                .filter_map(Company::purge_request)
                .filter(|other| {
                    other.requested_by() == request.requested_by() && other.created_at() > since
                })
                .count();
            if others as i64
                >= crate::enterprise::entities::company_purge_request::PURGE_REQUESTS_A_DAY
            {
                return Ok(false);
            }
        }
        self.save(company, action, events).await?;
        Ok(true)
    }

    async fn list_removed_owned_by(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let mut companies: Vec<Company> = self
            .all()
            .into_iter()
            .filter(|company| {
                company.deleted_at().is_some()
                    && company
                        .active_member_of(user_id)
                        .is_some_and(|member| member.is_owner())
            })
            .collect();
        companies.sort_by_key(|company| std::cmp::Reverse((company.deleted_at(), company.id())));
        Ok(paginate(companies, page))
    }

    async fn list_due_purge_company_ids(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|company| {
                company
                    .purge_request()
                    .is_some_and(|request| request.is_due(now))
            })
            .map(|company| company.id())
            .collect())
    }

    async fn save_with_inbox(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if self.inbox.lock().unwrap().contains(inbox) {
            return Ok(false);
        }
        self.store(company)?;
        self.record_entry(inbox);
        self.log(action, events);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.record_entry(inbox);
        Ok(())
    }

    async fn purge(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if self.inbox.lock().unwrap().contains(inbox) {
            return Ok(false);
        }
        if self.stale.lock().unwrap().contains(&company.id()) {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        }
        let mut companies = self.companies.lock().unwrap();
        let Some(index) = companies.iter().position(|stored| {
            stored.id() == company.id() && stored.version() == company.version()
        }) else {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        };
        companies.remove(index);
        drop(companies);
        self.record_entry(inbox);
        self.log(action, events);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::application::usecases::fixtures::{anonymous, company_owned_by};
    use crate::enterprise::value_objects::member::role::Role;

    fn action(company: &Company) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.company.test", "company", company.id())
    }

    #[tokio::test]
    async fn save_bumps_the_stored_version() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);

        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();

        assert_eq!(repository.stored(company.id()).unwrap().version(), 2);
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict_that_writes_nothing() {
        let mut company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();
        company.rename("Segunda").unwrap();

        let stale = repository.save(&company, &action(&company), &[]).await;

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            repository.stored(company.id()).unwrap().name(),
            "Cerealista Boa Safra"
        );
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_company_made_stale_conflicts_on_save_and_writes_nothing() {
        let company = company_owned_by(Uuid::now_v7());
        let other = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone(), other.clone()]);
        repository.make_stale(company.id());

        let stale = repository.save(&company, &action(&company), &[]).await;
        let fresh = repository.save(&other, &action(&other), &[]).await;

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert!(fresh.is_ok());
        assert_eq!(repository.stored(company.id()).unwrap().version(), 1);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_conflict_with_an_inbox_entry_records_neither_the_change_nor_the_entry() {
        let mut company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();
        company.rename("Segunda").unwrap();
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.test",
        };

        let stale = repository
            .save_with_inbox(&company, &action(&company), &[], &entry)
            .await;

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert!(repository.inbox().is_empty());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn save_with_inbox_writes_once_per_entry() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.test",
        };
        let stored = repository.stored(company.id()).unwrap();

        let first = repository
            .save_with_inbox(&stored, &action(&company), &[], &entry)
            .await
            .unwrap();
        let again = repository
            .save_with_inbox(&stored, &action(&company), &[], &entry)
            .await
            .unwrap();

        assert!(first);
        assert!(!again);
        assert_eq!(repository.stored(company.id()).unwrap().version(), 2);
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(repository.inbox(), [entry]);
    }

    #[tokio::test]
    async fn purge_deletes_only_the_company_with_the_current_version_once_per_entry() {
        let company = company_owned_by(Uuid::now_v7());
        let other = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone(), other.clone()]);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.test",
        };
        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();

        let stale = repository
            .purge(&company, &action(&company), &[], &entry)
            .await;
        let current = repository.stored(company.id()).unwrap();
        let purged = repository
            .purge(&current, &action(&company), &[], &entry)
            .await
            .unwrap();
        let again = repository
            .purge(&current, &action(&company), &[], &entry)
            .await
            .unwrap();

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert!(purged);
        assert!(!again);
        assert!(repository.stored(company.id()).is_none());
        assert!(repository.stored(other.id()).is_some());
        assert_eq!(repository.inbox(), [entry]);
    }

    #[tokio::test]
    async fn a_canceled_request_is_not_loaded_again_like_in_the_database() {
        let owner = Uuid::now_v7();
        let mut company = company_owned_by(owner);
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        company
            .request_purge(owner, shared_kernel::value_objects::Channel::Email)
            .unwrap();
        company.cancel_purge(owner).unwrap().unwrap();

        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();

        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .purge_request()
                .is_none()
        );
    }

    #[tokio::test]
    async fn saving_an_unknown_company_is_a_conflict() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::default();

        assert!(matches!(
            repository.save(&company, &action(&company), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[tokio::test]
    async fn the_document_is_unique_among_active_companies_only() {
        let first = company_owned_by(Uuid::now_v7());
        let twin = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::default();
        repository.register(&first, &action(&first)).await.unwrap();

        assert!(matches!(
            repository.register(&twin, &action(&twin)).await,
            Err(RepositoryError::Conflict(_))
        ));

        let mut removed = first.clone();
        removed.remove();
        repository
            .save(&removed, &action(&removed), &[])
            .await
            .unwrap();
        assert!(repository.register(&twin, &action(&twin)).await.is_ok());
    }

    #[tokio::test]
    async fn a_user_cannot_be_an_active_member_twice() {
        let mut company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        let user_id = Uuid::now_v7();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        let first_member = company.active_member_of(user_id).unwrap().id();
        company.remove_member(first_member).unwrap();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();

        assert!(
            repository
                .save(&company, &action(&company), &[])
                .await
                .is_ok()
        );
    }
}
