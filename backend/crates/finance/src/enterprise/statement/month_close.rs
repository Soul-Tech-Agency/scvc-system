use std::collections::BTreeSet;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::enterprise::entities::bank_statement::{first_day, last_day};

pub const ACCOUNT_REQUIRED_FROM_FIRST_MONTH: bool = true;

pub const STOCK_LOCK_ACTIVE: bool = false;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountTimeline {
    pub opening_on: NaiveDate,
    pub removed_on: Option<NaiveDate>,
    pub first_close_month: Option<NaiveDate>,
    pub moved_months: BTreeSet<NaiveDate>,
}

impl AccountTimeline {
    pub fn exists_in(&self, month: NaiveDate) -> bool {
        let month = first_day(month);
        let end = last_day(month);
        self.opening_on <= end
            && match self.removed_on {
                None => true,
                Some(removed_on) => removed_on > end || self.moved_months.contains(&month),
            }
    }

    pub fn required_for(&self, month: NaiveDate) -> bool {
        self.required_with(month, ACCOUNT_REQUIRED_FROM_FIRST_MONTH)
    }

    pub fn required_with(&self, month: NaiveDate, from_first_month: bool) -> bool {
        self.exists_in(month)
            && match self.first_close_month {
                None => true,
                Some(first) => !from_first_month || first <= first_day(month),
            }
    }
}

pub fn oldest_closable_month<'a>(
    timelines: impl IntoIterator<Item = &'a AccountTimeline>,
) -> Option<NaiveDate> {
    let timelines: Vec<&AccountTimeline> = timelines.into_iter().collect();
    timelines
        .iter()
        .filter_map(|timeline| timeline.first_close_month)
        .min()
        .or_else(|| {
            timelines
                .iter()
                .map(|timeline| first_day(timeline.opening_on))
                .min()
        })
}

pub fn open_required<'a, I>(accounts: I, month: NaiveDate, closed: &BTreeSet<Uuid>) -> Vec<Uuid>
where
    I: IntoIterator<Item = (Uuid, &'a AccountTimeline)>,
{
    accounts
        .into_iter()
        .filter(|(id, timeline)| timeline.required_for(month) && !closed.contains(id))
        .map(|(id, _)| id)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthCloseCause {
    LastAccount,
    Manual,
}

impl MonthCloseCause {
    pub fn as_str(&self) -> &'static str {
        match self {
            MonthCloseCause::LastAccount => "last_account",
            MonthCloseCause::Manual => "manual",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "last_account" => Some(MonthCloseCause::LastAccount),
            "manual" => Some(MonthCloseCause::Manual),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthState {
    Open,
    Closed,
    Reopened,
}

impl MonthState {
    pub fn as_str(&self) -> &'static str {
        match self {
            MonthState::Open => "open",
            MonthState::Closed => "closed",
            MonthState::Reopened => "reopened",
        }
    }

    pub fn of(reopened: impl IntoIterator<Item = bool>) -> Self {
        let mut state = MonthState::Open;
        for reopened in reopened {
            if !reopened {
                return MonthState::Closed;
            }
            state = MonthState::Reopened;
        }
        state
    }
}

#[cfg(test)]
mod tests;
