use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{SheetSources, adjusted_punches, punch_ids};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::unique;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::{date_of, end_of, start_of};
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::time_sheet::{SheetDay, sheet_days};

const DAYS_TO_CHECK: i64 = 30;

pub struct GetTimeSheetDayRequest {
    pub date: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayEmployee {
    pub employee: Employee,
    pub name: Option<String>,
    pub day: SheetDay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayToCheck {
    pub employee_id: Uuid,
    pub employee_name: Option<String>,
    pub date: NaiveDate,
    pub long_pair: bool,
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSheetDay {
    pub date: NaiveDate,
    pub employees: Vec<DayEmployee>,
    pub to_check: Vec<DayToCheck>,
    pub adjusted: HashSet<Uuid>,
}

pub struct GetTimeSheetDayResponse {
    pub data: TimeSheetDay,
    pub server_time: DateTime<Utc>,
}

pub struct GetTimeSheetDayUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    sources: SheetSources,
}

fn by_name(name: &Option<String>, id: Uuid) -> (bool, &str, Uuid) {
    (name.is_none(), name.as_deref().unwrap_or_default(), id)
}

impl GetTimeSheetDayUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, sources: SheetSources) -> Self {
        Self {
            employee_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTimeSheetDayRequest,
    ) -> Result<GetTimeSheetDayResponse, UseCaseError> {
        actor.require("time_punch:read")?;

        let now = Utc::now();
        let today = date_of(now);
        let date = request.date.unwrap_or(today);
        let check_from = today - Duration::days(DAYS_TO_CHECK - 1);
        let company_id = actor.company_id();

        let employees = self.employee_repository.all(company_id).await?;
        let ids: Vec<Uuid> = employees.iter().map(Employee::id).collect();
        let punches = if ids.is_empty() {
            Vec::new()
        } else {
            self.sources
                .punches
                .for_pairing(
                    company_id,
                    &ids,
                    start_of(date.min(check_from)),
                    Some(end_of(date.max(today)) + Duration::hours(24)),
                )
                .await?
        };
        let mut punches_of: HashMap<Uuid, Vec<TimePunch>> = HashMap::new();
        for punch in punches {
            punches_of
                .entry(punch.employee_id())
                .or_default()
                .push(punch);
        }
        let closed: HashSet<(Uuid, Month)> = if ids.is_empty() {
            HashSet::new()
        } else {
            self.sources
                .closings
                .open_of(company_id, &ids)
                .await?
                .iter()
                .map(|closing| (closing.employee_id(), closing.month()))
                .collect()
        };
        let partner_ids = unique(employees.iter().map(Employee::partner_id));
        let names: HashMap<Uuid, String> = if partner_ids.is_empty() {
            HashMap::new()
        } else {
            self.sources
                .partners
                .find(company_id, &partner_ids)
                .await?
                .into_iter()
                .map(|(id, partner)| (id, partner.name))
                .collect()
        };

        let mut listed = Vec::new();
        let mut to_check = Vec::new();
        for employee in employees {
            let name = names.get(&employee.partner_id()).cloned();
            let mut book = sheet_days(
                punches_of
                    .get(&employee.id())
                    .map_or(&[][..], Vec::as_slice),
                now,
            );
            for (day, line) in book.range(check_from..=today) {
                if (line.has_long_pair() || line.incomplete())
                    && !closed.contains(&(employee.id(), Month::of(*day)))
                {
                    to_check.push(DayToCheck {
                        employee_id: employee.id(),
                        employee_name: name.clone(),
                        date: *day,
                        long_pair: line.has_long_pair(),
                        incomplete: line.incomplete(),
                    });
                }
            }
            let day = book.remove(&date).unwrap_or_else(|| SheetDay::empty(date));
            let shown = employee.works_on(date)
                && (employee.kind() == EmploymentKind::Registered || day.has_punches());
            if shown {
                listed.push(DayEmployee {
                    employee,
                    name,
                    day,
                });
            }
        }
        listed.sort_by(|left, right| {
            by_name(&left.name, left.employee.id()).cmp(&by_name(&right.name, right.employee.id()))
        });
        to_check.sort_by(|left, right| {
            right.date.cmp(&left.date).then_with(|| {
                by_name(&left.employee_name, left.employee_id)
                    .cmp(&by_name(&right.employee_name, right.employee_id))
            })
        });
        let adjusted = adjusted_punches(
            self.sources.punches.as_ref(),
            company_id,
            &punch_ids(listed.iter().map(|listed| &listed.day)),
        )
        .await?;

        Ok(GetTimeSheetDayResponse {
            data: TimeSheetDay {
                date,
                employees: listed,
                to_check,
                adjusted,
            },
            server_time: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_ago, member, owner};
    use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};

    fn usecase(world: &World) -> GetTimeSheetDayUseCase {
        GetTimeSheetDayUseCase::new(world.store.clone(), world.sources())
    }

    fn names(view: &TimeSheetDay) -> Vec<&str> {
        view.employees
            .iter()
            .map(|listed| listed.name.as_deref().unwrap_or("-"))
            .collect()
    }

    #[tokio::test]
    async fn registered_employees_always_appear_and_diaristas_only_when_they_punched() {
        let world = World::new();
        let day = days_ago(3);
        world.punches(&world.jose, day, &["07:58", "11:30", "13:00", "17:32"]);

        let view = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:read"]),
                GetTimeSheetDayRequest { date: Some(day) },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(names(&view), ["José da Silva", "Maria Souza"]);
        assert_eq!(view.employees[0].day.minutes(), 8 * 60 + 4);
        assert_eq!(view.employees[0].day.pairs().len(), 2);
        assert!(view.employees[1].day.pairs().is_empty());
        assert!(view.to_check.is_empty());
    }

    #[tokio::test]
    async fn a_diarista_who_punched_appears() {
        let world = World::new();
        let day = days_ago(3);
        world.punches(&world.antonio, day, &["07:00", "16:00"]);

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: Some(day) },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            names(&view),
            ["Antônio Lima", "José da Silva", "Maria Souza"]
        );
    }

