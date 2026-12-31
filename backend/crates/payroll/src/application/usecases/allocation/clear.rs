use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::usecases::{AUDIT_READ_PERMISSION, PAYROLL_CREATE, require_write};
use crate::enterprise::value_objects::competence::Competence;

pub struct ClearMonthAllocationRequest {
    pub employee_id: Uuid,
    pub competence: NaiveDate,
}

pub struct ClearMonthAllocationResponse;

pub struct ClearMonthAllocationUseCase {
    allocation_repository: Arc<dyn AllocationRepository>,
}

impl ClearMonthAllocationUseCase {
    pub fn new(allocation_repository: Arc<dyn AllocationRepository>) -> Self {
        Self {
            allocation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ClearMonthAllocationRequest,
    ) -> Result<ClearMonthAllocationResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
        let competence = Competence::new("competence", request.competence)?;
        let action = ActionPerformed::new(
            actor,
            "payroll.allocation.set",
            "payroll_allocation",
            request.employee_id,
        )
        .after(json!({ "employee_id": request.employee_id, "month": competence.first_day(), "cleared": true }))
        .personal_fields(["/month"])
        .read_permission(AUDIT_READ_PERMISSION);
        if !self
            .allocation_repository
            .clear_month(actor.company_id(), request.employee_id, competence, &action)
            .await?
        {
            return Err(UseCaseError::NotFound("payroll_allocation"));
        }
        Ok(ClearMonthAllocationResponse)
    }
}
