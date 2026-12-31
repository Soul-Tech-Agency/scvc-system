use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeProcurement, State, fold, names_matching};
use crate::application::repositories::traits::purchase_request_repository::{
    Audit, FilesAudit, PurchaseRequestFilter, PurchaseRequestRepository,
};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;
use crate::enterprise::value_objects::request_number::RequestNumber;

fn matches(request: &PurchaseRequest, filter: &PurchaseRequestFilter) -> bool {
    (filter.statuses.is_empty() || filter.statuses.contains(&request.status()))
        && filter
            .pending_expense
            .is_none_or(|pending| request.pending_expense() == pending)
        && filter
            .from
            .is_none_or(|from| request.requested_on() >= from)
        && filter.to.is_none_or(|to| request.requested_on() <= to)
        && filter
            .requested_by
            .as_deref()
            .is_none_or(|name| request.requested_by() == name)
        && filter
            .product_id
            .is_none_or(|product_id| request.product_id() == Some(product_id))
        && filter.search.as_ref().is_none_or(|search| {
            fold(request.item()).contains(&fold(&search.text))
                || search.number == Some(request.number())
        })
}

fn page_of(requests: Vec<PurchaseRequest>, page: &PageRequest) -> Page<PurchaseRequest> {
    let total = requests.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();
    Page {
        items: requests.into_iter().skip(offset).take(limit).collect(),
        total,
    }
}

fn store(state: &mut State, request: &PurchaseRequest) -> Result<(), RepositoryError> {
    let stored = state
        .requests
        .iter_mut()
        .find(|stored| stored.id() == request.id() && stored.company_id() == request.company_id())
        .filter(|stored| stored.version() == request.version())
        .ok_or_else(|| RepositoryError::Conflict("procurement.purchase_requests".to_string()))?;
    let mut saved = request.clone();
    saved.saved();
    *stored = saved;
    Ok(())
}

impl FakeProcurement {
    async fn check_unclaimed(&self, attempt: &Attempt) -> Result<(), RepositoryError> {
        match self.find_attempt(attempt).await? {
            Some(_) => Err(RepositoryError::Conflict(CLAIMED.to_string())),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl PurchaseRequestRepository for FakeProcurement {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        Ok(self
            .state()
            .requests
            .iter()
            .find(|request| request.company_id() == company_id && request.id() == id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError> {
        let mut requests: Vec<PurchaseRequest> = self
            .state()
            .requests
            .iter()
            .filter(|request| request.company_id() == company_id && matches(request, filter))
            .cloned()
            .collect();
        requests.sort_by_key(|request| {
            std::cmp::Reverse((request.number().year(), request.number().sequence()))
        });
        Ok(page_of(requests, page))
    }

    async fn list_of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError> {
        let mut requests: Vec<PurchaseRequest> = self
            .state()
            .requests
            .iter()
            .filter(|request| {
                request.company_id() == company_id
                    && request.task_id() == Some(task_id)
                    && matches(request, filter)
            })
            .cloned()
            .collect();
        requests.sort_by_key(|request| (request.number().year(), request.number().sequence()));
        Ok(page_of(requests, page))
    }

    async fn register(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        let mut state = self.state();
        if state.register_conflicts > 0 {
            state.register_conflicts -= 1;
            return Err(RepositoryError::Conflict(
                "procurement.purchase_requests_number_key".to_string(),
            ));
        }
        let of_task = state
            .requests
            .iter()
            .filter(|stored| {
                stored.company_id() == request.company_id() && stored.task_id() == request.task_id()
            })
            .count() as i64;
        if request.task_id().is_some() && task_limit.is_some_and(|limit| of_task >= limit) {
            return Ok(None);
        }
        let year = request.number().year();
        let highest = state
            .requests
            .iter()
            .filter(|stored| {
                stored.company_id() == request.company_id() && stored.number().year() == year
            })
            .map(|stored| stored.number().sequence())
            .max()
            .unwrap_or(0);
        let mut numbered = request.clone();
        numbered.renumber(RequestNumber::following(highest, year));
        let action = audit(&numbered);
        state.requests.push(numbered.clone());
        state.actions.push(action);
        Ok(Some(numbered))
    }

    async fn register_attempt(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
        attempt: &Attempt,
    ) -> Result<Option<PurchaseRequest>, RepositoryError> {
        self.check_unclaimed(attempt).await?;
        let registered =
            PurchaseRequestRepository::register(self, request, task_limit, audit).await?;
        if registered.is_some() {
            self.state().attempts.push((attempt.clone(), request.id()));
        }
        Ok(registered)
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self
            .state()
            .attempts
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            }))
    }

    async fn save(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        store(&mut state, request)?;
        state.actions.push(action.clone());
        state.events.extend_from_slice(events);
        Ok(())
    }

    async fn save_attempt(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        attempt: &Attempt,
        quote_id: Uuid,
    ) -> Result<(), RepositoryError> {
        self.check_unclaimed(attempt).await?;
        PurchaseRequestRepository::save(self, request, action, &[]).await?;
        self.state().attempts.push((attempt.clone(), quote_id));
        Ok(())
    }

    async fn save_without_quote(
        &self,
        request: &PurchaseRequest,
        _quote_id: Uuid,
        audit: &FilesAudit<'_>,
    ) -> Result<Vec<QuoteFile>, RepositoryError> {
        PurchaseRequestRepository::save(self, request, &audit(&[]), &[]).await?;
        Ok(Vec::new())
    }

    async fn save_received(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let key = (inbox.event_id, inbox.subscriber.to_string());
        if state.inbox.contains(&key) {
            return Ok(false);
        }
        store(&mut state, request)?;
        state.inbox.push(key);
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn receive(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self.state().record_inbox(inbox))
    }

    async fn store_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        let names: Vec<String> = self
            .state()
            .requests
            .iter()
            .filter(|request| request.company_id() == company_id)
            .flat_map(|request| {
                let typed = request
                    .choice()
                    .filter(|choice| choice.quote_id().is_none())
                    .map(|choice| choice.store_name().to_string());
                request
                    .quotes()
                    .iter()
                    .map(|quote| quote.store_name().to_string())
                    .chain(typed)
                    .collect::<Vec<_>>()
            })
            .collect();
        Ok(names_matching(names, search, limit))
    }

    async fn person_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        let names: Vec<String> = self
            .state()
            .requests
            .iter()
            .filter(|request| request.company_id() == company_id)
            .flat_map(|request| {
                std::iter::once(request.requested_by().to_string()).chain(
                    request
                        .bought()
                        .map(|bought| bought.bought_by().to_string()),
                )
            })
            .collect();
        Ok(names_matching(names, search, limit))
    }
}
