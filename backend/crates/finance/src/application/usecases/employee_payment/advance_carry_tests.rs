//! #183 with the fakes: an advance bigger than its month's salary goes on to the next ones.

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::cancel::{CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase};
use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
use super::repeating_lines::{
    RepeatingLineRequest, SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use super::salary_advances_tests::{cancel, deduct, pay, payment, raise, salary};
use super::scheduled_salary::{
    CancelScheduledSalaryRequest, CancelScheduledSalaryUseCase, ChangeScheduledSalaryAmountOutcome,
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use super::set_salary_lines::{SalaryLineRequest, SetSalaryLinesRequest, SetSalaryLinesUseCase};
use super::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date, inbox};

const WRITER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

#[derive(Clone, Copy)]
pub(super) struct Launch {
    id: Uuid,
    pub(super) salary: Uuid,
}

async fn launch(kit: &Kit, employee: Uuid, month: &str, due_on: &str) -> Launch {
    let id = Uuid::now_v7();
    let outcome = RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id: id,
                partner_id: employee,
                reference_month: date(month),
                amount: 300_000,
                due_on: date(due_on),
                category_id: kit.category("Salários").id(),
                inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
            },
        )
        .await
        .unwrap();
    let RegisterScheduledSalaryOutcome::Registered {
        employee_payment_id,
        ..
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    Launch {
        id,
        salary: employee_payment_id,
    }
}

async fn november(kit: &Kit, employee: Uuid) -> Launch {
    launch(kit, employee, "2026-11-01", "2026-12-05").await
}

pub(super) async fn december(kit: &Kit, employee: Uuid) -> Launch {
    launch(kit, employee, "2026-12-01", "2027-01-05").await
}

pub(super) async fn january(kit: &Kit, employee: Uuid) -> Launch {
    launch(kit, employee, "2027-01-01", "2027-02-05").await
}

async fn february(kit: &Kit, employee: Uuid) -> Launch {
    launch(kit, employee, "2027-02-01", "2027-03-05").await
}

pub(super) async fn vale(kit: &Kit, employee: Uuid, month: &str, amount: i64) -> Uuid {
    RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .carrying_advances()
        .handle(
            &kit.owner(),
            RegisterEmployeePaymentRequest {
                retry: None,
                employee_id: employee,
                kind: Some("advance".to_string()),
                reference_month: Some(month.to_string()),
                amount,
                days: None,
                category_id: kit.category("Salários").id(),
                notes: None,
                due_on: Some(date("2026-12-10")),
                paid_from: None,
            },
        )
        .await
        .unwrap()
        .data
        .id()
}

/// What the bill of the salary pays, the same as the payment.
fn paid(kit: &Kit, launch: Launch) -> i64 {
    let (amount, _, title) = salary(kit, launch.salary);
    assert_eq!(amount, title);
    amount
}

fn took(kit: &Kit, advance: Uuid, launch: Launch) -> i64 {
    payment(kit, advance)
        .takes()
        .filter(|take| take.salary_id == launch.salary)
        .map(|take| take.amount)
        .sum()
}

fn taken(kit: &Kit, advance: Uuid) -> i64 {
    payment(kit, advance).takes().map(|take| take.amount).sum()
}

async fn discount(kit: &Kit, launch: Launch, amount: i64) -> Result<(), UseCaseError> {
    SetSalaryLinesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&WRITER),
            SetSalaryLinesRequest {
                id: launch.salary,
                version: payment(kit, launch.salary).version(),
                lines: vec![SalaryLineRequest {
                    name: "INSS".to_string(),
                    kind: "deduct".to_string(),
                    amount,
                    notes: None,
                }],
            },
        )
        .await
        .map(|_| ())
}

async fn withdraw(kit: &Kit, launch: Launch) {
    CancelScheduledSalaryUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            CancelScheduledSalaryRequest {
                launch_id: launch.id,
                inbox: inbox("finance.EmployeeSalaryLaunchWithdrawn"),
            },
        )
        .await
        .unwrap();
}

pub(super) struct Case {
    pub(super) kit: Kit,
    pub(super) jose: Uuid,
    pub(super) december: Launch,
    pub(super) january: Launch,
    pub(super) vale: Uuid,
}

