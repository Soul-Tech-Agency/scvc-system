use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError, now};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, guide_json};
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_UPDATE, actor_id, require_guide,
};

pub struct RemoveGuideRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RemoveGuideResponse;

pub struct RemoveGuideUseCase {
    guide_repository: Arc<dyn GuideRepository>,
}

impl RemoveGuideUseCase {
    pub fn new(guide_repository: Arc<dyn GuideRepository>) -> Self {
        Self { guide_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveGuideRequest,
    ) -> Result<RemoveGuideResponse, UseCaseError> {
        require_guide(actor, PAYROLL_UPDATE)?;
        let mut guide = self
            .guide_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_guide"))?;
        if guide.version() != request.version {
            return Err(RepositoryError::Conflict("payroll.guides".to_string()).into());
        }
        let before = guide_json(&guide);
        let at = now();
        guide.remove(actor_id(actor), at)?;
        let action =
            ActionPerformed::new(actor, "payroll.guide.unlink", "payroll_guide", guide.id())
                .before(before)
                .personal_fields(PERSONAL_FIELDS)
                .read_permission(AUDIT_READ_PERMISSION);
        self.guide_repository
            .save(request.version, &guide, actor_id(actor), at, &action)
            .await?;
        Ok(RemoveGuideResponse)
    }
}
