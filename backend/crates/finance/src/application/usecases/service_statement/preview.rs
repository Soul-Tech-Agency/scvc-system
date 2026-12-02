use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CREATE, Computed, compute, total_of};
use crate::application::usecases::service_contract::tickets::{
    MAX_TICKETS, check_count, unique_ids,
};
use crate::application::usecases::service_contract::{closed, find_contract, service_tickets};
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::value_objects::calendar::{end_of, start_of};

pub const PERIOD_LINKS_LIMIT: usize = 5_000;

pub struct PreviewServiceStatementRequest {
    pub service_contract_id: Uuid,
    pub ticket_ids: Option<Vec<Uuid>>,
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

pub struct ServiceStatementPreview {
    pub contract_version: i64,
    pub computed: Computed,
    pub total: i64,
    pub truncated: bool,
}

pub struct PreviewServiceStatementResponse {
    pub data: ServiceStatementPreview,
}

pub struct PreviewServiceStatementUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PreviewServiceStatementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn in_period(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        from: NaiveDate,
        until: NaiveDate,
    ) -> Result<(Vec<Uuid>, bool), UseCaseError> {
        let mut links = self
            .repositories
            .service_contracts
            .first_links(company_id, contract_id, false, PERIOD_LINKS_LIMIT + 1)
            .await?;
        let more_links = links.len() > PERIOD_LINKS_LIMIT;
        links.truncate(PERIOD_LINKS_LIMIT);
        let ids: Vec<Uuid> = links.iter().map(|link| link.ticket_id()).collect();
        let tickets = service_tickets(&self.ports, company_id, &ids).await?;
        let (start, end) = (start_of(from), end_of(until));
        let mut weighed: Vec<_> = tickets
            .values()
            .filter(|ticket| ticket.second_weighing_at >= start && ticket.second_weighing_at <= end)
            .map(|ticket| (ticket.second_weighing_at, ticket.id))
            .collect();
        weighed.sort();
        let truncated = more_links || weighed.len() > MAX_TICKETS;
        weighed.truncate(MAX_TICKETS);
        Ok((weighed.into_iter().map(|(_, id)| id).collect(), truncated))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewServiceStatementRequest,
    ) -> Result<PreviewServiceStatementResponse, UseCaseError> {
        actor.require(CREATE)?;
        let company_id = actor.company_id();
        let (ids, period) = match (request.ticket_ids, request.from, request.until) {
            (Some(ids), None, None) => {
                check_count(&ids)?;
                (unique_ids(&ids), None)
            }
            (None, Some(from), Some(until)) if from <= until => (Vec::new(), Some((from, until))),
            (None, Some(_), Some(_)) => {
                return Err(invalid(
                    "until",
                    "O fim do período não pode ser antes do início.",
                ));
            }
            _ => {
                return Err(invalid(
                    "ticket_ids",
                    "Escolha os tickets ou um período, um dos dois.",
                ));
            }
        };
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        if !contract.is_open() {
            return Err(closed());
        }
        let (ids, truncated) = match period {
            Some((from, until)) => {
                self.in_period(company_id, contract.id(), from, until)
                    .await?
            }
            None => (ids, false),
        };
        let computed = compute(&self.repositories, &self.ports, &contract, &ids).await?;
        let total = total_of(&computed.items)?;
        Ok(PreviewServiceStatementResponse {
            data: ServiceStatementPreview {
                contract_version: contract.version(),
                computed,
                total,
                truncated,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use rust_decimal::Decimal;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, registered_with, request, ticket, ticket_at,
    };
    use crate::application::usecases::service_contract::tickets::Refusal;
    use crate::application::usecases::service_statement::fixtures::confirmed;
    use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;

    fn usecase(kit: &Kit) -> PreviewServiceStatementUseCase {
        PreviewServiceStatementUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn of_tickets(contract_id: Uuid, ids: Vec<Uuid>) -> PreviewServiceStatementRequest {
        PreviewServiceStatementRequest {
            service_contract_id: contract_id,
            ticket_ids: Some(ids),
            from: None,
            until: None,
        }
    }

    #[tokio::test]
    async fn bills_each_ticket_on_each_line_exactly_and_writes_nothing() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let wet = ticket_at(&kit, "2026-11-05T12:00:00Z".parse().unwrap(), &["18.5"]);
        linked(&kit, &contract, &wet);
        let commits = kit.store.commits();

        let preview = usecase(&kit)
            .handle(
                &kit.member(&["service_statement:create"]),
                of_tickets(contract.id(), vec![wet.id]),
            )
            .await
            .unwrap()
            .data;

        let items = &preview.computed.items;
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].value, 75_000);
        assert_eq!(
            items[1].moisture_points,
            Some("4.5".parse::<Decimal>().unwrap())
        );
        assert_eq!(items[1].value, 225_000);
        assert_eq!(preview.total, 300_000);
        assert_eq!(preview.computed.billable, [wet.id]);
        assert_eq!(preview.contract_version, contract.version());
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn the_final_weight_and_per_tonne_follow_the_contract() {
        let kit = Kit::new();
        let mut final_weight = request(&kit);
        final_weight.billing_basis = Some("final_after_discounts".to_string());
        final_weight.lines = vec![
            crate::application::usecases::service_contract::register::ServiceLineInput {
                service_type: "cleaning".to_string(),
                pricing: "per_ton".to_string(),
                price: 2_500,
                base_moisture: None,
            },
        ];
        let contract = registered_with(&kit, final_weight).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);

        let preview = usecase(&kit)
            .handle(&kit.owner(), of_tickets(contract.id(), vec![ticket.id]))
            .await
            .unwrap()
            .data;

        assert_eq!(preview.computed.items[0].basis_weight_grams, 29_400_000);
        assert_eq!(preview.total, 73_500);
    }

    #[tokio::test]
    async fn refused_tickets_are_flagged_named_only_when_linked_here() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let elsewhere_contract = registered(&kit).await;
        let dry = ticket_at(&kit, Utc::now(), &[]);
        let ambiguous = ticket_at(&kit, Utc::now(), &["18", "19"]);
        let too_wet = ticket_at(&kit, Utc::now(), &["100.5"]);
        let billed = ticket(&kit);
        let not_here = ticket(&kit);
        let removed = ticket(&kit);
        for linked_here in [&dry, &ambiguous, &too_wet, &billed, &removed] {
            linked(&kit, &contract, linked_here);
        }
        linked(&kit, &elsewhere_contract, &not_here);
        confirmed(&kit, &contract, &[billed.id]).await;
        kit.tickets.forget_service(removed.id);
        let foreign = ticket(&other);

        let preview = usecase(&kit)
            .handle(
                &kit.owner(),
                of_tickets(
                    contract.id(),
                    vec![
                        dry.id,
                        ambiguous.id,
                        too_wet.id,
                        billed.id,
                        not_here.id,
                        removed.id,
                        foreign.id,
                        Uuid::now_v7(),
                    ],
                ),
            )
            .await
            .unwrap()
            .data;

        let flags: Vec<_> = preview
            .computed
            .flags
            .iter()
            .map(|flag| {
                (
                    flag.refusal,
                    flag.scale_code.is_some(),
                    flag.second_weighing_at.is_some(),
                )
            })
            .collect();
        assert_eq!(
            flags,
            [
                (Refusal::WithoutMoisture, true, true),
                (Refusal::MoistureAmbiguous, true, true),
                (Refusal::MoistureAmbiguous, true, true),
                (Refusal::Billed, true, true),
                (Refusal::NotLinked, false, false),
                (Refusal::NotLinkable, false, false),
                (Refusal::NotLinkable, false, false),
                (Refusal::NotLinkable, false, false),
            ]
        );
        assert!(preview.computed.billable.is_empty());
        assert_eq!(preview.total, 0);
    }

