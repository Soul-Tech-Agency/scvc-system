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
