use chrono::NaiveDate;

use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskFacts {
    pub status: TaskStatus,
    pub deadline: Option<NaiveDate>,
    pub concluded_on: Option<NaiveDate>,
    pub created_on: NaiveDate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Figures {
    pub open: i64,
    pub overdue: i64,
    pub due_today: i64,
    pub created_in_month: i64,
    pub concluded_in_month: i64,
    concluded_with_deadline: i64,
    concluded_on_time: i64,
}

impl Figures {
    pub fn count(&mut self, facts: &TaskFacts, month: Month, today: NaiveDate) {
        if facts.status.is_open() {
            self.open += 1;
            match TaskSituation::read(facts.status, facts.deadline, None, today)
                .map(|reading| reading.situation)
            {
                Some(TaskSituation::Overdue) => self.overdue += 1,
                Some(TaskSituation::DueToday) => self.due_today += 1,
                _ => {}
            }
        }
        if month.contains(facts.created_on) {
            self.created_in_month += 1;
        }
        if let (TaskStatus::Done, Some(concluded_on)) = (facts.status, facts.concluded_on)
            && month.contains(concluded_on)
        {
            self.concluded_in_month += 1;
            if let Some(deadline) = facts.deadline {
                self.concluded_with_deadline += 1;
                if concluded_on <= deadline {
                    self.concluded_on_time += 1;
                }
            }
        }
    }

    pub fn on_time_percent(&self) -> Option<i64> {
        (self.concluded_with_deadline > 0).then(|| {
            (200 * self.concluded_on_time + self.concluded_with_deadline)
                / (2 * self.concluded_with_deadline)
        })
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, value).unwrap()
    }

    fn october() -> Month {
        Month::of(day(10, 1))
    }

    fn facts(
        status: TaskStatus,
        deadline: Option<NaiveDate>,
        concluded_on: Option<NaiveDate>,
        created_on: NaiveDate,
    ) -> TaskFacts {
        TaskFacts {
            status,
            deadline,
            concluded_on,
            created_on,
        }
    }

    #[test]
    fn ten_created_and_eight_concluded_six_with_deadline_five_on_time_give_83_percent() {
        let mut figures = Figures::default();
        let today = day(10, 17);
        for index in 0..8 {
            let deadline = match index {
                0..5 => Some(day(10, 20)),
                5 => Some(day(10, 2)),
                _ => None,
            };
            figures.count(
                &facts(TaskStatus::Done, deadline, Some(day(10, 10)), day(10, 1)),
                october(),
                today,
            );
        }
        for _ in 0..2 {
            figures.count(
                &facts(TaskStatus::ToDo, None, None, day(10, 3)),
                october(),
                today,
            );
        }

        assert_eq!(figures.created_in_month, 10);
        assert_eq!(figures.concluded_in_month, 8);
        assert_eq!(figures.on_time_percent(), Some(83));
        assert_eq!(figures.open, 2);
    }

    #[test]
    fn open_counts_overdue_and_due_today_as_of_now() {
        let mut figures = Figures::default();
        let today = day(10, 17);
        for deadline in [day(10, 15), day(10, 17), day(10, 18)] {
            figures.count(
                &facts(TaskStatus::InProgress, Some(deadline), None, day(9, 1)),
                october(),
                today,
            );
        }

        assert_eq!(
            (figures.open, figures.overdue, figures.due_today),
            (3, 1, 1)
        );
        assert_eq!(figures.created_in_month, 0);
    }

    #[test]
    fn a_canceled_task_counts_only_as_created() {
        let mut figures = Figures::default();
        figures.count(
            &facts(TaskStatus::Canceled, Some(day(10, 1)), None, day(10, 2)),
            october(),
            day(10, 17),
        );

        assert_eq!(figures.created_in_month, 1);
        assert_eq!(figures.open, 0);
        assert_eq!(figures.on_time_percent(), None);
    }

    #[test]
    fn half_a_percent_rounds_up() {
        let mut figures = Figures::default();
        for (deadline, concluded) in [
            (day(10, 10), day(10, 10)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
            (day(10, 10), day(10, 11)),
        ] {
            figures.count(
                &facts(TaskStatus::Done, Some(deadline), Some(concluded), day(9, 1)),
                october(),
                day(10, 17),
            );
        }

        assert_eq!(figures.on_time_percent(), Some(13));
    }

    fn percent_of(on_time: usize, late: usize) -> Option<i64> {
        let mut figures = Figures::default();
        for index in 0..(on_time + late) {
            let concluded = if index < on_time {
                day(10, 10)
            } else {
                day(10, 11)
            };
            figures.count(
                &facts(
                    TaskStatus::Done,
                    Some(day(10, 10)),
                    Some(concluded),
                    day(9, 1),
                ),
                october(),
                day(10, 17),
            );
        }
        figures.on_time_percent()
    }

    #[test]
    fn the_share_on_time_is_a_whole_percent_rounded_half_up() {
        assert_eq!(percent_of(0, 0), None);
        assert_eq!(percent_of(0, 3), Some(0));
        assert_eq!(percent_of(3, 0), Some(100));
        assert_eq!(percent_of(1, 2), Some(33));
        assert_eq!(percent_of(2, 1), Some(67));
        assert_eq!(percent_of(3, 5), Some(38));
        assert_eq!(percent_of(5, 1), Some(83));
    }

    #[test]
    fn concluded_without_a_deadline_counts_as_concluded_but_not_in_the_share() {
        let mut figures = Figures::default();
        figures.count(
            &facts(TaskStatus::Done, None, Some(day(10, 5)), day(9, 1)),
            october(),
            day(10, 17),
        );

        assert_eq!(figures.concluded_in_month, 1);
        assert_eq!(figures.on_time_percent(), None);
    }

    #[test]
    fn the_first_and_last_days_of_the_month_belong_to_it_and_their_neighbours_do_not() {
        let mut figures = Figures::default();
        for (created, concluded) in [
            (day(9, 30), day(9, 30)),
            (day(10, 1), day(10, 1)),
            (day(10, 31), day(10, 31)),
            (day(11, 1), day(11, 1)),
        ] {
            figures.count(
                &facts(TaskStatus::Done, None, Some(concluded), created),
                october(),
                day(11, 5),
            );
        }

        assert_eq!(figures.created_in_month, 2);
        assert_eq!(figures.concluded_in_month, 2);
    }

    #[test]
    fn an_open_task_without_a_deadline_is_open_but_never_late() {
        let mut figures = Figures::default();
        figures.count(
            &facts(TaskStatus::ToDo, None, None, day(10, 3)),
            october(),
            day(10, 17),
        );

        assert_eq!(
            (figures.open, figures.overdue, figures.due_today),
            (1, 0, 0)
        );
    }

    #[test]
    fn a_conclusion_in_another_month_is_not_counted() {
        let mut figures = Figures::default();
        figures.count(
            &facts(
                TaskStatus::Done,
                Some(day(9, 30)),
                Some(day(9, 29)),
                day(9, 1),
            ),
            october(),
            day(10, 17),
        );

        assert!(figures.is_empty());
    }
}