impl Case {
    /// Case a of the spec's table: two salaries of R$ 3.000,00 and an advance of R$ 3.800,00.
    pub(super) async fn new() -> Self {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let december = december(&kit, jose).await;
        let vale = vale(&kit, jose, "2026-12", 380_000).await;
        let january = january(&kit, jose).await;
        Self {
            kit,
            jose,
            december,
            january,
            vale,
        }
    }

    fn paid(&self) -> (i64, i64) {
        (
            paid(&self.kit, self.december),
            paid(&self.kit, self.january),
        )
    }

    fn took(&self) -> (i64, i64) {
        (
            took(&self.kit, self.vale, self.december),
            took(&self.kit, self.vale, self.january),
        )
    }
}

#[tokio::test]
async fn the_next_salary_is_launched_without_what_was_left() {
    let case = Case::new().await;

    assert_eq!(case.took(), (299_999, 80_001));
    assert_eq!(case.paid(), (1, 219_999));
    let action = case
        .kit
        .store
        .actions()
        .into_iter()
        .rfind(|action| action.entity_id == case.january.salary)
        .unwrap();
    assert_eq!(action.after.unwrap()["amount"], 219_999);
}

#[tokio::test]
async fn an_advance_comes_off_the_salaries_launched_already_and_each_says_why() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (december, january) = (december(&kit, jose).await, january(&kit, jose).await);

    let vale = vale(&kit, jose, "2026-12", 380_000).await;

    assert_eq!((paid(&kit, december), paid(&kit, january)), (1, 219_999));
    for launch in [december, january] {
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| {
                action.action == "finance.employee_payment.salary_amount_change"
                    && action.entity_id == launch.salary
            })
            .unwrap();
        assert_eq!(
            action.after.unwrap()["advance_ids"],
            serde_json::json!([vale])
        );
        assert_eq!(action.personal_fields, ["/amount", "/gross_amount"]);
    }
}

#[tokio::test]
async fn the_advances_come_off_in_the_order_of_their_months() {
    let case = Case::new().await;
    vale(&case.kit, case.jose, "2027-01", 50_000).await;

    assert_eq!(case.took(), (299_999, 80_001));
    assert_eq!(case.paid(), (1, 169_999));
}

#[tokio::test]
async fn an_advance_goes_on_for_as_many_months_as_it_needs() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let vale = vale(&kit, jose, "2026-12", 700_000).await;
    let january = january(&kit, jose).await;
    let february = february(&kit, jose).await;

    assert_eq!(
        [december, january, february].map(|launch| paid(&kit, launch)),
        [1, 1, 199_998]
    );
    assert_eq!(taken(&kit, vale), 700_000);
}

#[tokio::test]
async fn a_raise_counts_the_parts_again() {
    let case = Case::new().await;

    raise(&case.kit, case.january.id, 350_000).await;
    assert_eq!(case.paid(), (1, 269_999));
    raise(&case.kit, case.december.id, 350_000).await;
    assert_eq!(case.paid(), (1, 319_999));
    assert_eq!(case.took(), (349_999, 30_001));
}

#[tokio::test]
async fn a_paid_salary_keeps_what_it_took() {
    let case = Case::new().await;
    pay(&case.kit, case.january.salary, 219_999).await;

    assert_eq!(
        raise(&case.kit, case.december.id, 350_000).await,
        ChangeScheduledSalaryAmountOutcome::Changed
    );

    assert_eq!(case.paid(), (50_001, 219_999));
    assert_eq!(case.took(), (299_999, 80_001));
}

#[tokio::test]
async fn a_discount_is_refused_only_when_the_lines_alone_pass_the_salary() {
    let case = Case::new().await;

    discount(&case.kit, case.december, 25_000).await.unwrap();
    assert_eq!(case.paid(), (1, 194_999));
    assert_eq!(case.took(), (274_999, 105_001));

    discount(&case.kit, case.december, 299_999).await.unwrap();
    assert_eq!(case.took(), (0, 299_999));
    assert!(matches!(
        discount(&case.kit, case.december, 300_000).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "salary_deductions_exceed",
            ..
        }))
    ));
}

