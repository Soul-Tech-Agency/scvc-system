use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError, now};
use uuid::Uuid;

use super::payables::GuidePayables;
use super::{
    LineRequest, PERSONAL_FIELDS, TitleRequest, check_codes, check_titles, guide_json,
    linked_elsewhere, parse_lines, parse_titles,
};
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_UPDATE, actor_id, require_guide,
};
use crate::enterprise::entities::guide::Guide;

pub struct UpdateGuideRequest {
    pub id: Uuid,
    pub version: i64,
    pub titles: Option<Vec<TitleRequest>>,
    pub lines: Option<Vec<LineRequest>>,
}

pub struct UpdateGuideResponse {
    pub data: Guide,
}

pub struct UpdateGuideUseCase {
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
    payables: GuidePayables,
}

impl UpdateGuideUseCase {
    pub fn new(
        revenue_code_repository: Arc<dyn RevenueCodeRepository>,
        payables: GuidePayables,
    ) -> Self {
        Self {
            revenue_code_repository,
            payables,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateGuideRequest,
    ) -> Result<UpdateGuideResponse, UseCaseError> {
        require_guide(actor, PAYROLL_UPDATE)?;
        let company_id = actor.company_id();
        let mut guide = self
            .payables
            .guides
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_guide"))?;
        if guide.version() != request.version {
            return Err(RepositoryError::Conflict("payroll.guides".to_string()).into());
        }
        let before = guide_json(&guide);
        let titles = request.titles.as_deref().map(parse_titles).transpose()?;
        let lines = request.lines.as_deref().map(parse_lines);
        if let Some(titles) = &titles {
            let kept: Vec<Uuid> = guide.titles().iter().map(|title| title.title_id).collect();
            check_titles(actor, titles, guide.competence(), &kept, &self.payables).await?;
        }
        if let Some(lines) = &lines {
            check_codes(company_id, lines, self.revenue_code_repository.as_ref()).await?;
        }
        let at = now();
        guide.replace(titles.as_deref(), lines.as_deref(), actor_id(actor), at)?;
        let action =
            ActionPerformed::new(actor, "payroll.guide.update", "payroll_guide", guide.id())
                .before(before)
                .after(guide_json(&guide))
                .personal_fields(PERSONAL_FIELDS)
                .read_permission(AUDIT_READ_PERMISSION);
        self.payables
            .guides
            .save(request.version, &guide, actor_id(actor), at, &action)
            .await
            .map_err(linked_elsewhere)?;
        let saved = self
            .payables
            .guides
            .find(company_id, guide.id())
            .await?
            .ok_or(UseCaseError::NotFound("payroll_guide"))?;
        Ok(UpdateGuideResponse { data: saved })
    }
}
