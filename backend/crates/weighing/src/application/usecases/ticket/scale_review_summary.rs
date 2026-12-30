use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::TicketSources;
use crate::application::repositories::traits::ticket_repository::{
    ScaleReviewSummary, TicketRepository,
};

pub struct ScaleReviewSummaryRequest;

pub struct ScaleReviewSummaryResponse {
    pub data: ScaleReviewSummary,
    pub can_decide: bool,
}

pub struct ScaleReviewSummaryUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl ScaleReviewSummaryUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ScaleReviewSummaryRequest,
    ) -> Result<ScaleReviewSummaryResponse, UseCaseError> {
        actor.require("ticket:read")?;
        let discounted = self.sources.discounted_products(actor.company_id()).await?;
        Ok(ScaleReviewSummaryResponse {
            can_decide: actor.user_id().is_some() && actor.has("ticket:update"),
            data: self
                .ticket_repository
                .scale_review_summary(actor.company_id(), &discounted)
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::ticket_repository::{
        REVIEW_TICKET_IDS, ScaleReviewTicketIds,
    };
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> ScaleReviewSummaryUseCase {
        ScaleReviewSummaryUseCase::new(world.store.clone(), world.sources())
    }

    async fn ticket(world: &World, external_id: &str) -> Uuid {
        let mut request = world.request();
        request.external_id = external_id.to_string();
        world.import_request(request).await.id()
    }

    #[tokio::test]
    async fn counts_the_reviews_and_the_reasons_pending_of_the_company() {
        let world = World::new();
        let review = ticket(&world, "1").await;
        let with_reason = ticket(&world, "2").await;
        let removed = ticket(&world, "3").await;
        let untouched = ticket(&world, "4").await;
        for id in [review, with_reason, removed] {
            world.detect_removal(id);
        }
        world.give_removal_reason(with_reason, "test");
        world
            .store
            .update_ticket(removed, |ticket| ticket.remove_for_test());

        let reader = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                ScaleReviewSummaryRequest,
            )
            .await
            .unwrap();
        assert!(!reader.can_decide);
        let summary = reader.data;

        assert_eq!(
            summary,
            ScaleReviewSummary {
                removals: 2,
                changes: 0,
                reasons_pending: 1,
                months_closed: 0,
                awaiting_links: 3,
                rejected: 0,
                possible_duplicates: 0,
                awaiting_approval: 0,
                single_discounts: 3,
                ticket_ids: ScaleReviewTicketIds {
                    removals: vec![with_reason, review],
                    reasons_pending: vec![review],
                    awaiting_links: vec![untouched, with_reason, review],
                    single_discounts: vec![untouched, with_reason, review],
                    ..ScaleReviewTicketIds::default()
                },
            }
        );
        let other = usecase(&world)
            .handle(&owner(Uuid::now_v7()), ScaleReviewSummaryRequest)
            .await
            .unwrap()
            .data;
        assert_eq!(other, ScaleReviewSummary::default());
    }

    #[tokio::test]
    async fn tells_whether_the_caller_can_decide_the_reviews() {
        let world = World::new();
        let can_decide = |actor| {
            let usecase = usecase(&world);
            async move {
                usecase
                    .handle(&actor, ScaleReviewSummaryRequest)
                    .await
                    .unwrap()
                    .can_decide
            }
        };

        assert!(can_decide(owner(world.company_id)).await);
        assert!(can_decide(member(world.company_id, &["ticket:read", "ticket:update"])).await);
        assert!(!can_decide(member(world.company_id, &["ticket:read"])).await);
        assert!(
            !can_decide(crate::application::usecases::fixtures::integration(
                world.company_id,
                &["ticket:read", "ticket:update"]
            ))
            .await
        );
    }

    #[tokio::test]
    async fn counts_the_tickets_the_stock_waits_for_or_refused_for_every_reader() {
        let world = World::new();
        for external_id in ["1", "2", "3"] {
            ticket(&world, external_id).await;
        }
        let gone = ticket(&world, "4").await;
        world
            .store
            .update_ticket(gone, |ticket| ticket.remove_for_test());

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                ScaleReviewSummaryRequest,
            )
            .await
            .unwrap();
        assert!(!response.can_decide);
        assert_eq!(
            (response.data.awaiting_links, response.data.rejected),
            (3, 0)
        );

        let linked = World::new().linked();
        linked.ticket_in(StockStatus::Rejected).await;
        let refused = usecase(&linked)
            .handle(&owner(linked.company_id), ScaleReviewSummaryRequest)
            .await
            .unwrap()
            .data;
        assert_eq!((refused.awaiting_links, refused.rejected), (0, 1));
    }

    #[tokio::test]
    async fn counts_an_entry_of_soybean_without_discount_as_the_list_does() {
        let world = World::new().linked();
        let mut request = world.request();
        request.discounts.clear();
        let entry = world.import_request(request).await;

        let summary = usecase(&world)
            .handle(&owner(world.company_id), ScaleReviewSummaryRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.single_discounts, 1);
        assert_eq!(summary.ticket_ids.single_discounts, [entry.id()]);
    }

    #[tokio::test]
    async fn names_the_newest_tickets_of_a_count_and_counts_them_all() {
        let world = World::new();
        let oldest = ticket(&world, "9000").await;
        let mut newest = oldest;
        for external_id in 1..=REVIEW_TICKET_IDS {
            newest = ticket(&world, &external_id.to_string()).await;
        }

        let summary = usecase(&world)
            .handle(&owner(world.company_id), ScaleReviewSummaryRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.awaiting_links, REVIEW_TICKET_IDS as i64 + 1);
        let named = summary.ticket_ids.awaiting_links;
        assert_eq!(named.len(), REVIEW_TICKET_IDS);
        assert_eq!(named[0], newest);
        assert!(!named.contains(&oldest));
    }

    #[tokio::test]
    async fn requires_ticket_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &[]), ScaleReviewSummaryRequest)
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }
}