#[tokio::test]
async fn a_canceled_advance_gives_back_to_every_unpaid_salary() {
    let case = Case::new().await;
    cancel(&case.kit, case.vale).await;
    assert_eq!(case.paid(), (300_000, 300_000));
    assert_eq!(case.took(), (0, 0));

    let case = Case::new().await;
    pay(&case.kit, case.december.salary, 1).await;
    cancel(&case.kit, case.vale).await;
    assert_eq!(case.paid(), (1, 300_000));
    assert_eq!(case.took(), (299_999, 0));
}

#[tokio::test]
async fn an_advance_after_the_payment_comes_off_the_next_salary() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    pay(&kit, december.salary, 1_000).await;

    let vale = vale(&kit, jose, "2026-12", 50_000).await;
    let january = january(&kit, jose).await;

    assert_eq!(
        (paid(&kit, december), paid(&kit, january)),
        (300_000, 250_000)
    );
    assert_eq!(took(&kit, vale, january), 50_000);
}

#[tokio::test]
async fn a_closed_month_keeps_what_it_took_and_the_rest_goes_on() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let vale = vale(&kit, jose, "2026-12", 380_000).await;
    kit.store.close_month(kit.company_id, date("2026-12-01"));
    let before = payment(&kit, december.salary);

    let january = january(&kit, jose).await;

    assert_eq!(payment(&kit, december.salary), before);
    assert_eq!((paid(&kit, december), paid(&kit, january)), (1, 219_999));
    assert_eq!(took(&kit, vale, december), 299_999);
}

#[tokio::test]
async fn an_advance_taken_by_an_unpaid_salary_of_a_closed_month_is_not_canceled() {
    let case = Case::new().await;
    case.kit
        .store
        .close_month(case.kit.company_id, date("2027-01-01"));

    let refused = CancelEmployeePaymentUseCase::new(case.kit.repositories.clone())
        .handle(
            &case.kit.owner(),
            CancelEmployeePaymentRequest { id: case.vale },
        )
        .await
        .map(|_| ());

    assert!(
        matches!(refused, Err(UseCaseError::PeriodClosed { .. })),
        "{refused:?}"
    );
    assert_eq!(case.paid(), (1, 219_999));
    assert!(!payment(&case.kit, case.vale).is_canceled());
}

#[tokio::test]
async fn an_earlier_month_launched_later_takes_first_and_never_one_before_the_advance() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let november = november(&kit, jose).await;
    let vale = vale(&kit, jose, "2026-12", 380_000).await;
    let february = february(&kit, jose).await;
    assert_eq!(took(&kit, vale, february), 299_999);

    let december = december(&kit, jose).await;

    assert_eq!(
        [november, december, february].map(|launch| paid(&kit, launch)),
        [300_000, 1, 219_999]
    );
}

#[tokio::test]
async fn what_a_canceled_salary_had_taken_waits_for_the_next_one() {
    let case = Case::new().await;

    withdraw(&case.kit, case.january).await;
    assert_eq!(taken(&case.kit, case.vale), 299_999);
    let february = february(&case.kit, case.jose).await;

    assert_eq!(paid(&case.kit, february), 219_999);
}

#[tokio::test]
async fn a_salary_typed_by_hand_stops_the_advance_until_it_is_canceled() {
    let case = Case::new().await;
    let manual = recorded(&case.kit, case.jose, "salary", "2027-01", 300_000).await;
    let february = february(&case.kit, case.jose).await;
    assert_eq!(paid(&case.kit, february), 300_000);
    assert_eq!(taken(&case.kit, case.vale), 299_999);

    raise(&case.kit, case.december.id, 350_000).await;
    assert_eq!(paid(&case.kit, case.december), 50_001);

    let later = vale(&case.kit, case.jose, "2027-01", 20_000).await;
    assert_eq!(took(&case.kit, later, february), 20_000);

    cancel(&case.kit, manual.id()).await;
    assert_eq!(paid(&case.kit, case.december), 1);
    assert_eq!(paid(&case.kit, february), 300_000 - 30_001 - 20_000);
}

