use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{RubricNature, RunSource, RunType, VersionKind};
use crate::enterprise::value_objects::money::{MAX_CENTS, cents, overflow, signed_cents};

const MAX_LABEL: usize = 120;
const MAX_JOB_TITLE: usize = 120;
const MAX_REASON: usize = 10_000;
const MAX_MONTHLY_HOURS: i32 = 100_000;

pub const JOB_TITLE_MESSAGE: &str = "Informe o cargo, com até 120 caracteres.";

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    id: Uuid,
    company_id: Uuid,
    competence: Competence,
    run_type: RunType,
    label: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

impl Run {
    pub fn new(
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<&str>,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let label = trimmed(label);
        match (&label, run_type.takes_label()) {
            (None, true) => {
                return Err(invalid(
                    "label",
                    "Folhas de férias e de rescisão precisam de um nome que as distinga.",
                ));
            }
            (Some(_), false) => {
                return Err(invalid(
                    "label",
                    "Só folhas de férias e de rescisão têm nome; as outras são uma por competência.",
                ));
            }
            (Some(label), true) if label.chars().count() > MAX_LABEL => {
                return Err(invalid("label", "O nome da folha tem até 120 caracteres."));
            }
            _ => {}
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            competence,
            run_type,
            label,
            created_by,
            created_at: now,
        })
    }

    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<String>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            competence,
            run_type,
            label,
            created_by,
            created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn competence(&self) -> Competence {
        self.competence
    }

    pub fn run_type(&self) -> RunType {
        self.run_type
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub earnings: i64,
    pub deductions: i64,
    pub net: i64,
}

