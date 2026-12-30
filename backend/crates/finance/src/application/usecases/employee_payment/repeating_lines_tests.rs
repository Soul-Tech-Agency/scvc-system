//! FOL F5 with the fakes: what repeats every month on an employee's automatic salary.

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::repeating_lines::{
    GetRepeatingLinesRequest, GetRepeatingLinesUseCase, RepeatingLineRequest,
    SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use super::salary_advances_tests::{launch, pay_part, raise, salary};
use super::scheduled_salary::{
    RegisterScheduledSalaryOutcome, RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};
use super::set_salary_lines::{SalaryLineRequest, SetSalaryLinesRequest, SetSalaryLinesUseCase};
use super::tests::recorded;
use crate::application::usecases::fixtures::{Kit, date, inbox};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;

const WRITER: [&str; 2] = ["employee_payment:create", "employee_payment:read"];

fn fixed(name: &str, kind: &str, amount: i64) -> RepeatingLineRequest {
    RepeatingLineRequest {
        name: name.to_string(),
        kind: kind.to_string(),
        amount: Some(amount),
        rate: None,
        notes: None,
        last_month: None,
    }
}

fn rate(name: &str, rate: &str) -> RepeatingLineRequest {
    RepeatingLineRequest {
        amount: None,
        rate: Some(rate.to_string()),
        ..fixed(name, "deduct", 0)
    }
}

async fn set(
    kit: &Kit,
    granted: &[&str],
    employee_id: Uuid,
    (version, first_month): (i64, &str),
    lines: Vec<RepeatingLineRequest>,
) -> Result<RepeatingSalaryLines, UseCaseError> {
    SetRepeatingLinesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(granted),
            SetRepeatingLinesRequest {
                employee_id,
                version,
                first_month: first_month.to_string(),
                lines,
            },
        )
        .await
        .map(|response| response.data)
}

fn payment_version(kit: &Kit, id: Uuid) -> i64 {
    kit.store
        .state()
        .employee_payments
        .iter()
        .find(|payment| payment.id() == id)
        .unwrap()
        .version()
}

#[tokio::test]
async fn a_later_launch_has_the_lines_and_a_raise_counts_the_rate_again() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let saved = set(
        &kit,
        &WRITER,
        jose,
        (0, "2026-10"),
        vec![rate("Desconto", "7.5"), fixed("Ajuda", "add", 10_000)],
    )
    .await
    .unwrap();
    assert_eq!((saved.version(), saved.periods().len()), (1, 1));

    let (launch_id, id) = launch(&kit, jose).await;
    assert_eq!(salary(&kit, id), (287_500, 300_000, 287_500));

    raise(&kit, launch_id, 400_000).await;
    assert_eq!(salary(&kit, id), (380_000, 400_000, 380_000));
}

#[tokio::test]
async fn a_change_reaches_the_launched_month_and_keeps_what_was_typed_for_it() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    recorded(&kit, jose, "advance", "2026-11", 50_000).await;
    let typed = |version| SetSalaryLinesRequest {
        id,
        version,
        lines: vec![SalaryLineRequest {
            name: "Hora extra".to_string(),
            kind: "add".to_string(),
            amount: 10_000,
            notes: None,
        }],
    };
    let lines = SetSalaryLinesUseCase::new(kit.repositories.clone(), kit.ports.clone());
    lines
        .handle(&kit.member(&WRITER), typed(payment_version(&kit, id)))
        .await
        .unwrap();

    set(
        &kit,
        &WRITER,
        jose,
        (0, "2026-11"),
        vec![fixed("Plano", "deduct", 5_000)],
    )
    .await
    .unwrap();
    assert_eq!(salary(&kit, id), (255_000, 300_000, 255_000));

    lines
        .handle(&kit.member(&WRITER), typed(payment_version(&kit, id)))
        .await
        .unwrap();
    assert_eq!(salary(&kit, id), (255_000, 300_000, 255_000));

    set(&kit, &WRITER, jose, (1, "2026-12"), Vec::new())
        .await
        .unwrap();
    assert_eq!(salary(&kit, id), (255_000, 300_000, 255_000));

    set(&kit, &WRITER, jose, (2, "2026-11"), Vec::new())
        .await
        .unwrap();
    assert_eq!(salary(&kit, id), (260_000, 300_000, 260_000));
}

#[tokio::test]
async fn a_salary_with_a_settlement_never_changes() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    pay_part(&kit, id).await;

    set(
        &kit,
        &WRITER,
        jose,
        (0, "2026-11"),
        vec![rate("Desconto", "10")],
    )
    .await
    .unwrap();

    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
}

