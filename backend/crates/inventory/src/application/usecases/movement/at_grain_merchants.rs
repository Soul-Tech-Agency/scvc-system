use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::brasilia_date;
use crate::application::ports::company_link_directory::{CompanyLinkDirectory, CompanyLinkSummary};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::ticket_codes::TicketCodes;
use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitCount, OwnerExitRepository, OwnerExitTotal,
};
use crate::enterprise::value_objects::period::Period;

const PERMISSION: &str = "movement:read";
const TICKET_READ: &str = "ticket:read";
const RECENT_DAYS: i64 = 7;
const MAX_LINES: u8 = 100;

pub struct ExitsAtGrainMerchantsRequest {
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

pub struct ExitsAtGrainMerchantsResponse {
    pub data: Vec<GrainMerchantLine>,
}

pub struct GrainMerchantLine {
    pub grain_merchant_name: String,
    pub exits: GrainMerchantExits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrainMerchantExits {
    Forbidden,
    PartnerRemoved,
    Found {
        /// Of the last days, whatever the period asked.
        count: OwnerExitCount,
        lines: Vec<FarmExit>,
        more: bool,
        /// Of the whole period, the lines left out too.
        totals: Vec<OwnerExitTotal>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmExit {
    pub day: NaiveDate,
    pub product_name: String,
    pub quantity: i64,
    pub by_ticket: bool,
    pub ticket_code: Option<String>,
    pub undone: bool,
}

/// What the farm sees of its own grain leaving a grain merchant linked to it. Whatever else that
/// company has (the buyer, the price, the plate, the reason written there) never crosses.
pub struct ExitsAtGrainMerchantsUseCase {
    owner_exit_repository: Arc<dyn OwnerExitRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
    company_link_directory: Arc<dyn CompanyLinkDirectory>,
    ticket_codes: Arc<dyn TicketCodes>,
}

impl ExitsAtGrainMerchantsUseCase {
    pub fn new(
        owner_exit_repository: Arc<dyn OwnerExitRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
        company_link_directory: Arc<dyn CompanyLinkDirectory>,
        ticket_codes: Arc<dyn TicketCodes>,
    ) -> Self {
        Self {
            owner_exit_repository,
            membership_directory,
            company_link_directory,
            ticket_codes,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ExitsAtGrainMerchantsRequest,
    ) -> Result<ExitsAtGrainMerchantsResponse, UseCaseError> {
        actor.require(PERMISSION)?;
        let user_id = actor.caller().require_user()?;
        let period = Period::new(request.from, request.to)?;

        let mut data = Vec::new();
        for link in self
            .company_link_directory
            .links_of_farm(actor.company_id())
            .await?
        {
            let exits = self
                .exits(actor.company_id(), user_id, &link, &period)
                .await?;
            if let Some(exits) = exits {
                data.push(GrainMerchantLine {
                    grain_merchant_name: link.grain_merchant_name,
                    exits,
                });
            }
        }
        Ok(ExitsAtGrainMerchantsResponse { data })
    }

    /// Each check comes before the reads it protects: the first that fails is all the farm learns.
    /// `None` when the link's partner no longer has the farm's document.
    async fn exits(
        &self,
        farm_company_id: Uuid,
        user_id: Uuid,
        link: &CompanyLinkSummary,
        period: &Period,
    ) -> Result<Option<GrainMerchantExits>, UseCaseError> {
        let grain_merchant = link.grain_merchant_company_id;
        if !self
            .membership_directory
            .allows(grain_merchant, user_id, PERMISSION)
            .await?
        {
            return Ok(Some(GrainMerchantExits::Forbidden));
        }
        if link.partner_removed {
            return Ok(Some(GrainMerchantExits::PartnerRemoved));
        }
        if !self
            .company_link_directory
            .partner_is_the_farm(farm_company_id, link)
            .await?
        {
            return Ok(None);
        }

        let count = self
            .owner_exit_repository
            .count(
                grain_merchant,
                link.partner_id,
                shared_kernel::now() - TimeDelta::days(RECENT_DAYS),
            )
            .await?;
        let mut exits = self
            .owner_exit_repository
            .in_period(grain_merchant, link.partner_id, period, MAX_LINES + 1)
            .await?;
        let more = exits.newest.len() > usize::from(MAX_LINES);
        exits.newest.truncate(usize::from(MAX_LINES));
        let codes = self.codes(user_id, grain_merchant, &exits.newest).await?;
        Ok(Some(GrainMerchantExits::Found {
            count,
            lines: exits
                .newest
                .into_iter()
                .map(|exit| FarmExit {
                    day: brasilia_date(exit.occurred_at),
                    product_name: exit.product_name,
                    quantity: exit.quantity,
                    by_ticket: exit.ticket_id.is_some(),
                    ticket_code: exit.ticket_id.and_then(|id| codes.get(&id).cloned()),
                    undone: exit.undone,
                })
                .collect(),
            more,
            totals: exits.totals,
        }))
    }

    /// Only for who also reads the tickets there.
    async fn codes(
        &self,
        user_id: Uuid,
        grain_merchant: Uuid,
        exits: &[OwnerExit],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let tickets: Vec<Uuid> = exits.iter().filter_map(|exit| exit.ticket_id).collect();
        if tickets.is_empty()
            || !self
                .membership_directory
                .allows(grain_merchant, user_id, TICKET_READ)
                .await?
        {
            return Ok(HashMap::new());
        }
        self.ticket_codes.codes(grain_merchant, &tickets).await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::company_link_directory::FakeCompanyLinkDirectory;
    use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
    use crate::application::ports::fakes::ticket_codes::FakeTicketCodes;
    use crate::application::repositories::fakes::owner_exit_repository::FakeOwnerExitRepository;
    use crate::application::usecases::fixtures::{date, integration, member, owner, system};

    fn link(name: &str) -> CompanyLinkSummary {
        CompanyLinkSummary {
            link_id: Uuid::now_v7(),
            grain_merchant_company_id: Uuid::now_v7(),
            grain_merchant_name: name.to_string(),
            partner_id: Uuid::now_v7(),
            partner_removed: false,
        }
    }

    /// The farm's own record there: whose exits are read.
    fn farm_there(link: &CompanyLinkSummary) -> (Uuid, Uuid) {
        (link.grain_merchant_company_id, link.partner_id)
    }

    fn exit(occurred_at: DateTime<Utc>, ticket_id: Option<Uuid>) -> OwnerExit {
        OwnerExit {
            occurred_at,
            product_name: "Soja".to_string(),
            ticket_id,
            quantity: 30_000_000,
            undone: false,
        }
    }

    fn days_ago(days: i64) -> DateTime<Utc> {
        shared_kernel::now() - TimeDelta::days(days)
    }

    struct Farm {
        actor: Actor,
        exits: Arc<FakeOwnerExitRepository>,
        codes: Arc<FakeTicketCodes>,
        links: Arc<FakeCompanyLinkDirectory>,
        usecase: ExitsAtGrainMerchantsUseCase,
    }

    /// The farm of `actor`, who has these permissions in these grain merchants.
    fn farm_read_by(
        actor: Actor,
        links: FakeCompanyLinkDirectory,
        allowed: &[(&CompanyLinkSummary, &str)],
        exits: FakeOwnerExitRepository,
        codes: FakeTicketCodes,
    ) -> Farm {
        let mut memberships = FakeMembershipDirectory::default();
        for (link, permission) in allowed {
            memberships = memberships.allowing(
                link.grain_merchant_company_id,
                actor.user_id().unwrap(),
                permission,
            );
        }
        let (exits, codes, links) = (Arc::new(exits), Arc::new(codes), Arc::new(links));
        Farm {
            usecase: ExitsAtGrainMerchantsUseCase::new(
                exits.clone(),
                Arc::new(memberships),
                links.clone(),
                codes.clone(),
            ),
            actor,
            exits,
            codes,
            links,
        }
    }

    impl Farm {
        async fn read_between(
            &self,
            from: Option<DateTime<Utc>>,
            to: Option<DateTime<Utc>>,
        ) -> Result<Vec<GrainMerchantLine>, UseCaseError> {
            self.usecase
                .handle(&self.actor, ExitsAtGrainMerchantsRequest { from, to })
                .await
                .map(|response| response.data)
        }

        /// The only grain merchant of the answer, with the whole period.
        async fn read_one(&self) -> GrainMerchantExits {
            let mut data = self.read_between(None, None).await.unwrap();
            assert_eq!(data.len(), 1);
            data.remove(0).exits
        }
    }

    #[tokio::test]
    async fn a_person_with_access_to_both_reads_the_exits_of_the_farm() {
        let link = link("Cerealista Exemplo");
        let (ticket, removed) = (Uuid::now_v7(), Uuid::now_v7());
        let late = "2026-01-10T23:30:00-03:00".parse().unwrap();
        let actor = member(Uuid::now_v7(), &["movement:read"]);
        let exits = FakeOwnerExitRepository::default()
            .with(farm_there(&link), days_ago(1), exit(late, Some(ticket)))
            .with(farm_there(&link), days_ago(1), exit(late, None))
            .with(
                farm_there(&link),
                days_ago(1),
                OwnerExit {
                    undone: true,
                    ..exit(late, Some(removed))
                },
            );
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default().with(actor.company_id(), link.clone()),
            &[(&link, "movement:read"), (&link, "ticket:read")],
            exits,
            FakeTicketCodes::default().with(link.grain_merchant_company_id, ticket, "4521"),
        );

        let data = farm.read_between(None, None).await.unwrap();

        let line = |by_ticket, ticket_code: Option<&str>, undone| FarmExit {
            day: date("2026-01-10"),
            product_name: "Soja".to_string(),
            quantity: 30_000_000,
            by_ticket,
            ticket_code: ticket_code.map(str::to_string),
            undone,
        };
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].grain_merchant_name, "Cerealista Exemplo");
        assert_eq!(
            data[0].exits,
            GrainMerchantExits::Found {
                count: OwnerExitCount {
                    recent: 2,
                    standing: 2
                },
                lines: vec![
                    line(true, Some("4521"), false),
                    line(false, None, false),
                    line(true, None, true),
                ],
                more: false,
                totals: vec![OwnerExitTotal {
                    product_name: "Soja".to_string(),
                    quantity: 60_000_000
                }],
            }
        );
    }

    #[tokio::test]
    async fn without_access_to_the_cerealista_no_exit_is_read_nor_counted() {
        let (closed, open) = (link("Cerealista Exemplo"), link("Armazém Modelo"));
        let actor = owner(Uuid::now_v7());
        let mut exits = FakeOwnerExitRepository::default();
        for link in [&closed, &open] {
            exits = exits.with(farm_there(link), days_ago(1), exit(days_ago(1), None));
        }
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default()
                .with(actor.company_id(), closed.clone())
                .with(actor.company_id(), open.clone()),
            &[(&closed, "ticket:read"), (&open, "movement:read")],
            exits,
            FakeTicketCodes::default(),
        );

        let data = farm.read_between(None, None).await.unwrap();

        assert_eq!(data[0].exits, GrainMerchantExits::Forbidden);
        assert!(matches!(
            data[1].exits,
            GrainMerchantExits::Found {
                count: OwnerExitCount { recent: 1, .. },
                ..
            }
        ));
        assert_eq!(farm.links.compared(), [open.partner_id]);
        assert_eq!(
            farm.exits.asked(),
            [farm_there(&open), farm_there(&open)],
            "the count and the list, of the open one only"
        );
    }

    #[tokio::test]
    async fn a_removed_record_stops_before_the_exits() {
        let mut link = link("Cerealista Exemplo");
        link.partner_removed = true;
        let actor = owner(Uuid::now_v7());
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default().with(actor.company_id(), link.clone()),
            &[(&link, "movement:read"), (&link, "ticket:read")],
            FakeOwnerExitRepository::default().with(
                farm_there(&link),
                days_ago(1),
                exit(days_ago(1), None),
            ),
            FakeTicketCodes::default(),
        );

        assert_eq!(farm.read_one().await, GrainMerchantExits::PartnerRemoved);
        assert!(farm.exits.asked().is_empty());
    }

