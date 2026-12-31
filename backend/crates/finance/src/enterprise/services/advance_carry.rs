//! #183: an advance bigger than its month's salary goes on to the next ones.
use chrono::NaiveDate;
use uuid::Uuid;

use crate::enterprise::entities::employee_payment::Deduction;

pub struct CarrySalary {
    pub id: Uuid,
    pub month: NaiveDate,
    /// What is left of it before these advances; `None` when it can't change and keeps what it took.
    pub left: Option<i64>,
}

pub struct CarryAdvance {
    pub month: NaiveDate,
    pub amount: i64,
    /// No salary takes more of it than it already has.
    pub stopped: bool,
    pub taken: Vec<Deduction>,
}

/// What each salary takes of each advance, both in the order they count, but a stopped advance first:
/// what it loses no other salary takes. At least one cent is left on a salary, none takes an advance
/// of a later month, and an advance is never taken past its amount.
pub fn carry(salaries: &[CarrySalary], advances: &[CarryAdvance]) -> Vec<Vec<Deduction>> {
    let mut takes: Vec<Vec<Deduction>> = advances
        .iter()
        .map(|advance| {
            advance
                .taken
                .iter()
                .filter(|take| {
                    salaries
                        .iter()
                        .any(|salary| salary.id == take.salary_id && salary.left.is_none())
                })
                .copied()
                .collect()
        })
        .collect();
    let mut order: Vec<usize> = (0..advances.len()).collect();
    order.sort_by_key(|index| !advances[*index].stopped);
    for salary in salaries {
        let Some(mut left) = salary.left else {
            continue;
        };
        for index in &order {
            let (advance, takes) = (&advances[*index], &mut takes[*index]);
            if advance.month > salary.month {
                continue;
            }
            let spent: i64 = takes.iter().map(|take| take.amount).sum();
            let mut amount = (advance.amount - spent).min(left - 1);
            if advance.stopped {
                let had = advance
                    .taken
                    .iter()
                    .find(|take| take.salary_id == salary.id);
                amount = amount.min(had.map_or(0, |take| take.amount));
            }
            if amount > 0 {
                left -= amount;
                takes.push(Deduction {
                    salary_id: salary.id,
                    amount,
                });
            }
        }
    }
    takes
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECEMBER: &str = "2026-12-01";
    const JANUARY: &str = "2027-01-01";
    const FEBRUARY: &str = "2027-02-01";

    fn salary(month: &str, left: Option<i64>) -> CarrySalary {
        CarrySalary {
            id: Uuid::now_v7(),
            month: month.parse().unwrap(),
            left,
        }
    }

    fn advance(month: &str, amount: i64, taken: Vec<Deduction>) -> CarryAdvance {
        CarryAdvance {
            month: month.parse().unwrap(),
            amount,
            stopped: false,
            taken,
        }
    }

    fn by_salary(salaries: &[CarrySalary], advances: &[CarryAdvance]) -> Vec<i64> {
        let takes = carry(salaries, advances);
        for (advance, takes) in advances.iter().zip(&takes) {
            assert!(takes.iter().map(|take| take.amount).sum::<i64>() <= advance.amount);
        }
        salaries
            .iter()
            .map(|salary| {
                takes
                    .iter()
                    .flatten()
                    .filter(|take| take.salary_id == salary.id)
                    .map(|take| take.amount)
                    .sum()
            })
            .collect()
    }

    #[test]
    fn each_salary_takes_what_fits_and_the_rest_goes_on() {
        for (left, amounts, expected) in [
            (
                [300_000, 300_000, 300_000],
                vec![(DECEMBER, 380_000)],
                [299_999, 80_001, 0],
            ),
            (
                [300_000, 300_000, 300_000],
                vec![(DECEMBER, 380_000), (JANUARY, 50_000)],
                [299_999, 130_001, 0],
            ),
            (
                [300_000, 300_000, 300_000],
                vec![(DECEMBER, 700_000)],
                [299_999, 299_999, 100_002],
            ),
            (
                [350_000, 350_000, 350_000],
                vec![(DECEMBER, 380_000)],
                [349_999, 30_001, 0],
            ),
            (
                [275_000, 300_000, 300_000],
                vec![(DECEMBER, 380_000)],
                [274_999, 105_001, 0],
            ),
            (
                [300_000, 300_000, 300_000],
                vec![(JANUARY, 380_000)],
                [0, 299_999, 80_001],
            ),
        ] {
            let salaries = [
                salary(DECEMBER, Some(left[0])),
                salary(JANUARY, Some(left[1])),
                salary(FEBRUARY, Some(left[2])),
            ];
            let advances: Vec<CarryAdvance> = amounts
                .into_iter()
                .map(|(month, amount)| advance(month, amount, vec![]))
                .collect();

            assert_eq!(by_salary(&salaries, &advances), expected);
        }
    }

    #[test]
    fn a_salary_that_cannot_change_keeps_what_it_took() {
        let paid = salary(JANUARY, None);
        let taken = vec![Deduction {
            salary_id: paid.id,
            amount: 80_001,
        }];
        let salaries = [
            salary(DECEMBER, Some(350_000)),
            paid,
            salary(FEBRUARY, Some(300_000)),
        ];

        assert_eq!(
            by_salary(&salaries, &[advance(DECEMBER, 380_000, taken)]),
            [299_999, 80_001, 0]
        );
    }

    #[test]
    fn a_stopped_advance_never_takes_more_than_it_had() {
        let salaries = [
            salary(DECEMBER, Some(350_000)),
            salary(JANUARY, Some(300_000)),
        ];
        let stopped = CarryAdvance {
            stopped: true,
            ..advance(
                DECEMBER,
                380_000,
                vec![Deduction {
                    salary_id: salaries[0].id,
                    amount: 299_999,
                }],
            )
        };

        assert_eq!(by_salary(&salaries, &[stopped]), [299_999, 0]);
    }

    #[test]
    fn an_advance_of_an_earlier_month_never_takes_the_place_of_a_stopped_one() {
        let salaries = [
            salary(DECEMBER, Some(300_000)),
            salary(JANUARY, Some(300_000)),
        ];
        let taken = Deduction {
            salary_id: salaries[1].id,
            amount: 250_000,
        };
        let stopped = CarryAdvance {
            stopped: true,
            ..advance(JANUARY, 250_000, vec![taken])
        };

        let takes = carry(&salaries, &[advance(DECEMBER, 400_000, vec![]), stopped]);

        assert_eq!(takes[1], [taken]);
        assert_eq!(
            takes[0].iter().map(|take| take.amount).collect::<Vec<_>>(),
            [299_999, 49_999]
        );
    }
}