    #[tokio::test]
    async fn a_period_takes_the_linked_unbilled_tickets_weighed_in_it_by_brasilia_dates() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let late_night = ticket_at(&kit, "2026-11-11T02:30:00Z".parse().unwrap(), &["18"]);
        let next_day = ticket_at(&kit, "2026-11-11T03:30:00Z".parse().unwrap(), &["18"]);
        let unlinked = ticket_at(&kit, "2026-11-10T12:00:00Z".parse().unwrap(), &["18"]);
        linked(&kit, &contract, &late_night);
        linked(&kit, &contract, &next_day);

        let preview = usecase(&kit)
            .handle(
                &kit.owner(),
                PreviewServiceStatementRequest {
                    service_contract_id: contract.id(),
                    ticket_ids: None,
                    from: Some(date("2026-11-01")),
                    until: Some(date("2026-11-10")),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(preview.computed.billable, [late_night.id]);
        assert!(!preview.computed.billable.contains(&unlinked.id));
        assert!(!preview.truncated);
    }

    #[tokio::test]
    async fn a_period_stops_at_500_tickets_and_says_so() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let start: chrono::DateTime<Utc> = "2026-11-02T12:00:00Z".parse().unwrap();
        for minute in 0..501 {
            let ticket = ticket_at(&kit, start + Duration::minutes(minute), &["18"]);
            linked(&kit, &contract, &ticket);
        }

        let preview = usecase(&kit)
            .handle(
                &kit.owner(),
                PreviewServiceStatementRequest {
                    service_contract_id: contract.id(),
                    ticket_ids: None,
                    from: Some(date("2026-11-01")),
                    until: Some(date("2026-11-30")),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(preview.computed.billable.len(), 500);
        assert!(preview.truncated);
        assert!(
            kit.tickets
                .service_calls()
                .iter()
                .all(|batch| *batch <= 500)
        );
    }

    #[tokio::test]
    async fn a_period_reads_at_most_5000_links_and_says_there_may_be_more() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let start: chrono::DateTime<Utc> = "2026-11-02T12:00:00Z".parse().unwrap();
        let first = ticket_at(&kit, start, &["18"]);
        linked(&kit, &contract, &first);
        kit.store.seed(|state| {
            for _ in 0..PERIOD_LINKS_LIMIT {
                state.service_links.push(ServiceTicketLink::new(
                    kit.company_id,
                    contract.id(),
                    Uuid::now_v7(),
                    60_000,
                ));
            }
        });

        let preview = usecase(&kit)
            .handle(
                &kit.owner(),
                PreviewServiceStatementRequest {
                    service_contract_id: contract.id(),
                    ticket_ids: None,
                    from: Some(date("2026-11-01")),
                    until: Some(date("2026-11-30")),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(preview.computed.billable, vec![first.id]);
        assert!(preview.truncated);
        assert_eq!(
            kit.tickets.service_calls().iter().sum::<usize>(),
            PERIOD_LINKS_LIMIT + 1
        );
    }

    #[tokio::test]
    async fn a_period_with_exactly_5000_links_is_not_truncated() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let start: chrono::DateTime<Utc> = "2026-11-02T12:00:00Z".parse().unwrap();
        let first = ticket_at(&kit, start, &["18"]);
        linked(&kit, &contract, &first);
        kit.store.seed(|state| {
            for _ in 0..PERIOD_LINKS_LIMIT - 1 {
                state.service_links.push(ServiceTicketLink::new(
                    kit.company_id,
                    contract.id(),
                    Uuid::now_v7(),
                    60_000,
                ));
            }
        });

        let preview = usecase(&kit)
            .handle(
                &kit.owner(),
                PreviewServiceStatementRequest {
                    service_contract_id: contract.id(),
                    ticket_ids: None,
                    from: Some(date("2026-11-01")),
                    until: Some(date("2026-11-30")),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(preview.computed.billable, vec![first.id]);
        assert!(!preview.truncated);
    }

    #[tokio::test]
    async fn the_body_the_contract_and_the_permission_are_checked() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let foreign = registered(&other).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.member(&["service_statement:read"]),
                        of_tickets(contract.id(), vec![Uuid::now_v7()])
                    )
                    .await
            ),
            "forbidden:service_statement:create"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        PreviewServiceStatementRequest {
                            service_contract_id: contract.id(),
                            ticket_ids: Some(vec![Uuid::now_v7()]),
                            from: Some(date("2026-11-01")),
                            until: Some(date("2026-11-30")),
                        }
                    )
                    .await
            ),
            "invalid:ticket_ids"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), of_tickets(foreign.id(), vec![Uuid::now_v7()]))
                    .await
            ),
            "not_found:service_contract"
        );
        kit.store.seed(|state| state.service_contracts[0].close());
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        of_tickets(contract.id(), vec![Uuid::now_v7()])
                    )
                    .await
            ),
            "service_contract_closed"
        );
    }
}
