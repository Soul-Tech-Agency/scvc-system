use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{Repositories, personal_fields, request_json, require_system};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::expense_link::{ExpenseLink, ExpenseOrigin};

pub struct RecordExpenseRequest {
    pub inbox: InboxEntry,
    pub purchase_request_id: Uuid,
    pub origin: String,
    pub origin_id: Uuid,
    pub amount: i64,
    pub recorded: bool,
    pub occurred_at: DateTime<Utc>,
}

pub struct RecordExpenseResponse {
    pub data: Option<PurchaseRequest>,
}

pub struct RecordExpenseUseCase {
    repositories: Repositories,
}

impl RecordExpenseUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RecordExpenseRequest,
    ) -> Result<RecordExpenseResponse, UseCaseError> {
        require_system(actor)?;

        let origin: ExpenseOrigin = request.origin.parse()?;
        let Some(mut purchase_request) = self
            .repositories
            .requests
            .find(actor.company_id(), request.purchase_request_id)
            .await?
        else {
            self.repositories.requests.receive(&request.inbox).await?;
            return Ok(RecordExpenseResponse { data: None });
        };
        let before = purchase_request.clone();
        let changed = purchase_request.record_expense(ExpenseLink::new(
            origin,
            request.origin_id,
            request.amount,
            request.recorded,
            request.occurred_at,
        ));
        if !changed {
            self.repositories.requests.receive(&request.inbox).await?;
            return Ok(RecordExpenseResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "procurement.purchase_request.record_expense",
            "purchase_request",
            purchase_request.id(),
        )
        .before(request_json(&before))
        .after(request_json(&purchase_request))
        .personal_fields(personal_fields(&[&before, &purchase_request]));
        let saved = self
            .repositories
            .requests
            .save_received(&purchase_request, &action, &request.inbox)
            .await?;
        if !saved {
            return Ok(RecordExpenseResponse { data: None });
        }
        purchase_request.saved();
        Ok(RecordExpenseResponse {
            data: Some(purchase_request),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, inbox};

    const SUBSCRIBER: &str = "procurement.PurchaseRequestExpenseChanged";

    fn usecase(kit: &Kit) -> RecordExpenseUseCase {
        RecordExpenseUseCase::new(kit.repositories.clone())
    }

    fn event(
        request_id: Uuid,
        origin_id: Uuid,
        recorded: bool,
        occurred_at: DateTime<Utc>,
    ) -> RecordExpenseRequest {
        RecordExpenseRequest {
            inbox: inbox(SUBSCRIBER),
            purchase_request_id: request_id,
            origin: "title".to_string(),
            origin_id,
            amount: 40_000,
            recorded,
            occurred_at,
        }
    }

    #[tokio::test]
    async fn records_the_expense_and_leaves_falta_lancar() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();
        let title = Uuid::now_v7();

        let recorded = usecase(&kit)
            .handle(&kit.system(), event(stored.id(), title, true, Utc::now()))
            .await
            .unwrap()
            .data
            .unwrap();

        let expense = recorded.expense().unwrap();
        assert_eq!(expense.origin_id(), title);
        assert_eq!(expense.amount(), 40_000);
        assert!(!kit.stored(stored.id()).pending_expense());
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.record_expense"]
        );
        assert_eq!(kit.store.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn an_undone_expense_puts_the_request_back_in_falta_lancar() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();
        let title = Uuid::now_v7();
        let now = Utc::now();
        usecase(&kit)
            .handle(
                &kit.system(),
                event(stored.id(), title, true, now - Duration::seconds(5)),
            )
            .await
            .unwrap();

        usecase(&kit)
            .handle(&kit.system(), event(stored.id(), title, false, now))
            .await
            .unwrap();

        assert!(kit.stored(stored.id()).pending_expense());
        assert!(!kit.stored(stored.id()).expense().unwrap().recorded());
    }

    #[tokio::test]
    async fn an_older_event_is_ignored_but_received() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();
        let title = Uuid::now_v7();
        let now = Utc::now();
        usecase(&kit)
            .handle(&kit.system(), event(stored.id(), title, false, now))
            .await
            .unwrap();

        let response = usecase(&kit)
            .handle(
                &kit.system(),
                event(stored.id(), title, true, now - Duration::seconds(5)),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(!kit.stored(stored.id()).expense().unwrap().recorded());
        assert_eq!(kit.store.actions().len(), 1);
        assert_eq!(kit.store.state().inbox.len(), 2);
    }

    #[tokio::test]
    async fn the_same_event_twice_writes_once() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();
        let first = event(stored.id(), Uuid::now_v7(), true, Utc::now());
        let again = RecordExpenseRequest {
            inbox: InboxEntry {
                event_id: first.inbox.event_id,
                subscriber: SUBSCRIBER,
            },
            purchase_request_id: first.purchase_request_id,
            origin: first.origin.clone(),
            origin_id: first.origin_id,
            amount: first.amount,
            recorded: first.recorded,
            occurred_at: first.occurred_at + Duration::seconds(1),
        };

        usecase(&kit).handle(&kit.system(), first).await.unwrap();
        usecase(&kit).handle(&kit.system(), again).await.unwrap();

        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_request_not_in_the_company_is_ignored() {
        let kit = Kit::new();
        let other = Kit::new();
        let (stored, _) = other.bought();
        kit.adopt(&other);

        let response = usecase(&kit)
            .handle(
                &kit.system(),
                event(stored.id(), Uuid::now_v7(), true, Utc::now()),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(kit.stored(stored.id()).expense().is_none());
        assert_eq!(kit.store.state().inbox.len(), 1);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_expense_is_kept_whatever_the_status() {
        let kit = Kit::new();
        let stored = kit.waiting();

        usecase(&kit)
            .handle(
                &kit.system(),
                event(stored.id(), Uuid::now_v7(), true, Utc::now()),
            )
            .await
            .unwrap();

        assert!(kit.stored(stored.id()).expense().is_some());
    }

    #[tokio::test]
    async fn only_the_system_records_an_expense() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                event(stored.id(), Uuid::now_v7(), true, Utc::now()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
