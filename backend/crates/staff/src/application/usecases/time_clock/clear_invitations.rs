use std::sync::Arc;

use shared_kernel::{Caller, CallerKind, UseCaseError};

use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::time_clock_invitation_repository::TimeClockInvitationRepository;
use crate::enterprise::value_objects::calendar::date_of;

pub struct ClearInvitationsRequest;

pub struct ClearInvitationsResponse {
    pub data: u64,
}

/// The daily job that deletes the invitations nobody can use any more.
pub struct ClearInvitationsUseCase {
    invitations: Arc<dyn TimeClockInvitationRepository>,
    clock: Arc<dyn Clock>,
}

impl ClearInvitationsUseCase {
    pub fn new(invitations: Arc<dyn TimeClockInvitationRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { invitations, clock }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: ClearInvitationsRequest,
    ) -> Result<ClearInvitationsResponse, UseCaseError> {
        if *caller.kind() != CallerKind::System {
            return Err(UseCaseError::Forbidden("system"));
        }
        let now = self.clock.now();
        Ok(ClearInvitationsResponse {
            data: self.invitations.delete_stale(now, date_of(now)).await?,
        })
    }
}
