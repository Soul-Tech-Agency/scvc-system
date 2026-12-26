use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::text::normalize_for_search;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
use crate::application::repositories::issued_form_repository::{
    IssueSession, IssuedFilter, IssuedForm, IssuedFormRepository, LockedTemplate, PurgedCounts,
    REQUEST_REPEATED,
};
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub fn issued_form(company_id: Uuid) -> IssuedForm {
    issued_form_at(company_id, Utc::now())
}

pub fn issued_form_at(company_id: Uuid, issued_at: DateTime<Utc>) -> IssuedForm {
    IssuedForm {
        id: Uuid::now_v7(),
        company_id,
        template_id: Uuid::now_v7(),
        template_version: 1,
        kind: TemplateKind::Document,
        data_source: None,
        record_id: None,
        number: 1,
        template_name: "Recibo".to_string(),
        field_values: json!({}),
        search_text: String::new(),
        file_id: Uuid::now_v7(),
        file_sha256: vec![0; 32],
        file_size: 2048,
        page_count: 1,
        logo_sha256: None,
        request_id: Uuid::now_v7(),
        issued_by: Uuid::now_v7(),
        issued_at,
    }
}

#[derive(Debug, Default)]
struct Store {
    forms: Vec<IssuedForm>,
    counters: BTreeMap<(Uuid, Uuid), i64>,
    actions: Vec<ActionPerformed>,
    inbox: Vec<(Uuid, String)>,
}

#[derive(Debug, Clone)]
pub struct FakeIssuedFormRepository {
    store: Arc<Mutex<Store>>,
    templates: Arc<FakeTemplateRepository>,
}

impl FakeIssuedFormRepository {
    pub fn new(templates: Arc<FakeTemplateRepository>) -> Self {
        FakeIssuedFormRepository {
            store: Arc::default(),
            templates,
        }
    }

    pub fn seed(&self, form: IssuedForm) {
        self.store.lock().unwrap().forms.push(form);
    }

    pub fn forms(&self) -> Vec<IssuedForm> {
        self.store.lock().unwrap().forms.clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.store.lock().unwrap().actions.clone()
    }

    pub fn counter(&self, company_id: Uuid, template_id: Uuid) -> Option<i64> {
        self.store
            .lock()
            .unwrap()
            .counters
            .get(&(company_id, template_id))
            .copied()
    }
}

struct FakeSession {
    store: Arc<Mutex<Store>>,
    templates: Arc<FakeTemplateRepository>,
    company_id: Uuid,
    template_id: Uuid,
    number: Option<i64>,
}

#[async_trait]
impl IssueSession for FakeSession {
    async fn lock_template(&mut self) -> Result<Option<LockedTemplate>, RepositoryError> {
        Ok(self
            .templates
            .state(self.template_id)
            .filter(|state| state.template.company_id() == self.company_id)
            .map(|state| LockedTemplate {
                name: state.template.name().as_str().to_string(),
                archived: state.template.is_archived(),
                newest_published: state.published.map(|version| version.number),
            }))
    }

    async fn next_number(&mut self) -> Result<i64, RepositoryError> {
        let current = self
            .store
            .lock()
            .unwrap()
            .counters
            .get(&(self.company_id, self.template_id))
            .copied()
            .unwrap_or(0);
        self.number = Some(current + 1);
        Ok(current + 1)
    }

    async fn insert(
        self: Box<Self>,
        form: &IssuedForm,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut store = self.store.lock().unwrap();
        if store
            .forms
            .iter()
            .any(|other| other.company_id == form.company_id && other.request_id == form.request_id)
        {
            return Err(RepositoryError::Conflict(REQUEST_REPEATED.to_string()));
        }
        if let Some(number) = self.number {
            store
                .counters
                .insert((self.company_id, self.template_id), number);
        }
        store.forms.push(form.clone());
        store.actions.push(action.clone());
        Ok(())
    }
}

#[async_trait]
impl IssuedFormRepository for FakeIssuedFormRepository {
    async fn find_by_request(
        &self,
        company_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<IssuedForm>, RepositoryError> {
        Ok(self
            .forms()
            .into_iter()
            .find(|form| form.company_id == company_id && form.request_id == request_id))
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IssuedForm>, RepositoryError> {
        Ok(self
            .forms()
            .into_iter()
            .find(|form| form.company_id == company_id && form.id == id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &IssuedFilter,
        page: &PageRequest,
    ) -> Result<Page<IssuedForm>, RepositoryError> {
        let search = filter.search.as_deref().map(normalize_for_search);
        let mut forms: Vec<IssuedForm> = self
            .forms()
            .into_iter()
            .filter(|form| {
                form.company_id == company_id
                    && filter.template_id.is_none_or(|id| form.template_id == id)
                    && filter.number.is_none_or(|number| form.number == number)
                    && filter.kind.is_none_or(|kind| form.kind == kind)
                    && filter.issued_from.is_none_or(|from| {
                        form.issued_at.with_timezone(&Sao_Paulo).date_naive() >= from
                    })
                    && filter
                        .issued_by
                        .is_none_or(|user_id| form.issued_by == user_id)
                    && filter.issued_to.is_none_or(|to| {
                        form.issued_at.with_timezone(&Sao_Paulo).date_naive() <= to
                    })
                    && search
                        .as_deref()
                        .is_none_or(|search| form.search_text.contains(search))
            })
            .collect();
        forms.sort_by_key(|form| std::cmp::Reverse((form.issued_at, form.id)));
        let total = forms.len() as i64;
        Ok(Page {
            items: forms
                .into_iter()
                .skip(page.offset() as usize)
                .take(page.limit() as usize)
                .collect(),
            total,
        })
    }

    async fn begin_issue(
        &self,
        company_id: Uuid,
        template_id: Uuid,
    ) -> Result<Box<dyn IssueSession>, RepositoryError> {
        Ok(Box::new(FakeSession {
            store: self.store.clone(),
            templates: self.templates.clone(),
            company_id,
            template_id,
            number: None,
        }))
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<Option<PurgedCounts>, RepositoryError> {
        let mut store = self.store.lock().unwrap();
        let entry = (inbox.event_id, inbox.subscriber.to_string());
        if store.inbox.contains(&entry) {
            return Ok(None);
        }
        let before = store.forms.len();
        store.forms.retain(|form| form.company_id != company_id);
        let issued_forms = (before - store.forms.len()) as u64;
        store
            .counters
            .retain(|(company, _), _| *company != company_id);
        store.inbox.push(entry);
        store.actions.push(action.clone());
        Ok(Some(PurgedCounts {
            templates: 0,
            issued_forms,
        }))
    }
}
