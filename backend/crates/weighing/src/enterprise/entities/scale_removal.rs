use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::deletion_reason::DeletionReason;
use crate::enterprise::value_objects::scale_review::{
    EventActor, EventActorKind, RemovalEventKind, RemovalOrigin, RemovalOutcome, ReviewReason,
    ScaleRemovalStatus,
};
use crate::enterprise::value_objects::weights::moment;

const NOT_IN_REVIEW: &str = "Este ticket não está em revisão de exclusão.";
const NOT_OPEN: &str = "Este ticket não tem alerta de exclusão na balança aberto.";
const REASON_REQUIRED: &str = "Informe o motivo da exclusão antes de confirmar.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleRemovalEvent {
    id: Uuid,
    at: DateTime<Utc>,
    kind: RemovalEventKind,
    actor: EventActor,
    reason: Option<DeletionReason>,
    before_reason: Option<DeletionReason>,
}

impl ScaleRemovalEvent {
    fn new(kind: RemovalEventKind, actor: EventActor, at: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            at: moment(at),
            kind,
            actor,
            reason: None,
            before_reason: None,
        }
    }

    pub fn restore(
        id: Uuid,
        at: DateTime<Utc>,
        kind: RemovalEventKind,
        actor: EventActor,
        reason: Option<DeletionReason>,
        before_reason: Option<DeletionReason>,
    ) -> Self {
        Self {
            id,
            at,
            kind,
            actor,
            reason,
            before_reason,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn at(&self) -> DateTime<Utc> {
        self.at
    }

    pub fn kind(&self) -> RemovalEventKind {
        self.kind
    }

    pub fn actor(&self) -> EventActor {
        self.actor
    }

    pub fn reason(&self) -> Option<&DeletionReason> {
        self.reason.as_ref()
    }

    pub fn before_reason(&self) -> Option<&DeletionReason> {
        self.before_reason.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewReversal {
    Request,
    NotInStock,
    AlreadyReversed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleRemoval {
    id: Uuid,
    status: ScaleRemovalStatus,
    origin: RemovalOrigin,
    outcome: RemovalOutcome,
    reasons: Vec<ReviewReason>,
    automatic: bool,
    detected_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    removed_by_scale_user: Option<String>,
    kept_at: Option<DateTime<Utc>>,
    kept_by_user_id: Option<Uuid>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    returned_at: Option<DateTime<Utc>>,
    reposted_at: Option<DateTime<Utc>>,
    reason: Option<DeletionReason>,
    reason_set_at: Option<DateTime<Utc>>,
    reason_set_by_user_id: Option<Uuid>,
    events: Vec<ScaleRemovalEvent>,
    created_at: DateTime<Utc>,
}

pub struct ScaleRemovalRecord {
    pub id: Uuid,
    pub status: ScaleRemovalStatus,
    pub origin: RemovalOrigin,
    pub outcome: RemovalOutcome,
    pub reasons: Vec<ReviewReason>,
    pub automatic: bool,
    pub detected_at: DateTime<Utc>,
    pub removed_at_scale_at: Option<DateTime<Utc>>,
    pub removed_by_scale_user: Option<String>,
    pub kept_at: Option<DateTime<Utc>>,
    pub kept_by_user_id: Option<Uuid>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by_user_id: Option<Uuid>,
    pub reversed_at: Option<DateTime<Utc>>,
    pub returned_at: Option<DateTime<Utc>>,
    pub reposted_at: Option<DateTime<Utc>>,
    pub reason: Option<DeletionReason>,
    pub reason_set_at: Option<DateTime<Utc>>,
    pub reason_set_by_user_id: Option<Uuid>,
    pub events: Vec<ScaleRemovalEvent>,
    pub created_at: DateTime<Utc>,
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

pub fn not_in_review() -> DomainError {
    rule("scale_removal_not_in_review", NOT_IN_REVIEW)
}

pub fn not_open() -> DomainError {
    rule("scale_removal_not_open", NOT_OPEN)
}

fn corrupt(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn user_id_of(actor: EventActor) -> Option<Uuid> {
    match actor.kind {
        EventActorKind::User => actor.user_id,
        EventActorKind::System | EventActorKind::Integration => None,
    }
}

impl ScaleRemoval {
    pub fn to_review(
        detected_at: DateTime<Utc>,
        removed_at_scale_at: Option<DateTime<Utc>>,
        origin: RemovalOrigin,
        reasons: Vec<ReviewReason>,
        now: DateTime<Utc>,
    ) -> Self {
        let reporter = EventActor::integration();
        Self {
            id: Uuid::now_v7(),
            status: ScaleRemovalStatus::InReview,
            origin,
            outcome: RemovalOutcome::Pending,
            reasons,
            automatic: false,
            detected_at: moment(detected_at),
            removed_at_scale_at: removed_at_scale_at.map(moment),
            removed_by_scale_user: None,
            kept_at: None,
            kept_by_user_id: None,
            resolved_at: None,
            resolved_by_user_id: None,
            reversed_at: None,
            returned_at: None,
            reposted_at: None,
            reason: None,
            reason_set_at: None,
            reason_set_by_user_id: None,
            events: vec![
                ScaleRemovalEvent::new(RemovalEventKind::Detected, reporter, detected_at),
                ScaleRemovalEvent::new(RemovalEventKind::ToReview, reporter, now),
            ],
            created_at: moment(now),
        }
    }

    pub fn restore(record: ScaleRemovalRecord) -> Result<Self, DomainError> {
        if record.kept_at.is_some() != record.kept_by_user_id.is_some() {
            return Err(corrupt("kept_by_user_id", "Mantido sem usuário."));
        }
        if record.returned_at.is_some() != (record.status == ScaleRemovalStatus::Returned) {
            return Err(corrupt("returned_at", "Retorno sem a situação de volta."));
        }
        if record.status == ScaleRemovalStatus::Kept && record.kept_at.is_none() {
            return Err(corrupt("kept_at", "Mantido sem data."));
        }
        if record
            .returned_at
            .is_some_and(|returned_at| returned_at < record.detected_at)
        {
            return Err(corrupt("returned_at", "Voltou antes de ser detectado."));
        }
        if record
            .kept_at
            .is_some_and(|kept_at| kept_at < record.detected_at)
        {
            return Err(corrupt("kept_at", "Mantido antes de ser detectado."));
        }
        if record.resolved_at.is_some() != record.resolved_by_user_id.is_some() {
            return Err(corrupt("resolved_by_user_id", "Decidido sem usuário."));
        }
        if record.reason.is_some() != record.reason_set_at.is_some() {
            return Err(corrupt("reason_set_at", "Motivo sem data."));
        }
        Ok(Self {
            id: record.id,
            status: record.status,
            origin: record.origin,
            outcome: record.outcome,
            reasons: record.reasons,
            automatic: record.automatic,
            detected_at: record.detected_at,
            removed_at_scale_at: record.removed_at_scale_at,
            removed_by_scale_user: record.removed_by_scale_user,
            kept_at: record.kept_at,
            kept_by_user_id: record.kept_by_user_id,
            resolved_at: record.resolved_at,
            resolved_by_user_id: record.resolved_by_user_id,
            reversed_at: record.reversed_at,
            returned_at: record.returned_at,
            reposted_at: record.reposted_at,
            reason: record.reason,
            reason_set_at: record.reason_set_at,
            reason_set_by_user_id: record.reason_set_by_user_id,
            events: record.events,
            created_at: record.created_at,
        })
    }

    #[cfg(test)]
    pub fn created_earlier_for_test(&self, by: chrono::Duration) -> Self {
        Self {
            created_at: self.created_at - by,
            ..self.clone()
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn status(&self) -> ScaleRemovalStatus {
        self.status
    }

    pub fn origin(&self) -> RemovalOrigin {
        self.origin
    }

    pub fn outcome(&self) -> RemovalOutcome {
        self.outcome
    }

    pub fn reasons(&self) -> &[ReviewReason] {
        &self.reasons
    }

    pub fn automatic(&self) -> bool {
        self.automatic
    }

    pub fn detected_at(&self) -> DateTime<Utc> {
        self.detected_at
    }

    pub fn removed_at_scale_at(&self) -> Option<DateTime<Utc>> {
        self.removed_at_scale_at
    }

    pub fn removed_by_scale_user(&self) -> Option<&str> {
        self.removed_by_scale_user.as_deref()
    }

    pub fn kept_at(&self) -> Option<DateTime<Utc>> {
        self.kept_at
    }

    pub fn kept_by_user_id(&self) -> Option<Uuid> {
        self.kept_by_user_id
    }

    pub fn resolved_at(&self) -> Option<DateTime<Utc>> {
        self.resolved_at
    }

    pub fn resolved_by_user_id(&self) -> Option<Uuid> {
        self.resolved_by_user_id
    }

    pub fn reversed_at(&self) -> Option<DateTime<Utc>> {
        self.reversed_at
    }

    pub fn returned_at(&self) -> Option<DateTime<Utc>> {
        self.returned_at
    }

    pub fn reposted_at(&self) -> Option<DateTime<Utc>> {
        self.reposted_at
    }

    pub fn reason(&self) -> Option<&DeletionReason> {
        self.reason.as_ref()
    }

    pub fn reason_set_at(&self) -> Option<DateTime<Utc>> {
        self.reason_set_at
    }

    pub fn reason_set_by_user_id(&self) -> Option<Uuid> {
        self.reason_set_by_user_id
    }

    pub fn events(&self) -> &[ScaleRemovalEvent] {
        &self.events
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn is_returned(&self) -> bool {
        self.status == ScaleRemovalStatus::Returned
    }

    pub fn holds_the_ticket(&self) -> bool {
        self.status.holds_the_ticket()
    }

    fn next_event(
        &self,
        kind: RemovalEventKind,
        actor: EventActor,
        at: DateTime<Utc>,
    ) -> ScaleRemovalEvent {
        let at = self
            .events
            .last()
            .map_or(at, |last| last.at.max(moment(at)));
        ScaleRemovalEvent::new(kind, actor, at)
    }

    fn record(&mut self, kind: RemovalEventKind, actor: EventActor, at: DateTime<Utc>) {
        let event = self.next_event(kind, actor, at);
        self.events.push(event);
    }

    fn require_reason(&self) -> Result<(), DomainError> {
        if self.reason.is_none() {
            return Err(rule("scale_removal_reason_required", REASON_REQUIRED));
        }
        Ok(())
    }

    fn decide(&mut self, user_id: Uuid, at: DateTime<Utc>) {
        self.resolved_at = Some(moment(at));
        self.resolved_by_user_id = Some(user_id);
    }

    pub fn keep(&mut self, user_id: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        if !matches!(
            self.status,
            ScaleRemovalStatus::InReview | ScaleRemovalStatus::Excluded
        ) {
            return Err(not_in_review());
        }
        self.require_reason()?;
        let at = moment(at).max(self.detected_at);
        self.status = ScaleRemovalStatus::Kept;
        self.outcome = RemovalOutcome::Kept;
        self.kept_at = Some(at);
        self.kept_by_user_id = Some(user_id);
        self.decide(user_id, at);
        self.record(RemovalEventKind::Kept, EventActor::user(user_id), at);
        Ok(())
    }

    pub fn ensure_in_review(&self) -> Result<(), DomainError> {
        if self.status != ScaleRemovalStatus::InReview {
            return Err(not_in_review());
        }
        self.require_reason()
    }

    pub fn revert_in_review(
        &mut self,
        reversal: ReviewReversal,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.ensure_in_review()?;
        let actor = EventActor::user(user_id);
        self.decide(user_id, at);
        match reversal {
            ReviewReversal::Request => {
                self.status = ScaleRemovalStatus::Reverting;
                self.record(RemovalEventKind::ReversalRequested, actor, at);
            }
            ReviewReversal::NotInStock | ReviewReversal::AlreadyReversed => {
                self.status = ScaleRemovalStatus::Excluded;
                self.outcome = if reversal == ReviewReversal::NotInStock {
                    RemovalOutcome::NotInStock
                } else {
                    RemovalOutcome::AlreadyReversed
                };
                self.record(RemovalEventKind::Excluded, actor, at);
            }
        }
        Ok(())
    }

    pub fn finish_reversal(&mut self, at: DateTime<Utc>) -> bool {
        if self.status != ScaleRemovalStatus::Reverting {
            return false;
        }
        self.status = ScaleRemovalStatus::Excluded;
        self.outcome = if self.automatic {
            RemovalOutcome::ReversedBySystem
        } else {
            RemovalOutcome::ReversedInReview
        };
        self.reversed_at = Some(moment(at));
        self.record(RemovalEventKind::Reversed, EventActor::system(), at);
        self.record(RemovalEventKind::Excluded, EventActor::system(), at);
        true
    }

    pub fn refuse_reversal(&mut self, code: &str, at: DateTime<Utc>) -> bool {
        if self.status != ScaleRemovalStatus::Reverting {
            return false;
        }
        self.status = ScaleRemovalStatus::InReview;
        self.resolved_at = None;
        self.resolved_by_user_id = None;
        let reason = ReviewReason::of_refused_reversal(code);
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
        self.record(RemovalEventKind::ToReview, EventActor::system(), at);
        true
    }

    pub fn set_reason(
        &mut self,
        reason: DeletionReason,
        actor: EventActor,
        at: DateTime<Utc>,
    ) -> Result<bool, DomainError> {
        if self.is_returned() {
            return Err(not_open());
        }
        if self.reason.as_ref() == Some(&reason) {
            return Ok(false);
        }
        let before = self.reason.replace(reason.clone());
        self.reason_set_at = Some(moment(at));
        self.reason_set_by_user_id = user_id_of(actor);
        let kind = if before.is_none() {
            RemovalEventKind::ReasonSet
        } else {
            RemovalEventKind::ReasonChanged
        };
        let mut event = self.next_event(kind, actor, at);
        event.reason = Some(reason);
        event.before_reason = before;
        self.events.push(event);
        Ok(true)
    }

    pub fn give_back(&mut self, at: DateTime<Utc>) -> Result<(), DomainError> {
        let at = moment(at);
        if self.is_returned() || at < self.detected_at {
            return Err(corrupt("returned_at", "Retorno inválido."));
        }
        self.status = ScaleRemovalStatus::Returned;
        self.outcome = RemovalOutcome::Returned;
        self.returned_at = Some(at);
        self.record(RemovalEventKind::Returned, EventActor::integration(), at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn detected() -> ScaleRemoval {
        ScaleRemoval::to_review(
            at("2026-10-29T17:00:00Z"),
            None,
            RemovalOrigin::AppReport,
            vec![ReviewReason::AutoOff],
            at("2026-10-29T17:00:30Z"),
        )
    }

    fn with_reason() -> ScaleRemoval {
        let mut removal = detected();
        removal
            .set_reason(
                DeletionReason::chosen("duplicate", None).unwrap(),
                EventActor::user(Uuid::now_v7()),
                at("2026-10-29T17:01:00Z"),
            )
            .unwrap();
        removal
    }

    fn kinds(removal: &ScaleRemoval) -> Vec<RemovalEventKind> {
        removal
            .events()
            .iter()
            .map(ScaleRemovalEvent::kind)
            .collect()
    }

    fn code(result: Result<(), DomainError>) -> &'static str {
        match result {
            Err(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn a_detected_episode_goes_to_review_with_its_reasons_and_its_history() {
        let removal = detected();

        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.outcome(), RemovalOutcome::Pending);
        assert_eq!(removal.origin(), RemovalOrigin::AppReport);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
        assert!(removal.reason().is_none());
        assert!(removal.holds_the_ticket());
        assert!(!removal.automatic());
        assert_eq!(
            kinds(&removal),
            [RemovalEventKind::Detected, RemovalEventKind::ToReview]
        );
        assert_eq!(
            removal.events()[0].actor().kind,
            EventActorKind::Integration
        );
    }

    #[test]
    fn keeping_needs_a_reason_and_records_who_and_when() {
        let user = Uuid::now_v7();
        assert_eq!(
            code(detected().keep(user, at("2026-10-29T17:05:00Z"))),
            "scale_removal_reason_required"
        );
        let mut removal = with_reason();
        removal.keep(user, at("2026-10-29T17:05:00Z")).unwrap();

        assert_eq!(removal.status(), ScaleRemovalStatus::Kept);
        assert_eq!(removal.outcome(), RemovalOutcome::Kept);
        assert_eq!(removal.kept_by_user_id(), Some(user));
        assert_eq!(removal.resolved_by_user_id(), Some(user));
        assert_eq!(removal.kept_at(), Some(at("2026-10-29T17:05:00Z")));
        assert_eq!(kinds(&removal).last(), Some(&RemovalEventKind::Kept));
        assert!(!removal.holds_the_ticket());
    }

    #[test]
    fn an_excluded_episode_may_be_kept_but_a_kept_reverting_or_returned_one_may_not() {
        let mut excluded = with_reason();
        excluded
            .revert_in_review(ReviewReversal::NotInStock, Uuid::now_v7(), Utc::now())
            .unwrap();
        let mut kept = excluded.clone();
        kept.keep(Uuid::now_v7(), Utc::now()).unwrap();

        let mut reverting = with_reason();
        reverting
            .revert_in_review(ReviewReversal::Request, Uuid::now_v7(), Utc::now())
            .unwrap();
        let mut returned = with_reason();
        returned.give_back(at("2026-10-29T17:10:00Z")).unwrap();
        for removal in [&mut kept, &mut reverting, &mut returned] {
            assert_eq!(
                code(removal.keep(Uuid::now_v7(), Utc::now())),
                "scale_removal_not_in_review"
            );
        }
    }

    #[test]
    fn a_person_reverts_only_an_episode_in_review_with_a_reason() {
        assert_eq!(
            code(detected().revert_in_review(ReviewReversal::Request, Uuid::now_v7(), Utc::now())),
            "scale_removal_reason_required"
        );
        let user = Uuid::now_v7();
        let mut removal = with_reason();
        removal
            .revert_in_review(ReviewReversal::Request, user, at("2026-10-29T17:03:00Z"))
            .unwrap();

        assert_eq!(removal.status(), ScaleRemovalStatus::Reverting);
        assert_eq!(removal.outcome(), RemovalOutcome::Pending);
        assert_eq!(removal.resolved_by_user_id(), Some(user));
        assert_eq!(
            kinds(&removal).last(),
            Some(&RemovalEventKind::ReversalRequested)
        );
        assert_eq!(
            code(removal.revert_in_review(ReviewReversal::NotInStock, user, Utc::now())),
            "scale_removal_not_in_review"
        );
    }

    #[test]
    fn a_ticket_out_of_the_stock_is_excluded_at_once_with_its_outcome() {
        for (reversal, outcome) in [
            (ReviewReversal::NotInStock, RemovalOutcome::NotInStock),
            (
                ReviewReversal::AlreadyReversed,
                RemovalOutcome::AlreadyReversed,
            ),
        ] {
            let mut removal = with_reason();
            removal
                .revert_in_review(reversal, Uuid::now_v7(), Utc::now())
                .unwrap();

            assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
            assert_eq!(removal.outcome(), outcome);
            assert_eq!(kinds(&removal).last(), Some(&RemovalEventKind::Excluded));
        }
    }

    #[test]
    fn a_reversal_finishes_excluded_or_goes_back_to_review_once_refused() {
        let mut finished = with_reason();
        finished
            .revert_in_review(ReviewReversal::Request, Uuid::now_v7(), Utc::now())
            .unwrap();
        let reversed_at = at("2026-10-29T18:00:00Z");
        assert!(finished.finish_reversal(reversed_at));
        assert_eq!(finished.status(), ScaleRemovalStatus::Excluded);
        assert_eq!(finished.outcome(), RemovalOutcome::ReversedInReview);
        assert_eq!(finished.reversed_at(), Some(reversed_at));
        assert!(!finished.finish_reversal(reversed_at));

        let mut refused = with_reason();
        refused
            .revert_in_review(ReviewReversal::Request, Uuid::now_v7(), Utc::now())
            .unwrap();
        assert!(refused.refuse_reversal("insufficient_stock", Utc::now()));
        assert_eq!(refused.status(), ScaleRemovalStatus::InReview);
        assert_eq!(refused.resolved_at(), None);
        assert_eq!(refused.resolved_by_user_id(), None);
        assert_eq!(
            refused.reasons(),
            [ReviewReason::AutoOff, ReviewReason::InsufficientStock]
        );
        assert_eq!(kinds(&refused).last(), Some(&RemovalEventKind::ToReview));
        assert!(!refused.refuse_reversal("insufficient_stock", Utc::now()));
    }

    #[test]
    fn the_reason_changes_at_any_time_until_the_ticket_comes_back_and_each_version_is_kept() {
        let mut removal = with_reason();
        let user = EventActor::user(Uuid::now_v7());
        let same = DeletionReason::chosen("duplicate", None).unwrap();
        let test = DeletionReason::chosen("test", None).unwrap();

        assert!(!removal.set_reason(same.clone(), user, Utc::now()).unwrap());
        assert!(removal.set_reason(test.clone(), user, Utc::now()).unwrap());
        assert_eq!(removal.reason(), Some(&test));
        assert_eq!(removal.reason_set_by_user_id(), user.user_id);
        let changed = removal.events().last().unwrap();
        assert_eq!(changed.kind(), RemovalEventKind::ReasonChanged);
        assert_eq!(changed.reason(), Some(&test));
        assert_eq!(changed.before_reason(), Some(&same));
        assert_eq!(removal.events()[2].kind(), RemovalEventKind::ReasonSet);

        removal.keep(Uuid::now_v7(), Utc::now()).unwrap();
        assert!(
            removal
                .set_reason(
                    DeletionReason::chosen("wrong_product", None).unwrap(),
                    user,
                    Utc::now()
                )
                .unwrap()
        );
        removal.give_back(Utc::now()).unwrap();
        assert_eq!(
            code(removal.set_reason(test, user, Utc::now()).map(|_| ())),
            "scale_removal_not_open"
        );
    }

    #[test]
    fn the_history_never_goes_back_in_time() {
        let mut removal = with_reason();
        removal.give_back(at("2026-10-29T17:00:10Z")).unwrap();

        let times: Vec<_> = removal.events().iter().map(ScaleRemovalEvent::at).collect();
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
        assert_eq!(removal.returned_at(), Some(at("2026-10-29T17:00:10Z")));
    }

    #[test]
    fn coming_back_closes_any_episode_but_never_before_it_was_detected() {
        let mut open = detected();
        assert!(open.give_back(at("2026-10-29T16:59:59Z")).is_err());
        open.give_back(at("2026-10-29T17:00:00Z")).unwrap();

        assert!(open.is_returned());
        assert_eq!(open.status(), ScaleRemovalStatus::Returned);
        assert_eq!(open.outcome(), RemovalOutcome::Returned);
        assert_eq!(kinds(&open).last(), Some(&RemovalEventKind::Returned));
        assert!(open.give_back(at("2026-10-29T18:00:00Z")).is_err());
    }

    #[test]
    fn a_stored_episode_that_breaks_the_database_checks_is_refused() {
        let record = |status, kept_at, kept_by, returned_at| ScaleRemovalRecord {
            id: Uuid::now_v7(),
            status,
            origin: RemovalOrigin::AppReport,
            outcome: RemovalOutcome::Pending,
            reasons: Vec::new(),
            automatic: false,
            detected_at: at("2026-10-29T17:00:00Z"),
            removed_at_scale_at: None,
            removed_by_scale_user: None,
            kept_at,
            kept_by_user_id: kept_by,
            resolved_at: None,
            resolved_by_user_id: None,
            reversed_at: None,
            returned_at,
            reposted_at: None,
            reason: None,
            reason_set_at: None,
            reason_set_by_user_id: None,
            events: Vec::new(),
            created_at: at("2026-10-29T17:00:01Z"),
        };
        use ScaleRemovalStatus::{InReview, Kept, Returned};

        assert!(
            ScaleRemoval::restore(record(Kept, Some(at("2026-10-29T17:01:00Z")), None, None))
                .is_err()
        );
        assert!(ScaleRemoval::restore(record(Kept, None, None, None)).is_err());
        assert!(ScaleRemoval::restore(record(InReview, None, Some(Uuid::now_v7()), None)).is_err());
        assert!(
            ScaleRemoval::restore(record(
                Returned,
                None,
                None,
                Some(at("2026-10-29T16:00:00Z"))
            ))
            .is_err()
        );
        assert!(
            ScaleRemoval::restore(record(
                InReview,
                None,
                None,
                Some(at("2026-10-29T18:00:00Z"))
            ))
            .is_err()
        );
        assert!(ScaleRemoval::restore(record(Returned, None, None, None)).is_err());
        assert!(
            ScaleRemoval::restore(record(
                Kept,
                Some(at("2026-10-29T16:00:00Z")),
                Some(Uuid::now_v7()),
                None
            ))
            .is_err()
        );
        assert!(
            ScaleRemoval::restore(record(
                Returned,
                Some(at("2026-10-29T18:00:00Z")),
                Some(Uuid::now_v7()),
                Some(at("2026-10-29T17:30:00Z"))
            ))
            .is_ok()
        );
    }
}
