use std::collections::BTreeMap;

use uuid::Uuid;

use crate::enterprise::entities::run::{RunEmployee, RunVersion, Totals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
    Same,
}

impl ChangeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
            Self::Same => "same",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeDiff {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub change: ChangeKind,
    pub fields: Vec<&'static str>,
    pub before: Option<Totals>,
    pub after: Option<Totals>,
}

fn changed_fields(before: &RunEmployee, after: &RunEmployee) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if before.job_title() != after.job_title() {
        fields.push("job_title");
    }
    if before.base_salary() != after.base_salary() {
        fields.push("base_salary");
    }
    if before.monthly_hours() != after.monthly_hours() {
        fields.push("monthly_hours");
    }
    if before.bases() != after.bases() {
        fields.push("bases");
    }
    let lines = |employee: &RunEmployee| {
        employee
            .lines()
            .iter()
            .map(|line| {
                (
                    line.rubric_id(),
                    line.nature(),
                    line.reference(),
                    line.amount(),
                )
            })
            .collect::<Vec<_>>()
    };
    if lines(before) != lines(after) {
        fields.push("lines");
    }
    fields
}

pub fn diff(before: &RunVersion, after: &RunVersion) -> Vec<EmployeeDiff> {
    let index = |version: &RunVersion| -> BTreeMap<Uuid, RunEmployee> {
        version
            .employees()
            .iter()
            .map(|employee| (employee.employee_id(), employee.clone()))
            .collect()
    };
    let old = index(before);
    let new = index(after);
    let mut ids: Vec<Uuid> = old.keys().chain(new.keys()).copied().collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| match (old.get(&id), new.get(&id)) {
            (Some(was), Some(is)) => {
                let fields = changed_fields(was, is);
                Some(EmployeeDiff {
                    employee_id: id,
                    partner_id: is.partner_id(),
                    change: if fields.is_empty() {
                        ChangeKind::Same
                    } else {
                        ChangeKind::Changed
                    },
                    fields,
                    before: Some(was.totals()),
                    after: Some(is.totals()),
                })
            }
            (Some(was), None) => Some(EmployeeDiff {
                employee_id: id,
                partner_id: was.partner_id(),
                change: ChangeKind::Removed,
                fields: Vec::new(),
                before: Some(was.totals()),
                after: None,
            }),
            (None, Some(is)) => Some(EmployeeDiff {
                employee_id: id,
                partner_id: is.partner_id(),
                change: ChangeKind::Added,
                fields: Vec::new(),
                before: None,
                after: Some(is.totals()),
            }),
            (None, None) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::enterprise::entities::run::{
        Bases, EmployeeInput, LineInput, RecordedInput, Run, RunVersion,
    };
    use crate::enterprise::value_objects::competence::Competence;
    use crate::enterprise::value_objects::kinds::{RubricNature, RunSource, RunType};

    fn employee(employee_id: Uuid, amount: i64) -> RunEmployee {
        RunEmployee::new(EmployeeInput {
            employee_id,
            partner_id: Uuid::nil(),
            job_title: "Tratorista".to_string(),
            base_salary: 100,
            monthly_hours: 22_000,
            bases: Bases {
                inss_base: 100,
                fgts_base: 100,
                fgts_amount: 8,
                irrf_base: 100,
            },
            lines: vec![LineInput {
                rubric_id: Uuid::nil(),
                nature: RubricNature::Earning,
                reference: None,
                amount,
            }],
        })
        .unwrap()
    }

    fn version(run: &Run, number: i32, employees: Vec<RunEmployee>) -> RunVersion {
        RunVersion::recorded(
            run,
            RecordedInput {
                number,
                source: RunSource::Manual,
                import_id: None,
                reported: Totals::default(),
                reason: Some("x".to_string()),
                employees,
            },
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn tells_added_removed_changed_and_same_employees_apart() {
        let run = Run::new(
            Uuid::nil(),
            Competence::of(2026, 10).unwrap(),
            RunType::Monthly,
            None,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        let (a, b, c, d) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let before = version(
            &run,
            1,
            vec![employee(a, 100), employee(b, 100), employee(c, 5)],
        );
        let after = version(
            &run,
            2,
            vec![employee(a, 100), employee(b, 150), employee(d, 7)],
        );

        let changes: Vec<(Uuid, &str, Vec<&str>)> = diff(&before, &after)
            .into_iter()
            .map(|change| (change.employee_id, change.change.as_str(), change.fields))
            .collect();

        assert_eq!(
            changes,
            [
                (a, "same", vec![]),
                (b, "changed", vec!["lines"]),
                (c, "removed", vec![]),
                (d, "added", vec![]),
            ]
        );
    }
}
