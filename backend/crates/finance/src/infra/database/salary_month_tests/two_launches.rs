//! Two records of a person never have two automatic salaries of one month, on PostgreSQL.

use super::*;

fn refused() -> RegisterScheduledSalaryOutcome {
    RegisterScheduledSalaryOutcome::Rejected {
        code: "other_record_salary".to_string(),
    }
}

#[sqlx::test(migrations = false)]
async fn a_launch_enters_only_after_the_other_open_automatic_salary_is_canceled(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (payment_id, _) = pg.launched().await;

    assert_eq!(pg.launch().await.unwrap(), refused());
    assert_eq!(pg.unsettled_registered().await.len(), 1);

    CancelEmployeePaymentUseCase::new(pg.repositories.clone())
        .handle(&pg.owner, CancelEmployeePaymentRequest { id: payment_id })
        .await
        .unwrap();
    pg.launched().await;
    assert_eq!(pg.unsettled_registered().await.len(), 1);
}

/// Both decide on an empty month before either holds the lock: the second decides again.
#[sqlx::test(migrations = false)]
async fn two_launches_at_once_register_only_one(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let held = pg.hold().await;
    let mut racers = Vec::new();
    for waiting in 1..=2 {
        let racer = pg.clone();
        racers.push(tokio::spawn(async move { racer.launch().await }));
        pg.wait_for_waiters(waiting).await;
    }
    held.commit().await.unwrap();

    let mut refusals = 0;
    for racer in racers {
        if finish(racer).await.unwrap() == refused() {
            refusals += 1;
        }
    }

    assert_eq!(refusals, 1);
    assert_eq!(pg.unsettled_registered().await.len(), 1);
}
