use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::{NeedsAttention, TicketRepository, TicketTotals};
use crate::enterprise::value_objects::Direction;
use crate::enterprise::value_objects::brasilia::{date_of, end_of, start_of};

pub(crate) struct SummarizeTicketsRequest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WeightTotals {
    pub(crate) count: i64,
    pub(crate) net_weight_kg: i64,
}

impl WeightTotals {
    fn add(&mut self, totals: &TicketTotals) {
        self.count += totals.count;
        self.net_weight_kg += totals.net_weight_kg;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductTicketTotals {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) product_name: Option<String>,
    pub(crate) inbound: WeightTotals,
    pub(crate) outbound: WeightTotals,
}

pub(crate) struct TicketSummary {
    pub(crate) date: NaiveDate,
    pub(crate) as_of: DateTime<Utc>,
    pub(crate) inbound: WeightTotals,
    pub(crate) outbound: WeightTotals,
    pub(crate) third_party_count: i64,
    pub(crate) by_product: Vec<ProductTicketTotals>,
    pub(crate) needs_attention: NeedsAttention,
}

pub(crate) struct SummarizeTicketsResponse {
    pub(crate) data: TicketSummary,
}

pub(crate) struct SummarizeTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    product_catalog: Arc<dyn ProductCatalog>,
}

