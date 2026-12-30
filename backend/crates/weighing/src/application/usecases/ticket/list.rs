use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources};
use crate::application::ports::product_catalog::CatalogProduct;
use crate::application::repositories::traits::ticket_repository::{
    ApprovalFilter, HeldTicket, OriginFilter, PartnerFilter, PossibleDuplicate, RedoView,
    TicketFilter, TicketRepository, TicketSearch,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::period::Period;
use crate::enterprise::value_objects::scale_review::ScaleReview;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::text::{SCALE_CODE, SEARCH};

#[derive(Default)]
pub struct ListTicketsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub scale_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub scale_code: Option<String>,
    pub direction: Option<String>,
    pub third_party: Option<bool>,
    pub corrected: Option<bool>,
    pub stock_status: Option<String>,
    pub product_alias_id: Option<Uuid>,
    pub participant_alias_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub partner_type: Option<String>,
    pub search: Option<String>,
    pub negative_balance: Option<bool>,
    pub removed_at_scale: Option<bool>,
    pub scale_review: Option<String>,
    pub scale_kept: Option<bool>,
    pub scale_redo_target: Option<bool>,
    pub origin: Option<String>,
    pub possible_duplicate: Option<bool>,
    pub manual_approval: Option<String>,
    pub awaiting_month: Option<bool>,
    pub do_not_post: Option<bool>,
    pub single_discount_waiting: Option<bool>,
    pub weight_check_waiting: Option<bool>,
    pub removed: Option<bool>,
}

pub struct ListTicketsResponse {
    pub data: Vec<Ticket>,
    pub labels: TicketLabels,
    pub meta: PageMeta,
    pub redos: Vec<RedoView>,
    pub possible_duplicates: Vec<PossibleDuplicate>,
    pub held: Vec<HeldTicket>,
}

pub struct ListTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn filter(request: ListTicketsRequest) -> Result<TicketFilter, DomainError> {
    let partner_type = request
        .partner_type
        .as_deref()
        .map(str::parse::<PartnerType>)
        .transpose()?;
    let partner = match (request.partner_id, partner_type) {
        (Some(partner_id), partner_type) => Some(PartnerFilter {
            partner_id,
            partner_type,
        }),
        (None, Some(_)) => {
            return Err(DomainError::Invalid {
                field: "partner_type",
                message: "Escolha o parceiro para filtrar pelo papel.".to_string(),
            });
        }
        (None, None) => None,
    };
    Ok(TicketFilter {
        scale_id: request.scale_id,
        period: Period::new(request.from, request.to)?,
        scale_code: SCALE_CODE.optional(request.scale_code.as_deref())?,
        direction: request
            .direction
            .as_deref()
            .map(str::parse::<Direction>)
            .transpose()?,
        third_party: request.third_party,
        corrected: request.corrected,
        stock_status: request
            .stock_status
            .as_deref()
            .map(str::parse::<StockStatus>)
            .transpose()?,
        product_alias_id: request.product_alias_id,
        participant_alias_id: request.participant_alias_id,
        product_id: request.product_id,
        partner,
        search: SEARCH
            .optional(request.search.as_deref())?
            .map(|text| TicketSearch::new(&text)),
        negative_balance: request.negative_balance,
        removed_at_scale: request.removed_at_scale,
        scale_excluded: None,
        scale_review: request
            .scale_review
            .as_deref()
            .map(str::parse::<ScaleReview>)
            .transpose()?,
        scale_kept: request.scale_kept,
        scale_redo_target: request.scale_redo_target,
        origin: request.origin.as_deref().map(origin).transpose()?,
        possible_duplicate: request.possible_duplicate,
        manual_approval: request
            .manual_approval
            .as_deref()
            .map(manual_approval)
            .transpose()?,
        awaiting_month: request.awaiting_month,
        do_not_post: request.do_not_post,
        single_discount_waiting: request.single_discount_waiting,
        discounted_product_ids: Vec::new(),
        weight_check_waiting: request.weight_check_waiting,
        removed: request.removed.unwrap_or(false),
    })
}

fn origin(value: &str) -> Result<OriginFilter, DomainError> {
    match value {
        "scale" => Ok(OriginFilter::Scale),
        "manual" => Ok(OriginFilter::Manual),
        _ => Err(DomainError::Invalid {
            field: "origin",
            message: "Origem inválida. Use scale (balança) ou manual.".to_string(),
        }),
    }
}

