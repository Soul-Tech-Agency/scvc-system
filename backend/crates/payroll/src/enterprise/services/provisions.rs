use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{OpeningKind, RunType};

const RATE_SCALE: i128 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProvisionRates {
    hundredths_times_fap_scale: i128,
}

impl ProvisionRates {
    pub fn of(profile: &ChargeProfile) -> Self {
        let rates = profile.rates();
        let inss = if rates.inss_substitution.is_some() {
            0
        } else {
            i128::from(rates.employer_inss_rate.value())
        };
        let flat =
            i128::from(rates.fgts_rate.value()) + inss + i128::from(rates.third_parties_total());
        Self {
            hundredths_times_fap_scale: flat * 10_000
                + i128::from(rates.rat_rate.value()) * i128::from(rates.fap_factor.value()),
        }
    }

    pub fn charges(&self, amount: i64) -> i64 {
        half_up(
            i128::from(amount) * self.hundredths_times_fap_scale,
            RATE_SCALE,
        )
    }
}

fn half_up(value: i128, divisor: i128) -> i64 {
    let rounded = if value >= 0 {
        (value + divisor / 2) / divisor
    } else {
        -((-value + divisor / 2) / divisor)
    };
    i64::try_from(rounded).unwrap_or(if rounded > 0 { i64::MAX } else { i64::MIN })
}

pub fn variable_average(
    variable_by_month: &BTreeMap<Competence, i64>,
    competence: Competence,
) -> (i64, i64) {
    let start = competence.months_before(11).unwrap_or(competence);
    let window: Vec<i64> = variable_by_month
        .range(start..=competence)
        .map(|(_, amount)| *amount)
        .collect();
    let months = window.len() as i64;
    if months == 0 {
        return (0, 0);
    }
    let sum: i128 = window.iter().map(|amount| i128::from(*amount)).sum();
    (round_average_wide(sum, months), months)
}

fn round_average_wide(sum: i128, months: i64) -> i64 {
    if months == 0 {
        return 0;
    }
    i64::try_from((2 * sum + i128::from(months)) / (2 * i128::from(months))).unwrap_or(0)
}

