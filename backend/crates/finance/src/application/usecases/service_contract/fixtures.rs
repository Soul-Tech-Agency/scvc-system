use chrono::{DateTime, Datelike, Utc};
use rust_decimal::Decimal;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::register::{
    RegisterServiceContractRequest, RegisterServiceContractUseCase, ServiceLineInput,
};
use crate::application::ports::ticket_directory::{ServiceTicketInfo, TicketStockStatus};
use crate::application::usecases::fixtures::{Kit, date};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::ticket_direction::TicketDirection;

pub fn year() -> i32 {
    today().year()
}

pub fn cleaning_line() -> ServiceLineInput {
    ServiceLineInput {
        service_type: "cleaning".to_string(),
        pricing: "per_sack".to_string(),
        price: 150,
        base_moisture: None,
    }
}

pub fn drying_line() -> ServiceLineInput {
    ServiceLineInput {
        service_type: "drying".to_string(),
        pricing: "per_sack_per_moisture_point".to_string(),
        price: 100,
        base_moisture: Some(Decimal::from(14)),
    }
}

pub fn request(kit: &Kit) -> RegisterServiceContractRequest {
    RegisterServiceContractRequest {
        retry: None,
        number: None,
        partner_id: kit.producer,
        product_id: kit.soybean.id,
        harvest_id: kit.harvest.id,
        estimated_quantity: Some(60_000 * 1_000),
        billing_basis: None,
        payment_modality: "term".to_string(),
        payment_term_days: Some(30),
        payment_due_on: None,
        delivery_from: date("2026-11-01"),
        delivery_until: date("2026-11-30"),
        notes: Some("Serviço do Prado".to_string()),
        lines: vec![cleaning_line(), drying_line()],
        trading_field: None,
    }
}

pub async fn registered_with(
    kit: &Kit,
    request: RegisterServiceContractRequest,
) -> ServiceContract {
    RegisterServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
        .unwrap()
        .data
        .contract
}

pub async fn registered(kit: &Kit) -> ServiceContract {
    registered_with(kit, request(kit)).await
}

pub fn stored(kit: &Kit, id: Uuid) -> ServiceContract {
    kit.store
        .state()
        .service_contracts
        .iter()
        .find(|contract| contract.id() == id)
        .cloned()
        .unwrap()
}

pub fn ticket_at(kit: &Kit, at: DateTime<Utc>, moisture: &[&str]) -> ServiceTicketInfo {
    let id = Uuid::now_v7();
    let ticket = ServiceTicketInfo {
        id,
        scale_code: format!("T-{}", &id.simple().to_string()[20..]),
        direction: TicketDirection::Inbound,
        third_party: false,
        net_weight_kg: 30_000,
        final_weight_grams: Some(29_400_000),
        owner_id: Some(kit.producer),
        product_id: Some(kit.soybean.id),
        stock_status: TicketStockStatus::Posted,
        stock_movement_id: Some(Uuid::now_v7()),
        moisture_values: moisture
            .iter()
            .map(|value| value.parse().unwrap())
            .collect(),
        second_weighing_at: at,
    };
    kit.tickets.set_service(kit.company_id, ticket.clone());
    ticket
}

pub fn ticket(kit: &Kit) -> ServiceTicketInfo {
    ticket_at(kit, "2026-11-10T15:00:00Z".parse().unwrap(), &["18"])
}

pub fn linked(
    kit: &Kit,
    contract: &ServiceContract,
    ticket: &ServiceTicketInfo,
) -> ServiceTicketLink {
    let link = ServiceTicketLink::new(
        kit.company_id,
        contract.id(),
        ticket.id,
        ticket.final_weight_grams.unwrap_or_default(),
    );
    kit.store
        .seed(|state| state.service_links.push(link.clone()));
    link
}

pub fn code_of<T>(result: Result<T, UseCaseError>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => code(&error),
    }
}

pub fn code(error: &UseCaseError) -> String {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code.to_string(),
        UseCaseError::Domain(DomainError::Invalid { field, .. }) => format!("invalid:{field}"),
        UseCaseError::FieldRule { code, field, .. } => format!("{code}:{field}"),
        UseCaseError::Conflict { code, .. } => code.to_string(),
        UseCaseError::NotFound(entity) => format!("not_found:{entity}"),
        UseCaseError::Forbidden(permission) | UseCaseError::ForbiddenBecause { permission, .. } => {
            format!("forbidden:{permission}")
        }
        UseCaseError::AtIndex { index, error } => format!("{}@{index}", code(error)),
        UseCaseError::Repository(shared_kernel::RepositoryError::Conflict(_)) => {
            "conflict".to_string()
        }
        other => format!("{other:?}"),
    }
}
