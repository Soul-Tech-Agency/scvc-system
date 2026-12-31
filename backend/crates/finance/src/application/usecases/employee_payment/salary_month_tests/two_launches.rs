//! Two records of a person never have two automatic salaries of one month.

use super::*;

#[tokio::test]
async fn a_launch_is_refused_while_another_open_automatic_salary_of_its_month_is_registered() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let old = launched(&kit, jose, "2026-10-01").await;
    let payments = kit.store.state().employee_payments.len();

    let refused = launch(&kit, jose, "2026-10-01").await.unwrap();

    assert_eq!(
        refused,
        RegisterScheduledSalaryOutcome::Rejected {
            code: "other_record_salary".to_string()
        }
    );
    assert_eq!(kit.store.state().employee_payments.len(), payments);
    assert!(title_live(&kit, old.title_id));
    launched(&kit, jose, "2026-11-01").await;
    launched(&kit, kit.employee("Maria"), "2026-10-01").await;
}

#[tokio::test]
async fn a_launch_enters_after_the_other_automatic_salary_is_canceled() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let old = launched(&kit, jose, "2026-10-01").await;
    kit.store
        .state()
        .employee_payments
        .iter_mut()
        .find(|payment| payment.id() == old.payment_id)
        .unwrap()
        .cancel()
        .unwrap();

    launched(&kit, jose, "2026-10-01").await;
}

#[tokio::test]
async fn a_closed_month_never_launches_and_answers_period_closed_before_any_other_salary() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let rejected = |code: &str| RegisterScheduledSalaryOutcome::Rejected {
        code: code.to_string(),
    };

    kit.store.close_month(kit.company_id, date("2026-10-01"));
    assert_eq!(
        launch(&kit, jose, "2026-10-01").await.unwrap(),
        rejected("period_closed")
    );
    assert!(kit.store.state().employee_payments.is_empty());

    kit.store.seed(|state| state.month_closes.clear());
    launched(&kit, jose, "2026-10-01").await;
    kit.store.close_month(kit.company_id, date("2026-10-01"));
    assert_eq!(
        launch(&kit, jose, "2026-10-01").await.unwrap(),
        rejected("period_closed")
    );

    kit.store.seed(|state| state.month_closes.clear());
    assert_eq!(
        launch(&kit, jose, "2026-10-01").await.unwrap(),
        rejected("other_record_salary")
    );
    assert_eq!(kit.store.state().employee_payments.len(), 1);
}
