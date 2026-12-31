use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `staff` asks `finance` to launch one month of an employee's scheduled salary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeSalaryLaunchRequested {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub partner_id: Uuid,
    /// First day of the reference month.
    pub reference_month: NaiveDate,
    /// Cents.
    pub amount: i64,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
}

/// `staff` asks `finance` to cancel a launch. `reason`: `terminated`, `removed`
/// or `stopped`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeSalaryLaunchWithdrawn {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryRegistered {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub employee_payment_id: Uuid,
    pub title_id: Uuid,
}

/// `code`: `partner_not_employee`, `not_found`, `category_kind_mismatch`, `invalid`,
/// `salary_deductions_exceed`, `period_closed` (the reference month is closed in finance; staff
/// asks again every day), `another_salary_paid` (another automatic Salário of that month has a
/// payment), `other_record_salary` (another one is registered, still open) or `paid_by_hand` (a
/// registered manual Salário of that month exists; staff withdraws the month).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryRejected {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryCanceled {
    pub company_id: Uuid,
    pub launch_id: Uuid,
}

/// `code`: `title_has_settlements` or `period_closed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryCancelRefused {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub code: String,
}

/// `finance` tells `staff` that the payable of a scheduled salary launch became fully settled.
/// `settled_on`: the date of the settlement that completed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalarySettled {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub employee_payment_id: Uuid,
    pub title_id: Uuid,
    pub settled_on: NaiveDate,
}

/// `finance` canceled an unsettled scheduled salary launch because the clerk registered a manual
/// Salário of the same employee and reference month (`manual_payment_id`), in the same transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryReplacedByManual {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub employee_payment_id: Uuid,
    pub manual_payment_id: Uuid,
}

/// `staff` asks `finance` to set a launched month's payment and payable to `amount` (cents), after a
/// raise from a start reference month. `change_id` identifies this request in the answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeSalaryLaunchAmountChanged {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub change_id: Uuid,
    pub amount: i64,
}

/// `finance` set the launch's payment and payable to `amount` (or it already had it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryAmountChanged {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub change_id: Uuid,
    pub amount: i64,
}

/// `code`: `title_has_settlements`, `payment_canceled`, `period_closed` or `not_found`; nothing
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledSalaryAmountChangeRefused {
    pub company_id: Uuid,
    pub launch_id: Uuid,
    pub change_id: Uuid,
    pub code: String,
}

/// `staff` tells that a termination took effect: the day after `terminated_on` came (Brasília).
/// `user_id`: the linked account whose access ends; `None` without one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeTerminated {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Option<Uuid>,
    pub terminated_on: NaiveDate,
}

/// `staff` tells that a manager released an employee's account to punch the clock and linked it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeClockReleased {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub user_id: Uuid,
}