#[tokio::test]
async fn a_closed_month_refuses_the_lines_and_keeps_its_salary() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;
    let november = date("2026-11-01");
    kit.store.close_month(kit.company_id, november);
    let plan = || vec![fixed("Plano", "deduct", 5_000)];

    for first_month in ["2026-10", "2026-11"] {
        let refused = set(&kit, &WRITER, jose, (0, first_month), plan()).await;
        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == november
        ));
    }
    let other = kit.employee("Maria");
    let without_salary = set(&kit, &WRITER, other, (0, "2026-11"), plan()).await;
    assert!(matches!(
        without_salary,
        Err(UseCaseError::PeriodClosed { .. })
    ));
    assert!(kit.store.state().repeating_salary_lines.is_empty());

    set(&kit, &WRITER, jose, (0, "2026-12"), plan())
        .await
        .unwrap();
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));

    kit.store.seed(|state| state.month_closes.clear());
    set(&kit, &WRITER, jose, (1, "2026-11"), plan())
        .await
        .unwrap();
    assert_eq!(salary(&kit, id), (295_000, 300_000, 295_000));
}

#[tokio::test]
async fn lines_above_a_launched_salary_are_refused_with_its_month_and_nothing_is_saved() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let (_, id) = launch(&kit, jose).await;

    let refused = set(
        &kit,
        &WRITER,
        jose,
        (0, "2026-11"),
        vec![rate("Desconto", "100")],
    )
    .await;

    let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(code, "salary_deductions_exceed");
    assert!(message.starts_with("Em 11/2026: "), "{message}");
    assert_eq!(salary(&kit, id), (300_000, 300_000, 300_000));
    assert!(kit.store.state().repeating_salary_lines.is_empty());
}

#[tokio::test]
async fn a_launch_the_lines_would_empty_is_refused_and_goes_through_once_they_fit() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    set(
        &kit,
        &WRITER,
        jose,
        (0, "2026-11"),
        vec![fixed("Empréstimo", "deduct", 300_000)],
    )
    .await
    .unwrap();

    let refused = RegisterScheduledSalaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            RegisterScheduledSalaryRequest {
                launch_id: Uuid::now_v7(),
                partner_id: jose,
                reference_month: date("2026-11-01"),
                amount: 300_000,
                due_on: date("2026-12-05"),
                category_id: kit.category("Salários").id(),
                inbox: inbox("finance.EmployeeSalaryLaunchRequested"),
            },
        )
        .await
        .unwrap();

    let RegisterScheduledSalaryOutcome::Rejected { code } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(code, "salary_deductions_exceed");
    assert!(kit.store.state().employee_payments.is_empty());
    assert!(kit.store.live_titles().is_empty());

    set(
        &kit,
        &WRITER,
        jose,
        (1, "2026-11"),
        vec![fixed("Empréstimo", "deduct", 299_999)],
    )
    .await
    .unwrap();
    let (_, id) = launch(&kit, jose).await;
    assert_eq!(salary(&kit, id), (1, 300_000, 1));
}

#[tokio::test]
async fn lines_typed_over_an_older_version_are_refused() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let line = || vec![fixed("Plano", "deduct", 5_000)];
    set(&kit, &WRITER, jose, (0, "2026-11"), line())
        .await
        .unwrap();

    let refused = set(&kit, &WRITER, jose, (0, "2026-12"), Vec::new()).await;

    assert!(matches!(refused, Err(UseCaseError::Repository(_))));
}

#[tokio::test]
async fn a_line_has_an_amount_or_a_rate() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let both = RepeatingLineRequest {
        amount: Some(1),
        ..rate("Desconto", "1")
    };
    let none = RepeatingLineRequest {
        amount: None,
        ..fixed("Desconto", "deduct", 0)
    };
    for wrong in [both, none] {
        assert!(matches!(
            set(&kit, &WRITER, jose, (0, "2026-11"), vec![wrong]).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "amount",
                ..
            }))
        ));
    }
}

#[tokio::test]
async fn needs_both_permissions_and_an_employee_of_the_company() {
    let kit = Kit::new();
    let jose = kit.employee("José");
    let get = |granted: &'static [&'static str]| {
        let kit = &kit;
        async move {
            GetRepeatingLinesUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(granted),
                    GetRepeatingLinesRequest { employee_id: jose },
                )
                .await
        }
    };

    assert!(matches!(
        get(&["employee_payment:create"]).await,
        Err(UseCaseError::Forbidden("employee_payment:read"))
    ));
    assert_eq!(
        get(&["employee_payment:read"])
            .await
            .unwrap()
            .data
            .version(),
        0
    );
    for (granted, missing) in [
        ("employee_payment:create", "employee_payment:read"),
        ("employee_payment:read", "employee_payment:create"),
    ] {
        let refused = set(&kit, &[granted], jose, (0, "2026-11"), Vec::new()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden(code)) if code == missing));
    }
    assert!(matches!(
        set(&Kit::new(), &WRITER, jose, (0, "2026-11"), Vec::new()).await,
        Err(UseCaseError::NotFound("partner"))
    ));
}
