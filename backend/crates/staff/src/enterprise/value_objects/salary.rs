use chrono::{DateTime, Datelike, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::calendar::{BusinessWeek, national_holidays, nth_business_day};
use uuid::Uuid;

use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_history::SalaryHistory;

/// The permission that reads the salary's audit records (Decision 11): `finance`'s.
/// `application/usecases/salary/access.rs` checks it; this is only the audit's label.
pub const SALARY_READ_PERMISSION: &str = "employee_payment:read";

/// R$ 100 bilhões, in cents: the platform's bound for one amount.
pub const MAX_SALARY: i64 = 10_000_000_000_000;
pub const SALARY_REQUIRED: &str = "Informe o salário.";
pub const SALARY_POSITIVE: &str = "Informe um valor maior que zero.";
pub const SALARY_TOO_HIGH: &str = "Informe um valor de até R$ 100.000.000.000,00.";
pub const DAY_LABORER_MESSAGE: &str = "Diarista é pago por dia trabalhado.";
pub const PAY_DAY_MESSAGE: &str = "Escolha o dia do pagamento, de 1 a 28.";
pub const REGISTERED_PAY_DAY_MESSAGE: &str = "O Registrado recebe no 5º dia útil do mês.";
pub const CATEGORY_REQUIRED: &str = "Escolha a categoria.";
pub const STOP_MESSAGE: &str =
    "Para não lançar mais, use Parar de lançar na página do funcionário.";
pub const TERMINATED_MESSAGE: &str = "Funcionário desligado: nenhum mês novo é lançado.";
const OUT_OF_CALENDAR: &str = "Data fora do calendário.";
/// The salary's business day: Monday to Saturday, without national holidays (Q4).
const SALARY_WEEK: BusinessWeek = BusinessWeek::MondayToSaturday;
const SALARY_BUSINESS_DAY: u32 = 5;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

/// The month the payable is the salary of, for the due month `M` the schedule launches.
///
/// The single place of the rule (ADR 0015, Erratum 1, E1-M3). User answer to U-2
/// (2026-11-05): the month worked, the month before the due month (the salary due on
/// 07/11/2026 is October's), as finance's manual rule and the CLT.
pub fn reference_month_for(due_month: Month) -> Month {
    due_month.previous()
}

/// The last due month of an employee terminated on `terminated_on`: the month after the
/// termination month, which pays it (U-2). Later months are withdrawn (Q-E2).
///
/// Rule derived by Maestro from the U-2 answer (2026-11-05); the PO confirms.
pub fn last_due_month(terminated_on: NaiveDate) -> Month {
    Month::of(terminated_on).next()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalaryDueRule {
    /// Registrado (CLT): the 5th business day of the month.
    FifthBusinessDay,
    /// PJ: a fixed day of the month, 1 to 28, kept as is on Sundays and holidays (Q-E1).
    FixedDay(u8),
}

impl SalaryDueRule {
    pub fn restore(rule: &str, pay_day: Option<i16>) -> Result<Self, DomainError> {
        match (rule, pay_day) {
            ("fifth_business_day", None) => Ok(Self::FifthBusinessDay),
            ("fixed_day", Some(day)) => fixed_day(i64::from(day)),
            _ => Err(invalid("pay_day", PAY_DAY_MESSAGE)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FifthBusinessDay => "fifth_business_day",
            Self::FixedDay(_) => "fixed_day",
        }
    }

    pub fn pay_day(self) -> Option<u8> {
        match self {
            Self::FifthBusinessDay => None,
            Self::FixedDay(day) => Some(day),
        }
    }

    pub fn due_on(self, month: Month) -> Result<NaiveDate, DomainError> {
        let first = month.first_day();
        let due_on = match self {
            Self::FifthBusinessDay => national_holidays(first.year()).and_then(|holidays| {
                nth_business_day(
                    first.year(),
                    first.month(),
                    SALARY_BUSINESS_DAY,
                    SALARY_WEEK,
                    &holidays,
                )
            }),
            Self::FixedDay(day) => first.with_day(u32::from(day)),
        };
        due_on.ok_or_else(|| invalid("admitted_on", OUT_OF_CALENDAR))
    }
}

fn fixed_day(day: i64) -> Result<SalaryDueRule, DomainError> {
    u8::try_from(day)
        .ok()
        .filter(|day| (1..=28).contains(day))
        .map(SalaryDueRule::FixedDay)
        .ok_or_else(|| invalid("pay_day", PAY_DAY_MESSAGE))
}

fn checked_amount(amount: i64) -> Result<i64, DomainError> {
    if amount <= 0 {
        Err(invalid("salary", SALARY_POSITIVE))
    } else if amount > MAX_SALARY {
        Err(invalid("salary", SALARY_TOO_HIGH))
    } else {
        Ok(amount)
    }
}

/// The amount of one month edited by hand, in the limits of the salary.
pub fn edited_amount(amount: Option<i64>) -> Result<i64, DomainError> {
    let refuse = |message| invalid("amount", message);
    match amount {
        None => Err(refuse("Informe o valor.")),
        Some(amount) if amount <= 0 => Err(refuse("Informe um valor maior que zero.")),
        Some(amount) if amount > MAX_SALARY => Err(refuse(SALARY_TOO_HIGH)),
        Some(amount) => Ok(amount),
    }
}

/// A field of a request: `None` absent, `Some(None)` sent as `null`.
pub type Field<T> = Option<Option<T>>;

/// The salary fields of a register or an update.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SalaryChange {
    pub amount: Field<i64>,
    pub pay_day: Field<i64>,
    pub category_id: Field<Uuid>,
}

impl SalaryChange {
    pub fn is_empty(&self) -> bool {
        self.amount.is_none() && self.pay_day.is_none() && self.category_id.is_none()
    }
}

/// The fixed salary of a Registrado or a PJ (ADR 0015, Decision 1): amount in cents,
/// the due rule, the finance category of the payables, and the first month the
/// schedule may launch (the month the salary was first set; no backfill).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SalaryTerms {
    amount: i64,
    due_rule: SalaryDueRule,
    category_id: Uuid,
    starts_month: Month,
    informed_paid_month: Option<Month>,
}

pub struct SalaryTermsRecord {
    pub amount: i64,
    pub due_rule: String,
    pub pay_day: Option<i16>,
    pub category_id: Uuid,
    pub starts_month: NaiveDate,
    pub informed_paid_month: Option<NaiveDate>,
}

impl SalaryTerms {
    pub fn restore(record: SalaryTermsRecord) -> Result<Self, DomainError> {
        Ok(Self {
            amount: checked_amount(record.amount)?,
            due_rule: SalaryDueRule::restore(&record.due_rule, record.pay_day)?,
            category_id: record.category_id,
            starts_month: Month::restore(record.starts_month)?,
            informed_paid_month: record.informed_paid_month.map(Month::restore).transpose()?,
        })
    }

    /// The terms after `change`, for an employee of `kind` whose terms are `current`.
    ///
    /// A Diarista refuses every salary field. Without current terms, `amount` and the
    /// category (and the pay day of a PJ) are required once any field is sent, or always
    /// when `required` (register of a Registrado or PJ, AC-18). With terms, `null`
    /// refuses: only termination stops the launches (Q-D4).
    pub fn apply(
        kind: EmploymentKind,
        current: Option<&Self>,
        change: &SalaryChange,
        required: bool,
        starts_month: Month,
    ) -> Result<Option<Self>, DomainError> {
        if !kind.has_fixed_salary() {
            if change.amount.is_some() {
                return Err(invalid("salary", DAY_LABORER_MESSAGE));
            }
            if change.pay_day.is_some() {
                return Err(invalid("pay_day", DAY_LABORER_MESSAGE));
            }
            if change.category_id.is_some() {
                return Err(invalid("salary_category_id", DAY_LABORER_MESSAGE));
            }
            return Ok(None);
        }
        if change.is_empty() && !(required && current.is_none()) {
            return Ok(current.copied());
        }
        let amount = match change.amount {
            Some(Some(amount)) => checked_amount(amount)?,
            Some(None) if current.is_some() => return Err(invalid("salary", STOP_MESSAGE)),
            _ => current
                .map(|terms| terms.amount)
                .ok_or_else(|| invalid("salary", SALARY_REQUIRED))?,
        };
        let due_rule = match kind {
            EmploymentKind::Contractor => match change.pay_day {
                Some(Some(day)) => fixed_day(day)?,
                Some(None) => return Err(invalid("pay_day", PAY_DAY_MESSAGE)),
                None => current
                    .map(|terms| terms.due_rule)
                    .filter(|rule| matches!(rule, SalaryDueRule::FixedDay(_)))
                    .ok_or_else(|| invalid("pay_day", PAY_DAY_MESSAGE))?,
            },
            _ => {
                if matches!(change.pay_day, Some(Some(_))) {
                    return Err(invalid("pay_day", REGISTERED_PAY_DAY_MESSAGE));
                }
                SalaryDueRule::FifthBusinessDay
            }
        };
        let category_id = match change.category_id {
            Some(Some(category_id)) => category_id,
            Some(None) => return Err(invalid("salary_category_id", CATEGORY_REQUIRED)),
            None => current
                .map(|terms| terms.category_id)
                .ok_or_else(|| invalid("salary_category_id", CATEGORY_REQUIRED))?,
        };
        Ok(Some(Self {
            amount,
            due_rule,
            category_id,
            starts_month: current.map_or(starts_month, |terms| terms.starts_month),
            informed_paid_month: current.and_then(|terms| terms.informed_paid_month),
        }))
    }

    /// The same terms at another amount: the amount in force for one reference month.
    pub fn with_amount(self, amount: i64) -> Self {
        Self { amount, ..self }
    }

    /// The terms at the amount in force for `reference` (AC-46): the history for the months before
    /// a raise, the latest amount from it on, for the days the month pays (FOL F2).
    pub fn of_month(self, history: &SalaryHistory, reference: Month, worked: Option<i16>) -> Self {
        let amount = history.amount_for(reference, self.amount);
        self.with_amount(worked.map_or(amount, |days| proportional(amount, reference, days)))
    }

    /// The terms starting at `starts_month` instead (the first set, Erratum 4, E4-1).
    pub fn starting(self, starts_month: Month) -> Self {
        Self {
            starts_month,
            ..self
        }
    }

    /// The terms with the reference month informed as already paid at the first set.
    pub fn informing_paid(self, informed_paid_month: Option<Month>) -> Self {
        Self {
            informed_paid_month,
            ..self
        }
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn due_rule(&self) -> SalaryDueRule {
        self.due_rule
    }

    pub fn pay_day(&self) -> Option<u8> {
        self.due_rule.pay_day()
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn starts_month(&self) -> Month {
        self.starts_month
    }

    pub fn informed_paid_month(&self) -> Option<Month> {
        self.informed_paid_month
    }
}

/// One month the schedule launches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedMonth {
    pub due_month: Month,
    pub reference_month: Month,
    pub due_on: NaiveDate,
}

/// The first due month of the schedule: the later of the month the salary was set and the
/// month after the admission month (it pays the admission month, U-2). Rule derived by
/// Maestro; the PO confirms (and CR M2 waits on the user).
pub fn first_due_month(starts_month: Month, admitted_on: NaiveDate) -> Month {
    starts_month.max(Month::of(admitted_on).next())
}

/// The 422 of an admission moved past a month already in the ledger (CR M1; QA I-4: the
/// month may be launched, pending or refused, so the message doesn't say "paid").
pub fn admission_past_launch_message(due_month: Month) -> String {
    format!(
        "O salário de {} já está nos lançamentos deste funcionário. A admissão pode ir até {}.",
        reference_month_for(due_month).first_day().format("%m/%Y"),
        latest_admission_for(due_month).format("%d/%m/%Y"),
    )
}

/// The days of `reference` from the admission to its end: every day of a month after the
/// admission month (FOL F2, user 2026-12-29). Calendar days, as the month's total is. A
/// termination counts only in the admission month: any other one pays the full month.
pub fn worked_days(
    reference: Month,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
) -> i16 {
    let last_day = terminated_on
        .filter(|day| Month::of(*day) == reference && Month::of(admitted_on) == reference);
    reference
        .days()
        .filter(|day| *day >= admitted_on && last_day.is_none_or(|last_day| *day <= last_day))
        .fold(0, |days, _| days + 1)
}

fn month_days(reference: Month) -> i16 {
    worked_days(reference, reference.first_day(), None)
}

/// `worked` when it is less than the whole month.
pub fn partial_days(reference: Month, worked: i16) -> Option<i16> {
    (worked < month_days(reference)).then_some(worked)
}

/// The salary of `reference` for the days worked, half up to the cent, never zero.
pub fn proportional(amount: i64, reference: Month, worked: i16) -> i64 {
    let month_days = i64::from(month_days(reference));
    ((2 * amount * i64::from(worked) + month_days) / (2 * month_days)).max(1)
}

/// The month the schedule starts at when the salary is first set (Erratum 4, E4-1, user
/// answer 1a): the current month `C`, unless the employee was admitted before `C` and
/// finance already has a `Salário` payment for `reference_month_for(C)`, or that month was
/// informed as already paid (FOL F2b); then `C + 1`.
pub fn first_starts_month(current: Month, admitted_on: NaiveDate, already_paid: bool) -> Month {
    if Month::of(admitted_on) < current && already_paid {
        current.next()
    } else {
        current
    }
}

/// Whether setting a salary first on an employee admitted on `admitted_on` asks finance
/// (E4-1): only one admitted before the current month.
pub fn first_set_needs_check(current: Month, admitted_on: NaiveDate) -> bool {
    Month::of(admitted_on) < current
}

/// The latest admission that keeps `due_month` inside the schedule: the last day of the
/// month before it (CR M1).
pub fn latest_admission_for(due_month: Month) -> NaiveDate {
    due_month.previous().last_day()
}

/// The due months the launcher keeps launched (ADR 0015, Decision 3, with the U-2
/// answer; rule derived by Maestro, the PO confirms):
///
/// - first: the later of `starts_month` (the month the salary was set) and the month
///   after the admission month (it pays the admission month, U-2);
/// - last: the next month (two open launches, Q1); at the hire, when the first due month
///   is already the next month, also the month after it, so a new hire starts with two
///   launches too; never after [`last_due_month`] of a termination;
/// - a current month already overdue is included (Q2).
///
/// An employee who gets a salary in November launches due November (October's) and
/// December (November's); one admitted in November launches due December (November's)
/// and January (December's).
pub fn salary_window(
    starts_month: Month,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<(Month, Month)> {
    let first = first_due_month(starts_month, admitted_on);
    let next = Month::of(today).next();
    let window_end = next.max(first.next().min(next.next()));
    let last = terminated_on.map_or(window_end, |day| window_end.min(last_due_month(day)));
    (first <= last).then_some((first, last))
}

pub fn planned_months(
    rule: SalaryDueRule,
    window: Option<(Month, Month)>,
) -> Result<Vec<PlannedMonth>, DomainError> {
    let mut months = Vec::new();
    let Some((first, last)) = window else {
        return Ok(months);
    };
    let mut month = first;
    while month <= last {
        months.push(PlannedMonth {
            due_month: month,
            reference_month: reference_month_for(month),
            due_on: rule.due_on(month)?,
        });
        month = month.next();
    }
    Ok(months)
}

/// A rejected launch is re-requested by the daily job when it was last asked this long
/// ago (once per daily run, Decision 4).
pub const REJECTED_RETRY_AFTER_HOURS: i64 = 12;
/// A launch still `requested` this long after it was asked is asked again (E1-L4).
pub const STUCK_REQUEST_AFTER_HOURS: i64 = 24;

pub fn older_than(at: DateTime<Utc>, now: DateTime<Utc>, hours: i64) -> bool {
    at < now - chrono::Duration::hours(hours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_admission_month_pays_the_calendar_days_from_the_admission() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let november = Month::parse("2026-11").unwrap();
        let worked = worked_days(november, day("2026-11-20"), None);

        assert_eq!(worked, 11);
        assert_eq!(proportional(300_000, november, worked), 110_000);
        assert_eq!(partial_days(november, worked), Some(11));
        for admitted_on in ["2026-11-01", "2026-10-20"] {
            let worked = worked_days(november, day(admitted_on), None);
            assert_eq!(worked, 30);
            assert_eq!(proportional(300_000, november, worked), 300_000);
            assert_eq!(partial_days(november, worked), None);
        }
    }

    #[test]
    fn a_termination_counts_only_in_the_admission_month() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let november = Month::parse("2026-11").unwrap();
        let worked = |admitted_on: &str, terminated_on: &str| {
            worked_days(november, day(admitted_on), Some(day(terminated_on)))
        };

        assert_eq!(worked("2026-11-20", "2026-11-22"), 3);
        assert_eq!(worked("2026-11-20", "2026-11-20"), 1);
        assert_eq!(worked("2026-11-20", "2026-12-05"), 11);
        assert_eq!(worked("2026-10-20", "2026-11-22"), 30);
    }

    #[test]
    fn a_proportional_amount_rounds_half_up_and_is_never_zero() {
        let november = Month::parse("2026-11").unwrap();

        assert_eq!(proportional(45, november, 1), 2);
        assert_eq!(proportional(44, november, 1), 1);
        assert_eq!(proportional(1, november, 1), 1);
        assert_eq!(proportional(100, Month::parse("2028-02").unwrap(), 29), 100);
    }

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn field_of<T: std::fmt::Debug>(result: Result<T, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    fn change(amount: Option<i64>, pay_day: Option<i64>, category: Option<Uuid>) -> SalaryChange {
        SalaryChange {
            amount: amount.map(Some),
            pay_day: pay_day.map(Some),
            category_id: category.map(Some),
        }
    }

    #[test]
    fn the_fifth_business_day_skips_sundays_and_national_holidays_only() {
        let rule = SalaryDueRule::FifthBusinessDay;

        assert_eq!(rule.due_on(month("2026-11")).unwrap(), date("2026-11-07"));
        assert_eq!(rule.due_on(month("2026-12")).unwrap(), date("2026-12-05"));
        assert_eq!(rule.due_on(month("2025-03")).unwrap(), date("2025-03-06"));
        assert_eq!(rule.due_on(month("2026-04")).unwrap(), date("2026-04-07"));
    }

    #[test]
    fn a_pj_day_is_kept_as_is_even_on_a_sunday_or_holiday() {
        assert_eq!(
            SalaryDueRule::FixedDay(15)
                .due_on(month("2026-11"))
                .unwrap(),
            date("2026-11-15")
        );
        assert_eq!(
            SalaryDueRule::FixedDay(28)
                .due_on(month("2027-02"))
                .unwrap(),
            date("2027-02-28")
        );
    }

    #[test]
    fn the_reference_month_is_the_month_before_the_due_month() {
        assert_eq!(reference_month_for(month("2026-11")), month("2026-10"));
        assert_eq!(reference_month_for(month("2027-01")), month("2026-12"));
    }

    #[test]
    fn a_first_salary_starts_next_month_when_this_months_reference_is_already_paid() {
        let november = month("2026-11");

        assert_eq!(
            first_starts_month(november, date("2024-03-01"), false),
            november
        );
        assert_eq!(
            first_starts_month(november, date("2024-03-01"), true),
            month("2026-12")
        );
        assert_eq!(
            first_starts_month(november, date("2026-11-02"), true),
            november
        );
        assert!(first_set_needs_check(november, date("2026-10-31")));
        assert!(!first_set_needs_check(november, date("2026-11-01")));
        assert_eq!(
            admission_past_launch_message(month("2026-11")),
            "O salário de 10/2026 já está nos lançamentos deste funcionário. A admissão pode ir até 31/10/2026."
        );
    }

    #[test]
    fn a_termination_is_paid_the_month_after() {
        assert_eq!(last_due_month(date("2026-11-30")), month("2026-12"));
        assert_eq!(last_due_month(date("2026-12-01")), month("2027-01"));
    }

    #[test]
    fn a_registered_employee_needs_amount_and_category_and_no_pay_day() {
        let category = Uuid::now_v7();
        let starts = month("2026-11");
        let kind = EmploymentKind::Registered;

        let terms = SalaryTerms::apply(
            kind,
            None,
            &change(Some(250_000), None, Some(category)),
            true,
            starts,
        )
        .unwrap()
        .unwrap();
        assert_eq!(terms.amount(), 250_000);
        assert_eq!(terms.due_rule(), SalaryDueRule::FifthBusinessDay);
        assert_eq!(terms.starts_month(), starts);

        let cases = [
            (change(None, None, None), "salary", SALARY_REQUIRED),
            (
                change(Some(0), None, Some(category)),
                "salary",
                SALARY_POSITIVE,
            ),
            (
                change(Some(-1), None, Some(category)),
                "salary",
                SALARY_POSITIVE,
            ),
            (
                change(Some(MAX_SALARY + 1), None, Some(category)),
                "salary",
                SALARY_TOO_HIGH,
            ),
            (
                change(Some(1), None, None),
                "salary_category_id",
                CATEGORY_REQUIRED,
            ),
            (
                change(None, None, Some(category)),
                "salary",
                SALARY_REQUIRED,
            ),
            (
                change(Some(1), Some(10), Some(category)),
                "pay_day",
                REGISTERED_PAY_DAY_MESSAGE,
            ),
        ];
        for (change, field, message) in cases {
            assert_eq!(
                field_of(SalaryTerms::apply(kind, None, &change, true, starts)),
                (field, message.to_string()),
                "{change:?}"
            );
        }
        assert!(
            SalaryTerms::apply(
                kind,
                None,
                &change(Some(MAX_SALARY), None, Some(category)),
                true,
                starts
            )
            .is_ok()
        );
    }

    #[test]
    fn a_pj_needs_a_pay_day_from_1_to_28() {
        let category = Uuid::now_v7();
        let starts = month("2026-11");
        let kind = EmploymentKind::Contractor;

        let terms = SalaryTerms::apply(
            kind,
            None,
            &change(Some(400_000), Some(10), Some(category)),
            true,
            starts,
        )
        .unwrap()
        .unwrap();
        assert_eq!(terms.pay_day(), Some(10));
        for day in [None, Some(0), Some(29), Some(-3), Some(300)] {
            assert_eq!(
                field_of(SalaryTerms::apply(
                    kind,
                    None,
                    &change(Some(1), day, Some(category)),
                    true,
                    starts
                ))
                .0,
                "pay_day",
                "{day:?}"
            );
        }
    }

    #[test]
    fn a_diarista_refuses_every_salary_field() {
        let kind = EmploymentKind::DayLaborer;
        let starts = month("2026-11");
        let cases = [
            (change(Some(1), None, None), "salary"),
            (change(None, Some(5), None), "pay_day"),
            (
                change(None, None, Some(Uuid::now_v7())),
                "salary_category_id",
            ),
        ];
        for (change, field) in cases {
            assert_eq!(
                field_of(SalaryTerms::apply(kind, None, &change, false, starts)),
                (field, DAY_LABORER_MESSAGE.to_string())
            );
        }
        assert_eq!(
            SalaryTerms::apply(kind, None, &SalaryChange::default(), true, starts).unwrap(),
            None
        );
    }

    #[test]
    fn an_update_changes_one_field_keeps_the_start_and_refuses_null() {
        let category = Uuid::now_v7();
        let kind = EmploymentKind::Contractor;
        let current = SalaryTerms::apply(
            kind,
            None,
            &change(Some(400_000), Some(10), Some(category)),
            true,
            month("2026-11"),
        )
        .unwrap()
        .unwrap();

        let raised = SalaryTerms::apply(
            kind,
            Some(&current),
            &change(Some(420_000), None, None),
            false,
            month("2027-03"),
        )
        .unwrap()
        .unwrap();
        let unchanged = SalaryTerms::apply(
            kind,
            Some(&current),
            &SalaryChange::default(),
            false,
            month("2027-03"),
        )
        .unwrap();
        let stop = SalaryTerms::apply(
            kind,
            Some(&current),
            &SalaryChange {
                amount: Some(None),
                ..SalaryChange::default()
            },
            false,
            month("2027-03"),
        );

        assert_eq!(raised.amount(), 420_000);
        assert_eq!(raised.pay_day(), Some(10));
        assert_eq!(raised.category_id(), category);
        assert_eq!(raised.starts_month(), month("2026-11"));
        assert_eq!(unchanged, Some(current));
        assert_eq!(field_of(stop), ("salary", STOP_MESSAGE.to_string()));
    }

    #[test]
    fn an_existing_employee_without_salary_stays_without_one_until_it_is_set() {
        let kind = EmploymentKind::Registered;

        assert_eq!(
            SalaryTerms::apply(
                kind,
                None,
                &SalaryChange::default(),
                false,
                month("2026-11")
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn an_employee_with_a_salary_set_in_november_launches_november_and_december() {
        let starts = month("2026-11");

        assert_eq!(
            salary_window(starts, date("2024-03-01"), None, date("2026-11-04")),
            Some((month("2026-11"), month("2026-12")))
        );
        assert_eq!(
            salary_window(starts, date("2024-03-01"), None, date("2026-12-01")),
            Some((month("2026-11"), month("2027-01")))
        );
        assert_eq!(
            salary_window(starts, date("2024-03-01"), None, date("2027-02-01")),
            Some((month("2026-11"), month("2027-03")))
        );
    }

    #[test]
    fn a_hire_admitted_in_november_launches_december_and_january() {
        let starts = month("2026-11");

        assert_eq!(
            salary_window(starts, date("2026-11-04"), None, date("2026-11-04")),
            Some((month("2026-12"), month("2027-01")))
        );
        assert_eq!(
            salary_window(starts, date("2026-11-04"), None, date("2026-12-01")),
            Some((month("2026-12"), month("2027-01")))
        );
        assert_eq!(
            salary_window(starts, date("2026-11-04"), None, date("2027-01-01")),
            Some((month("2026-12"), month("2027-02")))
        );
    }

    #[test]
    fn a_future_admission_launches_nothing_before_its_window() {
        let starts = month("2026-11");

        assert_eq!(
            salary_window(starts, date("2027-02-01"), None, date("2026-11-04")),
            None
        );
        assert_eq!(
            salary_window(starts, date("2027-02-01"), None, date("2027-01-04")),
            Some((month("2027-03"), month("2027-03")))
        );
        assert_eq!(
            salary_window(starts, date("2027-02-01"), None, date("2027-02-04")),
            Some((month("2027-03"), month("2027-04")))
        );
    }

    #[test]
    fn a_termination_keeps_the_month_that_pays_it_and_nothing_after() {
        let starts = month("2026-11");

        assert_eq!(
            salary_window(
                starts,
                date("2024-03-01"),
                Some(date("2026-11-30")),
                date("2026-11-20")
            ),
            Some((month("2026-11"), month("2026-12")))
        );
        assert_eq!(
            salary_window(
                starts,
                date("2024-03-01"),
                Some(date("2026-10-31")),
                date("2026-11-04")
            ),
            Some((month("2026-11"), month("2026-11")))
        );
        assert_eq!(
            salary_window(
                starts,
                date("2024-03-01"),
                Some(date("2026-09-30")),
                date("2026-11-04")
            ),
            None
        );
    }

    #[test]
    fn plans_each_month_of_the_window_with_its_due_date() {
        let planned = planned_months(
            SalaryDueRule::FifthBusinessDay,
            Some((month("2026-11"), month("2026-12"))),
        )
        .unwrap();

        assert_eq!(
            planned,
            [
                PlannedMonth {
                    due_month: month("2026-11"),
                    reference_month: month("2026-10"),
                    due_on: date("2026-11-07"),
                },
                PlannedMonth {
                    due_month: month("2026-12"),
                    reference_month: month("2026-11"),
                    due_on: date("2026-12-05"),
                },
            ]
        );
        assert!(
            planned_months(SalaryDueRule::FifthBusinessDay, None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn restores_only_consistent_terms() {
        let record = |rule: &str, pay_day: Option<i16>, amount: i64| SalaryTermsRecord {
            amount,
            due_rule: rule.to_string(),
            pay_day,
            category_id: Uuid::now_v7(),
            starts_month: date("2026-11-01"),
            informed_paid_month: None,
        };

        assert!(SalaryTerms::restore(record("fifth_business_day", None, 1)).is_ok());
        assert!(SalaryTerms::restore(record("fixed_day", Some(28), 1)).is_ok());
        assert!(SalaryTerms::restore(record("fixed_day", None, 1)).is_err());
        assert!(SalaryTerms::restore(record("fifth_business_day", Some(5), 1)).is_err());
        assert!(SalaryTerms::restore(record("fixed_day", Some(29), 1)).is_err());
        assert!(SalaryTerms::restore(record("fifth_business_day", None, 0)).is_err());
        let informed = |day: &str| {
            SalaryTerms::restore(SalaryTermsRecord {
                informed_paid_month: Some(date(day)),
                ..record("fifth_business_day", None, 1)
            })
        };
        assert_eq!(
            informed("2026-10-01").unwrap().informed_paid_month(),
            Some(month("2026-10"))
        );
        assert!(informed("2026-10-02").is_err());
    }
}
