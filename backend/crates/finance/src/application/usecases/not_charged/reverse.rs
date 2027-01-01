use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    READ_PERMISSION, offset_summary, require_owner, require_owner_on_screen, title_summary,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::contract_advance::require_person;
use crate::application::usecases::contract_advance::undo_deduction::undo_deduction;
use crate::application::usecases::paid_by_other::check_reversal;
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::period_lock;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::title::{TitleView, check_version, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, invalid, load_labels, rule};
use crate::enterprise::entities::offset::{FORGOTTEN_REASON, reversal_is_final};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;

pub const OFFSET_IS_INTERCOMPANY: &str =
    "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias.";

pub fn offset_is_intercompany() -> UseCaseError {
    rule("offset_is_intercompany", OFFSET_IS_INTERCOMPANY)
}

/// The owner reverses any offset; who reverses payments, only the deduction of an advance. Which one
/// it is, `ReverseOffsetUseCase` checks.
pub fn may_reverse(actor: &Actor) -> Result<(), UseCaseError> {
    match require_owner(actor) {
        Err(refused) if require_person(actor, "settlement:delete").is_err() => Err(refused),
        _ => Ok(()),
    }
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
    title_id: Option<Uuid>,
    load: Option<Uuid>,
}

impl ReverseOffsetUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            title_id: None,
            load: None,
        }
    }

    /// The load it was for, on a fixation's bill more than one load shares.
    pub fn of_load(mut self, sale_id: Option<Uuid>) -> Self {
        self.load = sale_id;
        self
    }

    /// The account the owner acts from: required for an encontro, which has two.
    pub fn for_title(mut self, title_id: Option<Uuid>) -> Self {
        self.title_id = title_id;
        self
    }

    /// A2.4, A11.4 and ADR 0048 D3.1: the whole "Não cobrar" or encontro is reversed in one commit;
    /// every row is kept, marked reversed with who and why, and the installments open again.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseOffsetRequest,
    ) -> Result<ReverseOffsetResponse, UseCaseError> {
        may_reverse(actor)?;
        let company_id = actor.company_id();
        let found = self
            .repositories
            .settlements
            .offset(company_id, request.id)
            .await?;
        if let Some(offset) = &found
            && offset.purpose() == OffsetPurpose::ContractAdvance
        {
            let title_id = undo_deduction(
                &self.repositories,
                &self.ports,
                actor,
                offset.clone(),
                &request.reason,
                request.version,
                self.load,
            )
            .await?;
            return self.respond(company_id, title_id).await;
        }
        let user_id = require_owner_on_screen(actor)?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let mut offset = found.ok_or(UseCaseError::NotFound("offset"))?;
        if offset.is_reversal() {
            return Err(reversal_is_final().into());
        }
        if offset.purpose() == OffsetPurpose::IntercompanyNotCharged {
            return Err(offset_is_intercompany());
        }
        let encontro = offset.purpose() == OffsetPurpose::Encontro;
        if !offset.is_not_charged() && !encontro {
            return Err(UseCaseError::NotFound("offset"));
        }
        let mut settlements = self
            .repositories
            .settlements
            .of_offset(company_id, offset.id())
            .await?;
        let mut title_ids: Vec<Uuid> = settlements
            .iter()
            .map(|settlement| settlement.title_id())
            .collect();
        title_ids.sort();
        title_ids.dedup();
        let first = *title_ids.first().ok_or(UseCaseError::NotFound("offset"))?;
        if !encontro && title_ids.len() > 1 {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.offsets".to_string(),
            )));
        }
        let title_id = match self.title_id {
            Some(id) if title_ids.contains(&id) => id,
            None if !encontro => first,
            _ => {
                return Err(invalid(
                    "title_id",
                    "Informe uma das contas desta compensação.",
                ));
            }
        };
        let mut titles = Vec::with_capacity(title_ids.len());
        for id in title_ids {
            titles.push(
                self.repositories
                    .titles
                    .find(company_id, id)
                    .await?
                    .ok_or(UseCaseError::NotFound("title"))?,
            );
        }
        let acting = titles
            .iter()
            .position(|title| title.id() == title_id)
            .ok_or(UseCaseError::NotFound("title"))?;
        check_version(&titles[acting], Some(request.version))?;
        let before = titles[acting].clone();
        // Both sides of an encontro are with the partner of the receivable: the payable may be a
        // bill he paid for the company, still named after the store.
        let partner_id = titles
            .iter()
            .find(|title| encontro && title.kind() == TitleKind::Receivable)
            .unwrap_or(&titles[acting])
            .partner_id();
        let reason = match partner_id {
            Some(partner_id)
                if encontro && !self.ports.partners.exists(company_id, partner_id).await? =>
            {
                NotChargedReason::parse_reversal(FORGOTTEN_REASON)?
            }
            _ => reason,
        };

        for settlement in &mut settlements {
            let title = titles
                .iter_mut()
                .find(|title| title.id() == settlement.title_id())
                .ok_or(UseCaseError::NotFound("title"))?;
            check_reversal(&self.repositories, &self.ports, actor, title, settlement).await?;
            title.unsettle(settlement.installment_number(), settlement.amount())?;
            settlement.remove(reason.as_str());
        }
        offset.reverse(user_id, reason, Utc::now());
        let title = &titles[acting];
        let (action_name, entity, entity_id) = if encontro {
            ("finance.offset.reverse", "offset", offset.id())
        } else {
            ("finance.title.not_charged_reverse", "title", title.id())
        };
        let other = titles.iter().find(|other| other.id() != title.id());
        let mut subjects: Vec<Uuid> = titles.iter().filter_map(Title::partner_id).collect();
        subjects.sort_unstable();
        subjects.dedup();

        let action = ActionPerformed::new(actor, action_name, entity, entity_id)
            .after(json!({
                "title": title_summary(title),
                "other_title": other.map(title_summary),
                "offset": offset_summary(&offset),
                "reason": offset.reason(),
                "reversal_reason": offset.reversal_reason(),
                "reversed_by": offset.reversed_by(),
                "reversed_at": offset.deleted_at(),
                "open_before": before.open_amount(),
                "open_after": title.open_amount(),
                "settlement_ids": settlements.iter().map(|settlement| settlement.id()).collect::<Vec<_>>(),
            }))
            .personal_fields([
                "/reason",
                "/reversal_reason",
                "/title/description",
                "/other_title/description",
            ])
            .read_permission(READ_PERMISSION)
            .subject_ids(subjects);
        let mut changes = Changes::audited(action);
        changes
            .periods
            .push(PeriodTouch::month(company_id, offset.settled_on()));
        changes
            .titles
            .extend(titles.into_iter().map(Stored::Changed));
        changes.offsets.push(Stored::Changed(offset));
        changes
            .settlements
            .extend(settlements.into_iter().map(Stored::Changed));
        retire_undone(
            &self.repositories,
            actor,
            PaidLoad::Named(self.load),
            &mut changes,
        )
        .await?;
        period_lock::commit(&self.repositories, changes).await?;
        self.respond(company_id, title_id).await
    }

    async fn respond(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<ReverseOffsetResponse, UseCaseError> {
        let title = self
            .repositories
            .titles
            .find_any(company_id, title_id)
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
