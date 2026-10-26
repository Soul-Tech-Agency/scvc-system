use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
use crate::enterprise::value_objects::text::ADJUSTMENT_REASON;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimePunchAdjustment {
    id: Uuid,
    company_id: Uuid,
    punch_id: Uuid,
    kind: AdjustmentKind,
    before: Option<DateTime<Utc>>,
    after: Option<DateTime<Utc>>,
    reason: String,
    adjusted_by: Uuid,
    created_at: DateTime<Utc>,
}

pub struct TimePunchAdjustmentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub punch_id: Uuid,
    pub kind: AdjustmentKind,
    pub before: Option<DateTime<Utc>>,
    pub after: Option<DateTime<Utc>>,
    pub reason: String,
    pub adjusted_by: Uuid,
    pub created_at: DateTime<Utc>,
}

pub enum Adjustment {
    Add,
    Change { before: DateTime<Utc> },
    Disregard,
}

fn consistent(
    kind: AdjustmentKind,
    before: Option<DateTime<Utc>>,
    after: Option<DateTime<Utc>>,
) -> bool {
    match kind {
        AdjustmentKind::Add => before.is_none() && after.is_some(),
        AdjustmentKind::Change => before.is_some() && after.is_some(),
        AdjustmentKind::Disregard => before.is_none() && after.is_none(),
    }
}

impl TimePunchAdjustment {
    pub fn new(
        punch: &TimePunch,
        adjustment: Adjustment,
        reason: Option<&str>,
        adjusted_by: Uuid,
    ) -> Result<Self, DomainError> {
        let reason = ADJUSTMENT_REASON.required(reason)?;
        let (kind, before, after) = match adjustment {
            Adjustment::Add => (AdjustmentKind::Add, None, Some(punch.punched_at())),
            Adjustment::Change { before } => (
                AdjustmentKind::Change,
                Some(before),
                Some(punch.punched_at()),
            ),
            Adjustment::Disregard => (AdjustmentKind::Disregard, None, None),
        };
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: punch.company_id(),
            punch_id: punch.id(),
            kind,
            before,
            after,
            reason,
            adjusted_by,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: TimePunchAdjustmentRecord) -> Result<Self, DomainError> {
        if !consistent(record.kind, record.before, record.after) {
            return Err(DomainError::Invalid {
                field: "kind",
                message: "Ajuste de ponto inconsistente.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            punch_id: record.punch_id,
            kind: record.kind,
            before: record.before,
            after: record.after,
            reason: record.reason,
            adjusted_by: record.adjusted_by,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn punch_id(&self) -> Uuid {
        self.punch_id
    }

    pub fn kind(&self) -> AdjustmentKind {
        self.kind
    }

    pub fn before(&self) -> Option<DateTime<Utc>> {
        self.before
    }

    pub fn after(&self) -> Option<DateTime<Utc>> {
        self.after
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn adjusted_by(&self) -> Uuid {
        self.adjusted_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::enterprise::entities::employee::{Employee, NewEmployee};
    use crate::enterprise::value_objects::punch_origin::PunchOrigin;

    fn punch() -> TimePunch {
        let employee = Employee::new(NewEmployee {
            company_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operador"),
            admitted_on: Some(NaiveDate::from_ymd_opt(2024, 3, 1).unwrap()),
            notes: None,
        })
        .unwrap();
        TimePunch::new(&employee, PunchOrigin::Employee, None, Utc::now()).unwrap()
    }

    #[test]
    fn each_kind_keeps_the_times_it_needs() {
        let punch = punch();
        let before = punch.punched_at() - chrono::Duration::minutes(8);
        let by = Uuid::now_v7();

        let added =
            TimePunchAdjustment::new(&punch, Adjustment::Add, Some(" Esqueceu "), by).unwrap();
        let changed =
            TimePunchAdjustment::new(&punch, Adjustment::Change { before }, Some("Ajuste"), by)
                .unwrap();
        let disregarded =
            TimePunchAdjustment::new(&punch, Adjustment::Disregard, Some("Duplicada"), by).unwrap();

        assert_eq!(added.reason(), "Esqueceu");
        assert_eq!(
            (added.before(), added.after()),
            (None, Some(punch.punched_at()))
        );
        assert_eq!(
            (changed.before(), changed.after()),
            (Some(before), Some(punch.punched_at()))
        );
        assert_eq!((disregarded.before(), disregarded.after()), (None, None));
        assert_eq!(disregarded.punch_id(), punch.id());
    }

    #[test]
    fn requires_a_reason_of_three_characters() {
        for reason in [None, Some(""), Some(" ab ")] {
            assert!(matches!(
                TimePunchAdjustment::new(&punch(), Adjustment::Disregard, reason, Uuid::now_v7()),
                Err(DomainError::Invalid {
                    field: "reason",
                    ..
                })
            ));
        }
    }

    #[test]
    fn restore_refuses_times_that_do_not_fit_the_kind() {
        let record = TimePunchAdjustmentRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            punch_id: Uuid::now_v7(),
            kind: AdjustmentKind::Disregard,
            before: None,
            after: Some(Utc::now()),
            reason: "Duplicada".to_string(),
            adjusted_by: Uuid::now_v7(),
            created_at: Utc::now(),
        };

        assert!(TimePunchAdjustment::restore(record).is_err());
    }
}
