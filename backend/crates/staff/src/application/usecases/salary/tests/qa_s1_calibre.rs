//! Independent QA (Calibre) of #74 S1 on a506cf70: the guard through the update path (CR L2),
//! beyond the first-set check of AC-26.

use super::*;
use crate::application::usecases::employee::SalaryPorts;

fn update_with_paid(kit: &Kit, day: &str, reference: &str) -> UpdateEmployeeUseCase {
    UpdateEmployeeUseCase::new(
        kit.world.store.clone(),
        kit.world.store.clone(),
        Arc::new(kit.world.partners()),
        Arc::new(kit.world.memberships()),
        SalaryPorts {
            ledger: kit.world.store.clone(),
            finance: Arc::new(kit.world.finance().salary_paid(
                kit.world.company_id,
                kit.world.maria.partner_id(),
                date(reference),
            )),
            clock: clock(day),
        },
    )
}

fn maria_due_months(kit: &Kit) -> Vec<String> {
    kit.world
        .store
        .launches()
        .into_iter()
        .filter(|launch| launch.employee_id() == kit.world.maria.id())
        .map(|launch| launch.due_month().label())
        .collect()
}

/// CR L2: the first salary set on an existing employee; the manual Salário is of the reference
/// of C + 1 (11/2026), which the first-set check (reference of C, 10/2026) never looks at.
#[tokio::test]
async fn qa_the_first_salary_on_update_skips_a_month_paid_by_hand_beyond_the_first() {
    let kit = Kit::new();

    let launched = update_with_paid(&kit, "2026-11-04", "2026-11-01")
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary: Some(Some(180_000)),
                salary_category_id: Some(Some(kit.world.salary_category)),
                ..UpdateEmployeeRequest::new(kit.world.maria.id())
            },
        )
        .await
        .unwrap()
        .launched;

    let months: Vec<String> = launched
        .iter()
        .map(|launch| launch.due_month().label())
        .collect();
    assert_eq!(months, ["2026-11"], "December pays November, paid by hand");
    assert_eq!(maria_due_months(&kit), ["2026-11"], "no row for December");
    assert_eq!(kit.count("EmployeeSalaryLaunchRequested"), 1);
}

/// CR L2: a salary change on an employee who already has terms, with the month the next run
/// would add (C + 1 after a month turn) paid by hand: the update launches nothing for it.
#[tokio::test]
async fn qa_a_salary_change_after_the_month_turn_skips_the_month_paid_by_hand() {
    let kit = Kit::new();
    update_with_paid(&kit, "2026-11-04", "2026-01-01")
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary: Some(Some(180_000)),
                salary_category_id: Some(Some(kit.world.salary_category)),
                ..UpdateEmployeeRequest::new(kit.world.maria.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(maria_due_months(&kit), ["2026-11", "2026-12"]);
    let version = kit
        .world
        .store
        .employee(kit.world.maria.id())
        .unwrap()
        .version();

    update_with_paid(&kit, "2027-01-02", "2026-12-01")
        .handle(
            &kit.actor(),
            UpdateEmployeeRequest {
                salary: Some(Some(190_000)),
                version: Some(version),
                ..UpdateEmployeeRequest::new(kit.world.maria.id())
            },
        )
        .await
        .unwrap();

    assert_eq!(
        maria_due_months(&kit),
        ["2026-11", "2026-12", "2027-02"],
        "January pays December, paid by hand: not launched by the update; February is"
    );
}
