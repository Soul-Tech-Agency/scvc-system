use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{TicketFilter, TicketRepository};
use crate::enterprise::entities::Ticket;
use crate::enterprise::value_objects::{Direction, StockStatus};

#[derive(Default)]
pub(crate) struct ListTicketsRequest {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) scale_code: Option<String>,
    pub(crate) direction: Option<String>,
    pub(crate) stock_status: Option<String>,
    pub(crate) product_alias_id: Option<Uuid>,
    pub(crate) participant_alias_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) partner_type: Option<String>,
    pub(crate) page: Option<PageRequest>,
}

pub(crate) struct ListTicketsResponse {
    pub(crate) data: Vec<Ticket>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl ListTicketsUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListTicketsRequest,
    ) -> Result<ListTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let page = match request.page {
            Some(page) => page,
            None => PageRequest::new(None, None)?,
        };
        let filter = TicketFilter {
            scale_id: request.scale_id,
            from: request.from,
            to: request.to,
            scale_code: request
                .scale_code
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty()),
            direction: request
                .direction
                .as_deref()
                .map(Direction::parse)
                .transpose()?,
            stock_status: request
                .stock_status
                .as_deref()
                .map(StockStatus::parse_list)
                .transpose()?
                .unwrap_or_default(),
            product_alias_id: request.product_alias_id,
            participant_alias_id: request.participant_alias_id,
            product_id: request.product_id,
            partner_id: request.partner_id,
            partner_type: request
                .partner_type
                .as_deref()
                .map(PartnerType::from_str)
                .transpose()?,
        };
        let found = self
            .ticket_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListTicketsResponse {
            data: found.items,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::enterprise::entities::StockResult;
    use crate::enterprise::entities::ticket::tests::{at, fields, links, ticket};

    #[tokio::test]
    async fn lists_newest_second_weighing_first_with_filters() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = Uuid::now_v7();
        let mut early = fields(company, scale);
        early.second_weighing_at = at(18, 0);
        let early = fake.add_ticket(ticket(early));
        let mut late = fields(company, scale);
        late.second_weighing_at = at(20, 0);
        late.direction = Direction::Outbound;
        let late = fake.add_ticket(ticket(late));
        fake.add_ticket(ticket(fields(Uuid::now_v7(), scale)));
        let usecase = ListTicketsUseCase::new(fake);

        let all = usecase
            .handle(&owner(company), ListTicketsRequest::default())
            .await
            .unwrap();
        let outbound = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    direction: Some("outbound".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await
            .unwrap();
        let period = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    from: Some(at(18, 0)),
                    to: Some(at(20, 0)),
                    ..ListTicketsRequest::default()
                },
            )
            .await
            .unwrap();

        let ids = |tickets: &[Ticket]| tickets.iter().map(Ticket::id).collect::<Vec<_>>();
        assert_eq!(ids(&all.data), [late.id(), early.id()]);
        assert_eq!(all.meta.total, 2);
        assert_eq!(ids(&outbound.data), [late.id()]);
        assert_eq!(ids(&period.data), [early.id()]);
    }

    #[tokio::test]
    async fn filters_by_several_stock_statuses_combined_by_or() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = Uuid::now_v7();
        let with_result = |result: Option<StockResult>| {
            let mut ticket = ticket(fields(company, scale));
            if let Some(result) = result {
                ticket.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
                ticket.apply(result);
            }
            fake.add_ticket(ticket).id()
        };
        let awaiting = with_result(None);
        let rejected = with_result(Some(StockResult::Rejected("product_not_found".into())));
        with_result(Some(StockResult::Posted(Uuid::now_v7())));
        let usecase = ListTicketsUseCase::new(fake);

        let both = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    stock_status: Some("awaiting_links,rejected".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await
            .unwrap();
        let one = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    stock_status: Some("rejected".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await
            .unwrap();
        let unknown = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    stock_status: Some("rejected,done".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await;

        let mut ids: Vec<Uuid> = both.data.iter().map(Ticket::id).collect();
        ids.sort();
        let mut expected = vec![awaiting, rejected];
        expected.sort();
        assert_eq!(ids, expected);
        assert_eq!(both.meta.total, 2);
        assert_eq!(
            one.data.iter().map(Ticket::id).collect::<Vec<_>>(),
            [rejected]
        );
        assert_eq!(invalid_field(&unknown), Some("stock_status"));
    }

    #[tokio::test]
    async fn rejects_unknown_filter_values_and_a_missing_permission() {
        let usecase = ListTicketsUseCase::new(FakeWeighing::new());
        let company = Uuid::now_v7();

        let status = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    stock_status: Some("done".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await;
        let partner_type = usecase
            .handle(
                &owner(company),
                ListTicketsRequest {
                    partner_type: Some("owner".into()),
                    ..ListTicketsRequest::default()
                },
            )
            .await;
        let forbidden = usecase
            .handle(&restricted(company, &[]), ListTicketsRequest::default())
            .await;

        assert_eq!(invalid_field(&status), Some("stock_status"));
        assert_eq!(invalid_field(&partner_type), Some("partner_type"));
        assert!(is_forbidden(&forbidden));
    }
}
