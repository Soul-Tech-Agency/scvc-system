use uuid::Uuid;

use super::*;

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn timeline(opening_on: &str) -> AccountTimeline {
    AccountTimeline {
        opening_on: day(opening_on),
        first_close_month: Some(day("2026-07-01")),
        ..AccountTimeline::default()
    }
}

const JULY: &str = "2026-07-01";

#[test]
fn a_live_account_opened_by_the_month_s_last_day_is_required() {
    assert!(timeline("2026-07-31").required_for(day(JULY)));
    assert!(timeline("2026-01-01").required_for(day("2026-07-15")));
}

#[test]
fn an_account_opened_after_the_month_is_not_required() {
    assert!(!timeline("2026-08-01").required_for(day(JULY)));
}

#[test]
fn an_account_removed_after_the_month_s_last_day_is_required() {
    let removed = AccountTimeline {
        removed_on: Some(day("2026-08-01")),
        ..timeline("2026-01-01")
    };
    assert!(removed.required_for(day(JULY)));
}

#[test]
fn an_account_removed_within_the_month_without_movement_is_not_required() {
    let removed = AccountTimeline {
        removed_on: Some(day("2026-07-31")),
        ..timeline("2026-01-01")
    };
    assert!(!removed.required_for(day(JULY)));
}

#[test]
fn an_account_removed_earlier_with_a_live_transaction_in_the_month_is_required() {
    let removed = AccountTimeline {
        removed_on: Some(day("2026-06-10")),
        moved_months: BTreeSet::from([day(JULY)]),
        ..timeline("2026-01-01")
    };
    assert!(removed.required_for(day(JULY)));
    assert!(!removed.required_for(day("2026-08-01")));
}

#[test]
fn an_account_without_a_first_month_blocks_every_month() {
    let unset = AccountTimeline {
        first_close_month: None,
        ..timeline("2026-01-01")
    };
    assert!(unset.required_with(day(JULY), true));
    assert!(unset.required_with(day(JULY), false));
}

#[test]
fn under_q23_a_an_account_is_not_required_before_its_first_month() {
    let later = AccountTimeline {
        first_close_month: Some(day("2026-09-01")),
        ..timeline("2026-01-01")
    };
    assert!(!later.required_for(day(JULY)));
    assert!(!later.required_with(day("2026-08-01"), true));
    assert!(later.required_with(day("2026-09-01"), true));
}

#[test]
fn under_q23_b_an_account_is_required_whatever_its_first_month() {
    let later = AccountTimeline {
        first_close_month: Some(day("2026-09-01")),
        ..timeline("2026-01-01")
    };
    assert!(later.required_with(day(JULY), false));
}

#[test]
fn the_oldest_closable_month_is_the_earliest_first_month_else_the_earliest_opening() {
    let unset = AccountTimeline {
        first_close_month: None,
        ..timeline("2026-03-20")
    };
    let later = AccountTimeline {
        first_close_month: Some(day("2026-09-01")),
        ..timeline("2026-02-10")
    };
    assert_eq!(
        oldest_closable_month([&unset, &timeline("2026-01-20"), &later]),
        Some(day(JULY))
    );
    assert_eq!(oldest_closable_month([&unset]), Some(day("2026-03-01")));
    assert_eq!(oldest_closable_month([]), None);
}

#[test]
fn the_month_state_is_closed_with_a_live_close_reopened_with_only_reopened_ones() {
    assert_eq!(MonthState::of([]), MonthState::Open);
    assert_eq!(MonthState::of([true, true]), MonthState::Reopened);
    assert_eq!(MonthState::of([true, false]), MonthState::Closed);
}

#[test]
fn the_close_cause_reads_back_its_text() {
    assert_eq!(
        MonthCloseCause::parse("last_account"),
        Some(MonthCloseCause::LastAccount)
    );
    assert_eq!(
        MonthCloseCause::parse("manual"),
        Some(MonthCloseCause::Manual)
    );
    assert_eq!(MonthCloseCause::LastAccount.as_str(), "last_account");
    assert_eq!(MonthCloseCause::Manual.as_str(), "manual");
    assert_eq!(MonthCloseCause::parse("other"), None);
}

struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn month(&mut self) -> NaiveDate {
        day("2026-04-01")
            .checked_add_months(chrono::Months::new(self.below(7) as u32))
            .unwrap()
    }

    fn day_in(&mut self, month: NaiveDate) -> NaiveDate {
        month + chrono::Days::new(self.below(28))
    }
}

fn reference(timeline: &AccountTimeline, month: NaiveDate, from_first_month: bool) -> bool {
    let end = last_day(month);
    timeline.opening_on <= end
        && (timeline.removed_on.is_none_or(|removed| removed > end)
            || timeline.moved_months.contains(&month))
        && (timeline.first_close_month.is_none()
            || !from_first_month
            || timeline
                .first_close_month
                .is_some_and(|first| first <= month))
}

#[test]
fn the_month_closes_iff_every_required_account_is_closed_over_generated_companies() {
    let mut seed = Seed(0x9E37_79B9_7F4A_7C15);
    for _ in 0..400 {
        let month = seed.month();
        let accounts: Vec<(Uuid, AccountTimeline)> = (0..seed.below(6) + 1)
            .map(|_| {
                let opening = seed.month();
                let timeline = AccountTimeline {
                    opening_on: seed.day_in(opening),
                    removed_on: (seed.below(3) == 0).then(|| {
                        let removed = seed.month();
                        seed.day_in(removed)
                    }),
                    first_close_month: (seed.below(4) != 0).then(|| seed.month()),
                    moved_months: (0..seed.below(3)).map(|_| seed.month()).collect(),
                };
                (Uuid::now_v7(), timeline)
            })
            .collect();
        let closed: BTreeSet<Uuid> = accounts
            .iter()
            .filter(|_| seed.below(3) != 0)
            .map(|(id, _)| *id)
            .collect();
        for from_first_month in [true, false] {
            let every_required_closed = accounts.iter().all(|(id, timeline)| {
                !reference(timeline, month, from_first_month) || closed.contains(id)
            });
            let open: Vec<Uuid> = accounts
                .iter()
                .filter(|(id, timeline)| {
                    timeline.required_with(month, from_first_month) && !closed.contains(id)
                })
                .map(|(id, _)| *id)
                .collect();
            assert_eq!(open.is_empty(), every_required_closed);
        }
        let open = open_required(
            accounts.iter().map(|(id, timeline)| (*id, timeline)),
            month,
            &closed,
        );
        let every_required_closed = accounts.iter().all(|(id, timeline)| {
            !reference(timeline, month, ACCOUNT_REQUIRED_FROM_FIRST_MONTH) || closed.contains(id)
        });
        assert_eq!(open.is_empty(), every_required_closed);
    }
}
