use shared_kernel::{Caller, UseCaseError};

pub struct PurgeUnconfirmedUsersRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeUnconfirmedUsersResponse {
    pub purged: u64,
}

pub struct PurgeUnconfirmedUsersUseCase {}

impl PurgeUnconfirmedUsersUseCase {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn handle(
        &self,
        _caller: &Caller,
        _request: PurgeUnconfirmedUsersRequest,
    ) -> Result<PurgeUnconfirmedUsersResponse, UseCaseError> {
        todo!()
    }
}
