use rust_decimal::Decimal;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::basis_grams;
use crate::application::ports::ticket_directory::{ServiceTicketInfo, TicketStockStatus};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::ServiceStatementItem;
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::value_objects::service_pricing::points_of;
use crate::enterprise::value_objects::ticket_direction::TicketDirection;

pub const MAX_TICKETS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotLinkable,
    NotLinked,
    AlreadyLinked,
    Billed,
    WithoutMoisture,
    MoistureAmbiguous,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::NotLinkable => "ticket_not_linkable",
            Refusal::NotLinked => "ticket_not_linked",
            Refusal::AlreadyLinked => "ticket_already_linked",
            Refusal::Billed => "ticket_billed",
            Refusal::WithoutMoisture => "ticket_without_moisture",
            Refusal::MoistureAmbiguous => "ticket_moisture_ambiguous",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Refusal::NotLinkable => {
                "Este ticket não pode entrar neste contrato de serviço. Confira se é uma entrada lançada no estoque, com peso, do cliente e do produto do contrato."
            }
            Refusal::NotLinked => "Este ticket não está vinculado a este contrato de serviço.",
            Refusal::AlreadyLinked => "Este ticket já está vinculado a um contrato de serviço.",
            Refusal::Billed => {
                "Este ticket já foi cobrado em uma medição. Para desvinculá-lo ou cobrá-lo de novo, estorne a medição."
            }
            Refusal::WithoutMoisture => {
                "Este ticket não tem umidade medida, ou o desconto não estava marcado como umidade quando ele chegou. Marque o código em Descontos da balança, valendo também para os já recebidos, ou corrija o ticket na balança."
            }
            Refusal::MoistureAmbiguous => {
                "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem."
            }
        }
    }

    /// The 422 of link and confirm: `error.index` is the ticket's position in the request, which
    /// the route turns into `error.ticket_id`.
    pub fn error(self, index: usize) -> UseCaseError {
        UseCaseError::Domain(DomainError::Rule {
            code: self.code(),
            message: self.message().to_string(),
        })
        .at_index(index)
    }
}

pub fn unique_ids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut unique: Vec<Uuid> = Vec::with_capacity(ids.len());
    for id in ids {
        if !unique.contains(id) {
            unique.push(*id);
        }
    }
    unique
}

pub fn check_count(ids: &[Uuid]) -> Result<(), UseCaseError> {
    if ids.is_empty() || ids.len() > MAX_TICKETS {
        return Err(crate::application::usecases::invalid(
            "ticket_ids",
            "Escolha de 1 a 500 tickets.",
        ));
    }
    Ok(())
}

pub fn of_the_client(contract: &ServiceContract, ticket: &ServiceTicketInfo) -> bool {
    ticket.direction == TicketDirection::Inbound
        && !ticket.third_party
        && ticket.stock_status == TicketStockStatus::Posted
        && ticket.owner_id == Some(contract.partner_id())
        && ticket.product_id == Some(contract.product_id())
}

pub fn moisture(ticket: &ServiceTicketInfo) -> Result<Decimal, Refusal> {
    match ticket.moisture_values.as_slice() {
        [] => Err(Refusal::WithoutMoisture),
        [value] if *value < Decimal::ZERO || *value > Decimal::ONE_HUNDRED => {
            Err(Refusal::MoistureAmbiguous)
        }
        [value] => Ok(*value),
        _ => Err(Refusal::MoistureAmbiguous),
    }
}

/// Link's check of one ticket, in the order of ADR 0034 D3 (steps 1, 3 and 4).
pub fn check_link(
    contract: &ServiceContract,
    ticket: Option<&ServiceTicketInfo>,
    linked: bool,
) -> Result<(), Refusal> {
    let Some(ticket) = ticket else {
        return Err(Refusal::NotLinkable);
    };
    if !of_the_client(contract, ticket) || measured_grams(ticket).is_none() {
        return Err(Refusal::NotLinkable);
    }
    if linked {
        return Err(Refusal::AlreadyLinked);
    }
    Ok(())
}

pub fn measured_grams(ticket: &ServiceTicketInfo) -> Option<i64> {
    ticket.final_weight_grams.filter(|grams| *grams > 0)
}

