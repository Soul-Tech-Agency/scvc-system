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
