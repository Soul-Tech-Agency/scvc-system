use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{SheetSources, adjusted_punches, punch_ids, told_of_absences};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::{closed_months_of, unique};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::{date_of, end_of, start_of};
use crate::enterprise::value_objects::collation::collation_key;
use crate::enterprise::value_objects::expected_hours::ExpectedHours;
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
    pub chosen_role: bool,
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

fn by_name(name: &Option<String>, id: Uuid) -> (bool, String, &str, Uuid) {
    let text = name.as_deref().unwrap_or_default();
    (name.is_none(), collation_key(text), text, id)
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
        let oldest_role = self
            .sources
            .punches
            .oldest_role_to_check(company_id)
            .await?
            .map_or(check_from, date_of);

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
                    start_of(date.min(check_from).min(oldest_role)),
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
        let closed = closed_months_of(self.sources.closings.as_ref(), company_id, &ids).await?;
        let schedules = self
            .sources
            .schedules
            .of_employees(company_id, &ids)
            .await?;
        let absences = self.sources.absences.of_employees(company_id, &ids).await?;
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
            let months = closed.get(&employee.id()).cloned().unwrap_or_default();
            let mut book = sheet_days(
                punches_of
                    .get(&employee.id())
                    .map_or(&[][..], Vec::as_slice),
                &months,
                now,
            );
            for (day, line) in book.range(..=today) {
                let adjustable = *day >= check_from && !months.contains(Month::of(*day));
                let long_pair = adjustable && line.has_long_pair();
                let incomplete = adjustable && line.incomplete();
                let chosen_role = line.has_role_to_check();
                if long_pair || incomplete || chosen_role {
                    to_check.push(DayToCheck {
                        employee_id: employee.id(),
                        employee_name: name.clone(),
                        date: *day,
                        long_pair,
                        incomplete,
                        chosen_role,
                    });
                }
            }
            let day = book.remove(&date).unwrap_or_else(|| SheetDay::empty(date));
            let shown =
                employee.works_on(date) && (employee.shows_without_punches() || day.has_punches());
            if shown {
                let his_schedules = schedules
                    .iter()
                    .filter(|schedule| schedule.employee_id() == employee.id())
                    .cloned()
                    .collect();
                let his_absences: Vec<_> = absences
                    .iter()
                    .filter(|absence| absence.employee_id() == employee.id())
                    .copied()
                    .collect();
                let expected =
                    ExpectedHours::new(&employee, his_schedules, &his_absences).of_day(date);
                let day = day.expecting(expected, today);
                listed.push(DayEmployee {
                    employee,
                    name,
                    day: if told_of_absences(actor) {
                        day
                    } else {
                        day.hours_only()
                    },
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
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, date, days_ago, integration, member, owner,
    };
    use crate::enterprise::entities::employee::NewEmployee;
    use crate::enterprise::entities::time_sheet_closing::{
        TimeSheetClosing, TimeSheetClosingRecord,
    };
    use crate::enterprise::value_objects::pairing::PunchRole;
    use crate::enterprise::value_objects::time_sheet::DaySituation;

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
    async fn the_choice_of_each_person_says_who_shows_without_a_punch() {
        let world = World::new();
        let day = days_ago(3);
        world.store.update_employee(world.antonio.id(), |antonio| {
            antonio.change_expected_to_punch(Some(true));
        });
        for name in [world.jose.id(), world.maria.id()] {
            world.store.update_employee(name, |employee| {
                employee.change_expected_to_punch(Some(false));
            });
        }
        world.punches(&world.jose, day, &["07:00", "16:00"]);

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
            ["Antônio Lima", "José da Silva"],
            "the diarista shows as absent, and who punched always appears"
        );
    }

    #[tokio::test]
    async fn a_pj_without_a_punch_appears_only_when_chosen_for_him() {
        let world = World::new();
        let carlos = Employee::new(NewEmployee {
            company_id: world.company_id,
            partner_id: world.carlos_partner,
            kind: Some("contractor"),
            user_id: None,
            job_title: Some("Operador"),
            admitted_on: Some(date("2024-03-01")),
            notes: None,
        })
        .unwrap();
        world.store.add_employee(carlos.clone());

        for (choice, shown) in [(None, false), (Some(true), true), (Some(false), false)] {
            world.store.update_employee(carlos.id(), |carlos| {
                carlos.change_expected_to_punch(choice);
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

            assert_eq!(names(&view).contains(&"Carlos Pereira"), shown);
        }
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
                    chosen_role: false,
                },
                DayToCheck {
                    employee_id: world.jose.id(),
                    employee_name: Some("José da Silva".to_string()),
                    date: days_ago(5),
                    long_pair: false,
                    incomplete: true,
                    chosen_role: false,
                },
            ]
        );
    }

    fn closed_on(world: &World, employee: &Employee, month: Month) {
        world.store.add_closing(
            TimeSheetClosing::restore(TimeSheetClosingRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                employee_id: employee.id(),
                month: month.first_day(),
                signed_on: days_ago(0),
                closed_by: world.manager_user,
                created_at: Utc::now(),
                reopened_at: None,
                reopened_by: None,
                reopen_reason: None,
            })
            .unwrap(),
        );
    }

    fn checked(view: &TimeSheetDay) -> Vec<Uuid> {
        view.to_check
            .iter()
            .map(|check| check.employee_id)
            .collect()
    }

    #[tokio::test]
    async fn a_role_the_employee_picked_is_to_check() {
        let world = World::new();
        world.punch_choosing(&world.jose, at(days_ago(2), "07:00"), PunchRole::Entrada);
        world.punch(&world.jose, at(days_ago(2), "11:00"));

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.to_check.len(), 1);
        assert!(view.to_check[0].chosen_role);
        assert!(!view.to_check[0].incomplete);
    }

    #[tokio::test]
    async fn a_picked_role_stays_to_check_in_a_closed_month_and_past_the_thirty_days() {
        let world = World::new();
        for day in [days_ago(2), days_ago(70)] {
            world.punch_choosing(&world.jose, at(day, "07:00"), PunchRole::Entrada);
            closed_on(&world, &world.jose, Month::of(day));
        }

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
                .map(|check| (check.date, check.chosen_role, check.incomplete))
                .collect::<Vec<_>>(),
            [(days_ago(2), true, false), (days_ago(70), true, false)]
        );
    }

    #[tokio::test]
    async fn a_day_in_a_closed_month_is_not_to_check() {
        let world = World::new();
        let day = days_ago(2);
        world.punches(&world.jose, day, &["07:58"]);
        world.punches(&world.antonio, day, &["07:00"]);
        closed_on(&world, &world.jose, Month::of(day));

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(checked(&view), [world.antonio.id()]);
    }

    #[tokio::test]
    async fn the_closing_of_one_employee_does_not_hide_the_days_of_another() {
        let world = World::new();
        let day = days_ago(2);
        world.punches(&world.jose, day, &["07:58"]);
        world.punches(&world.antonio, day, &["07:00"]);
        closed_on(&world, &world.antonio, Month::of(day));

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(checked(&view), [world.jose.id()]);
    }

    #[tokio::test]
    async fn a_reopened_month_brings_its_days_back_to_check() {
        let world = World::new();
        let day = days_ago(2);
        world.punches(&world.jose, day, &["07:58"]);
        closed_on(&world, &world.jose, Month::of(day));
        world.store.update_closing(0, |closing| {
            closing
                .reopen(world.manager_user, Some("Faltou conferir"))
                .unwrap()
        });

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(checked(&view), [world.jose.id()]);
    }

    #[tokio::test]
    async fn the_last_thirty_days_start_twenty_nine_days_before_today() {
        let world = World::new();
        world.punches(&world.jose, days_ago(29), &["07:00"]);
        world.punches(&world.antonio, days_ago(30), &["07:00"]);
        world.punches(&world.maria, days_ago(0), &["07:00"]);

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(checked(&view), [world.jose.id()]);
        assert_eq!(view.to_check[0].date, days_ago(29));
    }

    #[tokio::test]
    async fn an_entrada_open_for_less_than_a_day_is_not_to_check_yet() {
        let world = World::new();
        world.punch(&world.jose, Utc::now() - Duration::hours(2));

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert!(view.to_check.is_empty());
        let listed = view
            .employees
            .iter()
            .find(|listed| listed.employee.id() == world.jose.id())
            .unwrap();
        assert!(listed.day.pairs().iter().all(|pair| pair.in_progress()));
    }

    #[tokio::test]
    async fn a_pair_over_twelve_hours_and_an_incomplete_one_on_the_same_day_list_both_reasons() {
        let world = World::new();
        let day = days_ago(4);
        world.punches(&world.jose, day, &["06:00", "19:00", "20:00"]);

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: None },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.to_check.len(), 1);
        assert!(view.to_check[0].long_pair);
        assert!(view.to_check[0].incomplete);
    }

    #[tokio::test]
    async fn a_diarista_who_only_has_a_disregarded_punch_that_day_is_listed_without_hours() {
        let world = World::new();
        let day = days_ago(3);
        let punches = world.punches(&world.antonio, day, &["07:00"]);
        world
            .store
            .update_punch(punches[0].id(), |punch| punch.disregard().unwrap());

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest { date: Some(day) },
            )
            .await
            .unwrap()
            .data;

        let antonio = view
            .employees
            .iter()
            .find(|listed| listed.employee.id() == world.antonio.id())
            .unwrap();
        assert_eq!(antonio.day.minutes(), 0);
        assert_eq!(antonio.day.disregarded().len(), 1);
    }

    #[tokio::test]
    async fn each_one_has_what_explains_his_own_day() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);
        world.absence(&world.maria, "vacation", "2026-10-12", "2026-10-16");
        world.punches(&world.jose, date("2026-10-14"), &["08:00", "17:00"]);
        let usecase = usecase(&world);
        let actor = member(world.company_id, &["time_punch:read"]);

        for (day, jose, maria) in [
            ("2026-10-09", Some(DaySituation::Missing), None),
            (
                "2026-10-12",
                Some(DaySituation::Holiday),
                Some(DaySituation::Vacation),
            ),
            (
                "2026-10-13",
                Some(DaySituation::Missing),
                Some(DaySituation::Vacation),
            ),
            ("2026-10-14", None, Some(DaySituation::Vacation)),
            ("2026-10-18", None, None),
        ] {
            let request = GetTimeSheetDayRequest {
                date: Some(date(day)),
            };
            let view = usecase.handle(&actor, request).await.unwrap().data;

            assert_eq!(names(&view), ["José da Silva", "Maria Souza"]);
            let situations: Vec<Option<DaySituation>> = view
                .employees
                .iter()
                .map(|listed| listed.day.situation())
                .collect();
            assert_eq!(situations, [jose, maria], "{day}");
        }
        let vacation = GetTimeSheetDayRequest {
            date: Some(date("2026-10-13")),
        };
        let key = integration(world.company_id, &["time_punch:read"]);
        let view = usecase.handle(&key, vacation).await.unwrap().data;
        assert_eq!(view.employees.len(), 2);
        assert!(
            view.employees
                .iter()
                .all(|listed| listed.day.situation().is_none())
        );
    }

    #[tokio::test]
    async fn the_first_and_last_day_of_the_employment_show_him_and_the_days_around_do_not() {
        let world = World::new();
        world.store.update_employee(world.maria.id(), |maria| {
            maria.change_admission(days_ago(10));
            maria.change_termination(Some(days_ago(5)));
        });
        let usecase = usecase(&world);
        let on = |date| GetTimeSheetDayRequest { date: Some(date) };
        let actor = owner(world.company_id);
        let mut shown = Vec::new();

        for date in [days_ago(11), days_ago(10), days_ago(5), days_ago(4)] {
            let view = usecase.handle(&actor, on(date)).await.unwrap().data;
            shown.push(
                view.employees
                    .iter()
                    .any(|listed| listed.employee.id() == world.maria.id()),
            );
        }

        assert_eq!(shown, [false, true, true, false]);
    }

    #[tokio::test]
    async fn employees_are_ordered_by_the_pt_br_alphabet() {
        use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
        use shared_kernel::value_objects::PartnerType;

        let world = World::new();
        let employee = [PartnerType::Employee];
        let partners = FakePartnerDirectory::default()
            .with(
                world.company_id,
                world.jose.partner_id(),
                "Zélia Souza",
                "52998224725",
                &employee,
            )
            .with(
                world.company_id,
                world.maria.partner_id(),
                "ana Lima",
                "11144477735",
                &employee,
            )
            .with(
                world.company_id,
                world.antonio.partner_id(),
                "Ísis Alves",
                "39053344705",
                &employee,
            );
        world.punches(&world.antonio, days_ago(3), &["07:00"]);
        let sources = SheetSources {
            partners: Arc::new(partners),
            ..world.sources()
        };

        let view = GetTimeSheetDayUseCase::new(world.store.clone(), sources)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest {
                    date: Some(days_ago(3)),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(names(&view), ["ana Lima", "Ísis Alves", "Zélia Souza"]);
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

    #[tokio::test]
    async fn the_held_punch_is_an_entrada_of_its_day_in_the_day_view() {
        let world = World::new();
        let (entrada, held) = world.held_punch();

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetDayRequest {
                    date: Some(date("2025-11-01")),
                },
            )
            .await
            .unwrap()
            .data;

        let jose = view
            .employees
            .iter()
            .find(|listed| listed.employee.id() == world.jose.id())
            .unwrap();
        assert_eq!(jose.day.pairs().len(), 1);
        assert_eq!(jose.day.pairs()[0].entrada().punch_id, held.id());
        assert_eq!(jose.day.pairs()[0].saida(), None);
        assert_ne!(entrada.id(), held.id());
    }
}
