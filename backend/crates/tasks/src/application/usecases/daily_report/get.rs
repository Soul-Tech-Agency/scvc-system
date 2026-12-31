use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::observation::{FUTURE_DATE, Observation};
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::score::SectorScore;

pub struct GetDailyReportRequest {
    pub date: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPoint {
    pub point: Option<String>,
    pub observations: Vec<Observation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportSector {
    pub sector_id: Uuid,
    pub score: SectorScore,
    pub points: Vec<ReportPoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportArea {
    pub area_id: Uuid,
    pub sectors: Vec<ReportSector>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotVisited {
    pub sector_id: Uuid,
    pub last_observed_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyReport {
    pub date: NaiveDate,
    pub inspected_by: Vec<Uuid>,
    pub areas: Vec<ReportArea>,
    pub not_visited: Vec<NotVisited>,
    /// Not concluded, concluded after the day, or with an item left unchecked.
    pub routines: Vec<RoutineRun>,
}

pub struct GetDailyReportResponse {
    pub data: DailyReport,
    pub labels: Labels,
}

pub struct GetDailyReportUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
}

fn by_name(name: Option<&str>) -> (bool, String) {
    (name.is_none(), name.unwrap_or_default().to_lowercase())
}

fn points(observations: Vec<Observation>) -> Vec<ReportPoint> {
    let mut groups: BTreeMap<(bool, String, String), Vec<Observation>> = BTreeMap::new();
    for observation in observations {
        let point = observation.point().map(str::to_string);
        let key = (
            point.is_some(),
            point.as_deref().unwrap_or_default().to_lowercase(),
            point.unwrap_or_default(),
        );
        groups.entry(key).or_default().push(observation);
    }
    groups
        .into_iter()
        .map(|((named, _, point), observations)| ReportPoint {
            point: named.then_some(point),
            observations,
        })
        .collect()
}

impl GetDailyReportUseCase {
    pub fn new(lookups: Lookups, observation_repository: Arc<dyn ObservationRepository>) -> Self {
        Self {
            lookups,
            observation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDailyReportRequest,
    ) -> Result<GetDailyReportResponse, UseCaseError> {
        actor.require("observation:read")?;

        let today = today();
        if request.date > today {
            return Err(DomainError::Invalid {
                field: "date",
                message: FUTURE_DATE.to_string(),
            }
            .into());
        }
        let company_id = actor.company_id();
        let observations: Vec<Observation> = self
            .observation_repository
            .on_day(company_id, request.date)
            .await?
            .into_iter()
            .filter(|observation| observation.sector_id().is_some())
            .collect();
        let last_observed = self
            .observation_repository
            .last_observed(company_id, request.date)
            .await?;
        let not_visited: Vec<NotVisited> = self
            .lookups
            .sectors
            .active(company_id)
            .await?
            .into_iter()
            .filter_map(|sector| {
                let last = last_observed.get(&sector.id()).copied();
                sector
                    .not_visited_on(request.date, last)
                    .then_some(NotVisited {
                        sector_id: sector.id(),
                        last_observed_on: last,
                    })
            })
            .collect();

        let routines: Vec<RoutineRun> = self
            .lookups
            .runs
            .on_day(company_id, request.date)
            .await?
            .into_iter()
            .filter(|run| {
                run.conclusion.is_none()
                    || run.is_late()
                    || run.items.iter().any(|item| !item.checked)
            })
            .collect();

        let mut needs = Needs::default();
        for observation in &observations {
            needs.observation(observation);
        }
        for run in &routines {
            needs.run(run);
        }
        for sector in &not_visited {
            needs.sector_id(sector.sector_id);
        }
        needs.caller(actor.user_id());
        let labels = self.lookups.labels(company_id, &needs, today).await?;

        let mut inspected_by: Vec<Uuid> = observations.iter().map(Observation::author_id).collect();
        inspected_by.sort();
        inspected_by.dedup();
        inspected_by.sort_by_key(|id| (by_name(labels.person(*id).name.as_deref()), *id));

        let mut grouped: BTreeMap<Uuid, BTreeMap<Uuid, Vec<Observation>>> = BTreeMap::new();
        for observation in observations {
            let Some(sector) = observation.sector_id().and_then(|id| labels.sector(id)) else {
                continue;
            };
            grouped
                .entry(sector.area_id())
                .or_default()
                .entry(sector.id())
                .or_default()
                .push(observation);
        }
        let mut areas: Vec<ReportArea> = grouped
            .into_iter()
            .map(|(area_id, sectors)| {
                let mut sectors: Vec<ReportSector> = sectors
                    .into_iter()
                    .filter_map(|(sector_id, observations)| {
                        let score =
                            SectorScore::of(observations.iter().map(Observation::situation))?;
                        Some(ReportSector {
                            sector_id,
                            score,
                            points: points(observations),
                        })
                    })
                    .collect();
                sectors.sort_by_key(|sector| {
                    (
                        by_name(labels.sector(sector.sector_id).map(|sector| sector.name())),
                        sector.sector_id,
                    )
                });
                ReportArea { area_id, sectors }
            })
            .collect();
        areas.sort_by_key(|area| {
            (
                by_name(labels.area(area.area_id).map(|area| area.name())),
                area.area_id,
            )
        });
        let mut not_visited = not_visited;
        not_visited.sort_by_key(|item| {
            let sector = labels.sector(item.sector_id);
            (
                by_name(
                    sector
                        .and_then(|sector| labels.area(sector.area_id()))
                        .map(|area| area.name()),
                ),
                by_name(sector.map(|sector| sector.name())),
                item.sector_id,
            )
        });

        Ok(GetDailyReportResponse {
            data: DailyReport {
                date: request.date,
                inspected_by,
                areas,
                not_visited,
                routines,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::entities::observation::NewObservation;
    use crate::enterprise::entities::routine::Routine;
    use crate::enterprise::entities::routine_run::Conclusion;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::record_of::RecordOf;

    fn usecase(world: &World) -> GetDailyReportUseCase {
        GetDailyReportUseCase::new(world.lookups(), world.store.clone())
    }

    fn at_point(
        world: &World,
        sector_id: Uuid,
        point: Option<&str>,
        situation: ObservationSituation,
        author: Uuid,
    ) -> Observation {
        let observation = Observation::new(
            NewObservation {
                company_id: world.company_id,
                date: None,
                record_of: RecordOf::Inspection,
                sector_id: Some(sector_id),
                point,
                text: "Visto",
                situation,
                author_id: author,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(observation.clone());
        observation
    }

    #[tokio::test]
    async fn groups_the_days_observations_by_area_sector_and_point_with_each_score() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let animais = world.area("Animais");
        let deposito = world.sector(&barracao, "Depósito", 1, &[]);
        let galinheiro = world.sector(&animais, "Galinheiro", 1, &[]);
        let telhado = at_point(
            &world,
            deposito.id(),
            Some("telhado"),
            ObservationSituation::Minor,
            world.joao,
        );
        let loose = at_point(
            &world,
            deposito.id(),
            None,
            ObservationSituation::Moderate,
            world.ana,
        );
        let ok = at_point(
            &world,
            galinheiro.id(),
            None,
            ObservationSituation::Ok,
            world.ana,
        );
        world.observation(
            &galinheiro,
            days_from_today(-1),
            ObservationSituation::Severe,
        );

        let report = usecase(&world)
            .handle(
                &world.member(world.pedro, &["observation:read"]),
                GetDailyReportRequest { date: today() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(report.inspected_by, [world.ana, world.joao]);
        assert_eq!(report.areas.len(), 2);
        assert_eq!(report.areas[0].area_id, animais.id());
        assert_eq!(report.areas[0].sectors[0].score.tenths(), 50);
        assert_eq!(report.areas[0].sectors[0].points[0].observations, [ok]);
        let deposito_line = &report.areas[1].sectors[0];
        assert_eq!(deposito_line.sector_id, deposito.id());
        assert_eq!(deposito_line.score.tenths(), 35);
        assert_eq!(deposito_line.points[0].point, None);
        assert_eq!(deposito_line.points[0].observations, [loose]);
        assert_eq!(deposito_line.points[1].point.as_deref(), Some("telhado"));
        assert_eq!(deposito_line.points[1].observations, [telhado]);
        assert!(report.not_visited.is_empty());
    }

    #[tokio::test]
    async fn the_days_runs_not_done_done_late_or_with_an_item_left_come_by_title() {
        let world = World::new();
        let area = world.area("Criações");
        let joao = [PersonRef::Member(world.joao)];
        let yesterday = days_from_today(-1);
        let on_its_day = |routine: &Routine, checked: usize| {
            let mut run = RoutineRun::of(routine, yesterday);
            let ids: Vec<Uuid> = run.items.iter().map(|item| item.item_id).collect();
            let at = yesterday.and_hms_opt(15, 0, 0).unwrap().and_utc();
            let by = world.joao;
            run.conclude(&ids[..checked], Conclusion { by, at })
                .unwrap();
            world.store.add_run(run.clone());
            run
        };
        let items = ["Ração", "Água", "Ovos"];
        let item_left = on_its_day(&world.routine(&area, &joao, &items), 2);
        on_its_day(&world.routine(&area, &joao, &items), 3);
        let weigh = world.titled_routine("Aferir a balança", &area, &joao);
        let not_done = world.run(&weigh, yesterday);
        world.run(&weigh, today());
        let clean = world.titled_routine("limpar a moega", &area, &joao);
        let late = world.concluded_run(&clean, yesterday, world.joao);
        let other = World {
            store: world.store.clone(),
            ..World::new()
        };
        let theirs = other.titled_routine("Varrer", &other.area("Pátio"), &joao);
        other.run(&theirs, yesterday);

        let report = usecase(&world)
            .handle(
                &world.member(world.pedro, &["observation:read"]),
                GetDailyReportRequest { date: yesterday },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(report.routines, [not_done, late, item_left]);
    }

    #[tokio::test]
    async fn not_visited_lists_the_sectors_due_with_their_last_visit() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let galinheiro = world.sector(&barracao, "Galinheiro", 1, &[]);
        let oficina = world.sector(&barracao, "Oficina", 7, &[]);
        let mut removed = world.sector(&barracao, "Antigo", 1, &[]);
        removed.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(removed)],
                ..Changes::default()
            })
            .await
            .unwrap();
        world.observation(&galinheiro, days_from_today(-1), ObservationSituation::Ok);
        world.observation(&oficina, days_from_today(-3), ObservationSituation::Ok);

        let report = usecase(&world)
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert_eq!(
            report.not_visited,
            [NotVisited {
                sector_id: galinheiro.id(),
                last_observed_on: Some(days_from_today(-1)),
            }]
        );
        assert!(report.areas.is_empty());
        assert!(report.inspected_by.is_empty());
    }

    #[tokio::test]
    async fn an_observation_on_a_task_without_sector_stays_out() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);
        world.store.add_observation(
            Observation::new(
                NewObservation {
                    company_id: world.company_id,
                    date: None,
                    record_of: RecordOf::Task(task.id()),
                    sector_id: None,
                    point: None,
                    text: "Feito",
                    situation: ObservationSituation::Done,
                    author_id: world.joao,
                },
                today(),
            )
            .unwrap(),
        );

        let report = usecase(&world)
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert!(report.areas.is_empty());
        assert!(report.inspected_by.is_empty());
    }

    fn sector_since(
        world: &World,
        area: &crate::enterprise::entities::area::Area,
        name: &str,
        frequency_days: i32,
        days_ago: i64,
    ) -> crate::enterprise::entities::sector::Sector {
        let sector = crate::enterprise::entities::sector::Sector::restore(
            crate::enterprise::entities::sector::SectorRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                area_id: area.id(),
                name: name.to_string(),
                caretakers: Vec::new(),
                what_to_look_at: None,
                frequency_days,
                version: 0,
                created_at: chrono::Utc::now() - chrono::Duration::days(days_ago),
                deleted_at: None,
            },
        )
        .unwrap();
        world.store.add_sector(sector.clone());
        sector
    }

    #[tokio::test]
    async fn the_report_of_a_past_day_judges_falta_visitar_by_what_was_seen_up_to_that_day() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = sector_since(&world, &area, "Oficina", 3, 30);
        world.observation(&oficina, days_from_today(-10), ObservationSituation::Ok);
        world.observation(&oficina, days_from_today(-2), ObservationSituation::Minor);
        let usecase = usecase(&world);

        let before_the_visit = usecase
            .handle(
                &world.owner(),
                GetDailyReportRequest {
                    date: days_from_today(-4),
                },
            )
            .await
            .unwrap()
            .data;
        let on_the_visit = usecase
            .handle(
                &world.owner(),
                GetDailyReportRequest {
                    date: days_from_today(-2),
                },
            )
            .await
            .unwrap()
            .data;
        let two_days_after = usecase
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert_eq!(
            before_the_visit.not_visited,
            [NotVisited {
                sector_id: oficina.id(),
                last_observed_on: Some(days_from_today(-10)),
            }]
        );
        assert!(before_the_visit.areas.is_empty());
        assert!(on_the_visit.not_visited.is_empty());
        assert_eq!(on_the_visit.areas[0].sectors[0].score.tenths(), 45);
        assert!(two_days_after.not_visited.is_empty());
    }

    #[tokio::test]
    async fn the_window_closes_on_the_day_the_frequency_runs_out() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = sector_since(&world, &area, "Oficina", 7, 30);
        world.observation(&oficina, days_from_today(-9), ObservationSituation::Ok);
        let usecase = usecase(&world);
        let on = |offset: i64| GetDailyReportRequest {
            date: days_from_today(offset),
        };

        let still_covered = usecase.handle(&world.owner(), on(-3)).await.unwrap();
        let due = usecase.handle(&world.owner(), on(-2)).await.unwrap();

        assert!(still_covered.data.not_visited.is_empty());
        assert_eq!(due.data.not_visited.len(), 1);
        assert_eq!(
            due.data.not_visited[0].last_observed_on,
            Some(days_from_today(-9))
        );
    }

    #[tokio::test]
    async fn a_sector_registered_after_the_day_is_not_falta_visitar_that_day() {
        let world = World::new();
        let area = world.area("Barracão");
        sector_since(&world, &area, "Oficina", 1, 3);
        let usecase = usecase(&world);

        let before_it_existed = usecase
            .handle(
                &world.owner(),
                GetDailyReportRequest {
                    date: days_from_today(-5),
                },
            )
            .await
            .unwrap();
        let the_day_it_was_registered = usecase
            .handle(
                &world.owner(),
                GetDailyReportRequest {
                    date: days_from_today(-3),
                },
            )
            .await
            .unwrap();

        assert!(before_it_existed.data.not_visited.is_empty());
        assert_eq!(the_day_it_was_registered.data.not_visited.len(), 1);
    }

    #[tokio::test]
    async fn an_observation_on_a_task_with_a_sector_is_a_visit_and_counts_in_the_score() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 1, &[]);
        let task = world.task(&area, &[world.joao]);
        world.observation(&oficina, today(), ObservationSituation::Minor);
        let on_task = Observation::new(
            NewObservation {
                company_id: world.company_id,
                date: None,
                record_of: RecordOf::Task(task.id()),
                sector_id: Some(oficina.id()),
                point: Some("bancada"),
                text: "Bancada quebrada",
                situation: ObservationSituation::Moderate,
                author_id: world.joao,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(on_task.clone());

        let report = usecase(&world)
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert!(report.not_visited.is_empty());
        assert_eq!(report.inspected_by, [world.ana, world.joao]);
        let line = &report.areas[0].sectors[0];
        assert_eq!(line.score.tenths(), 35);
        assert_eq!(line.points[1].point.as_deref(), Some("bancada"));
        assert_eq!(line.points[1].observations, [on_task]);
    }

    #[tokio::test]
    async fn a_sector_moved_to_another_area_shows_under_the_new_one() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let animais = world.area("Animais");
        let mut galinheiro = world.sector(&barracao, "Galinheiro", 1, &[]);
        world.observation(&galinheiro, today(), ObservationSituation::Ok);
        galinheiro.move_to(animais.id());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(galinheiro.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();

        let report = usecase(&world)
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert_eq!(report.areas.len(), 1);
        assert_eq!(report.areas[0].area_id, animais.id());
        assert_eq!(report.areas[0].sectors[0].sector_id, galinheiro.id());
    }

    #[tokio::test]
    async fn a_removed_sector_keeps_what_was_seen_in_it_but_is_never_falta_visitar() {
        let world = World::new();
        let area = world.area("Barracão");
        let mut oficina = world.sector(&area, "Oficina", 1, &[]);
        let mut never_seen = world.sector(&area, "Antigo", 1, &[]);
        world.observation(&oficina, today(), ObservationSituation::Moderate);
        oficina.remove(chrono::Utc::now());
        never_seen.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![
                    Stored::Changed(oficina.clone()),
                    Stored::Changed(never_seen),
                ],
                ..Changes::default()
            })
            .await
            .unwrap();

        let report = usecase(&world)
            .handle(&world.owner(), GetDailyReportRequest { date: today() })
            .await
            .unwrap();

        assert!(report.data.not_visited.is_empty());
        assert_eq!(report.data.areas[0].sectors[0].sector_id, oficina.id());
        assert_eq!(
            report
                .labels
                .sector(oficina.id())
                .map(|sector| sector.name()),
            Some("Oficina")
        );
    }

    #[tokio::test]
    async fn another_companys_observations_never_reach_the_report() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 1, &[]);
        world.observation(&oficina, today(), ObservationSituation::Severe);

        let report = usecase(&world)
            .handle(&world.stranger(), GetDailyReportRequest { date: today() })
            .await
            .unwrap()
            .data;

        assert!(report.areas.is_empty());
        assert!(report.not_visited.is_empty());
        assert!(report.inspected_by.is_empty());
    }

