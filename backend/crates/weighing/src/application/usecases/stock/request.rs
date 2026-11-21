use shared_kernel::{Caller, UseCaseError};

pub struct RequestTicketStockRequest;

pub struct RequestTicketStockResponse {
    pub requested: u64,
}

pub struct RequestTicketStockUseCase {}

impl RequestTicketStockUseCase {
    pub async fn handle(
        &self,
        caller: &Caller,
        request: RequestTicketStockRequest,
    ) -> Result<RequestTicketStockResponse, UseCaseError> {
        let _ = (caller, request);
        todo!()
    }
}
