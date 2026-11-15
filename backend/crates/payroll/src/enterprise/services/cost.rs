use uuid::Uuid;

use super::allocation::prorate;
use crate::enterprise::value_objects::kinds::{GuideComponent, GuideKind, TitleRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleFacts {
    pub role: TitleRole,
    pub total: i64,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideFacts {
    pub kind: GuideKind,
    pub lines: Vec<(GuideComponent, i64)>,
    pub titles: Vec<TitleFacts>,
}

impl GuideFacts {
    fn personnel_total(&self) -> i64 {
        self.titles
            .iter()
            .filter(|title| title.role == TitleRole::Personnel && !title.removed)
            .map(|title| title.total)
            .sum()
    }

    fn sum(&self, wanted: impl Fn(GuideComponent) -> bool) -> i64 {
        self.lines
            .iter()
            .filter(|(component, _)| wanted(*component))
            .map(|(_, amount)| *amount)
            .sum()
    }

    pub fn consistency(&self) -> Vec<RoleConsistency> {
        if self.lines.is_empty() {
            return Vec::new();
        }
        let mut roles: Vec<TitleRole> = self.titles.iter().map(|title| title.role).collect();
        roles.extend(self.lines.iter().map(|(component, _)| component.role()));
        roles.sort();
        roles.dedup();
        roles
            .into_iter()
            .map(|role| {
                let titles: i64 = self
                    .titles
                    .iter()
                    .filter(|title| title.role == role && !title.removed)
                    .map(|title| title.total)
                    .sum();
                let lines = self.sum(|component| component.role() == role);
                RoleConsistency {
                    role,
                    titles,
                    lines,
                    consistent: titles == lines,
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleConsistency {
    pub role: TitleRole,
    pub titles: i64,
    pub lines: i64,
    pub consistent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Actual {
    pub fgts: Option<i64>,
    pub employer_previdenciario: Option<i64>,
    pub employee_inss: Option<i64>,
    pub irrf: Option<i64>,
    pub no_breakdown: bool,
}

pub fn actual(guides: &[GuideFacts], run_employee_inss: i64, run_irrf: i64) -> Actual {
    let mut result = Actual::default();
    let add = |slot: &mut Option<i64>, amount: i64| *slot = Some(slot.unwrap_or(0) + amount);
    let mut unbroken_personnel = 0;
    let mut unbroken = false;
    let mut itemized_inss = false;
    let mut itemized_irrf = false;
    for guide in guides {
        let has = |wanted: fn(&GuideComponent) -> bool| {
            guide.lines.iter().any(|(component, _)| wanted(component))
        };
        if has(|component| *component == GuideComponent::Fgts) {
            add(
                &mut result.fgts,
                guide.sum(|component| component == GuideComponent::Fgts),
            );
        } else if guide.kind == GuideKind::FgtsDigital {
            add(&mut result.fgts, guide.personnel_total());
        }
        if has(|component| *component == GuideComponent::EmployeeInss) {
            itemized_inss = true;
            add(
                &mut result.employee_inss,
                guide.sum(|component| component == GuideComponent::EmployeeInss),
            );
        }
        if has(|component| *component == GuideComponent::Irrf) {
            itemized_irrf = true;
            add(
                &mut result.irrf,
                guide.sum(|component| component == GuideComponent::Irrf),
            );
        }
        if has(GuideComponent::is_employer_previdenciario) {
            add(
                &mut result.employer_previdenciario,
                guide.sum(|component| component.is_employer_previdenciario()),
            );
        } else if guide.kind == GuideKind::DctfwebDarf && guide.personnel_total() > 0 {
            unbroken = true;
            unbroken_personnel += guide.personnel_total()
                - guide.sum(|component| component.role() == TitleRole::Personnel);
        }
    }
    if unbroken {
        let deduction = if itemized_inss { 0 } else { run_employee_inss }
            + if itemized_irrf { 0 } else { run_irrf };
        add(
            &mut result.employer_previdenciario,
            unbroken_personnel - deduction,
        );
        result.no_breakdown = true;
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeMonth {
    pub employee_id: Uuid,
    pub earnings: i64,
    pub consumed: i64,
    pub inss_base: i64,
    pub inss_base_thirteenth: i64,
    pub fgts_amount: i64,
    pub provisions: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeCost {
    pub employee_id: Uuid,
    pub earnings: i64,
    pub consumed: i64,
    pub fgts: i64,
    pub previdenciario: i64,
    pub charges_on_remainder: i64,
    pub provisions: i64,
    pub cost: i64,
}

fn share_of(amount: i64, part: i64, whole: i64) -> i64 {
    if whole == 0 {
        return 0;
    }
    let value = i128::from(amount) * i128::from(part);
    let whole = i128::from(whole);
    i64::try_from((value + whole / 2) / whole).unwrap_or(0)
}

pub fn employer_costs(
    employees: &[EmployeeMonth],
    fgts_total: i64,
    previdenciario_total: i64,
    thirteenth_total: i64,
) -> Vec<EmployeeCost> {
    let mut ordered: Vec<EmployeeMonth> = employees.to_vec();
    ordered.sort_by_key(|employee| employee.employee_id);
    let fgts = prorate(
        fgts_total,
        &ordered
            .iter()
            .map(|employee| employee.fgts_amount)
            .collect::<Vec<_>>(),
    );
    let monthly = prorate(
        previdenciario_total,
        &ordered
            .iter()
            .map(|employee| employee.inss_base)
            .collect::<Vec<_>>(),
    );
    let thirteenth = prorate(
        thirteenth_total,
        &ordered
            .iter()
            .map(|employee| employee.inss_base_thirteenth)
            .collect::<Vec<_>>(),
    );
    let previdenciario: Vec<i64> = monthly
        .iter()
        .zip(&thirteenth)
        .map(|(a, b)| a + b)
        .collect();
    ordered
        .iter()
        .zip(fgts)
        .zip(previdenciario)
        .map(|((employee, fgts), previdenciario)| {
            let remainder = employee.earnings - employee.consumed;
            let charges_on_remainder =
                share_of(fgts + previdenciario, remainder, employee.earnings);
            EmployeeCost {
                employee_id: employee.employee_id,
                earnings: employee.earnings,
                consumed: employee.consumed,
                fgts,
                previdenciario,
                charges_on_remainder,
                provisions: employee.provisions,
                cost: remainder + charges_on_remainder + employee.provisions,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn darf(lines: Vec<(GuideComponent, i64)>, total: i64) -> GuideFacts {
        GuideFacts {
            kind: GuideKind::DctfwebDarf,
            lines,
            titles: vec![TitleFacts {
                role: TitleRole::Personnel,
                total,
                removed: false,
            }],
        }
    }

    #[test]
    fn a_broken_down_darf_gives_the_employer_part_and_the_withholdings_apart() {
        let guide = darf(
            vec![
                (GuideComponent::ThirdParties, 36_691),
                (GuideComponent::EmployeeInss, 172_449 - 46_495),
            ],
            36_691 + 125_954,
        );

        let actual = actual(std::slice::from_ref(&guide), 125_954, 0);

        assert_eq!(actual.employer_previdenciario, Some(36_691));
        assert_eq!(actual.employee_inss, Some(125_954));
        assert_eq!(actual.fgts, None);
        assert!(!actual.no_breakdown);
        assert!(guide.consistency().iter().all(|role| role.consistent));
    }

    #[test]
    fn a_darf_without_breakdown_deducts_the_withholdings() {
        let actual = actual(&[darf(vec![], 200_000)], 120_000, 10_000);

        assert_eq!(actual.employer_previdenciario, Some(70_000));
        assert!(actual.no_breakdown);
    }

    #[test]
    fn two_darfs_without_breakdown_deduct_the_withholdings_once() {
        let actual = actual(
            &[darf(vec![], 100_000), darf(vec![], 100_000)],
            120_000,
            10_000,
        );

        assert_eq!(actual.employer_previdenciario, Some(70_000));
        assert!(actual.no_breakdown);
    }

    #[test]
    fn a_darf_without_employer_lines_is_treated_as_without_breakdown() {
        let actual = actual(
            &[darf(
                vec![(GuideComponent::EmployeeInss, 125_954)],
                36_691 + 125_954,
            )],
            125_954,
            0,
        );

        assert_eq!(actual.employer_previdenciario, Some(36_691));
        assert_eq!(actual.employee_inss, Some(125_954));
        assert!(actual.no_breakdown);
    }

    #[test]
    fn an_fgts_guide_without_lines_counts_its_title_and_funrural_never_counts() {
        let fgts = GuideFacts {
            kind: GuideKind::FgtsDigital,
            lines: vec![],
            titles: vec![TitleFacts {
                role: TitleRole::Personnel,
                total: 110_000,
                removed: false,
            }],
        };
        let funrural = GuideFacts {
            kind: GuideKind::DctfwebDarf,
            lines: vec![
                (GuideComponent::ThirdParties, 36_691),
                (GuideComponent::FunruralProduction, 50_000),
            ],
            titles: vec![
                TitleFacts {
                    role: TitleRole::Personnel,
                    total: 36_691,
                    removed: false,
                },
                TitleFacts {
                    role: TitleRole::FunruralProduction,
                    total: 49_000,
                    removed: false,
                },
            ],
        };

        let actual = actual(&[fgts, funrural.clone()], 0, 0);

        assert_eq!(actual.fgts, Some(110_000));
        assert_eq!(actual.employer_previdenciario, Some(36_691));
        let consistency = funrural.consistency();
        assert!(
            consistency
                .iter()
                .any(|role| role.role == TitleRole::FunruralProduction && !role.consistent)
        );
        assert!(
            consistency
                .iter()
                .any(|role| role.role == TitleRole::Personnel && role.consistent)
        );
    }

    #[test]
    fn cost_is_accrual_based_and_sums_the_prorated_charges() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let employees = [
            EmployeeMonth {
                employee_id: b,
                earnings: 223_509,
                consumed: 128_509,
                inss_base: 223_509,
                inss_base_thirteenth: 0,
                fgts_amount: 17_880,
                provisions: 25_000,
            },
            EmployeeMonth {
                employee_id: a,
                earnings: 350_837,
                consumed: 0,
                inss_base: 350_837,
                inss_base_thirteenth: 0,
                fgts_amount: 28_066,
                provisions: 40_000,
            },
        ];

        let costs = employer_costs(&employees, 46_000, 15_500, 0);

        assert_eq!(costs[0].employee_id, a);
        assert_eq!(costs[0].fgts + costs[1].fgts, 46_000);
        assert_eq!(costs[0].previdenciario + costs[1].previdenciario, 15_500);
        assert_eq!(
            costs[0].charges_on_remainder,
            costs[0].fgts + costs[0].previdenciario
        );
        assert_eq!(
            costs[0].cost,
            350_837 + costs[0].charges_on_remainder + 40_000
        );
        let remainder = 223_509 - 128_509;
        assert_eq!(
            costs[1].cost,
            remainder + costs[1].charges_on_remainder + 25_000
        );
        assert!(costs[1].charges_on_remainder < costs[1].fgts + costs[1].previdenciario);
    }
}
