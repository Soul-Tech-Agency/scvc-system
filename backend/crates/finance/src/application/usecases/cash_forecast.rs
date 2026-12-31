use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};

use super::document::sees_payroll;
use super::invalid;
use crate::application::repositories::traits::cash_forecast_reader::{
    CashForecastReader, ForecastAmounts, ForecastFigures,
};
use crate::enterprise::value_objects::calendar;
use crate::enterprise::value_objects::expense_periods::MAX_DAYS;
use crate::enterprise::value_objects::forecast_group::ForecastGroup;
use crate::enterprise::value_objects::money::cents;

pub struct CashForecastRequest {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub group: ForecastGroup,
}

/// What falls due in one day, week or month, and the balance expected at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForecastLine {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub amounts: ForecastAmounts,
    pub balance: i64,
}

/// `None` for what the caller has no permission to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisiblePending {
    pub purchases: Option<i64>,
    pub sales: Option<i64>,
    pub contracts_to_deliver: Option<i64>,
    pub contracts_to_receive: Option<i64>,
    pub customer_credits: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashForecast {
    pub today: NaiveDate,
    pub balance: i64,
    /// Due from today until the day before `from`: already in the lines' balances.
    pub before: ForecastAmounts,
    pub lines: Vec<ForecastLine>,
    pub lowest_on: NaiveDate,
    pub lowest_balance: i64,
    pub overdue: ForecastAmounts,
    pub undone: ForecastAmounts,
    /// Already taken off the lines, `before` and `overdue`.
    pub advances: ForecastAmounts,
    pub payroll_hidden: bool,
    pub pending: VisiblePending,
}

pub struct CashForecastResponse {
    pub data: CashForecast,
}

pub struct CashForecastUseCase {
    reader: Arc<dyn CashForecastReader>,
}

fn add(total: &mut ForecastAmounts, more: ForecastAmounts) -> Result<(), UseCaseError> {
    total.receivable = cents(i128::from(total.receivable) + i128::from(more.receivable))?;
    total.payable = cents(i128::from(total.payable) + i128::from(more.payable))?;
    Ok(())
}

impl CashForecastUseCase {
    pub fn new(reader: Arc<dyn CashForecastReader>) -> Self {
        Self { reader }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CashForecastRequest,
    ) -> Result<CashForecastResponse, UseCaseError> {
        actor.require("title:read")?;
        actor.require("account:read")?;
        let today = calendar::today();
        check(&request, today)?;
        let figures = self
            .reader
            .read(
                actor.company_id(),
                today,
                request.to,
                sees_payroll(actor),
                actor.has("contract:read"),
            )
            .await?;
        Ok(CashForecastResponse {
            data: forecast(actor, today, request, figures)?,
        })
    }
}

fn check(request: &CashForecastRequest, today: NaiveDate) -> Result<(), UseCaseError> {
    if request.from < today {
        return Err(invalid("from", "A previsão começa hoje ou depois de hoje."));
    }
    if request.to < request.from {
        return Err(invalid("to", "A data final não pode ser antes da inicial."));
    }
    if (request.to - today).num_days() >= MAX_DAYS {
        return Err(invalid("to", "Escolha uma data final de até um ano."));
    }
    Ok(())
}

