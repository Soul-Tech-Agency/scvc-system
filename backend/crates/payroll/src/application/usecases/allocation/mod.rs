pub mod clear;
pub mod list;
pub mod set;

use std::collections::HashSet;

use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, Share};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::CostCenterSystemKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareRequest {
    pub cost_center_id: Uuid,
    pub share: i32,
}

pub async fn split_of(
    company_id: Uuid,
    lines: &[ShareRequest],
    cost_centers: &dyn CostCenterRepository,
) -> Result<AllocationSplit, UseCaseError> {
    let split = AllocationSplit::new(
        lines
            .iter()
            .map(|line| Share {
                cost_center_id: line.cost_center_id,
                share: line.share,
            })
            .collect(),
    )?;
    let live: HashSet<Uuid> = cost_centers
        .list(company_id)
        .await?
        .iter()
        .map(CostCenter::id)
        .collect();
    if split
        .shares()
        .iter()
        .any(|share| !live.contains(&share.cost_center_id))
    {
        return Err(UseCaseError::NotFound("cost_center"));
    }
    Ok(split)
}

pub fn administrative(centers: &[CostCenter]) -> Option<Uuid> {
    centers
        .iter()
        .find(|center| center.system_key() == Some(CostCenterSystemKey::Administrative))
        .map(CostCenter::id)
}

/// The centers already removed at the end of the month. The earlier months keep the cost of a
/// center that existed then.
pub fn removed_by(centers: &[CostCenter], competence: Competence) -> Vec<Uuid> {
    centers
        .iter()
        .filter(|center| {
            center
                .deleted_at()
                .map(|at| at.with_timezone(&Sao_Paulo).date_naive())
                .zip(competence.last_day())
                .is_some_and(|(removed_on, last)| removed_on <= last)
        })
        .map(CostCenter::id)
        .collect()
}

pub fn allocation_json(allocation: &Allocation) -> Value {
    json!({
        "id": allocation.id(),
        "employee_id": allocation.employee_id(),
        "scope": allocation.scope().as_str(),
        "valid_from": allocation.valid_from().first_day(),
        "origin": allocation.origin().as_str(),
        "lines": allocation.split().shares().iter().map(|share| json!({
            "cost_center_id": share.cost_center_id,
            "share": share.share,
        })).collect::<Vec<_>>(),
    })
}
