use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ShareRequest, allocation_json, split_of};
use crate::application::ports::clock::Clock;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, conflict, map_conflict, require_write,
};
use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::AllocationScope;

pub struct SetAllocationRequest {
    pub employee_ids: Vec<Uuid>,
    pub scope: String,
    pub valid_from: NaiveDate,
    pub lines: Vec<ShareRequest>,
    /// The recorded division the caller saw (`Some(None)`: none): the default for the scope
    /// `default`, the one in effect in the month for `month`.
    /// `None` checks nothing.
    pub expected: Option<Option<Uuid>>,
}

pub struct SetAllocationResponse {
    pub data: Vec<Allocation>,
}

pub struct SetAllocationUseCase {
    allocation_repository: Arc<dyn AllocationRepository>,
    cost_center_repository: Arc<dyn CostCenterRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    clock: Arc<dyn Clock>,
}

impl SetAllocationUseCase {
    pub fn new(
        allocation_repository: Arc<dyn AllocationRepository>,
        cost_center_repository: Arc<dyn CostCenterRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            allocation_repository,
            cost_center_repository,
            employee_directory,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetAllocationRequest,
    ) -> Result<SetAllocationResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
        let company_id = actor.company_id();
        let mut ids = request.employee_ids.clone();
        ids.sort();
        ids.dedup();
        if ids.is_empty() || ids.len() > 500 {
            return Err(shared_kernel::DomainError::Invalid {
                field: "employee_ids",
                message: "Escolha de 1 a 500 funcionários.".to_string(),
            }
            .into());
        }
        let found = self.employee_directory.find_many(company_id, &ids).await?;
        if found.len() != ids.len() {
            return Err(UseCaseError::NotFound("employee"));
        }
        let scope: AllocationScope = request.scope.parse()?;
        let valid_from = Competence::new("valid_from", request.valid_from)?;
        let today = self.clock.today();
        let current = Competence::of(today.year(), today.month())?;
        let split = split_of(
            company_id,
            &request.lines,
            self.cost_center_repository.as_ref(),
        )
        .await?;
        let now = self.clock.now();
        let allocations = ids
            .iter()
            .map(|employee_id| {
                Allocation::by_user(
                    company_id,
                    *employee_id,
                    scope,
                    valid_from,
                    split.clone(),
                    current,
                    actor_id(actor),
                    now,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let subjects: Vec<Uuid> = found.iter().map(|employee| employee.partner_id).collect();
        let action = ActionPerformed::new(
            actor,
            "payroll.allocation.set",
            "payroll_allocation",
            allocations[0].id(),
        )
        .after(Value::Array(
            allocations.iter().map(allocation_json).collect(),
        ))
        .personal_fields((0..allocations.len()).map(|index| format!("/{index}/lines")))
        .subject_ids(subjects)
        .read_permission(AUDIT_READ_PERMISSION);
        self.allocation_repository
            .set(&allocations, request.expected, &action)
            .await
            .map_err(|error| {
                map_conflict(error, "allocations_key", || {
                    conflict(
                        "allocation_changed",
                        "Este rateio mudou depois que você abriu. Abra de novo, confira e salve.",
                    )
                })
            })?;
        Ok(SetAllocationResponse { data: allocations })
    }
}