#[cfg(test)]
fn round_average(sum: i64, months: i64) -> i64 {
    round_average_wide(i128::from(sum), months)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Amounts {
    pub vacation: i64,
    pub vacation_charges: i64,
    pub thirteenth: i64,
    pub thirteenth_charges: i64,
}

impl Amounts {
    pub fn total(&self) -> i64 {
        self.vacation + self.vacation_charges + self.thirteenth + self.thirteenth_charges
    }

    fn add(&mut self, other: Amounts) {
        self.vacation += other.vacation;
        self.vacation_charges += other.vacation_charges;
        self.thirteenth += other.thirteenth;
        self.thirteenth_charges += other.thirteenth_charges;
    }

    fn subtract(&mut self, other: Amounts) {
        self.vacation -= other.vacation;
        self.vacation_charges -= other.vacation_charges;
        self.thirteenth -= other.thirteenth;
        self.thirteenth_charges -= other.thirteenth_charges;
    }
}

pub fn accrual(base: i64, rates: ProvisionRates) -> Amounts {
    let vacation = half_up(i128::from(base) * 4, 36);
    let thirteenth = half_up(i128::from(base), 12);
    Amounts {
        vacation,
        vacation_charges: rates.charges(vacation),
        thirteenth,
        thirteenth_charges: rates.charges(thirteenth),
    }
}

pub fn consumption(vacation: i64, thirteenth: i64, rates: ProvisionRates) -> Amounts {
    Amounts {
        vacation,
        vacation_charges: rates.charges(vacation),
        thirteenth,
        thirteenth_charges: rates.charges(thirteenth),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthFacts {
    pub competence: Competence,
    pub base_salary: Option<i64>,
    pub variable_average: i64,
    pub months_counted: i64,
    pub consumed: Vec<(i64, i64)>,
    pub rates: ProvisionRates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub kind: OpeningKind,
    pub as_of: Competence,
    pub amount: i64,
    pub rates: ProvisionRates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Opening,
    Accrual,
    Consumption,
    ConsumptionAdjustment,
    ConsumptionReversal,
}

impl RowKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::Accrual => "accrual",
            Self::Consumption => "consumption",
            Self::ConsumptionAdjustment => "consumption_adjustment",
            Self::ConsumptionReversal => "consumption_reversal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatementRow {
    pub competence: Competence,
    pub kind: RowKind,
    pub amounts: Amounts,
    pub base_salary: Option<i64>,
    pub variable_average: i64,
    pub months_counted: i64,
    pub balance: Amounts,
    pub source: Option<RowSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSource {
    pub run_id: Uuid,
    pub run_type: RunType,
    pub version: i32,
    pub recorded_at: DateTime<Utc>,
}

fn kept(
    amounts: Amounts,
    competence: Competence,
    starts: (Option<Competence>, Option<Competence>),
) -> Amounts {
    let vacation = starts.0.is_none_or(|start| competence >= start);
    let thirteenth = starts.1.is_none_or(|start| competence >= start);
    Amounts {
        vacation: if vacation { amounts.vacation } else { 0 },
        vacation_charges: if vacation {
            amounts.vacation_charges
        } else {
            0
        },
        thirteenth: if thirteenth { amounts.thirteenth } else { 0 },
        thirteenth_charges: if thirteenth {
            amounts.thirteenth_charges
        } else {
            0
        },
    }
}

fn opening_amounts(opening: &Opening) -> Amounts {
    let charges = opening.rates.charges(opening.amount);
    match opening.kind {
        OpeningKind::VacationDue | OpeningKind::VacationProportional => Amounts {
            vacation: opening.amount,
            vacation_charges: charges,
            ..Amounts::default()
        },
        OpeningKind::ThirteenthProportional => Amounts {
            thirteenth: opening.amount,
            thirteenth_charges: charges,
            ..Amounts::default()
        },
    }
}

pub fn opening_starts(openings: &[Opening]) -> (Option<Competence>, Option<Competence>) {
    let start = |vacation: bool| {
        openings
            .iter()
            .filter(|opening| {
                matches!(opening.kind, OpeningKind::ThirteenthProportional) != vacation
            })
            .map(|opening| opening.as_of)
            .min()
    };
    (start(true), start(false))
}

pub fn statement(months: &[MonthFacts], openings: &[Opening]) -> Vec<StatementRow> {
    let starts = opening_starts(openings);
    let mut pending: Vec<&Opening> = openings.iter().collect();
    pending.sort_by_key(|opening| opening.as_of);
    let mut pending = pending.into_iter().peekable();
    let mut balance = Amounts::default();
    let mut rows = Vec::new();
    let mut open =
        |until: Option<Competence>, balance: &mut Amounts, rows: &mut Vec<StatementRow>| {
            while let Some(opening) =
                pending.next_if(|opening| until.is_none_or(|until| opening.as_of <= until))
            {
                let amounts = opening_amounts(opening);
                balance.add(amounts);
                rows.push(StatementRow {
                    competence: opening.as_of,
                    kind: RowKind::Opening,
                    amounts,
                    base_salary: None,
                    variable_average: 0,
                    months_counted: 0,
                    balance: *balance,
                    source: None,
                });
            }
        };
    let mut ordered: Vec<&MonthFacts> = months.iter().collect();
    ordered.sort_by_key(|month| month.competence);
    for month in ordered {
        open(Some(month.competence), &mut balance, &mut rows);
        if let Some(base_salary) = month.base_salary {
            let amounts = kept(
                accrual(base_salary + month.variable_average, month.rates),
                month.competence,
                starts,
            );
            if amounts != Amounts::default() {
                balance.add(amounts);
                rows.push(StatementRow {
                    competence: month.competence,
                    kind: RowKind::Accrual,
                    amounts,
                    base_salary: Some(base_salary),
                    variable_average: month.variable_average,
                    months_counted: month.months_counted,
                    balance,
                    source: None,
                });
            }
        }
        let mut consumed = Amounts::default();
        for (vacation, thirteenth) in &month.consumed {
            consumed.add(consumption(*vacation, *thirteenth, month.rates));
        }
        let consumed = kept(consumed, month.competence, starts);
        if consumed != Amounts::default() {
            balance.subtract(consumed);
            rows.push(StatementRow {
                competence: month.competence,
                kind: RowKind::Consumption,
                amounts: consumed,
                base_salary: None,
                variable_average: 0,
                months_counted: 0,
                balance,
                source: None,
            });
        }
    }
    open(None, &mut balance, &mut rows);
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionConsumption {
    pub number: i32,
    pub void: bool,
    pub recorded_at: DateTime<Utc>,
    pub vacation: i64,
    pub thirteenth: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHistory {
    pub run_id: Uuid,
    pub competence: Competence,
    pub run_type: RunType,
    pub versions: Vec<VersionConsumption>,
    pub rates: ProvisionRates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryEvent {
    pub competence: Competence,
    pub kind: RowKind,
    pub amounts: Amounts,
    pub source: RowSource,
}

fn delta(rates: ProvisionRates, before: (i64, i64), after: (i64, i64)) -> Amounts {
    Amounts {
        vacation: after.0 - before.0,
        vacation_charges: rates.charges(after.0) - rates.charges(before.0),
        thirteenth: after.1 - before.1,
        thirteenth_charges: rates.charges(after.1) - rates.charges(before.1),
    }
}

pub fn history_events(runs: &[RunHistory]) -> Vec<HistoryEvent> {
    let mut events = Vec::new();
    for run in runs {
        let mut versions = run.versions.clone();
        versions.sort_by_key(|version| version.number);
        let mut counted = (0, 0);
        for version in versions {
            let source = RowSource {
                run_id: run.run_id,
                run_type: run.run_type,
                version: version.number,
                recorded_at: version.recorded_at,
            };
            let now = if version.void {
                (0, 0)
            } else {
                (version.vacation, version.thirteenth)
            };
            let kind = if now == counted {
                None
            } else if version.void {
                Some(RowKind::ConsumptionReversal)
            } else if counted == (0, 0) {
                Some(RowKind::Consumption)
            } else {
                Some(RowKind::ConsumptionAdjustment)
            };
            if let Some(kind) = kind {
                events.push(HistoryEvent {
                    competence: run.competence,
                    kind,
                    amounts: delta(run.rates, counted, now),
                    source,
                });
            }
            counted = now;
        }
    }
    events
}

pub fn statement_with_history(
    months: &[MonthFacts],
    runs: &[RunHistory],
    openings: &[Opening],
) -> Vec<StatementRow> {
    let accruals: Vec<MonthFacts> = months
        .iter()
        .map(|month| MonthFacts {
            consumed: Vec::new(),
            ..month.clone()
        })
        .collect();
    let base = statement(&accruals, openings);
    let starts = opening_starts(openings);
    let mut events: Vec<HistoryEvent> = history_events(runs)
        .into_iter()
        .map(|event| HistoryEvent {
            amounts: kept(event.amounts, event.competence, starts),
            ..event
        })
        .filter(|event| event.amounts != Amounts::default())
        .collect();
    events.sort_by_key(|event| {
        (
            event.competence,
            event.source.recorded_at,
            event.source.version,
        )
    });
    let mut rows: Vec<StatementRow> = Vec::with_capacity(base.len() + events.len());
    let mut balance = Amounts::default();
    let mut pending = events.into_iter().peekable();
    for row in base {
        while let Some(event) = pending.next_if(|event| event.competence < row.competence) {
            balance.subtract(event.amounts);
            rows.push(event_row(event, balance));
        }
        balance.add(row.amounts);
        rows.push(StatementRow { balance, ..row });
        while let Some(event) = pending.next_if(|event| event.competence == row.competence) {
            balance.subtract(event.amounts);
            rows.push(event_row(event, balance));
        }
    }
    for event in pending {
        balance.subtract(event.amounts);
        rows.push(event_row(event, balance));
    }
    rows
}

fn event_row(event: HistoryEvent, balance: Amounts) -> StatementRow {
    StatementRow {
        competence: event.competence,
        kind: event.kind,
        amounts: event.amounts,
        base_salary: None,
        variable_average: 0,
        months_counted: 0,
        balance,
        source: Some(event.source),
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::CompanyKind;
    use uuid::Uuid;

    use super::*;

    fn farm_rates() -> ProvisionRates {
        ProvisionRates::of(&ChargeProfile::seed(
            Uuid::nil(),
            CompanyKind::Farm,
            Utc::now(),
        ))
    }

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    #[test]
    fn the_farm_charges_on_provisions_are_fgts_and_terceiros() {
        let rates = farm_rates();
        assert_eq!(rates.charges(100_000), 10_700);
        let merchant = ProvisionRates::of(&ChargeProfile::seed(
            Uuid::nil(),
            CompanyKind::GrainMerchant,
            Utc::now(),
        ));
        assert_eq!(merchant.charges(100_000), 33_800);
    }

    #[test]
    fn accrual_is_one_ninth_for_vacation_and_one_twelfth_for_the_thirteenth() {
        let amounts = accrual(351_092, farm_rates());

        assert_eq!(amounts.vacation, 39_010);
        assert_eq!(amounts.thirteenth, 29_258);
        assert_eq!(amounts.vacation_charges, 4_174);
        assert_eq!(amounts.thirteenth_charges, 3_131);
    }

    #[test]
    fn the_average_takes_up_to_twelve_months_and_rounds_half_up() {
        let mut variable = BTreeMap::new();
        let mut competence = month(2025, 10);
        for index in 0..13 {
            variable.insert(competence, if index == 0 { 1_300 } else { 100 });
            competence = competence.next().unwrap();
        }
        assert_eq!(variable_average(&variable, month(2026, 9)), (200, 12));
        assert_eq!(variable_average(&variable, month(2026, 10)), (100, 12));
        assert_eq!(variable_average(&BTreeMap::new(), month(2026, 10)), (0, 0));
        assert_eq!(round_average(5, 2), 3);
        assert_eq!(round_average(0, 0), 0);
    }

    #[test]
    fn paying_vacation_consumes_the_provision_and_the_balance_may_go_negative() {
        let rates = farm_rates();
        let october = MonthFacts {
            competence: month(2026, 10),
            base_salary: Some(190_000),
            variable_average: 0,
            months_counted: 1,
            consumed: vec![(13_382 + 95_000 + 36_127, 0)],
            rates,
        };

        let rows = statement(&[october], &[]);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, RowKind::Accrual);
        assert_eq!(rows[0].amounts.vacation, 21_111);
        assert_eq!(rows[1].kind, RowKind::Consumption);
        assert_eq!(rows[1].amounts.vacation, 144_509);
        assert_eq!(rows[1].balance.vacation, 21_111 - 144_509);
        assert!(rows[1].balance.vacation < 0);
    }

    #[test]
    fn an_opening_balance_replaces_earlier_accruals() {
        let rates = farm_rates();
        let facts = |competence, consumed| MonthFacts {
            competence,
            base_salary: Some(120_000),
            variable_average: 0,
            months_counted: 1,
            consumed: vec![(consumed, 0)],
            rates,
        };
        let opening = Opening {
            kind: OpeningKind::VacationDue,
            as_of: month(2026, 10),
            amount: 300_000,
            rates,
        };
        let thirteenth = Opening {
            kind: OpeningKind::ThirteenthProportional,
            as_of: month(2026, 11),
            amount: 50_000,
            rates,
        };
        let both = statement(
            &[
                facts(month(2026, 9), 0),
                facts(month(2026, 10), 0),
                facts(month(2026, 11), 0),
            ],
            &[opening, thirteenth],
        );
        let openings: Vec<Competence> = both
            .iter()
            .filter(|row| row.kind == RowKind::Opening)
            .map(|row| row.competence)
            .collect();
        assert_eq!(openings, [month(2026, 10), month(2026, 11)]);
        let october_accrual = both
            .iter()
            .find(|row| row.kind == RowKind::Accrual && row.competence == month(2026, 10))
            .unwrap();
        assert_eq!(october_accrual.amounts.thirteenth, 0);
        assert_eq!(october_accrual.amounts.vacation, 13_333);
        assert!(!both.iter().any(|row| row.competence == month(2026, 9)));

        let rows = statement(
            &[facts(month(2026, 9), 0), facts(month(2026, 10), 100_000)],
            &[opening],
        );

        assert_eq!(rows[0].kind, RowKind::Accrual);
        assert_eq!(
            (rows[0].amounts.vacation, rows[0].amounts.thirteenth),
            (0, 10_000)
        );
        assert_eq!(rows[1].kind, RowKind::Opening);
        assert_eq!(rows[1].amounts.vacation_charges, 32_100);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3].balance.vacation, 300_000 + 13_333 - 100_000);
    }
}
