use uuid::Uuid;

use super::preview::{PreviewServiceStatementRequest, PreviewServiceStatementUseCase};
use super::register::{RegisterServiceStatementRequest, RegisterServiceStatementUseCase};
use crate::application::usecases::fixtures::{Kit, date};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::ServiceStatement;

pub async fn preview_total(kit: &Kit, contract: &ServiceContract, ids: &[Uuid]) -> (i64, i64) {
    let preview = PreviewServiceStatementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            PreviewServiceStatementRequest {
                service_contract_id: contract.id(),
                ticket_ids: Some(ids.to_vec()),
                from: None,
                until: None,
            },
        )
        .await
        .unwrap()
        .data;
    (preview.contract_version, preview.total)
}

pub async fn confirm_request(
    kit: &Kit,
    contract: &ServiceContract,
    ids: &[Uuid],
) -> RegisterServiceStatementRequest {
    let (contract_version, total) = preview_total(kit, contract, ids).await;
    RegisterServiceStatementRequest {
        service_contract_id: contract.id(),
        contract_version,
        ticket_ids: ids.to_vec(),
        issued_on: date("2026-11-20"),
        category_id: kit.income().id(),
        total,
    }
}

pub async fn confirmed(kit: &Kit, contract: &ServiceContract, ids: &[Uuid]) -> ServiceStatement {
    let request = confirm_request(kit, contract, ids).await;
    RegisterServiceStatementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
        .unwrap()
        .data
        .statement
}
