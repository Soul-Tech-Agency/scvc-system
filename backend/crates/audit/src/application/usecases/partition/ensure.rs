use shared_kernel::{Caller, UseCaseError};

pub struct EnsurePartitionsRequest;

pub struct EnsurePartitionsResponse {
    pub created: u64,
}

pub struct EnsurePartitionsUseCase {}

impl EnsurePartitionsUseCase {
    pub async fn handle(
        &self,
        caller: &Caller,
        request: EnsurePartitionsRequest,
    ) -> Result<EnsurePartitionsResponse, UseCaseError> {
        let _ = (caller, request);
        todo!()
    }
}
