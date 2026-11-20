use shared_kernel::{Caller, UseCaseError};

pub struct CleanUpRequest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanUpResponse {
    pub codes: u64,
    pub sessions: u64,
}

pub struct CleanUpUseCase {}

impl CleanUpUseCase {
    pub async fn handle(
        &self,
        caller: &Caller,
        request: CleanUpRequest,
    ) -> Result<CleanUpResponse, UseCaseError> {
        let _ = (caller, request);
        todo!()
    }
}