    #[tokio::test]
    async fn an_employee_not_current_on_the_date_is_left_out() {
        let world = World::new();
        world.store.update_employee(world.maria.id(), |maria| {
            maria.terminate(Some(days_ago(10)), None).unwrap()
        });

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest {
                    date: Some(days_ago(3)),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(names(&view), ["José da Silva"]);
    }

    #[tokio::test]
    async fn lists_the_days_to_check_of_the_last_thirty_days_newest_first() {
        let world = World::new();
        world.punches(&world.jose, days_ago(5), &["07:58", "11:30", "13:00"]);
        world.punches(&world.antonio, days_ago(2), &["06:00", "20:00"]);
        world.punches(&world.jose, days_ago(40), &["07:00"]);

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.date, days_ago(0));
        assert_eq!(
            view.to_check,
            [
                DayToCheck {
                    employee_id: world.antonio.id(),
                    employee_name: Some("Antônio Lima".to_string()),
                    date: days_ago(2),
                    long_pair: true,
                    incomplete: false,
                },
                DayToCheck {
                    employee_id: world.jose.id(),
                    employee_name: Some("José da Silva".to_string()),
                    date: days_ago(5),
                    long_pair: false,
                    incomplete: true,
                },
            ]
        );
    }

    #[tokio::test]
    async fn a_day_in_a_closed_month_is_not_to_check() {
        let world = World::new();
        let month = Month::of(days_ago(0));
        let day = month.first_day() - Duration::days(1);
        if day < days_ago(DAYS_TO_CHECK - 1) {
            return;
        }
        world.punches(&world.jose, day, &["07:58"]);
        world.punches(&world.antonio, day, &["07:00"]);
        world.store.add_closing(
            TimeSheetClosing::new(
                NewClosing {
                    company_id: world.company_id,
                    employee_id: world.jose.id(),
                    month: Month::of(day),
                    signed_on: Some(days_ago(0)),
                    closed_by: world.manager_user,
                },
                days_ago(0),
            )
            .unwrap(),
        );

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            view.to_check
                .iter()
                .map(|check| check.employee_id)
                .collect::<Vec<_>>(),
            [world.antonio.id()]
        );
    }

    #[tokio::test]
    async fn another_company_sees_nobody_and_an_employee_is_forbidden() {
        let world = World::new();

        let elsewhere = usecase(&world)
            .handle(
                &owner(Uuid::now_v7()),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert!(elsewhere.employees.is_empty());
        assert!(matches!(
            usecase(&world)
                .handle(&world.jose_actor(), GetTimeSheetDayRequest { date: None })
                .await,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
    }

    #[tokio::test]
    async fn the_day_marks_the_adjusted_punches() {
        let world = World::new();
        let day = days_ago(3);
        let punches = world.punches(&world.jose, day, &["07:58", "11:30"]);
        world.store.add_adjustment(
            crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment::new(
                &punches[1],
                crate::enterprise::entities::time_punch_adjustment::Adjustment::Add,
                Some("Esqueceu"),
                world.manager_user,
            )
            .unwrap(),
        );

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: Some(day) },
            )
            .await
            .unwrap()
            .data;

        assert!(view.adjusted.contains(&punches[1].id()));
        assert!(!view.adjusted.contains(&punches[0].id()));
    }
}
