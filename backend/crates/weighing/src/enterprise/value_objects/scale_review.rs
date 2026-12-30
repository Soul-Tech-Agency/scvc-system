use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::presence::SettledReport;

pub const FIRST_DAY: Duration = Duration::hours(24);
pub const AUTO_REVERSAL_WINDOW: Duration = Duration::hours(24);
pub const NOTICE_WINDOW: Duration = Duration::hours(24);
const CAP_FLOOR: i64 = 3;
const CAP_CEILING: i64 = 20;

pub fn daily_cap(tickets: i64, days_with_tickets: i64) -> i64 {
    if days_with_tickets <= 0 || tickets <= 0 {
        return CAP_FLOOR;
    }
    let tenth_of_average = (tickets + 10 * days_with_tickets - 1) / (10 * days_with_tickets);
    tenth_of_average.clamp(CAP_FLOOR, CAP_CEILING)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScaleRemovalStatus {
    Open,
    Reverting,
    InReview,
    Excluded,
    Kept,
    Returned,
}

text_enum!(ScaleRemovalStatus, "status", "Situação na balança inválida.", {
    Open => "open",
    Reverting => "reverting",
    InReview => "in_review",
    Excluded => "excluded",
    Kept => "kept",
    Returned => "returned",
});

impl ScaleRemovalStatus {
    pub fn holds_the_ticket(&self) -> bool {
        matches!(
            self,
            ScaleRemovalStatus::Open
                | ScaleRemovalStatus::Reverting
                | ScaleRemovalStatus::InReview
                | ScaleRemovalStatus::Excluded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewReason {
    AutoOff,
    Backlog,
    InsufficientStock,
    StockRejected,
    Linked,
    DailyCap,
    LinkedAfterReversal,
    ProducerChange,
    ProductChange,
    CustomerChange,
    DirectionChange,
    ThirdPartyChange,
    DateOtherHarvest,
    HarvestUnknown,
    MonthClosed,
}

text_enum!(ReviewReason, "reasons", "Motivo de revisão inválido.", {
    AutoOff => "auto_off",
    Backlog => "backlog",
    InsufficientStock => "insufficient_stock",
    StockRejected => "stock_rejected",
    Linked => "linked",
    DailyCap => "daily_cap",
    LinkedAfterReversal => "linked_after_reversal",
    ProducerChange => "producer_change",
    ProductChange => "product_change",
    CustomerChange => "customer_change",
    DirectionChange => "direction_change",
    ThirdPartyChange => "third_party_change",
    DateOtherHarvest => "date_other_harvest",
    HarvestUnknown => "harvest_unknown",
    MonthClosed => "month_closed",
});

impl ReviewReason {
    pub fn of_refused_reversal(code: &str) -> Self {
        match code {
            "insufficient_stock" => ReviewReason::InsufficientStock,
            "period_closed" => ReviewReason::MonthClosed,
            _ => ReviewReason::StockRejected,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScaleChangeStatus {
    Open,
    InReview,
    Reverting,
    Applied,
    Declined,
    Superseded,
}

text_enum!(ScaleChangeStatus, "status", "Situação da alteração na balança inválida.", {
    Open => "open",
    InReview => "in_review",
    Reverting => "reverting",
    Applied => "applied",
    Declined => "declined",
    Superseded => "superseded",
});

impl ScaleChangeStatus {
    pub fn is_resolved(&self) -> bool {
        matches!(
            self,
            ScaleChangeStatus::Applied
                | ScaleChangeStatus::Declined
                | ScaleChangeStatus::Superseded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RedoStatus {
    Suggested,
    Confirmed,
    Rejected,
}

text_enum!(RedoStatus, "status", "Situação da ligação inválida.", {
    Suggested => "suggested",
    Confirmed => "confirmed",
    Rejected => "rejected",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RedoMatch {
    ScaleCode,
    TractorPlate,
    FirstWeighingAt,
    Manual,
}

text_enum!(RedoMatch, "matched_on", "Critério da ligação inválido.", {
    ScaleCode => "scale_code",
    TractorPlate => "tractor_plate",
    FirstWeighingAt => "first_weighing_at",
    Manual => "manual",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemovalOrigin {
    AppReport,
    Reconciliation,
}

text_enum!(RemovalOrigin, "origin", "Origem da exclusão inválida.", {
    AppReport => "app_report",
    Reconciliation => "reconciliation",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PresenceSource {
    Log,
    Absence,
    Reconciliation,
}

text_enum!(PresenceSource, "source", "Origem do aviso inválida: use log, absence ou reconciliation.", {
    Log => "log",
    Absence => "absence",
    Reconciliation => "reconciliation",
});

impl PresenceSource {
    pub fn origin(source: Option<PresenceSource>) -> RemovalOrigin {
        match source {
            Some(PresenceSource::Reconciliation) => RemovalOrigin::Reconciliation,
            Some(PresenceSource::Log | PresenceSource::Absence) | None => RemovalOrigin::AppReport,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemovalOutcome {
    Pending,
    ReversedBySystem,
    ReversedInReview,
    NotInStock,
    AlreadyReversed,
    Kept,
    Returned,
    ReturnedReposted,
}

text_enum!(RemovalOutcome, "outcome", "Resultado da exclusão inválido.", {
    Pending => "pending",
    ReversedBySystem => "reversed_by_system",
    ReversedInReview => "reversed_in_review",
    NotInStock => "not_in_stock",
    AlreadyReversed => "already_reversed",
    Kept => "kept",
    Returned => "returned",
    ReturnedReposted => "returned_reposted",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemovalEventKind {
    Detected,
    ToReview,
    ReversalRequested,
    Reversed,
    Excluded,
    Kept,
    Returned,
    Reposted,
    ReasonSet,
    ReasonChanged,
}

text_enum!(RemovalEventKind, "kind", "Evento da exclusão inválido.", {
    Detected => "detected",
    ToReview => "to_review",
    ReversalRequested => "reversal_requested",
    Reversed => "reversed",
    Excluded => "excluded",
    Kept => "kept",
    Returned => "returned",
    Reposted => "reposted",
    ReasonSet => "reason_set",
    ReasonChanged => "reason_changed",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventActorKind {
    User,
    System,
    Integration,
}

text_enum!(EventActorKind, "actor_kind", "Autor do evento inválido.", {
    User => "user",
    System => "system",
    Integration => "integration",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventActor {
    pub kind: EventActorKind,
    pub user_id: Option<Uuid>,
}

impl EventActor {
    pub fn user(user_id: Uuid) -> Self {
        Self {
            kind: EventActorKind::User,
            user_id: Some(user_id),
        }
    }

    pub fn system() -> Self {
        Self {
            kind: EventActorKind::System,
            user_id: None,
        }
    }

    pub fn integration() -> Self {
        Self {
            kind: EventActorKind::Integration,
            user_id: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScaleReview {
    Removal,
    Change,
    ReasonPending,
    MonthClosed,
}

text_enum!(ScaleReview, "scale_review", "Filtro de revisão da balança inválido.", {
    Removal => "removal",
    Change => "change",
    ReasonPending => "reason_pending",
    MonthClosed => "month_closed",
});

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReviewGates {
    pub auto_resolve_since: Option<DateTime<Utc>>,
    pub first_accepted_at: Option<DateTime<Utc>>,
}

impl ReviewGates {
    pub fn reasons(
        &self,
        report: &SettledReport,
        second_weighing_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Vec<ReviewReason> {
        let mut reasons = Vec::new();
        let mut backlog = report.backlog()
            || self
                .first_accepted_at
                .is_none_or(|first| now < first + FIRST_DAY);
        match self.auto_resolve_since {
            None => reasons.push(ReviewReason::AutoOff),
            Some(since) => {
                let deleted_at = report.removed_at_scale_at().unwrap_or(second_weighing_at);
                backlog |= report.observed_at() < since || deleted_at < since;
            }
        }
        if backlog {
            reasons.push(ReviewReason::Backlog);
        }
        reasons
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::presence::PresenceReport;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn settled(observed: &str, removed: Option<&str>, backlog: bool) -> SettledReport {
        PresenceReport::new(Some(false), Some(observed), removed, backlog)
            .unwrap()
            .settle(at("2026-12-10T12:00:00Z"))
            .unwrap()
    }

    const WEIGHED: &str = "2026-12-01T12:00:00Z";
    const NOW: &str = "2026-12-10T12:00:00Z";

    fn reasons(gates: ReviewGates, report: &SettledReport) -> Vec<ReviewReason> {
        gates.reasons(report, at(WEIGHED), at(NOW))
    }

    fn on_since(since: &str) -> ReviewGates {
        ReviewGates {
            auto_resolve_since: Some(at(since)),
            first_accepted_at: Some(at("2026-12-05T12:00:00Z")),
        }
    }

    #[test]
    fn every_code_reads_back_as_itself() {
        for reason in ReviewReason::ALL {
            assert_eq!(reason.as_str().parse::<ReviewReason>().unwrap(), *reason);
        }
        for origin in RemovalOrigin::ALL {
            assert_eq!(origin.as_str().parse::<RemovalOrigin>().unwrap(), *origin);
        }
        for outcome in RemovalOutcome::ALL {
            assert_eq!(
                outcome.as_str().parse::<RemovalOutcome>().unwrap(),
                *outcome
            );
        }
        for kind in RemovalEventKind::ALL {
            assert_eq!(kind.as_str().parse::<RemovalEventKind>().unwrap(), *kind);
        }
        for kind in EventActorKind::ALL {
            assert_eq!(kind.as_str().parse::<EventActorKind>().unwrap(), *kind);
        }
        for review in ScaleReview::ALL {
            assert_eq!(review.as_str().parse::<ScaleReview>().unwrap(), *review);
        }
        for source in PresenceSource::ALL {
            assert_eq!(source.as_str().parse::<PresenceSource>().unwrap(), *source);
        }
        for status in ScaleChangeStatus::ALL {
            assert_eq!(
                status.as_str().parse::<ScaleChangeStatus>().unwrap(),
                *status
            );
        }
        for status in RedoStatus::ALL {
            assert_eq!(status.as_str().parse::<RedoStatus>().unwrap(), *status);
        }
        for matched in RedoMatch::ALL {
            assert_eq!(matched.as_str().parse::<RedoMatch>().unwrap(), *matched);
        }
    }

    #[test]
    fn only_a_reconciliation_notice_has_the_reconciliation_origin() {
        assert_eq!(PresenceSource::origin(None), RemovalOrigin::AppReport);
        assert_eq!(
            PresenceSource::origin(Some(PresenceSource::Log)),
            RemovalOrigin::AppReport
        );
        assert_eq!(
            PresenceSource::origin(Some(PresenceSource::Absence)),
            RemovalOrigin::AppReport
        );
        assert_eq!(
            PresenceSource::origin(Some(PresenceSource::Reconciliation)),
            RemovalOrigin::Reconciliation
        );
        assert!("manual".parse::<PresenceSource>().is_err());
    }

    #[test]
    fn a_refused_reversal_names_the_consumed_grain_and_the_closed_month_apart() {
        assert_eq!(
            ReviewReason::of_refused_reversal("insufficient_stock"),
            ReviewReason::InsufficientStock
        );
        assert_eq!(
            ReviewReason::of_refused_reversal("period_closed"),
            ReviewReason::MonthClosed
        );
        assert_eq!(
            ReviewReason::of_refused_reversal("movement_not_found"),
            ReviewReason::StockRejected
        );
    }

    #[test]
    fn every_status_but_kept_and_returned_holds_the_ticket() {
        for status in ScaleRemovalStatus::ALL {
            assert_eq!(
                status.holds_the_ticket(),
                !matches!(
                    status,
                    ScaleRemovalStatus::Kept | ScaleRemovalStatus::Returned
                ),
                "{status}"
            );
        }
    }

    #[test]
    fn with_automatic_mode_off_the_reason_is_auto_off() {
        let gates = ReviewGates {
            auto_resolve_since: None,
            first_accepted_at: Some(at("2026-12-05T12:00:00Z")),
        };

        assert_eq!(
            reasons(gates, &settled("2026-12-10T11:00:00Z", None, false)),
            [ReviewReason::AutoOff]
        );
    }

    #[test]
    fn the_first_day_of_the_scales_notices_is_backlog_even_with_automatic_mode_off() {
        for first in [None, Some(at("2026-12-09T12:00:01Z"))] {
            let gates = ReviewGates {
                auto_resolve_since: None,
                first_accepted_at: first,
            };

            assert_eq!(
                reasons(gates, &settled("2026-12-10T11:00:00Z", None, false)),
                [ReviewReason::AutoOff, ReviewReason::Backlog]
            );
        }
    }

    #[test]
    fn a_notice_observed_before_automatic_mode_is_backlog() {
        let report = settled("2026-12-08T11:00:00Z", Some("2026-12-08T10:00:00Z"), false);

        assert_eq!(
            reasons(on_since("2026-12-09T00:00:00Z"), &report),
            [ReviewReason::Backlog]
        );
    }

    #[test]
    fn a_delete_at_the_scale_before_automatic_mode_is_backlog() {
        let report = settled("2026-12-10T11:00:00Z", Some("2026-12-08T10:00:00Z"), false);

        assert_eq!(
            reasons(on_since("2026-12-09T00:00:00Z"), &report),
            [ReviewReason::Backlog]
        );
    }

    #[test]
    fn without_the_scales_delete_time_a_ticket_weighed_before_automatic_mode_is_backlog() {
        let report = settled("2026-12-10T11:00:00Z", None, false);

        assert_eq!(
            reasons(on_since("2026-12-02T00:00:00Z"), &report),
            [ReviewReason::Backlog]
        );
        assert!(reasons(on_since("2026-11-30T00:00:00Z"), &report).is_empty());
    }

    #[test]
    fn the_apps_backlog_mark_is_backlog() {
        let report = settled("2026-12-10T11:00:00Z", None, true);

        assert_eq!(
            reasons(on_since("2026-11-30T00:00:00Z"), &report),
            [ReviewReason::Backlog]
        );
    }

    #[test]
    fn the_daily_cap_is_a_tenth_of_the_daily_average_between_3_and_20() {
        assert_eq!(daily_cap(0, 0), 3);
        assert_eq!(daily_cap(80, 20), 3);
        assert_eq!(daily_cap(800, 20), 4);
        assert_eq!(daily_cap(801, 20), 5);
        assert_eq!(daily_cap(1_200, 30), 4);
        assert_eq!(daily_cap(30_000, 30), 20);
    }

    #[test]
    fn a_notice_after_every_gate_has_no_review_reason() {
        let report = settled("2026-12-10T11:00:00Z", Some("2026-12-10T10:00:00Z"), false);

        assert!(reasons(on_since("2026-11-30T00:00:00Z"), &report).is_empty());
    }
}
