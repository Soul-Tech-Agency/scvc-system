use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{AliasReaders, TicketAliasMap, TicketLabels, TicketSources, scale_removal_action};
use crate::application::repositories::traits::ticket_repository::{
    Recorded, RedoWrite, TicketRepository,
};
use crate::application::usecases::{conflict, require_system_caller};
use crate::enterprise::entities::scale_redo::{Pairing, ScaleRedo, pair_automatically};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::deletion_reason::{DeletionReason, DeletionReasonCode};
use crate::enterprise::value_objects::scale_review::EventActor;
use crate::enterprise::value_objects::weights::moment;

const PAIRING_WINDOW: Duration = Duration::hours(48);
const BATCH: i64 = 100;
const PAGES_PER_RUN: usize = 10;
const IN_USE: &str = "Este ticket já está ligado a outro ticket excluído na balança.";
const TARGET_EXCLUDED: &str =
    "Este ticket também foi excluído na balança e não pode ser o novo ticket.";

pub fn redo_json(redo: &ScaleRedo) -> Value {
    json!({
        "id": redo.id(),
        "old_ticket_id": redo.old_ticket_id(),
        "new_ticket_id": redo.new_ticket_id(),
        "status": redo.status().as_str(),
        "matched_on": redo.matched_on().iter().map(|matched| matched.as_str()).collect::<Vec<_>>(),
        "suggested_at": redo.suggested_at(),
        "resolved_at": redo.resolved_at(),
        "resolved_by_user_id": redo.resolved_by_user_id(),
    })
}

fn redo_action(
    actor: &Actor,
    name: &str,
    before: Option<&ScaleRedo>,
    after: &ScaleRedo,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, "ticket", after.old_ticket_id())
        .before(before.map_or(Value::Null, redo_json))
        .after(redo_json(after))
}

fn in_use(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(constraint) if constraint.starts_with("ticket_scale_redos") => {
            conflict("scale_redo_in_use", IN_USE)
        }
        error => error.into(),
    }
}

/// The pairs a person's "Peso errado (refeito em outro ticket)" with a new
/// ticket writes (ADR 0008 §R6, §R18): the new ticket must be of the same
/// scale, not removed, not the same and not "Excluído na balança"; a pair
/// of the old ticket with another ticket is rejected, the same pair is
/// confirmed by the person.
pub async fn pair_manually(
    repository: &dyn TicketRepository,
    actor: &Actor,
    old: &Ticket,
    redo_ticket_id: Option<Uuid>,
    user_id: Uuid,
    at: DateTime<Utc>,
) -> Result<(Vec<RedoWrite>, Vec<Recorded>), UseCaseError> {
    let Some(redo_ticket_id) = redo_ticket_id else {
        return Ok((Vec::new(), Vec::new()));
    };
    let redone = old
        .pending_scale_removal()
        .and_then(|removal| removal.reason())
        .is_some_and(|reason| reason.code() == DeletionReasonCode::WrongWeightRedone);
    if !redone {
        return Err(UseCaseError::Domain(DomainError::Invalid {
            field: "redo_ticket_id",
            message:
                "Informe o novo ticket só com o motivo \"Peso errado (refeito em outro ticket)\"."
                    .to_string(),
        }));
    }
    let target = repository
        .find_by_id(actor.company_id(), redo_ticket_id)
        .await?
        .filter(|target| target.scale_id() == old.scale_id())
        .ok_or(UseCaseError::NotFound("ticket"))?;
    if target.id() == old.id() || target.held_by_scale_removal() {
        return Err(UseCaseError::Domain(DomainError::Rule {
            code: "scale_redo_ticket_excluded",
            message: TARGET_EXCLUDED.to_string(),
        }));
    }
    let of_target = repository
        .find_redos(actor.company_id(), target.id())
        .await?;
    if of_target.iter().any(|view| {
        view.redo.is_open()
            && view.redo.new_ticket_id() == target.id()
            && view.redo.old_ticket_id() != old.id()
    }) {
        return Err(conflict("scale_redo_in_use", IN_USE));
    }
    let mut writes = Vec::new();
    let mut records = Vec::new();
    let mut paired = false;
    for view in repository.find_redos(actor.company_id(), old.id()).await? {
        let mut redo = view.redo.clone();
        if !redo.is_open() || redo.old_ticket_id() != old.id() {
            continue;
        }
        let read_as = Some(redo.status());
        if redo.new_ticket_id() == target.id() {
            paired = true;
            if redo.confirm(user_id, at) {
                records.push(Recorded::action(redo_action(
                    actor,
                    "weighing.ticket.scale_redo_confirmed",
                    Some(&view.redo),
                    &redo,
                )));
                writes.push(RedoWrite { redo, read_as });
            }
        } else {
            redo.reject(user_id, at)?;
            records.push(Recorded::action(redo_action(
                actor,
                "weighing.ticket.scale_redo_rejected",
                Some(&view.redo),
                &redo,
            )));
            writes.push(RedoWrite { redo, read_as });
        }
    }
    if !paired {
        let redo = ScaleRedo::manual(old.id(), target.id(), user_id, at);
        records.push(Recorded::action(redo_action(
            actor,
            "weighing.ticket.scale_redo_confirmed",
            None,
            &redo,
        )));
        writes.push(RedoWrite {
            redo,
            read_as: None,
        });
    }
    Ok((writes, records))
}