impl_event!(
    EmployeeTerminated,
    TimeClockReleased,
    EmployeeSalaryLaunchRequested,
    EmployeeSalaryLaunchWithdrawn,
    ScheduledSalaryRegistered,
    ScheduledSalaryRejected,
    ScheduledSalaryCanceled,
    ScheduledSalaryCancelRefused,
    ScheduledSalarySettled,
    ScheduledSalaryReplacedByManual,
    EmployeeSalaryLaunchAmountChanged,
    ScheduledSalaryAmountChanged,
    ScheduledSalaryAmountChangeRefused
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Caller;
    use crate::events::{EventEnvelope, assert_round_trip};

    #[test]
    fn every_salary_event_round_trips_through_an_envelope() {
        let company_id = Uuid::now_v7();
        let launch_id = Uuid::now_v7();
        assert_round_trip(EmployeeSalaryLaunchRequested {
            company_id,
            launch_id,
            partner_id: Uuid::now_v7(),
            reference_month: "2026-11-01".parse().unwrap(),
            amount: i64::MAX,
            due_on: "2026-11-07".parse().unwrap(),
            category_id: Uuid::now_v7(),
        });
        assert_round_trip(EmployeeSalaryLaunchWithdrawn {
            company_id,
            launch_id,
            reason: "terminated".to_string(),
        });
        assert_round_trip(ScheduledSalaryRegistered {
            company_id,
            launch_id,
            employee_payment_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
        });
        assert_round_trip(ScheduledSalaryRejected {
            company_id,
            launch_id,
            code: "not_found".to_string(),
        });
        assert_round_trip(ScheduledSalaryCanceled {
            company_id,
            launch_id,
        });
        assert_round_trip(ScheduledSalaryCancelRefused {
            company_id,
            launch_id,
            code: "title_has_settlements".to_string(),
        });
        assert_round_trip(ScheduledSalarySettled {
            company_id,
            launch_id,
            employee_payment_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            settled_on: "2026-11-07".parse().unwrap(),
        });
    }

    #[test]
    fn the_terminated_event_has_the_fields_of_the_catalog_with_or_without_an_account() {
        for user_id in [Some(Uuid::now_v7()), None] {
            let event = EmployeeTerminated {
                company_id: Uuid::now_v7(),
                employee_id: Uuid::now_v7(),
                user_id,
                terminated_on: "2026-09-30".parse().unwrap(),
            };
            assert_round_trip(event.clone());
            let envelope = EventEnvelope::new(&Caller::system(None), &event);

            assert_eq!(envelope.event_type, "EmployeeTerminated");
            assert!(!envelope.sensitive);
            assert_eq!(envelope.payload["terminated_on"], "2026-09-30");
            assert_eq!(envelope.payload["user_id"].is_null(), user_id.is_none());
            assert_eq!(envelope.payload.as_object().unwrap().len(), 4);
        }
    }

    #[test]
    fn the_time_clock_release_has_the_fields_of_the_catalog() {
        let event = TimeClockReleased {
            company_id: Uuid::now_v7(),
            employee_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
        };
        assert_round_trip(event.clone());
        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.event_type, "TimeClockReleased");
        assert!(!envelope.sensitive);
        assert_eq!(envelope.payload.as_object().unwrap().len(), 3);
    }

    #[test]
    fn the_amount_change_events_round_trip_with_the_fields_of_the_catalog() {
        let (company_id, launch_id, change_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let asked = EmployeeSalaryLaunchAmountChanged {
            company_id,
            launch_id,
            change_id,
            amount: 380_000,
        };
        let changed = ScheduledSalaryAmountChanged {
            company_id,
            launch_id,
            change_id,
            amount: 380_000,
        };
        let refused = ScheduledSalaryAmountChangeRefused {
            company_id,
            launch_id,
            change_id,
            code: "title_has_settlements".to_string(),
        };
        assert_round_trip(asked.clone());
        assert_round_trip(changed.clone());
        assert_round_trip(refused.clone());

        let caller = Caller::system(None);
        for (envelope, kind) in [
            (
                EventEnvelope::new(&caller, &asked),
                "EmployeeSalaryLaunchAmountChanged",
            ),
            (
                EventEnvelope::new(&caller, &changed),
                "ScheduledSalaryAmountChanged",
            ),
            (
                EventEnvelope::new(&caller, &refused),
                "ScheduledSalaryAmountChangeRefused",
            ),
        ] {
            assert_eq!(envelope.event_type, kind);
            assert!(!envelope.sensitive);
            assert_eq!(envelope.payload.as_object().unwrap().len(), 4);
        }
        assert!(EventEnvelope::new(&caller, &asked).payload["amount"].is_i64());
    }

    #[test]
    fn the_replaced_by_manual_event_has_the_fields_of_the_catalog() {
        let event = ScheduledSalaryReplacedByManual {
            company_id: Uuid::now_v7(),
            launch_id: Uuid::now_v7(),
            employee_payment_id: Uuid::now_v7(),
            manual_payment_id: Uuid::now_v7(),
        };
        assert_round_trip(event.clone());
        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.event_type, "ScheduledSalaryReplacedByManual");
        assert!(!envelope.sensitive);
        assert_eq!(envelope.payload.as_object().unwrap().len(), 4);
    }

    #[test]
    fn the_settled_event_has_the_json_types_of_the_catalog() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &ScheduledSalarySettled {
                company_id: Uuid::now_v7(),
                launch_id: Uuid::now_v7(),
                employee_payment_id: Uuid::now_v7(),
                title_id: Uuid::now_v7(),
                settled_on: "2026-11-07".parse().unwrap(),
            },
        );

        assert_eq!(envelope.event_type, "ScheduledSalarySettled");
        assert!(!envelope.sensitive);
        assert_eq!(envelope.payload["settled_on"], "2026-11-07");
        assert_eq!(envelope.payload.as_object().unwrap().len(), 5);
    }

    #[test]
    fn the_launch_request_has_the_json_types_of_the_catalog() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &EmployeeSalaryLaunchRequested {
                company_id: Uuid::now_v7(),
                launch_id: Uuid::now_v7(),
                partner_id: Uuid::now_v7(),
                reference_month: "2026-11-01".parse().unwrap(),
                amount: 350_000,
                due_on: "2026-11-07".parse().unwrap(),
                category_id: Uuid::now_v7(),
            },
        );

        assert_eq!(envelope.event_type, "EmployeeSalaryLaunchRequested");
        assert!(!envelope.sensitive);
        assert_eq!(envelope.payload["reference_month"], "2026-11-01");
        assert_eq!(envelope.payload["due_on"], "2026-11-07");
        assert!(envelope.payload["amount"].is_i64());
        assert_eq!(envelope.payload.as_object().unwrap().len(), 7);
    }

    #[test]
    fn a_launch_request_requires_every_field() {
        let payload = serde_json::json!({
            "company_id": Uuid::now_v7(),
            "launch_id": Uuid::now_v7(),
            "partner_id": Uuid::now_v7(),
            "reference_month": "2026-11-01",
            "amount": 350_000,
            "due_on": "2026-11-07",
            "category_id": Uuid::now_v7(),
        });
        assert!(serde_json::from_value::<EmployeeSalaryLaunchRequested>(payload.clone()).is_ok());
        for key in payload.as_object().unwrap().keys() {
            let mut without = payload.clone();
            without.as_object_mut().unwrap().remove(key);
            assert!(
                serde_json::from_value::<EmployeeSalaryLaunchRequested>(without).is_err(),
                "{key}"
            );
        }
    }
}