    #[tokio::test]
    async fn a_record_with_another_document_is_left_out() {
        let link = link("Cerealista Exemplo");
        let actor = owner(Uuid::now_v7());
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default()
                .with(actor.company_id(), link.clone())
                .with_another_document(link.partner_id),
            &[(&link, "movement:read"), (&link, "ticket:read")],
            FakeOwnerExitRepository::default().with(
                farm_there(&link),
                days_ago(1),
                exit(days_ago(1), None),
            ),
            FakeTicketCodes::default(),
        );

        assert!(farm.read_between(None, None).await.unwrap().is_empty());
        assert!(farm.exits.asked().is_empty());
    }

    #[tokio::test]
    async fn the_owner_of_the_exits_always_comes_from_the_link() {
        let (of_this_farm, of_another) = (link("Cerealista Exemplo"), link("Armazém Modelo"));
        let actor = owner(Uuid::now_v7());
        let someone_else = (of_this_farm.grain_merchant_company_id, Uuid::now_v7());
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default()
                .with(actor.company_id(), of_this_farm.clone())
                .with(Uuid::now_v7(), of_another.clone()),
            &[
                (&of_this_farm, "movement:read"),
                (&of_another, "movement:read"),
            ],
            FakeOwnerExitRepository::default()
                .with(someone_else, days_ago(1), exit(days_ago(1), None))
                .with(
                    farm_there(&of_another),
                    days_ago(1),
                    exit(days_ago(1), None),
                ),
            FakeTicketCodes::default(),
        );

