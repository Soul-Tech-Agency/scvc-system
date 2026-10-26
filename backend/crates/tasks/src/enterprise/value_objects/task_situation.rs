use chrono::NaiveDate;

use crate::enterprise::value_objects::task_status::TaskStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskSituation {
    OnSchedule,
    DueToday,
    Overdue,
    OnTime,
    Late,
}

text_enum!(TaskSituation, "situation", "Escolha a situação: em dia, vence hoje, atrasada, no prazo ou com atraso.", {
    OnSchedule => "on_schedule",
    DueToday => "due_today",
    Overdue => "overdue",
    OnTime => "on_time",
    Late => "late",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub situation: TaskSituation,
    pub days_late: Option<i64>,
}

impl TaskSituation {
    pub fn read(
        status: TaskStatus,
        deadline: Option<NaiveDate>,
        concluded_on: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Option<Reading> {
        let deadline = deadline?;
        let reading = |situation, days_late| Reading {
            situation,
            days_late,
        };
        match status {
            TaskStatus::ToDo | TaskStatus::InProgress => Some(if deadline > today {
                reading(TaskSituation::OnSchedule, None)
            } else if deadline == today {
                reading(TaskSituation::DueToday, Some(0))
            } else {
                reading(TaskSituation::Overdue, Some((today - deadline).num_days()))
            }),
            TaskStatus::Done => {
                let concluded_on = concluded_on?;
                Some(if concluded_on <= deadline {
                    reading(TaskSituation::OnTime, None)
                } else {
                    reading(
                        TaskSituation::Late,
                        Some((concluded_on - deadline).num_days()),
                    )
                })
            }
            TaskStatus::Canceled => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, value).unwrap()
    }

    fn open(deadline: u32) -> Option<Reading> {
        TaskSituation::read(TaskStatus::ToDo, Some(day(deadline)), None, day(17))
    }

    #[test]
    fn round_trips_through_its_text() {
        for situation in TaskSituation::ALL {
            assert_eq!(
                situation.as_str().parse::<TaskSituation>().unwrap(),
                *situation
            );
        }
    }

    #[test]
    fn an_open_task_due_after_today_is_on_schedule_without_days_late() {
        assert_eq!(
            open(18),
            Some(Reading {
                situation: TaskSituation::OnSchedule,
                days_late: None
            })
        );
    }

    #[test]
    fn an_open_task_due_today_is_due_today_with_zero_days_late() {
        assert_eq!(
            open(17),
            Some(Reading {
                situation: TaskSituation::DueToday,
                days_late: Some(0)
            })
        );
    }

    #[test]
    fn an_open_task_due_before_today_is_overdue_by_the_days_since() {
        assert_eq!(
            open(15),
            Some(Reading {
                situation: TaskSituation::Overdue,
                days_late: Some(2)
            })
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::InProgress, Some(day(15)), None, day(17))
                .map(|reading| reading.situation),
            Some(TaskSituation::Overdue)
        );
    }

    #[test]
    fn a_task_concluded_by_its_deadline_is_on_time_and_after_it_late() {
        assert_eq!(
            TaskSituation::read(TaskStatus::Done, Some(day(15)), Some(day(15)), day(17)),
            Some(Reading {
                situation: TaskSituation::OnTime,
                days_late: None
            })
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::Done, Some(day(15)), Some(day(16)), day(17)),
            Some(Reading {
                situation: TaskSituation::Late,
                days_late: Some(1)
            })
        );
    }

    #[test]
    fn days_late_count_across_a_month_a_year_and_a_leap_day() {
        let on = |deadline: (i32, u32, u32), today: (i32, u32, u32)| {
            TaskSituation::read(
                TaskStatus::InProgress,
                NaiveDate::from_ymd_opt(deadline.0, deadline.1, deadline.2),
                None,
                NaiveDate::from_ymd_opt(today.0, today.1, today.2).unwrap(),
            )
        };

        assert_eq!(
            on((2025, 12, 31), (2026, 1, 2)).and_then(|reading| reading.days_late),
            Some(2)
        );
        assert_eq!(
            on((2026, 9, 30), (2026, 10, 1)).and_then(|reading| reading.days_late),
            Some(1)
        );
        assert_eq!(
            on((2028, 2, 28), (2028, 3, 1)).and_then(|reading| reading.days_late),
            Some(2)
        );
    }

    #[test]
    fn an_open_task_due_tomorrow_is_still_on_schedule_and_due_today_never_overdue() {
        assert_eq!(
            TaskSituation::read(TaskStatus::InProgress, Some(day(18)), None, day(17))
                .map(|reading| reading.situation),
            Some(TaskSituation::OnSchedule)
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::InProgress, Some(day(17)), None, day(17))
                .map(|reading| reading.situation),
            Some(TaskSituation::DueToday)
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::ToDo, Some(day(16)), None, day(17))
                .map(|reading| (reading.situation, reading.days_late)),
            Some((TaskSituation::Overdue, Some(1)))
        );
    }

    #[test]
    fn a_conclusion_before_the_deadline_is_on_time_and_one_past_a_month_end_is_late() {
        assert_eq!(
            TaskSituation::read(TaskStatus::Done, Some(day(20)), Some(day(17)), day(17)),
            Some(Reading {
                situation: TaskSituation::OnTime,
                days_late: None
            })
        );
        assert_eq!(
            TaskSituation::read(
                TaskStatus::Done,
                NaiveDate::from_ymd_opt(2026, 9, 30),
                NaiveDate::from_ymd_opt(2026, 10, 1),
                day(17)
            ),
            Some(Reading {
                situation: TaskSituation::Late,
                days_late: Some(1)
            })
        );
    }

    #[test]
    fn ac3_at_22_30_in_brasilia_a_deadline_of_that_day_is_still_due_today() {
        use crate::enterprise::value_objects::brasilia::brasilia_date;

        let evening = |text: &str| {
            brasilia_date(chrono::DateTime::parse_from_rfc3339(text).unwrap().to_utc())
        };
        let at_22_30 = evening("2026-10-18T01:30:00Z");
        let at_midnight = evening("2026-10-18T03:00:00Z");
        let just_before_midnight = evening("2026-10-18T02:59:59Z");

        assert_eq!(at_22_30, day(17));
        assert_eq!(just_before_midnight, day(17));
        assert_eq!(at_midnight, day(18));
        assert_eq!(
            TaskSituation::read(TaskStatus::ToDo, Some(day(17)), None, at_22_30),
            Some(Reading {
                situation: TaskSituation::DueToday,
                days_late: Some(0)
            })
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::ToDo, Some(day(18)), None, at_22_30)
                .map(|reading| reading.situation),
            Some(TaskSituation::OnSchedule)
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::ToDo, Some(day(17)), None, at_midnight),
            Some(Reading {
                situation: TaskSituation::Overdue,
                days_late: Some(1)
            })
        );
    }

    #[test]
    fn a_done_task_is_judged_by_its_conclusion_not_by_today() {
        let reading = TaskSituation::read(TaskStatus::Done, Some(day(1)), Some(day(1)), day(17));

        assert_eq!(
            reading.map(|reading| reading.situation),
            Some(TaskSituation::OnTime)
        );
    }

    #[test]
    fn a_canceled_task_and_one_without_deadline_have_no_situation() {
        assert_eq!(
            TaskSituation::read(TaskStatus::Canceled, Some(day(15)), None, day(17)),
            None
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::ToDo, None, None, day(17)),
            None
        );
        assert_eq!(
            TaskSituation::read(TaskStatus::Done, None, Some(day(16)), day(17)),
            None
        );
    }
}