async fn repeat(kit: &Kit, employee_id: Uuid, amount: i64) -> Result<(), UseCaseError> {
    SetRepeatingLinesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&WRITER),
            SetRepeatingLinesRequest {
                employee_id,
                version: 0,
                first_month: "2026-12".to_string(),
                lines: vec![RepeatingLineRequest {
                    name: "INSS".to_string(),
                    kind: "deduct".to_string(),
                    amount: Some(amount),
                    rate: None,
                    notes: None,
                    last_month: None,
                }],
            },
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn a_salary_due_in_a_closed_month_is_never_written_without_what_it_took() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let vale = vale(&kit, jose, "2026-12", 380_000).await;
    kit.store.close_month(kit.company_id, date("2027-01-01"));

    assert_eq!(
        raise(&kit, december.id, 350_000).await,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "period_closed".to_string()
        }
    );
    let action = kit.store.actions().pop().unwrap();
    assert_eq!(
        action.after.unwrap()["closed_months"],
        serde_json::json!(["2027-01"])
    );
    for refused in [
        repeat(&kit, jose, 25_000).await,
        discount(&kit, december, 25_000).await,
    ] {
        assert!(
            matches!(refused, Err(UseCaseError::PeriodClosed { .. })),
            "{refused:?}"
        );
    }

    assert_eq!(paid(&kit, december), 1);
    assert_eq!(took(&kit, vale, december), 299_999);
}

#[tokio::test]
async fn a_stopped_advance_keeps_what_it_took_and_the_line_that_does_not_fit_is_refused() {
    let case = Case::new().await;
    recorded(&case.kit, case.jose, "salary", "2027-01", 300_000).await;
    raise(&case.kit, case.december.id, 310_000).await;
    assert_eq!(paid(&case.kit, case.december), 10_001);

    for refused in [
        discount(&case.kit, case.december, 25_000).await,
        repeat(&case.kit, case.jose, 25_000).await,
    ] {
        let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(code, "salary_deductions_exceed");
        assert_eq!(
            message,
            "O salário de 12/2026 já tem vale que não passa para outro mês. Os descontos passam em R$ 150,00 do que cabe: além do vale, cabem até R$ 100,00."
        );
    }
    assert_eq!(
        raise(&case.kit, case.december.id, 299_999).await,
        ChangeScheduledSalaryAmountOutcome::Refused {
            code: "salary_deductions_exceed".to_string()
        }
    );
    assert_eq!(paid(&case.kit, case.december), 10_001);

    discount(&case.kit, case.december, 10_000).await.unwrap();
    assert_eq!(paid(&case.kit, case.december), 1);
    assert_eq!(taken(&case.kit, case.vale), 299_999);
}

#[tokio::test]
async fn with_the_switch_off_an_advance_stays_in_its_month() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let advance = recorded(&kit, jose, "advance", "2026-12", 380_000).await;
    let january = january(&kit, jose).await;

    assert!(!payment(&kit, advance.id()).goes_on());
    assert_eq!(taken(&kit, advance.id()), 299_999);
    assert_eq!((paid(&kit, december), paid(&kit, january)), (1, 300_000));
}

#[tokio::test]
async fn an_advance_from_before_the_switch_comes_off_first_and_never_goes_on() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    let old = recorded(&kit, jose, "advance", "2026-12", 100_000).await;
    let vale = vale(&kit, jose, "2026-12", 250_000).await;
    let january = january(&kit, jose).await;

    assert_eq!(taken(&kit, old.id()), 100_000);
    assert_eq!(took(&kit, vale, december), 199_999);
    assert_eq!((paid(&kit, december), paid(&kit, january)), (1, 249_999));
}

#[tokio::test]
async fn an_advance_before_the_first_automatic_salary_never_goes_on() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let vale = vale(&kit, jose, "2026-11", 50_000).await;

    let december = december(&kit, jose).await;

    assert_eq!(paid(&kit, december), 300_000);
    assert_eq!(taken(&kit, vale), 0);
}

#[tokio::test]
async fn discounting_again_changes_nothing() {
    let case = Case::new().await;

    for launch in [case.december, case.january] {
        assert!(matches!(
            deduct(&case.kit, &WRITER, launch.salary).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "no_advance_to_deduct",
                ..
            }))
        ));
    }
    assert_eq!(case.paid(), (1, 219_999));
}

#[tokio::test]
async fn a_month_that_changed_meanwhile_is_counted_again_once() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let december = december(&kit, jose).await;
    kit.store.seed(|state| state.salary_month_conflicts = 1);

    let vale = vale(&kit, jose, "2026-12", 380_000).await;

    assert_eq!(took(&kit, vale, december), 299_999);
    assert_eq!(paid(&kit, december), 1);
}
