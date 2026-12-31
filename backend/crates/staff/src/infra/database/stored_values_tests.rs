use sqlx::PgPool;

use super::testing::migrate;
use crate::enterprise::entities::salary_launch::SalaryLaunchStatus;
use crate::enterprise::value_objects::absence_kind::AbsenceKind;
use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;
use crate::enterprise::value_objects::salary::SalaryDueRule;

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column(
            "staff.absences.kind",
            variants!(AbsenceKind: Vacation, DayOff, JustifiedAbsence, Absence)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.employee_salaries.due_rule",
            variants!(SalaryDueRule: FifthBusinessDay, FixedDay(1)).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.employees.kind",
            variants!(EmploymentKind: Registered, DayLaborer, Contractor)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.salary_launches.status",
            variants!(SalaryLaunchStatus: Requested, Launched, Rejected, Withdrawing, Withdrawn, Kept).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.time_punch_adjustments.kind",
            variants!(AdjustmentKind: Add, Change, Disregard).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.time_punches.chosen_role",
            variants!(PunchRole: Entrada, Saida).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.time_punches.origin",
            variants!(PunchOrigin: Employee, Manager).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "staff.write_idempotency.caller_kind",
            ["user", "integration"],
        )
        .await;
    stored.assert();
}
