mod company_repository;
mod member_repository;
mod partner_repository;
mod user_purge_request_repository;
mod user_repository;

use std::sync::{Arc, Mutex, MutexGuard};

use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::{Company, Partner, User, UserPurgeRequest};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) users: Vec<User>,
    pub(crate) companies: Vec<Company>,
    pub(crate) partners: Vec<Partner>,
    pub(crate) purge_requests: Vec<UserPurgeRequest>,
    pub(crate) actions: Vec<ActionPerformed>,
    pub(crate) events: Vec<EventEnvelope>,
    pub(crate) inbox: Vec<InboxEntry>,
    pub(crate) failing_user: Option<Uuid>,
}

#[derive(Default)]
pub(crate) struct FakeParty {
    state: Mutex<State>,
}

impl FakeParty {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add_user(&self, user: User) {
        self.state().users.push(user);
    }

    pub(crate) fn add_company(&self, company: Company) {
        self.state().companies.push(company);
    }

    pub(crate) fn add_partner(&self, partner: Partner) {
        self.state().partners.push(partner);
    }

    pub(crate) fn add_purge_request(&self, request: UserPurgeRequest) {
        self.state().purge_requests.push(request);
    }

    pub(crate) fn purge_request(&self, id: Uuid) -> Option<UserPurgeRequest> {
        self.state()
            .purge_requests
            .iter()
            .find(|r| r.id() == id)
            .cloned()
    }

    pub(crate) fn purge_requests(&self) -> Vec<UserPurgeRequest> {
        self.state().purge_requests.clone()
    }

    pub(crate) fn user(&self, id: Uuid) -> Option<User> {
        self.state().users.iter().find(|u| u.id() == id).cloned()
    }

    pub(crate) fn company(&self, id: Uuid) -> Option<Company> {
        self.state()
            .companies
            .iter()
            .find(|c| c.id() == id)
            .cloned()
    }

    pub(crate) fn partner(&self, id: Uuid) -> Option<Partner> {
        self.state().partners.iter().find(|p| p.id() == id).cloned()
    }

    pub(crate) fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub(crate) fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }

    pub(crate) fn fail_for_user(&self, id: Uuid) {
        self.state().failing_user = Some(id);
    }
}

impl State {
    pub(crate) fn record(&mut self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.push(action.clone());
        self.events.extend(events.iter().cloned());
    }

    pub(crate) fn save_company(&mut self, company: &Company) -> Result<(), RepositoryError> {
        let position = self
            .companies
            .iter()
            .position(|c| c.id() == company.id())
            .ok_or_else(|| RepositoryError::Conflict("companies_version".into()))?;
        if self.companies[position].version() != company.version() {
            return Err(RepositoryError::Conflict("companies_version".into()));
        }
        self.companies[position] = bumped(company);
        Ok(())
    }
}

pub(crate) fn bumped(company: &Company) -> Company {
    Company::restore(
        company.id(),
        company.name().to_string(),
        company.document().clone(),
        company.kind(),
        company.version() + 1,
        company.created_at(),
        company.deleted_at(),
        company.members().to_vec(),
    )
    .unwrap()
}

pub(crate) fn paginate<T: Clone>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let items = items
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit() as usize)
        .collect();
    Page { items, total }
}