fn forecast(
    actor: &Actor,
    today: NaiveDate,
    request: CashForecastRequest,
    figures: ForecastFigures,
) -> Result<CashForecast, UseCaseError> {
    let mut balance = i128::from(figures.balance);
    let mut lowest = (today, balance);
    let mut before = ForecastAmounts::default();
    let mut lines: Vec<ForecastLine> = Vec::new();
    for (due_on, amounts) in figures.due {
        balance += i128::from(amounts.receivable) - i128::from(amounts.payable);
        if balance < lowest.1 {
            lowest = (due_on, balance);
        }
        if due_on < request.from {
            add(&mut before, amounts)?;
            continue;
        }
        let (first, last) = request.group.span(due_on);
        let from = first.max(request.from);
        match lines.last_mut().filter(|line| line.from == from) {
            Some(line) => {
                add(&mut line.amounts, amounts)?;
                line.balance = cents(balance)?;
            }
            None => lines.push(ForecastLine {
                from,
                to: last.min(request.to),
                amounts,
                balance: cents(balance)?,
            }),
        }
    }
    let pending = figures.pending;
    let shown = |permission: &str, count: i64| actor.has(permission).then_some(count);
    Ok(CashForecast {
        today,
        balance: figures.balance,
        before,
        lines,
        lowest_on: lowest.0,
        lowest_balance: cents(lowest.1)?,
        overdue: figures.overdue,
        undone: figures.undone,
        advances: figures.advances,
        payroll_hidden: figures.payroll_hidden,
        pending: VisiblePending {
            purchases: shown("purchase:read", pending.purchases),
            sales: shown("sale:read", pending.sales),
            contracts_to_deliver: shown("contract:read", pending.contracts_to_deliver),
            contracts_to_receive: shown("contract:read", pending.contracts_to_receive),
            customer_credits: pending.customer_credits,
        },
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use async_trait::async_trait;
    use chrono::Days;
    use shared_kernel::{DomainError, RepositoryError};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::cash_forecast_reader::ForecastPending;

    type Asked = (Uuid, NaiveDate, NaiveDate, bool, bool);

    #[derive(Default)]
    struct FakeReader {
        asked: Mutex<Vec<Asked>>,
    }

    #[async_trait]
    impl CashForecastReader for FakeReader {
        async fn read(
            &self,
            company_id: Uuid,
            today: NaiveDate,
            until: NaiveDate,
            sees_payroll: bool,
            sees_advances: bool,
        ) -> Result<ForecastFigures, RepositoryError> {
            self.asked.lock().unwrap().push((
                company_id,
                today,
                until,
                sees_payroll,
                sees_advances,
            ));
            Ok(ForecastFigures::default())
        }
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn owes(receivable: i64, payable: i64) -> ForecastAmounts {
        ForecastAmounts {
            receivable,
            payable,
        }
    }

    fn member(granted: &[&str]) -> Actor {
        let granted: BTreeSet<String> = granted.iter().map(|code| code.to_string()).collect();
        Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, granted)
    }

    fn owner() -> Actor {
        Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new())
    }

    fn figures() -> ForecastFigures {
        ForecastFigures {
            balance: 10_000,
            due: [
                (date("2027-01-04"), owes(0, 12_000)),
                (date("2027-01-06"), owes(5_000, 0)),
                (date("2027-01-12"), owes(7_000, 1_000)),
                (date("2027-02-01"), owes(0, 500)),
            ]
            .into(),
            overdue: owes(900, 300),
            pending: ForecastPending {
                purchases: 1,
                sales: 2,
                contracts_to_deliver: 3,
                contracts_to_receive: 4,
                customer_credits: 5,
            },
            ..ForecastFigures::default()
        }
    }

    fn asked(from: &str, to: &str, group: ForecastGroup) -> CashForecastRequest {
        CashForecastRequest {
            from: date(from),
            to: date(to),
            group,
        }
    }

    fn lines(request: CashForecastRequest) -> Vec<(String, String, i64, i64, i64)> {
        forecast(&owner(), date("2027-01-04"), request, figures())
            .unwrap()
            .lines
            .into_iter()
            .map(|line| {
                (
                    line.from.to_string(),
                    line.to.to_string(),
                    line.amounts.receivable,
                    line.amounts.payable,
                    line.balance,
                )
            })
            .collect()
    }

    fn line(from: &str, to: &str, figures: [i64; 3]) -> (String, String, i64, i64, i64) {
        let [receivable, payable, balance] = figures;
        (from.into(), to.into(), receivable, payable, balance)
    }

    #[test]
    fn each_day_week_or_month_has_what_falls_due_and_the_balance_after_it() {
        assert_eq!(
            lines(asked("2027-01-04", "2027-02-10", ForecastGroup::Day)),
            [
                line("2027-01-04", "2027-01-04", [0, 12_000, -2_000]),
                line("2027-01-06", "2027-01-06", [5_000, 0, 3_000]),
                line("2027-01-12", "2027-01-12", [7_000, 1_000, 9_000]),
                line("2027-02-01", "2027-02-01", [0, 500, 8_500]),
            ]
        );
        assert_eq!(
            lines(asked("2027-01-04", "2027-02-10", ForecastGroup::Week)),
            [
                line("2027-01-04", "2027-01-10", [5_000, 12_000, 3_000]),
                line("2027-01-11", "2027-01-17", [7_000, 1_000, 9_000]),
                line("2027-02-01", "2027-02-07", [0, 500, 8_500]),
            ]
        );
        assert_eq!(
            lines(asked("2027-01-04", "2027-02-10", ForecastGroup::Month)),
            [
                line("2027-01-04", "2027-01-31", [12_000, 13_000, 9_000]),
                line("2027-02-01", "2027-02-10", [0, 500, 8_500]),
            ]
        );
    }

    #[test]
    fn the_lowest_balance_is_of_a_day_even_when_the_lines_are_months() {
        let request = asked("2027-01-04", "2027-02-10", ForecastGroup::Month);
        let found = forecast(&owner(), date("2027-01-04"), request, figures()).unwrap();

        assert_eq!(
            (found.lowest_on, found.lowest_balance),
            (date("2027-01-04"), -2_000)
        );
        assert_eq!(found.balance, 10_000);
        assert_eq!(found.overdue, owes(900, 300));
    }

    #[test]
    fn what_falls_due_before_the_first_day_asked_is_told_apart_and_stays_in_the_balance() {
        let request = asked("2027-01-10", "2027-01-31", ForecastGroup::Week);
        let found = forecast(&owner(), date("2027-01-04"), request, figures()).unwrap();

        assert_eq!(found.before, owes(5_000, 12_000));
        assert_eq!(found.lines[0].balance, 9_000);
    }

    #[test]
    fn what_waits_for_a_price_shows_only_to_who_reads_it() {
        let request = asked("2027-01-04", "2027-01-31", ForecastGroup::Day);
        let reader = member(&["title:read", "account:read", "sale:read"]);
        let found = forecast(&reader, date("2027-01-04"), request, figures()).unwrap();

        assert_eq!(
            found.pending,
            VisiblePending {
                purchases: None,
                sales: Some(2),
                contracts_to_deliver: None,
                contracts_to_receive: None,
                customer_credits: 5,
            }
        );
    }

    #[tokio::test]
    async fn it_needs_both_permissions_and_tells_the_reader_who_sees_the_payroll_and_the_advances()
    {
        let today = calendar::today();
        let reader = Arc::new(FakeReader::default());
        let usecase = CashForecastUseCase::new(reader.clone());
        let ask = || CashForecastRequest {
            from: today,
            to: today,
            group: ForecastGroup::Day,
        };

        for granted in [&["title:read"], &["account:read"]] {
            let refused = usecase.handle(&member(granted), ask()).await;
            assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        }
        assert!(reader.asked.lock().unwrap().is_empty());

        let clerk = member(&["title:read", "account:read"]);
        let payroll = member(&["title:read", "account:read", "payroll:read"]);
        let contracts = member(&["title:read", "account:read", "contract:read"]);
        for (actor, payroll, advances) in [
            (&clerk, false, false),
            (&payroll, true, false),
            (&contracts, false, true),
            (&owner(), true, true),
        ] {
            usecase.handle(actor, ask()).await.unwrap();
            assert_eq!(
                reader.asked.lock().unwrap().pop(),
                Some((actor.company_id(), today, today, payroll, advances))
            );
        }
    }

    #[test]
    fn the_dates_start_today_and_end_within_a_year() {
        let today = date("2027-01-04");
        let field = |from: NaiveDate, to: NaiveDate| {
            let request = CashForecastRequest {
                from,
                to,
                group: ForecastGroup::Day,
            };
            match check(&request, today) {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => Some(field),
                _ => None,
            }
        };

        assert_eq!(field(today, today), None);
        assert_eq!(field(today, today + Days::new(365)), None);
        assert_eq!(field(today, today + Days::new(366)), Some("to"));
        assert_eq!(field(today - Days::new(1), today), Some("from"));
        assert_eq!(field(today + Days::new(2), today), Some("to"));
    }
}
