use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TicketRepository;
use crate::application::usecases::{require_system, stock_snapshot};
use crate::enterprise::entities::StockResult;

pub(crate) struct ApplyStockResultRequest {
    pub(crate) ticket_id: Uuid,
    pub(crate) result: StockResult,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct ApplyStockResultResponse {
    pub(crate) applied: bool,
}

pub(crate) struct ApplyStockResultUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl ApplyStockResultUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ApplyStockResultRequest,
    ) -> Result<ApplyStockResultResponse, UseCaseError> {
        require_system(actor.caller())?;

        let Some(mut ticket) = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.ticket_id)
            .await?
        else {
            self.ticket_repository.skip(&request.inbox).await?;
            return Ok(ApplyStockResultResponse { applied: false });
        };
        let before = stock_snapshot(&ticket);
        let Some(expected) = ticket.apply(request.result) else {
            self.ticket_repository.skip(&request.inbox).await?;
            return Ok(ApplyStockResultResponse { applied: false });
        };

        let action = shared_kernel::events::ActionPerformed::new(
            actor,
            "weighing.ticket.apply_stock_result",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(stock_snapshot(&ticket));
        let applied = self
            .ticket_repository
            .save_stock(&ticket, expected, &action, &[], Some(&request.inbox))
            .await?;

        Ok(ApplyStockResultResponse { applied })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner};
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};
    use crate::enterprise::value_objects::StockStatus;

    fn request(ticket_id: Uuid, result: StockResult) -> ApplyStockResultRequest {
        ApplyStockResultRequest {
            ticket_id,
            result,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "weighing.TicketStockPosted",
            },
        }
    }

    #[tokio::test]
    async fn posts_a_requested_ticket_once_per_event() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut requested = ticket(fields(company, Uuid::now_v7()));
        requested.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        fake.add_ticket(requested.clone());
        let movement = Uuid::now_v7();
        let usecase = ApplyStockResultUseCase::new(fake.clone());
        let actor = Actor::system(None, company);
        let first = request(requested.id(), StockResult::Posted(movement));
        let duplicate = ApplyStockResultRequest {
            ticket_id: first.ticket_id,
            result: StockResult::Posted(movement),
            inbox: first.inbox.clone(),
        };

        let applied = usecase.handle(&actor, first).await.unwrap();
        let replayed = usecase.handle(&actor, duplicate).await.unwrap();

        assert!(applied.applied);
        assert!(!replayed.applied);
        let stored = fake.ticket(requested.id()).unwrap();
        assert_eq!(stored.stock().status, StockStatus::Posted);
        assert_eq!(stored.stock().movement_id, Some(movement));
        assert_eq!(fake.actions().len(), 1);
        assert_eq!(
            fake.actions()[0].action,
            "weighing.ticket.apply_stock_result"
        );
    }

    #[tokio::test]
    async fn an_answer_for_another_status_or_an_unknown_ticket_only_records_the_inbox() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let awaiting = fake.add_ticket(ticket(fields(company, Uuid::now_v7())));
        let usecase = ApplyStockResultUseCase::new(fake.clone());
        let actor = Actor::system(None, company);

        let other_status = usecase
            .handle(
                &actor,
                request(
                    awaiting.id(),
                    StockResult::Rejected("insufficient_stock".into()),
                ),
            )
            .await
            .unwrap();
        let unknown = usecase
            .handle(
                &actor,
                request(Uuid::now_v7(), StockResult::Reversed(Uuid::now_v7())),
            )
            .await
            .unwrap();
        let user = usecase
            .handle(
                &owner(company),
                request(awaiting.id(), StockResult::Posted(Uuid::now_v7())),
            )
            .await;

        assert!(!other_status.applied && !unknown.applied);
        assert_eq!(fake.inbox_len(), 2);
        assert!(fake.actions().is_empty());
        assert_eq!(
            fake.ticket(awaiting.id()).unwrap().stock().status,
            StockStatus::AwaitingLinks
        );
        assert!(is_forbidden(&user));
    }
}
