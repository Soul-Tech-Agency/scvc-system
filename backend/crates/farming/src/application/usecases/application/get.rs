use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ApplicationDeps, ApplicationDetails};

pub struct GetApplicationRequest {
    pub id: Uuid,
}

pub struct GetApplicationResponse {
    pub data: ApplicationDetails,
}

pub struct GetApplicationUseCase {
    deps: ApplicationDeps,
}

impl GetApplicationUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetApplicationRequest,
    ) -> Result<GetApplicationResponse, UseCaseError> {
        actor.require("field_application:read")?;

        let application = self
            .deps
            .applications
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("application"))?;

        Ok(GetApplicationResponse {
            data: self.deps.one(actor.company_id(), application).await?,
        })
    }
}
