use chrono::DateTime;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{READ, find_contract};
use crate::application::ports::ticket_directory::{
    ServiceTicketCursor, ServiceTicketInfo, ServiceTicketSearch,
};
use crate::application::usecases::{Ports, Repositories, invalid};

pub const DEFAULT_LIMIT: u8 = 50;
pub const MAX_LIMIT: u8 = 100;
const WEIGHING_PAGES: usize = 5;

pub struct ServiceTicketSuggestionsRequest {
    pub service_contract_id: Uuid,
    pub after: Option<String>,
    pub limit: Option<u32>,
}

pub struct ServiceTicketSuggestionsResponse {
    pub data: Vec<ServiceTicketInfo>,
    pub next_cursor: Option<String>,
}

pub struct ServiceTicketSuggestionsUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub fn encode_cursor(cursor: ServiceTicketCursor) -> String {
    format!(
        "{}.{}",
        cursor.second_weighing_at.timestamp_micros(),
        cursor.id.simple()
    )
}

pub fn decode_cursor(text: &str) -> Result<ServiceTicketCursor, UseCaseError> {
    let malformed = || invalid("after", "O cursor da lista é inválido.");
    let (micros, id) = text.split_once('.').ok_or_else(malformed)?;
    let digits = micros.strip_prefix('-').unwrap_or(micros);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) || id.len() != 32 {
        return Err(malformed());
    }
    let micros: i64 = micros.parse().map_err(|_| malformed())?;
    let id = Uuid::try_parse(id).map_err(|_| malformed())?;
    let second_weighing_at = DateTime::from_timestamp_micros(micros).ok_or_else(malformed)?;
    Ok(ServiceTicketCursor {
        second_weighing_at,
        id,
    })
}

fn limit_of(limit: Option<u32>) -> Result<u8, UseCaseError> {
    match limit {
        None => Ok(DEFAULT_LIMIT),
        Some(limit) if (1..=u32::from(MAX_LIMIT)).contains(&limit) => {
            Ok(u8::try_from(limit).unwrap_or(MAX_LIMIT))
        }
        Some(_) => Err(invalid("limit", "Escolha de 1 a 100 tickets por página.")),
    }
}

impl ServiceTicketSuggestionsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ServiceTicketSuggestionsRequest,
    ) -> Result<ServiceTicketSuggestionsResponse, UseCaseError> {
        actor.require(READ)?;
        let limit = limit_of(request.limit)?;
        let mut after = request.after.as_deref().map(decode_cursor).transpose()?;
        let company_id = actor.company_id();
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        let mut data = Vec::new();
        let mut ended = false;
        'pages: for _ in 0..WEIGHING_PAGES {
            let page = self
                .ports
                .tickets
                .search_service_tickets(
                    company_id,
                    ServiceTicketSearch {
                        owner_id: contract.partner_id(),
                        product_id: contract.product_id(),
                        from: contract.delivery_from(),
                        until: contract.delivery_until(),
                        after,
                        limit,
                    },
                )
                .await?;
            let last_page = page.len() < usize::from(limit);
            let ids: Vec<Uuid> = page.iter().map(|ticket| ticket.id).collect();
            let linked = self
                .repositories
                .service_contracts
                .links_of_tickets(company_id, &ids)
                .await?;
            let count = page.len();
            for (index, ticket) in page.into_iter().enumerate() {
                after = Some(ServiceTicketCursor {
                    second_weighing_at: ticket.second_weighing_at,
                    id: ticket.id,
                });
                if !linked.iter().any(|link| link.ticket_id() == ticket.id) {
                    data.push(ticket);
                }
                if data.len() >= usize::from(limit) {
                    ended = last_page && index + 1 == count;
                    break 'pages;
                }
            }
            if last_page {
                ended = true;
                break;
            }
        }
        Ok(ServiceTicketSuggestionsResponse {
            data,
            next_cursor: if ended {
                None
            } else {
                after.map(encode_cursor)
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, ticket_at,
    };

    fn usecase(kit: &Kit) -> ServiceTicketSuggestionsUseCase {
        ServiceTicketSuggestionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(
        contract_id: Uuid,
        after: Option<String>,
        limit: u32,
    ) -> ServiceTicketSuggestionsRequest {
        ServiceTicketSuggestionsRequest {
            service_contract_id: contract_id,
            after,
            limit: Some(limit),
        }
    }

    #[tokio::test]
    async fn pages_the_unlinked_tickets_of_the_period_and_the_cursor_always_moves_on() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let start: chrono::DateTime<Utc> = "2026-11-02T12:00:00Z".parse().unwrap();
        let tickets: Vec<_> = (0..5)
            .map(|hour| ticket_at(&kit, start + Duration::hours(hour), &["18"]))
            .collect();
        ticket_at(&kit, "2026-12-02T12:00:00Z".parse().unwrap(), &["18"]);
        linked(&kit, &contract, &tickets[1]);
        let usecase = usecase(&kit);

        let first = usecase
            .handle(
                &kit.member(&["service_contract:read"]),
                request(contract.id(), None, 2),
            )
            .await
            .unwrap();
        let second = usecase
            .handle(
                &kit.owner(),
                request(contract.id(), first.next_cursor.clone(), 2),
            )
            .await
            .unwrap();
        let third = usecase
            .handle(
                &kit.owner(),
                request(contract.id(), second.next_cursor.clone(), 2),
            )
            .await
            .unwrap();

        let ids = |page: &ServiceTicketSuggestionsResponse| -> Vec<Uuid> {
            page.data.iter().map(|ticket| ticket.id).collect()
        };
        assert_eq!(ids(&first), [tickets[0].id, tickets[2].id]);
        assert_eq!(ids(&second), [tickets[3].id, tickets[4].id]);
        assert!(third.data.is_empty());
        assert_eq!(third.next_cursor, None);
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn a_malformed_cursor_or_limit_is_invalid() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let usecase = usecase(&kit);

        for cursor in [
            "",
            "abc",
            "12.xyz",
            "1.0000",
            "99999999999999999999.0190f2e0c9d27c6ab4a1e8ad4b6a4d5e",
        ] {
            assert_eq!(
                code_of(
                    usecase
                        .handle(
                            &kit.owner(),
                            request(contract.id(), Some(cursor.to_string()), 10)
                        )
                        .await
                ),
                "invalid:after",
                "{cursor}"
            );
        }
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), request(contract.id(), None, 101))
                    .await
            ),
            "invalid:limit"
        );
        let cursor = ServiceTicketCursor {
            second_weighing_at: "2026-11-02T12:00:00.123456Z".parse().unwrap(),
            id: Uuid::now_v7(),
        };
        assert_eq!(decode_cursor(&encode_cursor(cursor)).unwrap(), cursor);
    }

    #[tokio::test]
    async fn needs_service_contract_read() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["ticket:read"]),
                        request(contract.id(), None, 10)
                    )
                    .await
            ),
            "forbidden:service_contract:read"
        );
    }
}
