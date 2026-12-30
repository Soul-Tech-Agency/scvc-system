use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{READ_PERMISSION, offset_summary, require_owner_on_screen, title_summary};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::paid_by_other::check_reversal;
use crate::application::usecases::period_lock;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::title::{TitleView, check_version, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::offset::reversal_is_final;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub const OFFSET_IS_INTERCOMPANY: &str =
    "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias.";

pub fn offset_is_intercompany() -> UseCaseError {
    rule("offset_is_intercompany", OFFSET_IS_INTERCOMPANY)
}

pub struct ReverseOffsetRequest {
    pub id: Uuid,
    pub reason: String,
    pub version: i64,
}

pub struct ReverseOffsetResponse {
    pub data: TitleView,
    pub labels: Labels,
}

pub struct ReverseOffsetUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReverseOffsetUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    /// A2.4 and A11.4: the whole "Não cobrar" is reversed in one commit (title, then offset, then
    /// its settlements); every row is kept, marked reversed with who and why, and the installments
    /// open again. Only `not_charged` and `creditor_forgave` are reversed here.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseOffsetRequest,
    ) -> Result<ReverseOffsetResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let company_id = actor.company_id();

        let mut offset = self
            .repositories
            .settlements
            .offset(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("offset"))?;
        if offset.is_reversal() {
            return Err(reversal_is_final().into());
        }
        if offset.purpose() == OffsetPurpose::IntercompanyNotCharged {
            return Err(offset_is_intercompany());
        }
        if !offset.is_not_charged() {
            return Err(UseCaseError::NotFound("offset"));
        }
        let mut settlements = self
            .repositories
            .settlements
            .of_offset(company_id, offset.id())
            .await?;
        let title_id = settlements
            .first()
            .map(|settlement| settlement.title_id())
            .ok_or(UseCaseError::NotFound("offset"))?;
        if settlements
            .iter()
            .any(|settlement| settlement.title_id() != title_id)
        {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.offsets".to_string(),
            )));
        }
        let mut title = self
            .repositories
            .titles
            .find(company_id, title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_version(&title, Some(request.version))?;
        let before = title.clone();

        for settlement in &mut settlements {
            check_reversal(&self.repositories, &self.ports, actor, &title, settlement).await?;
            title.unsettle(settlement.installment_number(), settlement.amount())?;
            settlement.remove(reason.as_str());
        }
        offset.reverse(user_id, reason, Utc::now());

        let action = ActionPerformed::new(
            actor,
            "finance.title.not_charged_reverse",
            "title",
            title.id(),
        )
        .after(json!({
            "title": title_summary(&title),
            "offset": offset_summary(&offset),
            "reason": offset.reason(),
            "reversal_reason": offset.reversal_reason(),
            "reversed_by": offset.reversed_by(),
            "reversed_at": offset.deleted_at(),
            "open_before": before.open_amount(),
            "open_after": title.open_amount(),
            "settlement_ids": settlements.iter().map(|settlement| settlement.id()).collect::<Vec<_>>(),
        }))
        .personal_fields(["/reason", "/reversal_reason", "/title/description"])
        .read_permission(READ_PERMISSION)
        .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes
            .periods
            .push(PeriodTouch::month(company_id, offset.settled_on()));
        changes.titles.push(Stored::Changed(title));
        changes.offsets.push(Stored::Changed(offset));
        changes
            .settlements
            .extend(settlements.into_iter().map(Stored::Changed));
        retire_undone(&self.repositories, actor, &mut changes).await?;
        period_lock::commit(&self.repositories, changes).await?;

        let title = self
            .repositories
            .titles
            .find(company_id, title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let settlements = self
            .repositories
            .settlements
            .of_title(company_id, title.id())
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            company_id,
            crate::application::usecases::title::with_not_charged_history(
                label_ids(std::iter::once(&title), &settlements),
                &title,
            ),
        )
        .await?;
        Ok(ReverseOffsetResponse {
            data: TitleView { title, settlements },
            labels,
        })
    }
}