    #[tokio::test]
    async fn a_key_with_observation_read_gets_the_report_and_one_without_it_does_not() {
        let world = World::new();
        let usecase = usecase(&world);

        let allowed = usecase
            .handle(
                &crate::application::usecases::fixtures::integration(
                    world.company_id,
                    &["observation:read"],
                ),
                GetDailyReportRequest { date: today() },
            )
            .await;
        let refused = usecase
            .handle(
                &crate::application::usecases::fixtures::integration(
                    world.company_id,
                    &["task:read"],
                ),
                GetDailyReportRequest { date: today() },
            )
            .await;

        assert!(allowed.is_ok());
        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }

    #[tokio::test]
    async fn the_day_before_today_and_today_itself_are_valid_dates() {
        let world = World::new();

        for offset in [0, -1, -400] {
            assert!(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        GetDailyReportRequest {
                            date: days_from_today(offset)
                        }
                    )
                    .await
                    .is_ok(),
                "{offset}"
            );
        }
    }

    #[tokio::test]
    async fn a_future_date_is_invalid_and_observation_read_is_needed() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    GetDailyReportRequest {
                        date: days_from_today(1)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "date",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["observation:create"]),
                    GetDailyReportRequest { date: today() }
                )
                .await,
            Err(UseCaseError::Forbidden("observation:read"))
        ));
    }
}
