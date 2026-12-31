use std::sync::Arc;

use chrono::Utc;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AuditedSide, CheckedPair, CheckedSide, audited, check, claims, commit, readers_of};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::not_charged::{
    NotChargedInput, preview_stale, require_owner_on_screen,
};
use crate::application::usecases::sharing::both_companies;
use crate::application::usecases::{Repositories, attempt_of, record_removed};
use crate::enterprise::entities::intercompany_settlement::{
    IntercompanySettlement, PairKind, PairSide,
};
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RegisterIntercompanyNotChargedRequest {
    pub input: NotChargedInput,
    pub preview_token: String,
    pub retry: Option<RequestKey>,
}

pub struct RegisterIntercompanyNotChargedResponse {
    pub data: IntercompanySettlement,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterIntercompanyNotChargedUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
    key: PreviewKey,
}

impl RegisterIntercompanyNotChargedUseCase {
    pub fn new(
        repositories: Repositories,
        owners: Arc<dyn OwnerDirectory>,
        key: PreviewKey,
    ) -> Self {
        Self {
            repositories,
            owners,
            key,
        }
    }

    /// A3.3: one commit writes the pair, one offset per company, their settlements and both
    /// titles' new versions, with no account and no transaction. The token must match what was
    /// previewed now.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterIntercompanyNotChargedRequest,
    ) -> Result<RegisterIntercompanyNotChargedResponse, UseCaseError> {
        let user_id = require_owner_on_screen(actor)?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(data) => Ok(RegisterIntercompanyNotChargedResponse {
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(RegisterIntercompanyNotChargedResponse {
                data: self
                    .repositories
                    .sharing
                    .intercompany_settlement(actor.company_id(), id, PairKind::NotCharged)
                    .await?
                    .filter(|pair| !pair.is_reversed())
                    .ok_or_else(record_removed)?,
                replayed: true,
            }),
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterIntercompanyNotChargedRequest,
        attempt: Option<&Attempt>,
    ) -> Result<IntercompanySettlement, UseCaseError> {
        let input = &request.input;
        let checked = check(
            &self.repositories,
            self.owners.as_ref(),
            actor,
            user_id,
            input,
        )
        .await?;
        if !self.key.verify(
            &request.preview_token,
            &claims(actor, user_id, &checked, input),
            Utc::now(),
        ) {
            return Err(preview_stale());
        }
        let CheckedPair {
            id,
            payment_id,
            link_id,
            reason,
            own,
            other,
        } = checked;

        let pair_side = |side: &CheckedSide| PairSide {
            company_id: side.company_id,
            record_id: side.planned.offset.id(),
        };
        let pair = IntercompanySettlement {
            id,
            kind: PairKind::NotCharged,
            link_id,
            initiator: Some(pair_side(&own)),
            initiator_company_name: own.company_name.clone(),
            counterpart: Some(pair_side(&other)),
            counterpart_company_name: other.company_name.clone(),
            amount: input.amount,
            settled_on: input.settled_on,
            reason: reason.into_string(),
            created_by: user_id,
            created_at: Utc::now(),
            reversal: None,
        };
        let readers = readers_of(&self.repositories, actor, &own.title).await?;
        let copy = |side: &CheckedSide, other_company_name: &str| {
            audited(
                actor,
                readers,
                "finance.intercompany_settlement.create",
                id,
                AuditedSide {
                    before: &side.title,
                    after: &side.after,
                    offset: &side.planned.offset,
                    settlement_ids: side
                        .planned
                        .settlements
                        .iter()
                        .map(|settlement| settlement.id())
                        .collect(),
                    other_company_name,
                },
            )
        };
        let mut changes = Changes {
            idempotency: attempt.map(|attempt| (attempt.clone(), id)),
            periods: [&own, &other]
                .map(|side| PeriodTouch::month(side.company_id, input.settled_on))
                .into(),
            held_payments: vec![payment_id],
            intercompany_settlements: vec![Stored::New(pair.clone())],
            actions: both_companies(
                actor,
                other.company_id,
                copy(&own, &other.company_name),
                copy(&other, &own.company_name),
            ),
            ..Changes::default()
        };
        let companies = [
            (own.company_id, own.company_name.as_str()),
            (other.company_id, other.company_name.as_str()),
        ];
        for (after, planned) in [(own.after, own.planned), (other.after, other.planned)] {
            changes.titles.push(Stored::Changed(after));
            changes.offsets.push(Stored::New(planned.offset));
            changes
                .settlements
                .extend(planned.settlements.into_iter().map(Stored::New));
        }
        commit(&self.repositories, companies, input.settled_on, changes).await?;
        Ok(pair)
    }
}