impl SummarizeTicketsUseCase {
    pub(crate) fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        product_catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            ticket_repository,
            product_catalog,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: SummarizeTicketsRequest,
    ) -> Result<SummarizeTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let company_id = actor.company_id();
        let as_of = Utc::now();
        let date = date_of(as_of);
        let groups = self
            .ticket_repository
            .totals_between(company_id, start_of(date), end_of(date))
            .await?;
        let needs_attention = self.ticket_repository.needs_attention(company_id).await?;

        let mut inbound = WeightTotals::default();
        let mut outbound = WeightTotals::default();
        let mut third_party_count = 0;
        let mut by_product: Vec<ProductTicketTotals> = Vec::new();
        for group in &groups {
            if group.third_party {
                third_party_count += group.count;
                continue;
            }
            let index = match by_product
                .iter()
                .position(|p| p.product_id == group.product_id)
            {
                Some(index) => index,
                None => {
                    by_product.push(ProductTicketTotals {
                        product_id: group.product_id,
                        product_name: None,
                        inbound: WeightTotals::default(),
                        outbound: WeightTotals::default(),
                    });
                    by_product.len() - 1
                }
            };
            let product = &mut by_product[index];
            match group.direction {
                Direction::Inbound => {
                    inbound.add(group);
                    product.inbound.add(group);
                }
                Direction::Outbound => {
                    outbound.add(group);
                    product.outbound.add(group);
                }
            }
        }

        let ids: Vec<Uuid> = by_product.iter().filter_map(|p| p.product_id).collect();
        if !ids.is_empty() {
            let names: HashMap<Uuid, String> = self
                .product_catalog
                .find(company_id, &ids)
                .await?
                .into_iter()
                .map(|p| (p.id, p.name))
                .collect();
            for product in &mut by_product {
                product.product_name = product.product_id.and_then(|id| names.get(&id).cloned());
            }
        }
        by_product.sort_by(|a, b| {
            (a.product_name.is_none(), &a.product_name, a.product_id).cmp(&(
                b.product_name.is_none(),
                &b.product_name,
                b.product_id,
            ))
        });

        Ok(SummarizeTicketsResponse {
            data: TicketSummary {
                date,
                as_of,
                inbound,
                outbound,
                third_party_count,
                by_product,
                needs_attention,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{integration, is_forbidden, owner, restricted};
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};
    use crate::enterprise::entities::{StockResult, Ticket, TicketFields};

    fn weighed(company: Uuid, at: DateTime<Utc>, direction: Direction, net: i32) -> TicketFields {
        let mut fields = fields(company, Uuid::now_v7());
        fields.direction = direction;
        fields.tare_weight_kg = 10_000;
        fields.gross_weight_kg = 10_000 + net;
        fields.discounts = Vec::new();
        fields.first_weighing_at = at - Duration::minutes(30);
        fields.second_weighing_at = at;
        fields
    }

    fn today(company: Uuid, direction: Direction, net: i32) -> TicketFields {
        weighed(company, Utc::now(), direction, net)
    }

    fn add(fake: &FakeWeighing, fields: TicketFields, product_id: Option<Uuid>) -> Ticket {
        let ticket = fake.add_ticket(ticket(fields));
        if let Some(alias) = ticket.product() {
            fake.add_linked_product_alias(&ticket, alias.alias_id, product_id);
        }
        ticket
    }

    async fn summarize(
        fake: Arc<FakeWeighing>,
        ports: Arc<FakePorts>,
        actor: &Actor,
    ) -> TicketSummary {
        SummarizeTicketsUseCase::new(fake, ports)
            .handle(actor, SummarizeTicketsRequest)
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn counts_and_weighs_today_tickets_per_direction_and_product() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let soja = Uuid::now_v7();
        let milho = Uuid::now_v7();
        ports.add_named_product(company, soja, "Soja");
        ports.add_named_product(company, milho, "Milho");
        add(
            &fake,
            today(company, Direction::Inbound, 30_000),
            Some(soja),
        );
        add(
            &fake,
            today(company, Direction::Inbound, 20_000),
            Some(soja),
        );
        add(
            &fake,
            today(company, Direction::Outbound, 15_000),
            Some(soja),
        );
        add(
            &fake,
            today(company, Direction::Inbound, 12_000),
            Some(milho),
        );
        add(&fake, today(company, Direction::Inbound, 28_000), None);

        let summary = summarize(fake, ports, &owner(company)).await;

        assert_eq!(
            summary.inbound,
            WeightTotals {
                count: 4,
                net_weight_kg: 90_000
            }
        );
        assert_eq!(
            summary.outbound,
            WeightTotals {
                count: 1,
                net_weight_kg: 15_000
            }
        );
        assert_eq!(
            summary
                .by_product
                .iter()
                .map(|p| (
                    p.product_id,
                    p.product_name.as_deref(),
                    p.inbound,
                    p.outbound
                ))
                .collect::<Vec<_>>(),
            [
                (
                    Some(milho),
                    Some("Milho"),
                    WeightTotals {
                        count: 1,
                        net_weight_kg: 12_000
                    },
                    WeightTotals::default()
                ),
                (
                    Some(soja),
                    Some("Soja"),
                    WeightTotals {
                        count: 2,
                        net_weight_kg: 50_000
                    },
                    WeightTotals {
                        count: 1,
                        net_weight_kg: 15_000
                    }
                ),
                (
                    None,
                    None,
                    WeightTotals {
                        count: 1,
                        net_weight_kg: 28_000
                    },
                    WeightTotals::default()
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_removed_product_keeps_its_id_without_a_name_before_the_unlinked_group() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let removed = Uuid::now_v7();
        add(&fake, today(company, Direction::Inbound, 1_000), None);
        add(
            &fake,
            today(company, Direction::Inbound, 2_000),
            Some(removed),
        );

        let summary = summarize(fake, ports, &owner(company)).await;

        assert_eq!(
            summary
                .by_product
                .iter()
                .map(|p| (p.product_id, p.product_name.clone()))
                .collect::<Vec<_>>(),
            [(None, None), (Some(removed), None)]
        );
    }

    #[tokio::test]
    async fn counts_pesagens_avulsas_apart_from_the_weights() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let mut avulsa = today(company, Direction::Inbound, 40_000);
        avulsa.third_party = true;
        add(&fake, avulsa, None);
        add(&fake, today(company, Direction::Inbound, 10_000), None);

        let summary = summarize(fake, ports, &owner(company)).await;

        assert_eq!(summary.third_party_count, 1);
        assert_eq!(
            summary.inbound,
            WeightTotals {
                count: 1,
                net_weight_kg: 10_000
            }
        );
        assert_eq!(summary.by_product.len(), 1);
        assert_eq!(summary.by_product[0].inbound.net_weight_kg, 10_000);
    }

    #[tokio::test]
    async fn leaves_out_other_days_removed_tickets_and_other_companies() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let yesterday = start_of(date_of(Utc::now())) - Duration::minutes(1);
        let tomorrow = end_of(date_of(Utc::now()));
        add(
            &fake,
            weighed(company, yesterday, Direction::Inbound, 1_000),
            None,
        );
        add(
            &fake,
            weighed(company, tomorrow, Direction::Inbound, 1_000),
            None,
        );
        let removed = add(&fake, today(company, Direction::Inbound, 1_000), None);
        fake.set_status(removed.id(), |t| t.remove().unwrap());
        add(
            &fake,
            today(Uuid::now_v7(), Direction::Inbound, 1_000),
            None,
        );

        let summary = summarize(fake, ports, &owner(company)).await;

        assert_eq!(summary.inbound, WeightTotals::default());
        assert_eq!(summary.outbound, WeightTotals::default());
        assert!(summary.by_product.is_empty());
    }

    #[tokio::test]
    async fn counts_tickets_awaiting_links_or_rejected_of_any_day() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let old = Utc::now() - Duration::days(10);
        add(
            &fake,
            weighed(company, old, Direction::Inbound, 1_000),
            None,
        );
        add(&fake, today(company, Direction::Inbound, 1_000), None);
        let rejected = add(
            &fake,
            weighed(company, old, Direction::Inbound, 1_000),
            None,
        );
        let posted = add(&fake, today(company, Direction::Inbound, 1_000), None);
        let removed = add(&fake, today(company, Direction::Inbound, 1_000), None);
        let stock_links = links(Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        fake.set_status(rejected.id(), |t| {
            t.request_stock(&stock_links);
            t.apply(StockResult::Rejected("harvest_not_found".into()));
        });
        fake.set_status(posted.id(), |t| {
            t.request_stock(&stock_links);
            t.apply(StockResult::Posted(Uuid::now_v7()));
        });
        fake.set_status(removed.id(), |t| t.remove().unwrap());
        add(
            &fake,
            today(Uuid::now_v7(), Direction::Inbound, 1_000),
            None,
        );

        let summary = summarize(fake, ports, &owner(company)).await;

        assert_eq!(
            summary.needs_attention,
            NeedsAttention {
                awaiting_links: 2,
                rejected: 1
            }
        );
    }

    #[tokio::test]
    async fn answers_the_date_in_brasilia() {
        let summary = summarize(
            FakeWeighing::new(),
            FakePorts::new(),
            &owner(Uuid::now_v7()),
        )
        .await;

        assert_eq!(summary.date, date_of(summary.as_of));
    }

    #[tokio::test]
    async fn requires_ticket_read_and_accepts_an_integration_key_holding_it() {
        let company = Uuid::now_v7();
        let usecase = SummarizeTicketsUseCase::new(FakeWeighing::new(), FakePorts::new());

        let denied = usecase
            .handle(
                &restricted(company, &["scale:read"]),
                SummarizeTicketsRequest,
            )
            .await;
        let key = usecase
            .handle(
                &integration(company, &["ticket:read"]),
                SummarizeTicketsRequest,
            )
            .await;

        assert!(is_forbidden(&denied));
        assert!(key.is_ok());
    }
}
