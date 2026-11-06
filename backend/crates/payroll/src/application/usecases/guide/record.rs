use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};

use super::{
    LineRequest, TitleRequest, check_codes, check_titles, guide_json, linked_elsewhere,
    parse_lines, parse_titles,
};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{PAYROLL_CREATE, actor_id, require_write};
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
    guide_repository: Arc<dyn GuideRepository>,
    revenue_code_repository: Arc<dyn RevenueCodeRepository>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

impl RecordGuideUseCase {
    pub fn new(
        guide_repository: Arc<dyn GuideRepository>,
        revenue_code_repository: Arc<dyn RevenueCodeRepository>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            guide_repository,
            revenue_code_repository,
            finance_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RecordGuideRequest,
    ) -> Result<RecordGuideResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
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
        check_titles(company_id, &titles, self.finance_directory.as_ref()).await?;
        check_codes(company_id, &lines, self.revenue_code_repository.as_ref()).await?;
        let action = ActionPerformed::new(actor, "payroll.guide.link", "payroll_guide", guide.id())
            .after(guide_json(&guide));
        self.guide_repository
            .add(&guide, &action)
            .await
            .map_err(linked_elsewhere)?;
        Ok(RecordGuideResponse { data: guide })
    }
}
