use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};

use super::payables::GuidePayables;
use super::{
    LineRequest, PERSONAL_FIELDS, TitleRequest, check_codes, check_titles, guide_json,
    linked_elsewhere, parse_lines, parse_titles,
};
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, require_guide,
};
use crate::enterprise::entities::guide::Guide;
use crate::enterprise::value_objects::competence::Competence;

pub struct RecordGuideRequest {
    pub competence: NaiveDate,
    pub guide_kind: String,
    pub period: Option<String>,
    pub titles: Vec<TitleRequest>,
    pub lines: Vec<LineRequest>,
}

pub struct RecordGuideResponse {
    pub data: Guide,
}

pub struct RecordGuideUseCase {
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
    payables: GuidePayables,
}

impl RecordGuideUseCase {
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
        request: RecordGuideRequest,
    ) -> Result<RecordGuideResponse, UseCaseError> {
        require_guide(actor, PAYROLL_CREATE)?;
        let company_id = actor.company_id();
        let titles = parse_titles(&request.titles)?;
        let lines = parse_lines(&request.lines);
        let guide = Guide::new(
            company_id,
            Competence::new("competence", request.competence)?,
            request.guide_kind.parse()?,
            request.period.as_deref().unwrap_or("monthly").parse()?,
            &titles,
            &lines,
            actor_id(actor),
            now(),
        )?;
        check_titles(actor, &titles, guide.competence(), &[], &self.payables).await?;
        check_codes(company_id, &lines, self.revenue_code_repository.as_ref()).await?;
        let action = ActionPerformed::new(actor, "payroll.guide.link", "payroll_guide", guide.id())
            .after(guide_json(&guide))
            .personal_fields(PERSONAL_FIELDS)
            .read_permission(AUDIT_READ_PERMISSION);
        self.payables
            .guides
            .add(&guide, &action)
            .await
            .map_err(linked_elsewhere)?;
        Ok(RecordGuideResponse { data: guide })
    }
}