impl Totals {
    pub fn reported(earnings: i64, deductions: i64, net: i64) -> Result<Self, DomainError> {
        Ok(Self {
            earnings: cents("reported_earnings", earnings)?,
            deductions: cents("reported_deductions", deductions)?,
            net: signed_cents("reported_net", net)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bases {
    pub inss_base: i64,
    pub fgts_base: i64,
    pub fgts_amount: i64,
    pub irrf_base: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubricLine {
    id: Uuid,
    rubric_id: Uuid,
    nature: RubricNature,
    reference: Option<i64>,
    amount: i64,
    position: i16,
}

impl RubricLine {
    pub fn restore(
        id: Uuid,
        rubric_id: Uuid,
        nature: RubricNature,
        reference: Option<i64>,
        amount: i64,
        position: i16,
    ) -> Self {
        Self {
            id,
            rubric_id,
            nature,
            reference,
            amount,
            position,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn rubric_id(&self) -> Uuid {
        self.rubric_id
    }

    pub fn nature(&self) -> RubricNature {
        self.nature
    }

    pub fn reference(&self) -> Option<i64> {
        self.reference
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn position(&self) -> i16 {
        self.position
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineInput {
    pub rubric_id: Uuid,
    pub nature: RubricNature,
    pub reference: Option<i64>,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeInput {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub job_title: String,
    pub base_salary: i64,
    pub monthly_hours: i32,
    pub bases: Bases,
    pub lines: Vec<LineInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEmployee {
    id: Uuid,
    employee_id: Uuid,
    partner_id: Uuid,
    job_title: String,
    base_salary: i64,
    monthly_hours: i32,
    bases: Bases,
    lines: Vec<RubricLine>,
}

impl RunEmployee {
    pub fn new(input: EmployeeInput) -> Result<Self, DomainError> {
        let job_title = trimmed(Some(&input.job_title))
            .filter(|title| title.chars().count() <= MAX_JOB_TITLE)
            .ok_or_else(|| invalid("job_title", JOB_TITLE_MESSAGE))?;
        if !(1..=MAX_MONTHLY_HOURS).contains(&input.monthly_hours) {
            return Err(invalid(
                "monthly_hours",
                "As horas do mês vão de 0,01 a 1.000,00.",
            ));
        }
        if input.lines.len() > i16::MAX as usize {
            return Err(invalid("lines", "Rubricas demais para um funcionário."));
        }
        let mut lines = Vec::with_capacity(input.lines.len());
        for (position, line) in input.lines.iter().enumerate() {
            if let Some(reference) = line.reference {
                signed_cents("reference", reference)?;
            }
            lines.push(RubricLine {
                id: Uuid::now_v7(),
                rubric_id: line.rubric_id,
                nature: line.nature,
                reference: line.reference,
                amount: cents("amount", line.amount)?,
                position: i16::try_from(position).map_err(|_| overflow())?,
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            employee_id: input.employee_id,
            partner_id: input.partner_id,
            job_title,
            base_salary: cents("base_salary", input.base_salary)?,
            monthly_hours: input.monthly_hours,
            bases: Bases {
                inss_base: cents("inss_base", input.bases.inss_base)?,
                fgts_base: cents("fgts_base", input.bases.fgts_base)?,
                fgts_amount: cents("fgts_amount", input.bases.fgts_amount)?,
                irrf_base: cents("irrf_base", input.bases.irrf_base)?,
            },
            lines,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        employee_id: Uuid,
        partner_id: Uuid,
        job_title: String,
        base_salary: i64,
        monthly_hours: i32,
        bases: Bases,
        mut lines: Vec<RubricLine>,
    ) -> Self {
        lines.sort_by_key(RubricLine::position);
        Self {
            id,
            employee_id,
            partner_id,
            job_title,
            base_salary,
            monthly_hours,
            bases,
            lines,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn job_title(&self) -> &str {
        &self.job_title
    }

    pub fn base_salary(&self) -> i64 {
        self.base_salary
    }

    pub fn monthly_hours(&self) -> i32 {
        self.monthly_hours
    }

    pub fn bases(&self) -> Bases {
        self.bases
    }

    pub fn lines(&self) -> &[RubricLine] {
        &self.lines
    }

    pub fn totals(&self) -> Totals {
        let sum = |nature: RubricNature| -> i64 {
            self.lines
                .iter()
                .filter(|line| line.nature == nature)
                .map(|line| line.amount)
                .sum()
        };
        let earnings = sum(RubricNature::Earning);
        let deductions = sum(RubricNature::Deduction);
        Totals {
            earnings,
            deductions,
            net: earnings - deductions,
        }
    }

    fn checked_totals(&self) -> Result<Totals, DomainError> {
        let mut earnings: i128 = 0;
        let mut deductions: i128 = 0;
        for line in &self.lines {
            match line.nature {
                RubricNature::Earning => earnings += i128::from(line.amount),
                RubricNature::Deduction => deductions += i128::from(line.amount),
                RubricNature::Informative => {}
            }
        }
        if earnings > i128::from(MAX_CENTS) || deductions > i128::from(MAX_CENTS) {
            return Err(overflow());
        }
        Ok(self.totals())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TotalField {
    Earnings,
    Deductions,
    Net,
}

impl TotalField {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Earnings => "earnings",
            Self::Deductions => "deductions",
            Self::Net => "net",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunWarning {
    TotalsDiffer {
        field: TotalField,
        derived: i64,
        reported: i64,
    },
    RepeatedRubric {
        employee_id: Uuid,
        rubric_id: Uuid,
        count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunVersion {
    id: Uuid,
    company_id: Uuid,
    run_id: Uuid,
    number: i32,
    kind: VersionKind,
    source: RunSource,
    import_id: Option<Uuid>,
    reported: Option<Totals>,
    reason: Option<String>,
    employees: Vec<RunEmployee>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

pub struct RecordedInput {
    pub number: i32,
    pub source: RunSource,
    pub import_id: Option<Uuid>,
    pub reported: Totals,
    pub reason: Option<String>,
    pub employees: Vec<RunEmployee>,
}

fn valid_reason(number: i32, reason: Option<&str>) -> Result<Option<String>, DomainError> {
    let reason = trimmed(reason);
    match &reason {
        None if number > 1 => Err(invalid(
            "reason",
            "Informe o motivo da correção ou do estorno.",
        )),
        Some(reason) if reason.chars().count() > MAX_REASON => {
            Err(invalid("reason", "O motivo tem até 10.000 caracteres."))
        }
        _ => Ok(reason),
    }
}

impl RunVersion {
    pub fn recorded(
        run: &Run,
        input: RecordedInput,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if input.number < 1 {
            return Err(invalid("number", "Versão inválida."));
        }
        if (input.source == RunSource::Manual) != input.import_id.is_none() {
            return Err(invalid(
                "source",
                "Só uma folha importada aponta para a importação.",
            ));
        }
        if input.employees.is_empty() {
            return Err(invalid("employees", "Informe ao menos um funcionário."));
        }
        let mut seen = HashSet::new();
        if !input
            .employees
            .iter()
            .all(|employee| seen.insert(employee.employee_id))
        {
            return Err(invalid(
                "employees",
                "Cada funcionário aparece uma vez na folha.",
            ));
        }
        let mut earnings: i128 = 0;
        let mut deductions: i128 = 0;
        for employee in &input.employees {
            let totals = employee.checked_totals()?;
            earnings += i128::from(totals.earnings);
            deductions += i128::from(totals.deductions);
        }
        if earnings > i128::from(MAX_CENTS) || deductions > i128::from(MAX_CENTS) {
            return Err(overflow());
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: run.company_id,
            run_id: run.id,
            number: input.number,
            kind: VersionKind::Recorded,
            source: input.source,
            import_id: input.import_id,
            reported: Some(input.reported),
            reason: valid_reason(input.number, input.reason.as_deref())?,
            employees: input.employees,
            created_by,
            created_at: now,
        })
    }

    pub fn reversal(
        run: &Run,
        number: i32,
        reason: Option<&str>,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if number < 2 {
            return Err(invalid(
                "number",
                "Só uma folha registrada pode ser estornada.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: run.company_id,
            run_id: run.id,
            number,
            kind: VersionKind::Reversal,
            source: RunSource::Manual,
            import_id: None,
            reported: None,
            reason: valid_reason(number, reason)?,
            employees: Vec::new(),
            created_by,
            created_at: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        run_id: Uuid,
        number: i32,
        kind: VersionKind,
        source: RunSource,
        import_id: Option<Uuid>,
        reported: Option<Totals>,
        reason: Option<String>,
        employees: Vec<RunEmployee>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            run_id,
            number,
            kind,
            source,
            import_id,
            reported,
            reason,
            employees,
            created_by,
            created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn run_id(&self) -> Uuid {
        self.run_id
    }

    pub fn number(&self) -> i32 {
        self.number
    }

    pub fn kind(&self) -> VersionKind {
        self.kind
    }

    pub fn is_void(&self) -> bool {
        self.kind == VersionKind::Reversal
    }

    pub fn source(&self) -> RunSource {
        self.source
    }

    pub fn import_id(&self) -> Option<Uuid> {
        self.import_id
    }

    pub fn reported(&self) -> Option<Totals> {
        self.reported
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn employees(&self) -> &[RunEmployee] {
        &self.employees
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn totals(&self) -> Totals {
        self.employees
            .iter()
            .map(RunEmployee::totals)
            .fold(Totals::default(), |sum, totals| Totals {
                earnings: sum.earnings + totals.earnings,
                deductions: sum.deductions + totals.deductions,
                net: sum.net + totals.net,
            })
    }

    pub fn warnings(&self) -> Vec<RunWarning> {
        let mut warnings = Vec::new();
        if let Some(reported) = self.reported {
            let derived = self.totals();
            for (field, derived, reported) in [
                (TotalField::Earnings, derived.earnings, reported.earnings),
                (
                    TotalField::Deductions,
                    derived.deductions,
                    reported.deductions,
                ),
                (TotalField::Net, derived.net, reported.net),
            ] {
                if derived != reported {
                    warnings.push(RunWarning::TotalsDiffer {
                        field,
                        derived,
                        reported,
                    });
                }
            }
        }
        for employee in &self.employees {
            let mut counts: BTreeMap<Uuid, usize> = BTreeMap::new();
            for line in &employee.lines {
                *counts.entry(line.rubric_id).or_default() += 1;
            }
            for (rubric_id, count) in counts {
                if count > 1 {
                    warnings.push(RunWarning::RepeatedRubric {
                        employee_id: employee.employee_id,
                        rubric_id,
                        count,
                    });
                }
            }
        }
        warnings
    }
}

pub fn current(versions: &[RunVersion]) -> Option<&RunVersion> {
    versions.iter().max_by_key(|version| version.number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn october() -> Competence {
        Competence::of(2026, 10).unwrap()
    }

    fn monthly() -> Run {
        Run::new(
            Uuid::nil(),
            october(),
            RunType::Monthly,
            None,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap()
    }

    fn line(rubric_id: Uuid, nature: RubricNature, amount: i64) -> LineInput {
        LineInput {
            rubric_id,
            nature,
            reference: None,
            amount,
        }
    }

    fn employee(lines: Vec<LineInput>) -> RunEmployee {
        RunEmployee::new(EmployeeInput {
            employee_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            job_title: " Tratorista ".to_string(),
            base_salary: 290_000,
            monthly_hours: 22_000,
            bases: Bases {
                inss_base: 290_000,
                fgts_base: 290_000,
                fgts_amount: 23_200,
                irrf_base: 260_000,
            },
            lines,
        })
        .unwrap()
    }

    fn input(number: i32, employees: Vec<RunEmployee>, reported: Totals) -> RecordedInput {
        RecordedInput {
            number,
            source: RunSource::Manual,
            import_id: None,
            reported,
            reason: None,
            employees,
        }
    }

    #[test]
    fn only_vacation_and_termination_runs_carry_a_label() {
        assert!(
            Run::new(
                Uuid::nil(),
                october(),
                RunType::Monthly,
                Some("Outubro"),
                Uuid::nil(),
                Utc::now()
            )
            .is_err()
        );
        assert!(
            Run::new(
                Uuid::nil(),
                october(),
                RunType::Vacation,
                Some("  "),
                Uuid::nil(),
                Utc::now()
            )
            .is_err()
        );
        let vacation = Run::new(
            Uuid::nil(),
            october(),
            RunType::Termination,
            Some(" Fulano "),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        assert_eq!(vacation.label(), Some("Fulano"));
        assert_eq!(monthly().label(), None);
    }

    #[test]
    fn totals_are_derived_from_the_lines_by_nature() {
        let rubric = Uuid::now_v7();
        let worker = employee(vec![
            line(rubric, RubricNature::Earning, 290_000),
            line(Uuid::now_v7(), RubricNature::Earning, 67_455),
            line(Uuid::now_v7(), RubricNature::Informative, 1_000_000),
            line(Uuid::now_v7(), RubricNature::Deduction, 34_045),
        ]);

        assert_eq!(
            worker.totals(),
            Totals {
                earnings: 357_455,
                deductions: 34_045,
                net: 323_410
            }
        );
        assert_eq!(worker.job_title(), "Tratorista");
        assert_eq!(
            worker
                .lines()
                .iter()
                .map(RubricLine::position)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn a_mismatch_with_the_reported_totals_warns_and_never_blocks() {
        let worker = employee(vec![
            line(Uuid::now_v7(), RubricNature::Earning, 100_000),
            line(Uuid::now_v7(), RubricNature::Deduction, 10_000),
        ]);
        let version = RunVersion::recorded(
            &monthly(),
            input(
                1,
                vec![worker],
                Totals::reported(100_000, 10_000, 90_001).unwrap(),
            ),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(
            version.warnings(),
            [RunWarning::TotalsDiffer {
                field: TotalField::Net,
                derived: 90_000,
                reported: 90_001
            }]
        );
    }

    #[test]
    fn a_repeated_rubric_on_one_employee_is_a_warning() {
        let rubric = Uuid::now_v7();
        let worker = employee(vec![
            line(rubric, RubricNature::Earning, 10_000),
            line(rubric, RubricNature::Earning, 5_000),
        ]);
        let employee_id = worker.employee_id();
        let version = RunVersion::recorded(
            &monthly(),
            input(
                1,
                vec![worker],
                Totals::reported(15_000, 0, 15_000).unwrap(),
            ),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(
            version.warnings(),
            [RunWarning::RepeatedRubric {
                employee_id,
                rubric_id: rubric,
                count: 2
            }]
        );
    }

    #[test]
    fn a_correction_needs_a_reason_and_a_run_needs_distinct_employees() {
        let worker = employee(vec![]);
        assert!(matches!(
            RunVersion::recorded(
                &monthly(),
                input(2, vec![worker.clone()], Totals::default()),
                Uuid::nil(),
                Utc::now()
            ),
            Err(DomainError::Invalid {
                field: "reason",
                ..
            })
        ));
        assert!(matches!(
            RunVersion::recorded(
                &monthly(),
                input(1, vec![worker.clone(), worker], Totals::default()),
                Uuid::nil(),
                Utc::now()
            ),
            Err(DomainError::Invalid {
                field: "employees",
                ..
            })
        ));
        assert!(
            RunVersion::recorded(
                &monthly(),
                input(1, vec![], Totals::default()),
                Uuid::nil(),
                Utc::now()
            )
            .is_err()
        );
    }

    #[test]
    fn a_reversal_has_no_lines_and_voids_the_run() {
        let run = monthly();

        assert!(RunVersion::reversal(&run, 1, Some("Erro"), Uuid::nil(), Utc::now()).is_err());
        assert!(RunVersion::reversal(&run, 2, None, Uuid::nil(), Utc::now()).is_err());
        let reversal =
            RunVersion::reversal(&run, 2, Some(" Folha duplicada "), Uuid::nil(), Utc::now())
                .unwrap();

        assert!(reversal.is_void());
        assert_eq!(reversal.reason(), Some("Folha duplicada"));
        assert_eq!(reversal.reported(), None);
        assert_eq!(reversal.warnings(), []);
        assert_eq!(reversal.totals(), Totals::default());
    }

    #[test]
    fn the_current_version_is_the_highest_number() {
        let run = monthly();
        let first = RunVersion::recorded(
            &run,
            input(1, vec![employee(vec![])], Totals::default()),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        let reversal =
            RunVersion::reversal(&run, 2, Some("Erro"), Uuid::nil(), Utc::now()).unwrap();
        let versions = vec![reversal.clone(), first];

        assert_eq!(current(&versions), Some(&reversal));
    }

    #[test]
    fn amounts_follow_the_money_cap() {
        let mut big = EmployeeInput {
            employee_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            job_title: "Gerente".to_string(),
            base_salary: MAX_CENTS + 1,
            monthly_hours: 22_000,
            bases: Bases {
                inss_base: 0,
                fgts_base: 0,
                fgts_amount: 0,
                irrf_base: 0,
            },
            lines: vec![],
        };
        assert!(RunEmployee::new(big.clone()).is_err());
        big.base_salary = 0;
        big.monthly_hours = 0;
        assert!(RunEmployee::new(big.clone()).is_err());
        big.monthly_hours = 22_000;
        big.lines = vec![
            line(Uuid::now_v7(), RubricNature::Earning, MAX_CENTS),
            line(Uuid::now_v7(), RubricNature::Earning, 1),
        ];
        let worker = RunEmployee::new(big).unwrap();
        assert!(matches!(
            RunVersion::recorded(
                &monthly(),
                input(1, vec![worker], Totals::default()),
                Uuid::nil(),
                Utc::now()
            ),
            Err(DomainError::Rule {
                code: "payroll_overflow",
                ..
            })
        ));
    }
}
