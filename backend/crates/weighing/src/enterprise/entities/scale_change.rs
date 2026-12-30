use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::enterprise::entities::ticket::{
    Participant, ParticipantChange, TicketChanges, TicketProduct,
};
use crate::enterprise::entities::ticket_change::{FieldChange, FieldValue};
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::scale_review::{ReviewReason, ScaleChangeStatus};
use crate::enterprise::value_objects::ticket_link::TicketLink;
use crate::enterprise::value_objects::weights::moment;

/// How long a change may stay `open` before it is counted and listed with the ones in review.
/// `ticket_repository.rs` says the same in SQL.
#[cfg(test)]
pub const OPEN_LIMIT: chrono::Duration = chrono::Duration::minutes(10);

const NOT_IN_REVIEW: &str = "Este ticket não tem alteração da balança para revisar.";

pub fn change_not_in_review() -> DomainError {
    DomainError::Rule {
        code: "scale_change_not_in_review",
        message: NOT_IN_REVIEW.to_string(),
    }
}

fn corrupt(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn field_reasons(changes: &[FieldChange]) -> Vec<ReviewReason> {
    let mut reasons = Vec::new();
    for change in changes {
        let reason = match change.field.as_str() {
            "direction" => Some(ReviewReason::DirectionChange),
            "third_party" => Some(ReviewReason::ThirdPartyChange),
            "product" => Some(ReviewReason::ProductChange),
            _ => match change.participant_type() {
                Some(PartnerType::Producer) => Some(ReviewReason::ProducerChange),
                Some(PartnerType::Customer) => Some(ReviewReason::CustomerChange),
                _ => None,
            },
        };
        if let Some(reason) = reason
            && !reasons.contains(&reason)
        {
            reasons.push(reason);
        }
    }
    reasons
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleChange {
    id: Uuid,
    event_id: Option<String>,
    fingerprint: String,
    changes: Vec<FieldChange>,
    detected_at: DateTime<Utc>,
    changed_at_scale_at: Option<DateTime<Utc>>,
    status: ScaleChangeStatus,
    reasons: Vec<ReviewReason>,
    automatic: bool,
    links: Vec<TicketLink>,
    links_checked_at: Option<DateTime<Utc>>,
    date_harvest: Option<Option<Uuid>>,
    reversal_requested_at: Option<DateTime<Utc>>,
    reversed_at: Option<DateTime<Utc>>,
    applied_at: Option<DateTime<Utc>>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    decision_reason: Option<String>,
    notified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub struct ScaleChangeRecord {
    pub id: Uuid,
    pub event_id: Option<String>,
    pub fingerprint: String,
    pub changes: Vec<FieldChange>,
    pub detected_at: DateTime<Utc>,
    pub changed_at_scale_at: Option<DateTime<Utc>>,
    pub status: ScaleChangeStatus,
    pub reasons: Vec<ReviewReason>,
    pub automatic: bool,
    pub links: Vec<TicketLink>,
    pub links_checked_at: Option<DateTime<Utc>>,
    pub date_harvest: Option<Option<Uuid>>,
    pub reversal_requested_at: Option<DateTime<Utc>>,
    pub reversed_at: Option<DateTime<Utc>>,
    pub applied_at: Option<DateTime<Utc>>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by_user_id: Option<Uuid>,
    pub decision_reason: Option<String>,
    pub notified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct DetectedChange<'a> {
    pub fingerprint: &'a str,
    pub event_id: Option<&'a str>,
    pub changes: Vec<FieldChange>,
    pub date_harvest: Option<Option<Uuid>>,
    pub changed_at_scale_at: Option<DateTime<Utc>>,
    pub at: DateTime<Utc>,
}

impl ScaleChange {
    /// The new date of the second weighing, when the change moves it.
    pub fn weighing(&self) -> Option<DateTime<Utc>> {
        self.changes.iter().find_map(|change| match change.after {
            FieldValue::Moment(at) if change.field == "second_weighing_at" => Some(at),
            _ => None,
        })
    }

    pub fn detected(detected: DetectedChange<'_>) -> Self {
        let at = moment(detected.at);
        let reasons = field_reasons(&detected.changes);
        Self {
            id: Uuid::now_v7(),
            event_id: detected.event_id.map(str::to_string),
            fingerprint: detected.fingerprint.to_string(),
            status: if reasons.is_empty() {
                ScaleChangeStatus::Open
            } else {
                ScaleChangeStatus::InReview
            },
            changes: detected.changes,
            detected_at: at,
            changed_at_scale_at: detected.changed_at_scale_at.map(moment),
            reasons,
            automatic: false,
            links: Vec::new(),
            links_checked_at: None,
            date_harvest: detected.date_harvest,
            reversal_requested_at: None,
            reversed_at: None,
            applied_at: None,
            resolved_at: None,
            resolved_by_user_id: None,
            decision_reason: None,
            notified_at: None,
            created_at: at,
        }
    }

    pub fn restore(record: ScaleChangeRecord) -> Result<Self, DomainError> {
        if record.changes.is_empty() {
            return Err(corrupt(
                "changes",
                "A alteração da balança não muda nenhum campo.",
            ));
        }
        if record.resolved_at.is_some() != record.resolved_by_user_id.is_some() {
            return Err(corrupt("resolved_at", "Decisão da alteração inválida."));
        }
        if (record.status == ScaleChangeStatus::Applied) != record.applied_at.is_some() {
            return Err(corrupt("applied_at", "Aplicação da alteração inválida."));
        }
        Ok(Self {
            id: record.id,
            event_id: record.event_id,
            fingerprint: record.fingerprint,
            changes: record.changes,
            detected_at: record.detected_at,
            changed_at_scale_at: record.changed_at_scale_at,
            status: record.status,
            reasons: record.reasons,
            automatic: record.automatic,
            links: record.links,
            links_checked_at: record.links_checked_at,
            date_harvest: record.date_harvest,
            reversal_requested_at: record.reversal_requested_at,
            reversed_at: record.reversed_at,
            applied_at: record.applied_at,
            resolved_at: record.resolved_at,
            resolved_by_user_id: record.resolved_by_user_id,
            decision_reason: record.decision_reason,
            notified_at: record.notified_at,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn event_id(&self) -> Option<&str> {
        self.event_id.as_deref()
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn changes(&self) -> &[FieldChange] {
        &self.changes
    }

    pub fn detected_at(&self) -> DateTime<Utc> {
        self.detected_at
    }

    pub fn changed_at_scale_at(&self) -> Option<DateTime<Utc>> {
        self.changed_at_scale_at
    }

    pub fn status(&self) -> ScaleChangeStatus {
        self.status
    }

    pub fn reasons(&self) -> &[ReviewReason] {
        &self.reasons
    }

    pub fn automatic(&self) -> bool {
        self.automatic
    }

    pub fn links(&self) -> &[TicketLink] {
        &self.links
    }

    /// When the links were last read; `None` while they were not.
    pub fn links_checked_at(&self) -> Option<DateTime<Utc>> {
        self.links_checked_at
    }

    pub fn owes_links(&self) -> bool {
        self.status == ScaleChangeStatus::InReview && self.links_checked_at.is_none()
    }

    pub fn check_links(&mut self, links: Vec<TicketLink>, at: DateTime<Utc>) -> bool {
        if !self.owes_links() {
            return false;
        }
        if !links.is_empty() {
            self.add_reasons(&[ReviewReason::Linked]);
        }
        self.links = links;
        self.links_checked_at = Some(moment(at));
        true
    }

    pub fn date_harvest(&self) -> Option<Option<Uuid>> {
        self.date_harvest
    }

    pub fn reversal_requested_at(&self) -> Option<DateTime<Utc>> {
        self.reversal_requested_at
    }

    pub fn reversed_at(&self) -> Option<DateTime<Utc>> {
        self.reversed_at
    }

    pub fn applied_at(&self) -> Option<DateTime<Utc>> {
        self.applied_at
    }

    pub fn resolved_at(&self) -> Option<DateTime<Utc>> {
        self.resolved_at
    }

    pub fn resolved_by_user_id(&self) -> Option<Uuid> {
        self.resolved_by_user_id
    }

    /// Why the person applied or kept; `None` on a change decided before the reason was asked.
    pub fn decision_reason(&self) -> Option<&str> {
        self.decision_reason.as_deref()
    }

    /// In review, or `open` for longer than the job needs: a person must see it, even if it can
    /// only be decided once in review.
    #[cfg(test)]
    pub fn shows_in_review(&self, now: DateTime<Utc>) -> bool {
        match self.status {
            ScaleChangeStatus::InReview => true,
            ScaleChangeStatus::Open => self.detected_at < now - OPEN_LIMIT,
            _ => false,
        }
    }

    pub fn notified_at(&self) -> Option<DateTime<Utc>> {
        self.notified_at
    }

    pub fn mark_notified(&mut self, at: DateTime<Utc>) {
        self.notified_at = Some(moment(at));
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn is_resolved(&self) -> bool {
        self.status.is_resolved()
    }

    pub fn changes_date(&self) -> bool {
        self.changes
            .iter()
            .any(|change| change.field == "second_weighing_at")
    }

    pub fn same_changes(&self, changes: &[FieldChange]) -> bool {
        self.changes.len() == changes.len()
            && self
                .changes
                .iter()
                .zip(changes)
                .all(|(stored, sent)| stored.same_as(sent))
    }

    pub fn refingerprint(&mut self, fingerprint: &str, event_id: Option<&str>) -> bool {
        if self.is_resolved() || self.fingerprint == fingerprint {
            return false;
        }
        self.fingerprint = fingerprint.to_string();
        self.event_id = event_id.map(str::to_string);
        true
    }

    fn add_reasons(&mut self, reasons: &[ReviewReason]) {
        for reason in reasons {
            if !self.reasons.contains(reason) {
                self.reasons.push(*reason);
            }
        }
    }

    pub fn send_to_review(
        &mut self,
        reasons: &[ReviewReason],
        links: Vec<TicketLink>,
        at: DateTime<Utc>,
    ) -> bool {
        if self.status != ScaleChangeStatus::Open {
            return false;
        }
        self.status = ScaleChangeStatus::InReview;
        self.add_reasons(reasons);
        self.links = links;
        self.links_checked_at = Some(moment(at));
        true
    }

    pub fn revert_automatically(&mut self, at: DateTime<Utc>) -> bool {
        if self.status != ScaleChangeStatus::Open {
            return false;
        }
        self.status = ScaleChangeStatus::Reverting;
        self.automatic = true;
        self.reversal_requested_at = Some(moment(at));
        true
    }

    pub fn ensure_in_review(&self) -> Result<(), DomainError> {
        if self.status != ScaleChangeStatus::InReview {
            return Err(change_not_in_review());
        }
        Ok(())
    }

    fn decide(&mut self, user_id: Uuid, reason: &Reason, at: DateTime<Utc>) {
        self.resolved_at = Some(moment(at).max(self.detected_at));
        self.resolved_by_user_id = Some(user_id);
        self.decision_reason = Some(reason.as_str().to_string());
    }

    pub fn request_reversal(
        &mut self,
        user_id: Uuid,
        reason: &Reason,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.ensure_in_review()?;
        self.status = ScaleChangeStatus::Reverting;
        self.reversal_requested_at = Some(moment(at));
        self.decide(user_id, reason, at);
        Ok(())
    }

    pub fn apply_now(
        &mut self,
        user_id: Uuid,
        reason: &Reason,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.ensure_in_review()?;
        self.decide(user_id, reason, at);
        self.status = ScaleChangeStatus::Applied;
        self.applied_at = Some(moment(at).max(self.detected_at));
        Ok(())
    }

    pub fn decline(
        &mut self,
        user_id: Uuid,
        reason: &Reason,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.ensure_in_review()?;
        self.decide(user_id, reason, at);
        self.status = ScaleChangeStatus::Declined;
        Ok(())
    }

    /// A reversal the system asked before the automatic mode ended (user, 2026-12-29) goes to
    /// review, reversed and not applied; one a person asked is applied.
    pub fn finish_reversal(&mut self, at: DateTime<Utc>) -> bool {
        if self.status != ScaleChangeStatus::Reverting {
            return false;
        }
        let at = moment(at).max(self.detected_at);
        self.reversed_at = Some(at);
        if self.automatic {
            self.status = ScaleChangeStatus::InReview;
            self.automatic = false;
            self.reasons = vec![ReviewReason::AutoOff];
            return true;
        }
        self.status = ScaleChangeStatus::Applied;
        self.applied_at = Some(at);
        true
    }

    pub fn refuse_reversal(&mut self, code: &str, _at: DateTime<Utc>) -> bool {
        if self.status != ScaleChangeStatus::Reverting {
            return false;
        }
        self.status = ScaleChangeStatus::InReview;
        self.automatic = false;
        self.resolved_at = None;
        self.resolved_by_user_id = None;
        self.decision_reason = None;
        self.reasons = vec![ReviewReason::of_refused_reversal(code)];
        true
    }

    pub fn refresh(&mut self, detected: DetectedChange<'_>) -> bool {
        if !matches!(
            self.status,
            ScaleChangeStatus::Open | ScaleChangeStatus::InReview
        ) {
            return false;
        }
        let reasons = field_reasons(&detected.changes);
        self.status = if reasons.is_empty() {
            ScaleChangeStatus::Open
        } else {
            ScaleChangeStatus::InReview
        };
        self.reasons = reasons;
        self.links = Vec::new();
        self.links_checked_at = None;
        self.fingerprint = detected.fingerprint.to_string();
        self.event_id = detected.event_id.map(str::to_string);
        self.changes = detected.changes;
        self.date_harvest = detected.date_harvest;
        self.changed_at_scale_at = detected.changed_at_scale_at.map(moment);
        true
    }

    pub fn supersede(&mut self) -> bool {
        if !matches!(
            self.status,
            ScaleChangeStatus::Open | ScaleChangeStatus::InReview | ScaleChangeStatus::Reverting
        ) {
            return false;
        }
        self.status = ScaleChangeStatus::Superseded;
        true
    }

    pub fn close_by_import(&mut self, fingerprint: &str, at: DateTime<Utc>) -> bool {
        if !matches!(
            self.status,
            ScaleChangeStatus::Open | ScaleChangeStatus::InReview
        ) {
            return false;
        }
        if self.fingerprint == fingerprint {
            self.status = ScaleChangeStatus::Applied;
            self.applied_at = Some(moment(at).max(self.detected_at));
        } else {
            self.status = ScaleChangeStatus::Superseded;
        }
        true
    }

    pub fn ticket_changes(
        &self,
        participant_name: impl Fn(Uuid) -> Option<String>,
    ) -> Result<TicketChanges, DomainError> {
        let mut changes = TicketChanges::default();
        for change in &self.changes {
            match (change.field.as_str(), &change.after) {
                ("direction", FieldValue::Direction(direction)) => {
                    changes.direction = Some(*direction)
                }
                ("tare_weight_kg", FieldValue::Kilograms(kg)) => changes.tare_weight_kg = Some(*kg),
                ("gross_weight_kg", FieldValue::Kilograms(kg)) => {
                    changes.gross_weight_kg = Some(*kg)
                }
                ("second_weighing_at", FieldValue::Moment(at)) => {
                    changes.second_weighing_at = Some(*at)
                }
                ("third_party", FieldValue::Flag(flag)) => changes.third_party = Some(*flag),
                ("product", FieldValue::Product(product)) => {
                    changes.product = Some(
                        product
                            .as_ref()
                            .map(|product| TicketProduct::new(product.name(), product.alias_id()))
                            .transpose()?,
                    )
                }
                ("discounts", FieldValue::Discounts(discounts)) => {
                    changes.discounts = Some(discounts.clone())
                }
                ("tractor_plate", FieldValue::Plate(plate)) => {
                    changes.tractor_plate = Some(plate.clone())
                }
                ("trailer_plates", FieldValue::Plates(plates)) => {
                    changes.trailer_plates = Some(plates.clone())
                }
                (_, FieldValue::Participant(participant)) => {
                    let partner_type = change
                        .participant_type()
                        .ok_or_else(|| corrupt("changes", "Campo da alteração inválido."))?;
                    let participant = participant
                        .as_ref()
                        .map(|participant| {
                            Participant::new(
                                partner_type,
                                participant_name(participant.alias_id()).as_deref(),
                                participant.alias_id(),
                            )
                        })
                        .transpose()?;
                    changes.participants.push(ParticipantChange {
                        partner_type,
                        participant,
                    });
                }
                _ => return Err(corrupt("changes", "Campo da alteração inválido.")),
            }
        }
        Ok(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::plate::Plate;
    use chrono::Duration;

    fn weight(before: i32, after: i32) -> FieldChange {
        FieldChange::new(
            "gross_weight_kg",
            FieldValue::Kilograms(before),
            FieldValue::Kilograms(after),
        )
    }

    fn detected(changes: Vec<FieldChange>) -> ScaleChange {
        ScaleChange::detected(DetectedChange {
            fingerprint: "fp-1",
            event_id: Some("e-1"),
            changes,
            date_harvest: None,
            changed_at_scale_at: None,
            at: Utc::now(),
        })
    }

    fn producer() -> FieldChange {
        FieldChange::new(
            "participants.producer",
            FieldValue::Participant(None),
            FieldValue::Participant(Some(
                Participant::new(PartnerType::Producer, None, Uuid::now_v7()).unwrap(),
            )),
        )
    }

    #[test]
    fn a_weight_change_waits_for_the_resolver_and_a_producer_change_goes_to_review() {
        let weight_only = detected(vec![weight(30_000, 30_100)]);
        assert_eq!(weight_only.status(), ScaleChangeStatus::Open);
        assert!(weight_only.reasons().is_empty());

        let with_producer = detected(vec![weight(30_000, 30_100), producer()]);
        assert_eq!(with_producer.status(), ScaleChangeStatus::InReview);
        assert_eq!(with_producer.reasons(), [ReviewReason::ProducerChange]);
    }

    #[test]
    fn product_customer_direction_and_third_party_always_name_their_review_reason() {
        let changes = vec![
            FieldChange::new("direction", FieldValue::Flag(false), FieldValue::Flag(true)),
            FieldChange::new(
                "third_party",
                FieldValue::Flag(false),
                FieldValue::Flag(true),
            ),
            FieldChange::new(
                "product",
                FieldValue::Product(None),
                FieldValue::Product(None),
            ),
            FieldChange::new(
                "participants.customer",
                FieldValue::Participant(None),
                FieldValue::Participant(None),
            ),
            FieldChange::new(
                "discounts",
                FieldValue::Discounts(Vec::new()),
                FieldValue::Discounts(Vec::new()),
            ),
        ];

        assert_eq!(
            field_reasons(&changes),
            [
                ReviewReason::DirectionChange,
                ReviewReason::ThirdPartyChange,
                ReviewReason::ProductChange,
                ReviewReason::CustomerChange,
            ]
        );
    }

    #[test]
    fn an_automatic_reversal_ends_in_review_reversed_or_refused() {
        let mut change = detected(vec![weight(30_000, 30_100)]);
        assert!(change.revert_automatically(Utc::now()));
        assert!(change.automatic());
        assert_eq!(change.status(), ScaleChangeStatus::Reverting);

        let mut refused = change.clone();
        assert!(refused.refuse_reversal("insufficient_stock", Utc::now()));
        assert_eq!(refused.status(), ScaleChangeStatus::InReview);
        assert_eq!(refused.reasons(), [ReviewReason::InsufficientStock]);
        assert!(!refused.automatic());

        assert!(change.finish_reversal(Utc::now()));
        assert_eq!(change.status(), ScaleChangeStatus::InReview);
        assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
        assert!(change.reversed_at().is_some());
        assert!(change.applied_at().is_none());
        assert!(!change.automatic());
        assert!(!change.finish_reversal(Utc::now()));
    }

    #[test]
    fn a_person_decides_only_a_change_in_review() {
        let user = Uuid::now_v7();
        let reason = Reason::of_mark("Conferido no papel").unwrap();
        let mut open = detected(vec![weight(30_000, 30_100)]);
        assert!(matches!(
            open.decline(user, &reason, Utc::now()),
            Err(DomainError::Rule {
                code: "scale_change_not_in_review",
                ..
            })
        ));

        let mut in_review = detected(vec![producer()]);
        in_review.decline(user, &reason, Utc::now()).unwrap();
        assert_eq!(in_review.status(), ScaleChangeStatus::Declined);
        assert_eq!(in_review.resolved_by_user_id(), Some(user));
        assert_eq!(in_review.decision_reason(), Some("Conferido no papel"));
        assert!(in_review.apply_now(user, &reason, Utc::now()).is_err());

        let mut applied = detected(vec![producer()]);
        applied.apply_now(user, &reason, Utc::now()).unwrap();
        assert_eq!(applied.status(), ScaleChangeStatus::Applied);

        let mut reverting = detected(vec![producer()]);
        reverting
            .request_reversal(user, &reason, Utc::now())
            .unwrap();
        assert_eq!(reverting.status(), ScaleChangeStatus::Reverting);
        assert!(!reverting.automatic());
        assert_eq!(reverting.decision_reason(), Some("Conferido no papel"));

        assert!(reverting.refuse_reversal("insufficient_stock", Utc::now()));
        assert_eq!(reverting.resolved_by_user_id(), None);
        assert_eq!(reverting.decision_reason(), None);
    }

    #[test]
    fn an_open_change_is_shown_only_after_ten_minutes_and_one_in_review_at_once() {
        let open = detected(vec![weight(30_000, 30_100)]);
        let limit = open.detected_at() + OPEN_LIMIT;
        assert!(!open.shows_in_review(open.detected_at()));
        assert!(!open.shows_in_review(limit));
        assert!(open.shows_in_review(limit + Duration::seconds(1)));

        let in_review = detected(vec![producer()]);
        assert!(in_review.shows_in_review(in_review.detected_at()));

        let mut reverting = open.clone();
        reverting.revert_automatically(Utc::now());
        assert!(!reverting.shows_in_review(limit + Duration::hours(1)));
    }

    #[test]
    fn the_import_closes_a_change_as_applied_for_its_version_or_superseded_for_another() {
        let mut same = detected(vec![weight(30_000, 30_100)]);
        assert!(same.close_by_import("fp-1", Utc::now()));
        assert_eq!(same.status(), ScaleChangeStatus::Applied);

        let mut other = detected(vec![weight(30_000, 30_100)]);
        assert!(other.close_by_import("fp-2", Utc::now()));
        assert_eq!(other.status(), ScaleChangeStatus::Superseded);

        let mut reverting = detected(vec![weight(30_000, 30_100)]);
        reverting.revert_automatically(Utc::now());
        assert!(!reverting.close_by_import("fp-2", Utc::now()));
    }

    #[test]
    fn the_stored_changes_rebuild_the_fields_to_apply_with_the_aliases_names() {
        let alias_id = Uuid::now_v7();
        let change = detected(vec![
            weight(30_000, 30_100),
            FieldChange::new(
                "participants.producer",
                FieldValue::Participant(None),
                FieldValue::Participant(Some(
                    Participant::new(PartnerType::Producer, None, alias_id).unwrap(),
                )),
            ),
        ]);

        let changes = change
            .ticket_changes(|id| (id == alias_id).then(|| "Produtor Exemplo".to_string()))
            .unwrap();

        assert_eq!(changes.gross_weight_kg, Some(30_100));
        let producer = changes.participants[0].participant.as_ref().unwrap();
        assert_eq!(producer.name(), Some("Produtor Exemplo"));
        assert_eq!(producer.alias_id(), alias_id);
    }

    #[test]
    fn the_stored_plates_are_applied_and_a_cleared_one_stays_cleared() {
        let plate = |text| Plate::parse("tractor_plate", text).unwrap();
        let changes = |after: Option<Plate>, trailers: Vec<Plate>| {
            detected(vec![
                FieldChange::new(
                    "tractor_plate",
                    FieldValue::Plate(plate("XYZ9A87")),
                    FieldValue::Plate(after),
                ),
                FieldChange::new(
                    "trailer_plates",
                    FieldValue::Plates(plate("AAA1A11").into_iter().collect()),
                    FieldValue::Plates(trailers),
                ),
                weight(30_000, 30_100),
            ])
            .ticket_changes(|_| None)
            .unwrap()
        };

        let trailers: Vec<Plate> = plate("BBB2B22").into_iter().collect();
        let set = changes(plate("DEF4G56"), trailers.clone());
        assert_eq!(set.tractor_plate, Some(plate("DEF4G56")));
        assert_eq!(set.trailer_plates, Some(trailers));
        assert_eq!(set.gross_weight_kg, Some(30_100));

        let cleared = changes(None, Vec::new());
        assert_eq!(cleared.tractor_plate, Some(None));
        assert_eq!(cleared.trailer_plates, Some(Vec::new()));
    }

    #[test]
    fn a_stored_change_without_fields_or_with_a_half_decision_is_refused() {
        let record = |changes: Vec<FieldChange>, resolved: bool| ScaleChangeRecord {
            id: Uuid::now_v7(),
            event_id: None,
            fingerprint: "fp".to_string(),
            changes,
            detected_at: Utc::now(),
            changed_at_scale_at: None,
            status: ScaleChangeStatus::InReview,
            reasons: Vec::new(),
            automatic: false,
            links: Vec::new(),
            links_checked_at: None,
            date_harvest: None,
            reversal_requested_at: None,
            reversed_at: None,
            applied_at: None,
            resolved_at: resolved.then(Utc::now),
            resolved_by_user_id: None,
            decision_reason: None,
            notified_at: None,
            created_at: Utc::now(),
        };

        assert!(ScaleChange::restore(record(Vec::new(), false)).is_err());
        assert!(ScaleChange::restore(record(vec![weight(1, 2)], true)).is_err());
        assert!(ScaleChange::restore(record(vec![weight(1, 2)], false)).is_ok());
    }
}
