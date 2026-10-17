use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::observation::{FUTURE_DATE, Observation};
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

        let mut needs = Needs::default();
        for observation in &observations {
            needs.observation(observation);
        }
        for sector in &not_visited {
            needs.sector_id(sector.sector_id);
        }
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
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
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