fn manual_approval(value: &str) -> Result<ApprovalFilter, DomainError> {
    match value {
        "waiting" => Ok(ApprovalFilter::Waiting),
        "refused" => Ok(ApprovalFilter::Refused),
        "none" => Ok(ApprovalFilter::Clear),
        _ => Err(DomainError::Invalid {
            field: "manual_approval",
            message: "Aprovação inválida. Use waiting, refused ou none.".to_string(),
        }),
    }
}

pub const MANUAL_SEARCH_LIMIT: u32 = 200;

impl ListTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTicketsRequest,
    ) -> Result<ListTicketsResponse, UseCaseError> {
        actor.require("ticket:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let mut filter = filter(request)?;
        self.search_registries(actor.company_id(), &mut filter)
            .await?;
        if filter.single_discount_waiting.is_some() {
            filter.discounted_product_ids = self.discounted_products(actor.company_id()).await?;
        }

        let tickets = self
            .ticket_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let references: Vec<&Ticket> = tickets.items.iter().collect();
        let mut labels = TicketLabels::load(&self.sources, actor.company_id(), &references).await?;
        let ids: Vec<Uuid> = tickets.items.iter().map(Ticket::id).collect();
        let redos = self
            .ticket_repository
            .find_open_redos(actor.company_id(), &ids)
            .await?;
        labels
            .load_redo_users(&self.sources, actor.company_id(), &redos)
            .await?;
        labels
            .load_exits(
                &self.sources,
                self.ticket_repository.as_ref(),
                actor.company_id(),
                &references,
            )
            .await?;
        let possible_duplicates = self
            .ticket_repository
            .possible_duplicates(actor.company_id(), &ids)
            .await?;
        let held = self
            .ticket_repository
            .old_ones_in_review(actor.company_id(), &ids)
            .await?;

        Ok(ListTicketsResponse {
            data: tickets.items,
            labels,
            meta: PageMeta::new(&page, tickets.total),
            redos,
            possible_duplicates,
            held,
        })
    }

    async fn discounted_products(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        let linked = self
            .sources
            .aliases
            .products
            .linked_product_ids(company_id)
            .await?;
        Ok(self
            .sources
            .products
            .find(company_id, &linked)
            .await?
            .into_iter()
            .filter(CatalogProduct::expects_discounts)
            .map(|product| product.id)
            .collect())
    }

    async fn search_registries(
        &self,
        company_id: Uuid,
        filter: &mut TicketFilter,
    ) -> Result<(), UseCaseError> {
        let Some(search) = filter.search.as_mut() else {
            return Ok(());
        };
        if self.sources.scales.manual(company_id).await?.is_none() {
            return Ok(());
        }
        search.partner_ids = self
            .sources
            .partners
            .search_ids(company_id, &search.text, MANUAL_SEARCH_LIMIT)
            .await?;
        search.product_ids = self
            .sources
            .products
            .search_ids(company_id, &search.text, MANUAL_SEARCH_LIMIT)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, moment, owner};
    use crate::application::usecases::ticket::register::RegisterTicketRequest;
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};

    fn usecase(world: &World) -> ListTicketsUseCase {
        ListTicketsUseCase::new(world.store.clone(), world.sources())
    }

    async fn ids(world: &World, request: ListTicketsRequest) -> Vec<Uuid> {
        usecase(world)
            .handle(&member(world.company_id, &["ticket:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(Ticket::id)
            .collect()
    }

    struct Tickets {
        first: Ticket,
        second: Ticket,
        avulsa: Ticket,
    }

    async fn three_tickets(world: &World) -> Tickets {
        let first = world.import_request(world.request()).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.scale_code = "48214".to_string();
        request.second_weighing_at = moment("2026-10-14T09:12:00-03:00");
        request.tractor_plate = Some("QWE4R56".to_string());
        request.participants[0].external_id = "87".to_string();
        request.participants[0].name = "João".to_string();
        let second = world.import_request(request).await;
        let mut request = world.request();
        request.external_id = "9003".to_string();
        request.scale_code = "48215".to_string();
        request.first_weighing_at = moment("2026-10-12T07:30:00-03:00");
        request.second_weighing_at = moment("2026-10-12T08:00:00-03:00");
        request.third_party = true;
        request.direction = "outbound".to_string();
        let avulsa = world.import_request(request).await;
        Tickets {
            first,
            second,
            avulsa,
        }
    }

    #[tokio::test]
    async fn lists_the_latest_second_weighing_first() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;

        let response = usecase(&world)
            .handle(&owner(world.company_id), ListTicketsRequest::default())
            .await
            .unwrap();

        assert_eq!(
            response.data.iter().map(Ticket::id).collect::<Vec<_>>(),
            [tickets.second.id(), tickets.first.id(), tickets.avulsa.id()]
        );
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn filters_by_third_party_direction_status_and_code() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;

        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    third_party: Some(true),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.avulsa.id()]
        );
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    third_party: Some(false),
                    direction: Some("inbound".to_string()),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id(), tickets.first.id()]
        );
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    stock_status: Some("awaiting_links".to_string()),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id()]
        );
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    scale_code: Some(" 48214 ".to_string()),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id()]
        );
    }

    #[tokio::test]
    async fn filters_by_corrected() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                UpdateTicketRequest {
                    tractor_plate: Some(None),
                    ..UpdateTicketRequest::new(tickets.first.id(), "Placa errada")
                },
            )
            .await
            .unwrap();

        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    corrected: Some(true),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.first.id()]
        );
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    corrected: Some(false),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id(), tickets.avulsa.id()]
        );
    }

    #[tokio::test]
    async fn filters_by_the_period_of_the_second_weighing_with_both_ends_included() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;

        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    from: Some(moment("2026-10-13T14:55:00-03:00")),
                    to: Some(moment("2026-10-14T09:12:00-03:00")),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id(), tickets.first.id()]
        );
    }

    #[tokio::test]
    async fn filters_by_the_partner_and_product_linked_to_the_codes() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;

        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    partner_id: Some(world.magno),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.first.id(), tickets.avulsa.id()]
        );
        assert!(
            ids(
                &world,
                ListTicketsRequest {
                    partner_id: Some(world.magno),
                    partner_type: Some("driver".to_string()),
                    ..ListTicketsRequest::default()
                }
            )
            .await
            .is_empty()
        );
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    product_id: Some(world.soybean),
                    ..ListTicketsRequest::default()
                }
            )
            .await
            .len(),
            3
        );
        let joao = world.alias_of(PartnerType::Producer, "87");
        assert_eq!(
            ids(
                &world,
                ListTicketsRequest {
                    participant_alias_id: Some(joao.id()),
                    ..ListTicketsRequest::default()
                }
            )
            .await,
            [tickets.second.id()]
        );
    }

    #[tokio::test]
    async fn searches_codes_plates_and_names() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;

        for (search, expected) in [
            ("48214", vec![tickets.second.id()]),
            ("qwe-4r56", vec![tickets.second.id()]),
            ("JOAO", vec![tickets.second.id()]),
        ] {
            assert_eq!(
                ids(
                    &world,
                    ListTicketsRequest {
                        search: Some(search.to_string()),
                        ..ListTicketsRequest::default()
                    }
                )
                .await,
                expected,
                "{search}"
            );
        }
    }

    #[tokio::test]
    async fn a_role_without_a_partner_or_an_unknown_status_is_invalid() {
        let world = World::new();

        for (request, field) in [
            (
                ListTicketsRequest {
                    partner_type: Some("producer".to_string()),
                    ..ListTicketsRequest::default()
                },
                "partner_type",
            ),
            (
                ListTicketsRequest {
                    stock_status: Some("lancado".to_string()),
                    ..ListTicketsRequest::default()
                },
                "stock_status",
            ),
            (
                ListTicketsRequest {
                    per_page: Some(101),
                    ..ListTicketsRequest::default()
                },
                "per_page",
            ),
        ] {
            match usecase(&world)
                .handle(&owner(world.company_id), request)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field: actual, .. })) => {
                    assert_eq!(actual, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn lists_only_the_tickets_of_the_active_company_not_removed() {
        let world = World::new().linked();
        let tickets = three_tickets(&world).await;
        world.store.update_ticket(tickets.avulsa.id(), |ticket| {
            ticket.remove_for_test();
        });

        assert_eq!(
            ids(&world, ListTicketsRequest::default()).await,
            [tickets.second.id(), tickets.first.id()]
        );
        assert!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), ListTicketsRequest::default())
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_discount_filter_finds_the_soybean_entries_without_one() {
        let world = World::new().linked();
        let request = |external_id: &str, discounts| RegisterTicketRequest {
            external_id: external_id.to_string(),
            discounts,
            ..world.request()
        };
        let none = world.import_request(request("7001", Vec::new())).await;
        let one = world
            .import_request(request("7002", world.request().discounts))
            .await;
        let waiting = |single_discount_waiting| ListTicketsRequest {
            single_discount_waiting: Some(single_discount_waiting),
            ..ListTicketsRequest::default()
        };

        let mut found = ids(&world, waiting(true)).await;
        found.sort_unstable();
        let mut both = [none.id(), one.id()];
        both.sort_unstable();
        assert_eq!(found, both);
        assert!(ids(&world, waiting(false)).await.is_empty());
    }

    #[tokio::test]
    async fn requires_ticket_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &[]),
                    ListTicketsRequest::default()
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }
}