/// Saves a decision on a deletion with the pairs it writes, in one
/// transaction; a new ticket paired meanwhile answers `scale_redo_in_use`. The
/// ticket comes back when it was saved out of the stock as a possible duplicate.
pub async fn save_removal_with_redos(
    repository: &dyn TicketRepository,
    ticket: &Ticket,
    records: &[Recorded],
    writes: &[RedoWrite],
) -> Result<Option<Ticket>, UseCaseError> {
    let Some(removal) = ticket.pending_scale_removal() else {
        return Ok(None);
    };
    if writes.is_empty() {
        if records.is_empty() {
            return Ok(None);
        }
        return Ok(repository
            .save_scale_removal(ticket, removal, records)
            .await?);
    }
    repository
        .save_redos(
            ticket.company_id(),
            Some((ticket, removal)),
            writes,
            records,
        )
        .await
        .map_err(in_use)
}

pub struct PairScaleRedosRequest;

pub struct PairScaleRedosResponse {
    pub data: Vec<ScaleRedo>,
}

/// The automatic pairing of a ticket deleted at the scale with its redo
/// (ADR 0008 §R4, §R10): for 48 hours after the deletion was detected, one
/// candidate with the same code or plate is linked by the system (and the
/// deletion reason, when empty, becomes `redone`); one other candidate is
/// suggested; several or none link nothing.
pub struct PairScaleRedosUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    aliases: AliasReaders,
}

impl PairScaleRedosUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, aliases: AliasReaders) -> Self {
        Self {
            ticket_repository,
            aliases,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: PairScaleRedosRequest,
    ) -> Result<PairScaleRedosResponse, UseCaseError> {
        require_system_caller(caller)?;
        let now = moment(Utc::now());
        let mut paired = Vec::new();
        let mut after = None;
        for _ in 0..PAGES_PER_RUN {
            let due = self
                .ticket_repository
                .redos_due(now - PAIRING_WINDOW, after, BATCH)
                .await?;
            let Some(last) = due.last().copied() else {
                break;
            };
            for removal in due {
                let key = removal.key;
                let actor = Actor::system(caller.request_id(), key.company_id);
                match self.pair(&actor, key.id, now).await {
                    Ok(Some(redo)) => paired.push(redo),
                    Ok(None) => {}
                    Err(error) => tracing::warn!(
                        ticket_id = %key.id,
                        company_id = %key.company_id,
                        %error,
                        "the deleted ticket could not be paired; it is tried again next run"
                    ),
                }
            }
            after = Some(last);
        }
        Ok(PairScaleRedosResponse { data: paired })
    }

    async fn pair(
        &self,
        actor: &Actor,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<ScaleRedo>, UseCaseError> {
        let Some(mut ticket) = self
            .ticket_repository
            .find_by_id(actor.company_id(), id)
            .await?
        else {
            return Ok(None);
        };
        let Some(removal) = ticket.pending_scale_removal() else {
            return Ok(None);
        };
        let around = removal
            .removed_at_scale_at()
            .unwrap_or(removal.detected_at());
        let candidates = self
            .ticket_repository
            .redo_candidates(&ticket, around)
            .await?;
        let Some(pairing) = pair_automatically(ticket.id(), &candidates, now) else {
            return Ok(None);
        };
        let (redo, name) = match pairing {
            Pairing::Linked(redo) => (redo, "weighing.ticket.scale_redo_linked"),
            Pairing::Suggested(redo) => (redo, "weighing.ticket.scale_redo_suggested"),
        };
        let mut records = vec![Recorded::action(redo_action(actor, name, None, &redo))];
        let linked = name == "weighing.ticket.scale_redo_linked";
        let reason_set = if linked {
            let reason = DeletionReason::restore(DeletionReasonCode::Redone.as_str(), None)?;
            ticket.fill_scale_removal_reason(reason, EventActor::system(), now)?
        } else {
            None
        };
        if let Some(change) = &reason_set {
            let aliases =
                TicketAliasMap::load(&self.aliases, actor.company_id(), &[&ticket]).await?;
            records.push(Recorded::action(scale_removal_action(
                actor,
                "weighing.ticket.scale_removal_reason_set",
                &ticket,
                change,
                &aliases,
            )));
        }
        let writes = [RedoWrite {
            redo: redo.clone(),
            read_as: None,
        }];
        let with_ticket = reason_set.as_ref().map(|change| (&ticket, &change.after));
        match self
            .ticket_repository
            .save_redos(actor.company_id(), with_ticket, &writes, &records)
            .await
        {
            Ok(_) => Ok(Some(redo)),
            Err(RepositoryError::Conflict(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

pub struct RejectScaleRedoRequest {
    pub id: Uuid,
}

pub struct RejectScaleRedoResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

/// "Não é este" / "Desfazer ligação" (ADR 0008 §R11): a suggested or
/// confirmed pair becomes rejected; answers the old ticket.
pub struct RejectScaleRedoUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl RejectScaleRedoUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RejectScaleRedoRequest,
    ) -> Result<RejectScaleRedoResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let before = self
            .ticket_repository
            .find_redo(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale_redo"))?;
        let mut redo = before.clone();
        redo.reject(user_id, moment(Utc::now()))?;
        let records = [Recorded::action(redo_action(
            actor,
            "weighing.ticket.scale_redo_rejected",
            Some(&before),
            &redo,
        ))];
        self.ticket_repository
            .save_redos(
                actor.company_id(),
                None,
                &[RedoWrite {
                    redo,
                    read_as: Some(before.status()),
                }],
                &records,
            )
            .await?;
        let ticket = self
            .ticket_repository
            .find_any(actor.company_id(), before.old_ticket_id())
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(RejectScaleRedoResponse {
            data: ticket,
            labels,
        })
    }
}
