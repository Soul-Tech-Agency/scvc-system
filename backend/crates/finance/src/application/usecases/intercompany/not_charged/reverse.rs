use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    AuditedSide, REVERSAL_SIDE_PURGED, audited, check_months, commit, readers_of,
    require_owner_there,
};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::not_charged::require_owner_on_screen;
use crate::application::usecases::sharing::both_companies;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::intercompany_settlement::{
    IntercompanySettlement, PairKind, PairReversal,
};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct ReverseIntercompanyNotChargedRequest {
    pub id: Uuid,
    pub reason: String,
    /// The active company's title's.
    pub version: i64,
}

pub struct ReverseIntercompanyNotChargedResponse {
    pub data: IntercompanySettlement,
}

pub struct ReverseIntercompanyNotChargedUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
}

/// One company's rows of the pair, as read.
struct Half {
    company_id: Uuid,
    title: Title,
    offset: Offset,
    settlements: Vec<Settlement>,
}

struct ReversedHalf {
    company_id: Uuid,
    before: Title,
    title: Title,
    offset: Offset,
    settlements: Vec<Settlement>,
}

impl Half {
    fn reversed(
        self,
        by: Uuid,
        reason: NotChargedReason,
        at: DateTime<Utc>,
    ) -> Result<ReversedHalf, UseCaseError> {
        let before = self.title.clone();
        let (mut title, mut offset, mut settlements) = (self.title, self.offset, self.settlements);
        for settlement in &mut settlements {
            title.unsettle(settlement.installment_number(), settlement.amount())?;
            settlement.remove(reason.as_str());
        }
        offset.reverse(by, reason, at);
        Ok(ReversedHalf {
            company_id: self.company_id,
            before,
            title,
            offset,
            settlements,
        })
    }
}

impl ReverseIntercompanyNotChargedUseCase {
    pub fn new(repositories: Repositories, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            owners,
        }
    }

    /// A3.4: from either company, by an owner of both. Both companies' rows are kept, marked
    /// reversed with who and why in one commit, and both titles open again.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseIntercompanyNotChargedRequest,
    ) -> Result<ReverseIntercompanyNotChargedResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let company_id = actor.company_id();
        let not_found = || UseCaseError::NotFound("intercompany_settlement");
        let mut pair = self
            .repositories
            .sharing
            .intercompany_settlement(company_id, request.id, PairKind::NotCharged)
            .await?
            .filter(|pair| !pair.is_reversed())
            .ok_or_else(not_found)?;
        let own_offset = pair.record_of(company_id).ok_or_else(not_found)?;
        let there = pair
            .other_side(company_id)
            .cloned()
            .ok_or_else(|| rule("intercompany_settlement_side_purged", REVERSAL_SIDE_PURGED))?;
        require_owner_there(self.owners.as_ref(), there.company_id, user_id).await?;

        let own = self.half(company_id, own_offset).await?;
        check_version(&own.title, Some(request.version))?;
        let other = self.half(there.company_id, there.record_id).await?;

        let at = Utc::now();
        let own = own.reversed(user_id, reason.clone(), at)?;
        let other = other.reversed(user_id, reason.clone(), at)?;
        pair.reverse(PairReversal {
            reversed_by: user_id,
            reversed_at: at,
            reason: reason.into_string(),
        });

        let own_name = pair.other_company_name(there.company_id);
        let other_name = pair.other_company_name(company_id);
        let companies = [(company_id, own_name), (there.company_id, other_name)];
        check_months(&self.repositories, companies, pair.settled_on).await?;

        let readers = readers_of(&self.repositories, actor, &own.title).await?;
        let copy = |half: &ReversedHalf, other_company_name: &str| {
            audited(
                actor,
                readers,
                "finance.intercompany_settlement.reverse",
                pair.id,
                AuditedSide {
                    before: &half.before,
                    after: &half.title,
                    offset: &half.offset,
                    settlement_ids: half
                        .settlements
                        .iter()
                        .map(|settlement| settlement.id())
                        .collect(),
                    other_company_name,
                },
            )
        };
        let mut changes = Changes {
            periods: [&own, &other]
                .map(|half| PeriodTouch::month(half.company_id, pair.settled_on))
                .into(),
            intercompany_settlements: vec![Stored::Changed(pair.clone())],
            actions: both_companies(
                actor,
                there.company_id,
                copy(&own, other_name),
                copy(&other, own_name),
            ),
            ..Changes::default()
        };
        for half in [own, other] {
            changes.titles.push(Stored::Changed(half.title));
            changes.offsets.push(Stored::Changed(half.offset));
            changes
                .settlements
                .extend(half.settlements.into_iter().map(Stored::Changed));
        }
        commit(&self.repositories, companies, pair.settled_on, changes).await?;
        Ok(ReverseIntercompanyNotChargedResponse { data: pair })
    }

    async fn half(&self, company_id: Uuid, offset_id: Uuid) -> Result<Half, UseCaseError> {
        let not_found = || UseCaseError::NotFound("intercompany_settlement");
        let offset = self
            .repositories
            .settlements
            .offset(company_id, offset_id)
            .await?
            .ok_or_else(not_found)?;
        let settlements = self
            .repositories
            .settlements
            .of_offset(company_id, offset_id)
            .await?;
        let title_id = settlements
            .first()
            .map(|settlement| settlement.title_id())
            .ok_or_else(not_found)?;
        let title = self
            .repositories
            .titles
            .find(company_id, title_id)
            .await?
            .ok_or_else(not_found)?;
        Ok(Half {
            company_id,
            title,
            offset,
            settlements,
        })
    }
}