/// Preview's and confirm's check of one ticket, in the order of ADR 0034 D3, then its items.
pub fn bill(
    contract: &ServiceContract,
    ticket: Option<&ServiceTicketInfo>,
    link: Option<&ServiceTicketLink>,
) -> Result<Result<Vec<ServiceStatementItem>, Refusal>, DomainError> {
    let Some(ticket) = ticket else {
        return Ok(Err(Refusal::NotLinkable));
    };
    let Some(link) = link.filter(|link| link.service_contract_id() == contract.id()) else {
        return Ok(Err(Refusal::NotLinked));
    };
    if !of_the_client(contract, ticket) {
        return Ok(Err(Refusal::NotLinkable));
    }
    if link.is_billed() {
        return Ok(Err(Refusal::Billed));
    }
    let Some(grams) = basis_grams(contract, ticket) else {
        return Ok(Err(Refusal::NotLinkable));
    };
    let mut items = Vec::with_capacity(contract.lines().len());
    for line in contract.lines() {
        let pricing = line.pricing();
        let measured = if pricing.needs_moisture() {
            match moisture(ticket) {
                Ok(measured) => Some(measured),
                Err(refusal) => return Ok(Err(refusal)),
            }
        } else {
            None
        };
        items.push(ServiceStatementItem {
            ticket_id: ticket.id,
            scale_code: ticket.scale_code.clone(),
            second_weighing_at: ticket.second_weighing_at,
            service_type: line.service_type(),
            pricing,
            basis_weight_grams: grams,
            measured_moisture: measured,
            moisture_points: measured.map(|measured| points_of(pricing.points_milli(measured))),
            value: pricing.value(grams, measured)?,
        });
    }
    Ok(Ok(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(values: &[&str]) -> ServiceTicketInfo {
        ServiceTicketInfo {
            id: Uuid::now_v7(),
            scale_code: "T-1".to_string(),
            direction: TicketDirection::Inbound,
            third_party: false,
            net_weight_kg: 30_000,
            final_weight_grams: Some(29_000_000),
            owner_id: None,
            product_id: None,
            stock_status: TicketStockStatus::Posted,
            stock_movement_id: None,
            moisture_values: values.iter().map(|value| value.parse().unwrap()).collect(),
            second_weighing_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn one_moisture_value_is_the_measured_one() {
        assert_eq!(moisture(&ticket(&["18.5"])), Ok("18.5".parse().unwrap()));
        assert_eq!(moisture(&ticket(&["100"])), Ok(Decimal::ONE_HUNDRED));
    }

    #[test]
    fn no_value_is_without_moisture_and_two_or_one_above_100_are_ambiguous() {
        assert_eq!(moisture(&ticket(&[])), Err(Refusal::WithoutMoisture));
        assert_eq!(
            moisture(&ticket(&["18", "17"])),
            Err(Refusal::MoistureAmbiguous)
        );
        assert_eq!(
            moisture(&ticket(&["100.001"])),
            Err(Refusal::MoistureAmbiguous)
        );
    }

    #[test]
    fn a_moisture_from_0_to_100_is_accepted_and_outside_it_is_ambiguous() {
        assert_eq!(
            moisture(&ticket(&["-0.001"])),
            Err(Refusal::MoistureAmbiguous)
        );
        assert_eq!(moisture(&ticket(&["0"])), Ok(Decimal::ZERO));
        assert_eq!(moisture(&ticket(&["100"])), Ok(Decimal::ONE_HUNDRED));
        assert_eq!(
            moisture(&ticket(&["100.001"])),
            Err(Refusal::MoistureAmbiguous)
        );
    }

    #[test]
    fn a_refusal_at_an_index_carries_its_code() {
        match Refusal::Billed.error(3) {
            UseCaseError::AtIndex { index, error } => {
                assert_eq!(index, 3);
                assert!(matches!(
                    *error,
                    UseCaseError::Domain(DomainError::Rule {
                        code: "ticket_billed",
                        ..
                    })
                ));
            }
            other => panic!("expected an indexed error, got {other:?}"),
        }
    }

    #[test]
    fn duplicated_ids_count_once_in_their_first_place() {
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(unique_ids(&[first, second, first]), [first, second]);
        assert!(check_count(&[]).is_err());
        assert!(check_count(&vec![first; 501]).is_err());
        assert!(check_count(&[first]).is_ok());
    }
}
