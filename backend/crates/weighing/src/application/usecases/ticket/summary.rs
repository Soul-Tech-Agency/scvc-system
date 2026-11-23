use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, NaiveDate, SubsecRound, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::TicketRepository;
use crate::enterprise::value_objects::{Direction, brasilia};

pub(crate) struct SummarizeTicketsRequest {
    pub(crate) now: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DirectionTotals {
    pub(crate) count: i64,
    pub(crate) net_weight_kg: i64,
}

impl DirectionTotals {
    fn add(&mut self, count: i64, net_weight_kg: i64) {
        self.count += count;
        self.net_weight_kg += net_weight_kg;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductTotals {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) product_name: Option<String>,
    pub(crate) inbound: DirectionTotals,
    pub(crate) outbound: DirectionTotals,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TicketSummary {
    pub(crate) date: NaiveDate,
    pub(crate) as_of: DateTime<FixedOffset>,
    pub(crate) inbound: DirectionTotals,
    pub(crate) outbound: DirectionTotals,
    pub(crate) third_party: i64,
    pub(crate) by_product: Vec<ProductTotals>,
    pub(crate) awaiting_links: i64,
    pub(crate) rejected: i64,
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
        request: SummarizeTicketsRequest,
    ) -> Result<SummarizeTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let date = brasilia::date_of(request.now);
        let totals = self
            .ticket_repository
            .totals(
                actor.company_id(),
                brasilia::start_of(date),
                brasilia::end_of(date),
            )
            .await?;

        let mut inbound = DirectionTotals::default();
        let mut outbound = DirectionTotals::default();
        let mut third_party = 0;
        let mut by_product: BTreeMap<Option<Uuid>, (DirectionTotals, DirectionTotals)> =
            BTreeMap::new();
        for group in &totals.groups {
            if group.third_party {
                third_party += group.count;
                continue;
            }
            let row = by_product.entry(group.product_id).or_default();
            let (all, per_product) = match group.direction {
                Direction::Inbound => (&mut inbound, &mut row.0),
                Direction::Outbound => (&mut outbound, &mut row.1),
            };
            all.add(group.count, group.net_weight_kg);
            per_product.add(group.count, group.net_weight_kg);
        }

        let ids: Vec<Uuid> = by_product.keys().flatten().copied().collect();
        let names: HashMap<Uuid, String> = if ids.is_empty() {
            HashMap::new()
        } else {
            self.product_catalog
                .find(actor.company_id(), &ids)
                .await?
                .into_iter()
                .map(|p| (p.id, p.name))
                .collect()
        };
        let mut by_product: Vec<ProductTotals> = by_product
            .into_iter()
            .map(|(product_id, (inbound, outbound))| ProductTotals {
                product_id,
                product_name: product_id.and_then(|id| names.get(&id).cloned()),
                inbound,
                outbound,
            })
            .collect();
        by_product.sort_by(|a, b| {
            (
                a.product_name.is_none(),
                &a.product_name,
                a.product_id.is_none(),
                a.product_id,
            )
                .cmp(&(
                    b.product_name.is_none(),
                    &b.product_name,
                    b.product_id.is_none(),
                    b.product_id,
                ))
        });

        Ok(SummarizeTicketsResponse {
            data: TicketSummary {
                date,
                as_of: brasilia::local(request.now).trunc_subsecs(0),
                inbound,
                outbound,
                third_party,
                by_product,
                awaiting_links: totals.awaiting_links,
                rejected: totals.rejected,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{integration, is_forbidden, owner, restricted};
    use crate::application::usecases::ticket::register::tests::request;
    use crate::application::usecases::ticket::register::{
        ProductInput, RegisterTicketRequest, RegisterTicketUseCase,
    };
    use crate::enterprise::entities::StockResult;
    use crate::enterprise::entities::scale::tests::scale;
    use crate::enterprise::entities::ticket::tests::links;

    fn utc(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, hour, minute, 0)
            .unwrap()
    }

    struct Setup {
        fake: Arc<FakeWeighing>,
        ports: Arc<FakePorts>,
        company: Uuid,
        scale: Uuid,
        next: u32,
    }

    impl Setup {
        fn new() -> Self {
            let fake = FakeWeighing::new();
            let company = Uuid::now_v7();
            let scale = fake.add_scale(scale(company)).id();
            Self {
                fake,
                ports: FakePorts::new(),
                company,
                scale,
                next: 0,
            }
        }

        async fn ticket(
            &mut self,
            product: Option<&str>,
            direction: &str,
            second_weighing_at: DateTime<Utc>,
            third_party: bool,
        ) -> Uuid {
            self.next += 1;
            let request = RegisterTicketRequest {
                direction: direction.into(),
                first_weighing_at: second_weighing_at - Duration::hours(1),
                second_weighing_at,
                product: product.map(|code| ProductInput {
                    external_id: code.into(),
                    name: format!("PRODUTO {code}"),
                }),
                third_party: Some(third_party),
                ..request(self.scale, &self.next.to_string())
            };
            RegisterTicketUseCase::new(self.fake.clone())
                .handle(&owner(self.company), request)
                .await
                .unwrap()
                .data
                .id()
        }

        fn usecase(&self) -> SummarizeTicketsUseCase {
            SummarizeTicketsUseCase::new(self.fake.clone(), self.ports.clone())
        }
    }

    fn now() -> SummarizeTicketsRequest {
        SummarizeTicketsRequest {
            now: utc(23, 17, 5) + Duration::milliseconds(750),
        }
    }

    #[tokio::test]
    async fn totals_today_in_brasilia_per_direction_and_product() {
        let mut setup = Setup::new();
        let (corn, rice, removed) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        setup.ports.add_named_product(setup.company, corn, "Milho");
        setup.ports.add_named_product(setup.company, rice, "Arroz");
        setup
            .ticket(Some("12"), "inbound", utc(23, 3, 0), false)
            .await;
        setup
            .ticket(Some("12"), "outbound", utc(24, 2, 59), false)
            .await;
        setup
            .ticket(Some("15"), "inbound", utc(23, 12, 0), false)
            .await;
        setup
            .ticket(Some("13"), "inbound", utc(23, 12, 0), false)
            .await;
        setup.ticket(None, "inbound", utc(23, 12, 0), false).await;
        setup
            .ticket(Some("14"), "outbound", utc(23, 12, 0), false)
            .await;
        setup
            .ticket(Some("12"), "inbound", utc(23, 12, 0), true)
            .await;
        setup
            .ticket(Some("12"), "outbound", utc(23, 12, 0), true)
            .await;
        setup
            .ticket(Some("12"), "inbound", utc(23, 2, 59), false)
            .await;
        setup
            .ticket(Some("12"), "inbound", utc(24, 3, 0), false)
            .await;
        let gone = setup
            .ticket(Some("12"), "inbound", utc(23, 12, 0), false)
            .await;
        setup.fake.set_status(gone, |t| t.remove().unwrap());
        setup.fake.link_product("12", Some(corn));
        setup.fake.link_product("15", Some(rice));
        setup.fake.link_product("14", Some(removed));

        let summary = setup
            .usecase()
            .handle(&owner(setup.company), now())
            .await
            .unwrap()
            .data;

        let totals = |count, net_weight_kg| DirectionTotals {
            count,
            net_weight_kg,
        };
        assert_eq!(summary.date, NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        assert_eq!(summary.as_of.to_rfc3339(), "2026-11-23T14:05:00-03:00");
        assert_eq!(summary.inbound, totals(4, 132_000));
        assert_eq!(summary.outbound, totals(2, 66_000));
        assert_eq!(summary.third_party, 2);
        let rows: Vec<_> = summary
            .by_product
            .iter()
            .map(|r| {
                (
                    r.product_id,
                    r.product_name.as_deref(),
                    r.inbound,
                    r.outbound,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (Some(rice), Some("Arroz"), totals(1, 33_000), totals(0, 0)),
                (
                    Some(corn),
                    Some("Milho"),
                    totals(1, 33_000),
                    totals(1, 33_000)
                ),
                (Some(removed), None, totals(0, 0), totals(1, 33_000)),
                (None, None, totals(2, 66_000), totals(0, 0)),
            ]
        );
    }

    #[tokio::test]
    async fn counts_the_tickets_needing_attention_of_any_day() {
        let mut setup = Setup::new();
        setup
            .ticket(Some("12"), "inbound", utc(1, 12, 0), false)
            .await;
        setup
            .ticket(Some("12"), "inbound", utc(23, 12, 0), false)
            .await;
        let rejected = setup
            .ticket(Some("12"), "inbound", utc(2, 12, 0), false)
            .await;
        let posted = setup
            .ticket(Some("12"), "inbound", utc(2, 12, 0), false)
            .await;
        let gone = setup
            .ticket(Some("12"), "inbound", utc(2, 12, 0), false)
            .await;
        setup
            .ticket(Some("12"), "inbound", utc(2, 12, 0), true)
            .await;
        let result = |result: StockResult| {
            move |t: &mut crate::enterprise::entities::Ticket| {
                t.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
                t.apply(result);
            }
        };
        setup.fake.set_status(
            rejected,
            result(StockResult::Rejected("product_not_found".into())),
        );
        setup
            .fake
            .set_status(posted, result(StockResult::Posted(Uuid::now_v7())));
        setup.fake.set_status(gone, |t| t.remove().unwrap());

        let summary = setup
            .usecase()
            .handle(&owner(setup.company), now())
            .await
            .unwrap()
            .data;

        assert_eq!(summary.awaiting_links, 2);
        assert_eq!(summary.rejected, 1);
    }

    #[tokio::test]
    async fn reads_only_the_active_company() {
        let mut setup = Setup::new();
        setup
            .ticket(Some("12"), "inbound", utc(23, 12, 0), false)
            .await;

        let summary = setup
            .usecase()
            .handle(&owner(Uuid::now_v7()), now())
            .await
            .unwrap()
            .data;

        assert_eq!(summary.inbound, DirectionTotals::default());
        assert!(summary.by_product.is_empty());
        assert_eq!(summary.awaiting_links, 0);
    }

    #[tokio::test]
    async fn needs_ticket_read_and_accepts_an_integration_key_holding_it() {
        let setup = Setup::new();
        let usecase = setup.usecase();

        let denied = usecase
            .handle(&restricted(setup.company, &["scale:read"]), now())
            .await;
        let member = usecase
            .handle(&restricted(setup.company, &["ticket:read"]), now())
            .await;
        let key = usecase
            .handle(&integration(setup.company, &["ticket:read"]), now())
            .await;

        assert!(is_forbidden(&denied));
        assert!(member.is_ok());
        assert!(key.is_ok());
    }
}
