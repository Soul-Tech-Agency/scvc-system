use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};

use super::code_json;
use crate::application::repositories::traits::revenue_code_repository::{
    CODE_EXISTS, RevenueCodeRepository,
};
use crate::application::usecases::{PAYROLL_CREATE, conflict, map_conflict, require_write};
use crate::enterprise::entities::revenue_code::RevenueCode;

pub struct RegisterRevenueCodeRequest {
    pub code: String,
    pub description: String,
    pub component: String,
}

pub struct RegisterRevenueCodeResponse {
    pub data: RevenueCode,
}

pub struct RegisterRevenueCodeUseCase {
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
}

impl RegisterRevenueCodeUseCase {
    pub fn new(revenue_code_repository: Arc<dyn RevenueCodeRepository>) -> Self {
        Self {
            revenue_code_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterRevenueCodeRequest,
    ) -> Result<RegisterRevenueCodeResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
        let code = RevenueCode::new(
            actor.company_id(),
            &request.code,
            &request.description,
            request.component.parse()?,
            now(),
        )?;
        let action = ActionPerformed::new(
            actor,
            "payroll.revenue_code.create",
            "revenue_code",
            code.id(),
        )
        .after(code_json(&code));
        self.revenue_code_repository
            .register(&code, &action)
            .await
            .map_err(|error| {
                map_conflict(error, CODE_EXISTS, || {
                    conflict("revenue_code_exists", "Já existe este código de receita.")
                })
            })?;
        Ok(RegisterRevenueCodeResponse { data: code })
    }
}
