use shared_kernel::{Caller, UseCaseError};

pub struct AlertAwaitingTicketsRequest;

pub struct AlertAwaitingTicketsResponse {
    pub scales: u64,
    pub tickets: u64,
}

pub struct AlertAwaitingTicketsUseCase {}

impl AlertAwaitingTicketsUseCase {
    pub async fn handle(
        &self,
        caller: &Caller,
        request: AlertAwaitingTicketsRequest,
    ) -> Result<AlertAwaitingTicketsResponse, UseCaseError> {
        let _ = (caller, request);
        todo!()
    }
}