        assert_eq!(
            farm.read_one().await,
            GrainMerchantExits::Found {
                count: OwnerExitCount::default(),
                lines: Vec::new(),
                more: false,
                totals: Vec::new(),
            }
        );
        assert_eq!(
            farm.exits.asked(),
            [farm_there(&of_this_farm), farm_there(&of_this_farm)]
        );
    }

    #[tokio::test]
    async fn the_code_is_asked_only_with_ticket_read_there() {
        let link = link("Cerealista Exemplo");
        let ticket = Uuid::now_v7();
        for reads_tickets in [true, false] {
            let actor = member(Uuid::now_v7(), &["movement:read", "ticket:read"]);
            let mut allowed = vec![(&link, "movement:read")];
            if reads_tickets {
                allowed.push((&link, "ticket:read"));
            }
            let farm = farm_read_by(
                actor.clone(),
                FakeCompanyLinkDirectory::default().with(actor.company_id(), link.clone()),
                &allowed,
                FakeOwnerExitRepository::default()
                    .with(
                        farm_there(&link),
                        days_ago(1),
                        exit(days_ago(1), Some(ticket)),
                    )
                    .with(farm_there(&link), days_ago(1), exit(days_ago(1), None)),
                FakeTicketCodes::default().with(link.grain_merchant_company_id, ticket, "4521"),
            );

            let GrainMerchantExits::Found { lines, .. } = farm.read_one().await else {
                panic!("the exits are read");
            };

            assert!(lines[0].by_ticket && !lines[1].by_ticket);
            assert_eq!(
                lines[0].ticket_code.as_deref(),
                reads_tickets.then_some("4521")
            );
            let asked = [(link.grain_merchant_company_id, vec![ticket])];
            assert_eq!(farm.codes.asked(), &asked[..usize::from(reads_tickets)]);
        }
    }

    #[tokio::test]
    async fn a_hundred_and_one_exits_answer_a_hundred_more_and_the_total_of_all() {
        let link = link("Cerealista Exemplo");
        for exits in [100, 101] {
            let actor = owner(Uuid::now_v7());
            let mut stored = FakeOwnerExitRepository::default();
            for _ in 0..exits {
                stored = stored.with(farm_there(&link), days_ago(30), exit(days_ago(30), None));
            }
            let farm = farm_read_by(
                actor.clone(),
                FakeCompanyLinkDirectory::default().with(actor.company_id(), link.clone()),
                &[(&link, "movement:read")],
                stored,
                FakeTicketCodes::default(),
            );

            let GrainMerchantExits::Found {
                lines,
                more,
                totals,
                ..
            } = farm.read_one().await
            else {
                panic!("the exits are read");
            };

            assert_eq!((lines.len(), more), (100, exits > 100));
            assert_eq!(totals[0].quantity, exits * 30_000_000);
        }
    }

    #[tokio::test]
    async fn the_count_is_of_the_last_seven_days_and_the_lines_are_of_the_period() {
        let link = link("Cerealista Exemplo");
        let actor = owner(Uuid::now_v7());
        let typed_today = exit(days_ago(20), None);
        let farm = farm_read_by(
            actor.clone(),
            FakeCompanyLinkDirectory::default().with(actor.company_id(), link.clone()),
            &[(&link, "movement:read")],
            FakeOwnerExitRepository::default()
                .with(farm_there(&link), days_ago(0), typed_today)
                .with(farm_there(&link), days_ago(6), exit(days_ago(6), None))
                .with(farm_there(&link), days_ago(8), exit(days_ago(8), None)),
            FakeTicketCodes::default(),
        );
        let read = async |from| {
            let data = farm.read_between(Some(from), None).await.unwrap();
            match &data[0].exits {
                GrainMerchantExits::Found { count, lines, .. } => (count.recent, lines.len()),
                other => panic!("the exits are read, got {other:?}"),
            }
        };

        assert_eq!(read(days_ago(30)).await, (2, 3));
        assert_eq!(read(days_ago(7)).await, (2, 1));
        assert_eq!(read(days_ago(1)).await, (2, 0));
    }

    #[tokio::test]
    async fn an_integration_key_is_refused() {
        let link = link("Cerealista Exemplo");
        let company_id = Uuid::now_v7();
        let farm = farm_read_by(
            owner(company_id),
            FakeCompanyLinkDirectory::default().with(company_id, link.clone()),
            &[(&link, "movement:read")],
            FakeOwnerExitRepository::default(),
            FakeTicketCodes::default(),
        );
        let refused = async |actor: Actor| {
            let request = ExitsAtGrainMerchantsRequest {
                from: None,
                to: None,
            };
            farm.usecase.handle(&actor, request).await.err()
        };

        for actor in [
            integration(company_id, &["movement:read"]),
            system(company_id),
        ] {
            assert!(matches!(
                refused(actor).await,
                Some(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            refused(member(company_id, &["stock_balance:read"])).await,
            Some(UseCaseError::Forbidden("movement:read"))
        ));
        assert!(farm.links.compared().is_empty());
        assert!(farm.exits.asked().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_period_that_ends_before_it_starts() {
        let actor = owner(Uuid::now_v7());
        let farm = farm_read_by(
            actor,
            FakeCompanyLinkDirectory::default(),
            &[],
            FakeOwnerExitRepository::default(),
            FakeTicketCodes::default(),
        );

        let refused = farm
            .read_between(Some(days_ago(1)), Some(days_ago(2)))
            .await
            .err();

        assert!(matches!(
            refused,
            Some(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                ..
            }))
        ));
    }
}
