use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{PAYROLL_GUIDE_MANAGE, PAYROLL_READ, require_any};
use crate::enterprise::entities::revenue_code::RevenueCode;

pub struct ListRevenueCodesRequest;

pub struct ListRevenueCodesResponse {
    pub data: Vec<RevenueCode>,
}

pub struct ListRevenueCodesUseCase {
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
}

impl ListRevenueCodesUseCase {
    pub fn new(revenue_code_repository: Arc<dyn RevenueCodeRepository>) -> Self {
        Self {
            revenue_code_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListRevenueCodesRequest,
    ) -> Result<ListRevenueCodesResponse, UseCaseError> {
        require_any(actor, &[PAYROLL_READ, PAYROLL_GUIDE_MANAGE])?;
        Ok(ListRevenueCodesResponse {
            data: self
                .revenue_code_repository
                .list(actor.company_id())
                .await?,
        })
    }
}
