use shared_kernel::events::{EventEnvelope, FieldApplicationReversalRequested};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ApplicationDeps, ApplicationDetails, application_action};
use crate::enterprise::entities::application::Cancellation;

pub struct CancelApplicationRequest {
    pub id: Uuid,
}

pub struct CancelApplicationResponse {
    pub data: ApplicationDetails,
}

pub struct CancelApplicationUseCase {
    deps: ApplicationDeps,
}

impl CancelApplicationUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelApplicationRequest,
    ) -> Result<CancelApplicationResponse, UseCaseError> {
        actor.require("field_application:delete")?;
        let company_id = actor.company_id();

        let before = self
            .deps
            .applications
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("application"))?;
        let mut application = before.clone();
        let events = match application.cancel()? {
            Cancellation::Requested => vec![EventEnvelope::new(
                actor,
                &FieldApplicationReversalRequested {
                    application_id: application.id(),
                    company_id,
                },
            )],
            Cancellation::Done => Vec::new(),
        };
        let action = application_action(actor, "cancel", Some(&before), &application);
        self.deps
            .applications
            .save(&application, &action, &events)
            .await?;

        Ok(CancelApplicationResponse {
            data: self.deps.one(company_id, application).await?,
        })
    }
}
