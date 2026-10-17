use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::repositories::traits::observation_repository::{
    ObservationFilter, ObservationRepository, RecordKind,
};
use crate::application::repositories::traits::sector_repository::{SectorFilter, SectorRepository};
use crate::application::repositories::traits::task_repository::{TaskFilter, TaskRepository};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::task_status::TaskStatus;

#[derive(Default)]
pub struct FakeStore {
    areas: Mutex<Vec<Area>>,
    sectors: Mutex<Vec<Sector>>,
    tasks: Mutex<Vec<Task>>,
    observations: Mutex<Vec<Observation>>,
    sequences: Mutex<HashMap<Uuid, i64>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

fn page_of<T: Clone>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let items = items
        .into_iter()
        .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
        .take(usize::try_from(page.limit()).unwrap_or(0))
        .collect();
    Page { items, total }
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

impl FakeStore {
    pub fn add_area(&self, area: Area) {
        self.areas.lock().unwrap().push(area);
    }

    pub fn add_sector(&self, sector: Sector) {
        self.sectors.lock().unwrap().push(sector);
    }

    pub fn add_task(&self, task: Task) {
        let mut sequences = self.sequences.lock().unwrap();
        let last = sequences.entry(task.company_id()).or_default();
        *last = (*last).max(task.number());
        self.tasks.lock().unwrap().push(task);
    }

    pub fn add_observation(&self, observation: Observation) {
        self.observations.lock().unwrap().push(observation);
    }

    pub fn area(&self, id: Uuid) -> Option<Area> {
        self.areas
            .lock()
            .unwrap()
            .iter()
            .find(|area| area.id() == id)
            .cloned()
    }

    pub fn sector(&self, id: Uuid) -> Option<Sector> {
        self.sectors
            .lock()
            .unwrap()
            .iter()
            .find(|sector| sector.id() == id)
            .cloned()
    }

    pub fn task(&self, id: Uuid) -> Option<Task> {
        self.tasks
            .lock()
            .unwrap()
            .iter()
            .find(|task| task.id() == id)
            .cloned()
    }

    pub fn tasks(&self) -> Vec<Task> {
        self.tasks.lock().unwrap().clone()
    }

    pub fn observation(&self, id: Uuid) -> Option<Observation> {
        self.observations
            .lock()
            .unwrap()
            .iter()
            .find(|observation| observation.id() == id)
            .cloned()
    }

    pub fn observations(&self) -> Vec<Observation> {
        self.observations.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn area_name(&self, id: Uuid) -> String {
        self.area(id)
            .map(|area| area.name().to_lowercase())
            .unwrap_or_default()
    }

    fn area_of(&self, observation: &Observation) -> Option<Uuid> {
        match observation.sector_id() {
            Some(sector_id) => self.sector(sector_id).map(|sector| sector.area_id()),
            None => observation
                .record_of()
                .task_id()
                .and_then(|task_id| self.task(task_id))
                .map(|task| task.area_id()),
        }
    }

    fn check(&self, changes: &Changes) -> Result<(), RepositoryError> {
        let mut sequences = self.sequences.lock().unwrap().clone();
        for change in &changes.tasks {
            match change {
                Stored::New(task) => {
                    let last = sequences.entry(task.company_id()).or_default();
                    if *last + 1 != task.number() {
                        return Err(conflict("task_sequences"));
                    }
                    *last = task.number();
                }
                Stored::Changed(task) => {
                    let stored = self.task(task.id()).ok_or_else(|| conflict("tasks"))?;
                    if stored.version() != task.version() {
                        return Err(conflict("tasks"));
                    }
                }
            }
        }
        for change in &changes.observations {
            if let Stored::Changed(observation) = change {
                let stored = self
                    .observation(observation.id())
                    .ok_or_else(|| conflict("observations"))?;
                if stored.version() != observation.version() {
                    return Err(conflict("observations"));
                }
            }
        }
        Ok(())
    }
}

fn upsert<T: Clone>(items: &mut Vec<T>, change: &Stored<T>, id: impl Fn(&T) -> Uuid) {
    match change {
        Stored::New(entity) => items.push(entity.clone()),
        Stored::Changed(entity) => {
            if let Some(stored) = items.iter_mut().find(|item| id(item) == id(entity)) {
                *stored = entity.clone();
            }
        }
    }
}

#[async_trait]
impl UnitOfWork for FakeStore {
    async fn commit(&self, changes: Changes) -> Result<(), RepositoryError> {
        self.check(&changes)?;
        {
            let mut areas = self.areas.lock().unwrap();
            for change in &changes.areas {
                upsert(&mut areas, change, Area::id);
            }
        }
        {
            let mut sectors = self.sectors.lock().unwrap();
            for change in &changes.sectors {
                upsert(&mut sectors, change, Sector::id);
            }
        }
        {
            let mut observations = self.observations.lock().unwrap();
            for change in changes.observations {
                let change = match change {
                    Stored::Changed(mut observation) => {
                        observation.bump_version();
                        Stored::Changed(observation)
                    }
                    new => new,
                };
                upsert(&mut observations, &change, Observation::id);
            }
        }
        for change in changes.tasks {
            match change {
                Stored::New(task) => self.add_task(task),
                Stored::Changed(mut task) => {
                    task.bump_version();
                    upsert(
                        &mut self.tasks.lock().unwrap(),
                        &Stored::Changed(task),
                        Task::id,
                    );
                }
            }
        }
        self.actions.lock().unwrap().extend(changes.actions);
        Ok(())
    }
}

#[async_trait]
impl AreaRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Area>, RepositoryError> {
        Ok(self.area(id).filter(|area| area.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Area>, RepositoryError> {
        Ok(self
            .areas
            .lock()
            .unwrap()
            .iter()
            .filter(|area| area.company_id() == company_id && ids.contains(&area.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        include_removed: bool,
        page: &PageRequest,
    ) -> Result<Page<Area>, RepositoryError> {
        let mut areas: Vec<Area> = self
            .areas
            .lock()
            .unwrap()
            .iter()
            .filter(|area| {
                area.company_id() == company_id && (include_removed || !area.is_removed())
            })
            .cloned()
            .collect();
        areas.sort_by_key(|area| (area.name().to_lowercase(), area.id()));
        Ok(page_of(areas, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.areas.lock().unwrap().iter().any(|area| {
            area.company_id() == company_id
                && !area.is_removed()
                && Some(area.id()) != except
                && area.name().to_lowercase() == name.to_lowercase()
        }))
    }
}

#[async_trait]
impl SectorRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sector>, RepositoryError> {
        Ok(self
            .sector(id)
            .filter(|sector| sector.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Sector>, RepositoryError> {
        Ok(self
            .sectors
            .lock()
            .unwrap()
            .iter()
            .filter(|sector| sector.company_id() == company_id && ids.contains(&sector.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SectorFilter,
        page: &PageRequest,
    ) -> Result<Page<Sector>, RepositoryError> {
        let search = filter.search.as_deref().map(str::to_lowercase);
        let mut sectors: Vec<Sector> = self
            .sectors
            .lock()
            .unwrap()
            .iter()
            .filter(|sector| {
                sector.company_id() == company_id
                    && (filter.include_removed || !sector.is_removed())
                    && filter
                        .area_id
                        .is_none_or(|area_id| sector.area_id() == area_id)
                    && search
                        .as_deref()
                        .is_none_or(|search| sector.name().to_lowercase().contains(search))
            })
            .cloned()
            .collect();
        sectors.sort_by_key(|sector| {
            (
                self.area_name(sector.area_id()),
                sector.name().to_lowercase(),
                sector.id(),
            )
        });
        Ok(page_of(sectors, page))
    }

    async fn active(&self, company_id: Uuid) -> Result<Vec<Sector>, RepositoryError> {
        Ok(self
            .sectors
            .lock()
            .unwrap()
            .iter()
            .filter(|sector| sector.company_id() == company_id && !sector.is_removed())
            .cloned()
            .collect())
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.sectors.lock().unwrap().iter().any(|sector| {
            sector.company_id() == company_id
                && !sector.is_removed()
                && Some(sector.id()) != except
                && sector.name().to_lowercase() == name.to_lowercase()
        }))
    }

    async fn has_active_in_area(
        &self,
        company_id: Uuid,
        area_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.sectors.lock().unwrap().iter().any(|sector| {
            sector.company_id() == company_id && sector.area_id() == area_id && !sector.is_removed()
        }))
    }
}

fn matches_task(task: &Task, filter: &TaskFilter) -> bool {
    let created_on = brasilia_date(task.created_at());
    (filter.statuses.is_empty() || filter.statuses.contains(&task.status()))
        && filter.situation.is_none_or(|situation| {
            task.reading(filter.today).map(|reading| reading.situation) == Some(situation)
        })
        && filter.area_id.is_none_or(|id| task.area_id() == id)
        && filter
            .sector_id
            .is_none_or(|id| task.sector_id() == Some(id))
        && filter
            .responsible_id
            .is_none_or(|id| task.is_responsible(id))
        && filter
            .requester_id
            .is_none_or(|id| task.requester_id() == id)
        && filter
            .priority
            .is_none_or(|priority| task.priority() == priority)
        && filter
            .any_responsible_of
            .as_ref()
            .is_none_or(|ids| ids.iter().any(|id| task.is_responsible(*id)))
        && filter.created_from.is_none_or(|from| created_on >= from)
        && filter.created_to.is_none_or(|to| created_on <= to)
        && filter.search.as_deref().is_none_or(|search| {
            search.parse::<i64>().ok() == Some(task.number())
                || task.title().to_lowercase().contains(&search.to_lowercase())
        })
}

#[async_trait]
impl TaskRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Task>, RepositoryError> {
        Ok(self.task(id).filter(|task| task.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Task>, RepositoryError> {
        Ok(self
            .tasks()
            .into_iter()
            .filter(|task| task.company_id() == company_id && ids.contains(&task.id()))
            .collect())
    }

    async fn next_number(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(self
            .sequences
            .lock()
            .unwrap()
            .get(&company_id)
            .copied()
            .unwrap_or_default()
            + 1)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaskFilter,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError> {
        let mut tasks: Vec<Task> = self
            .tasks()
            .into_iter()
            .filter(|task| task.company_id() == company_id && matches_task(task, filter))
            .collect();
        tasks.sort_by_key(|task| std::cmp::Reverse(task.number()));
        Ok(page_of(tasks, page))
    }

    async fn list_mine(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError> {
        let mut tasks: Vec<Task> = self
            .tasks()
            .into_iter()
            .filter(|task| {
                task.company_id() == company_id
                    && task.status().is_open()
                    && task.is_responsible(user_id)
            })
            .collect();
        tasks.sort_by_key(|task| {
            (
                task.deadline().is_none(),
                task.deadline(),
                task.priority().rank(),
                task.number(),
            )
        });
        Ok(page_of(tasks, page))
    }

    async fn responsible_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .tasks()
            .iter()
            .filter(|task| task.company_id() == company_id)
            .flat_map(|task| task.responsible_ids().to_vec())
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    async fn for_month(
        &self,
        company_id: Uuid,
        first_day: NaiveDate,
        _next_first_day: NaiveDate,
    ) -> Result<Vec<Task>, RepositoryError> {
        let month = Month::of(first_day);
        Ok(self
            .tasks()
            .into_iter()
            .filter(|task| {
                task.company_id() == company_id
                    && (task.status().is_open()
                        || month.contains(brasilia_date(task.created_at()))
                        || (task.status() == TaskStatus::Done
                            && task.concluded_on().is_some_and(|day| month.contains(day))))
            })
            .collect())
    }

    async fn opened_by(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Task>, RepositoryError> {
        Ok(self
            .tasks()
            .into_iter()
            .filter(|task| {
                task.company_id() == company_id
                    && matches!(task.origin(), TaskOrigin::Observation(id) if observation_ids.contains(&id))
            })
            .collect())
    }
}

#[async_trait]
impl ObservationRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Observation>, RepositoryError> {
        Ok(self
            .observation(id)
            .filter(|observation| observation.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ObservationFilter,
        page: &PageRequest,
    ) -> Result<Page<Observation>, RepositoryError> {
        let mut observations: Vec<Observation> = self
            .observations()
            .into_iter()
            .filter(|observation| {
                observation.company_id() == company_id
                    && filter.from.is_none_or(|from| observation.date() >= from)
                    && filter.to.is_none_or(|to| observation.date() <= to)
                    && filter
                        .area_id
                        .is_none_or(|area_id| self.area_of(observation) == Some(area_id))
                    && filter
                        .sector_id
                        .is_none_or(|id| observation.sector_id() == Some(id))
                    && (filter.situations.is_empty()
                        || filter.situations.contains(&observation.situation()))
                    && filter
                        .author_id
                        .is_none_or(|id| observation.author_id() == id)
                    && filter
                        .task_id
                        .is_none_or(|id| observation.record_of() == RecordOf::Task(id))
                    && filter.record_of.is_none_or(|kind| match kind {
                        RecordKind::Inspection => observation.record_of() == RecordOf::Inspection,
                        RecordKind::Task => observation.record_of().task_id().is_some(),
                    })
            })
            .collect();
        observations.sort_by_key(|observation| {
            std::cmp::Reverse((
                observation.date(),
                observation.created_at(),
                observation.id(),
            ))
        });
        Ok(page_of(observations, page))
    }

    async fn on_day(
        &self,
        company_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Observation>, RepositoryError> {
        let mut observations: Vec<Observation> = self
            .observations()
            .into_iter()
            .filter(|observation| {
                observation.company_id() == company_id && observation.date() == date
            })
            .collect();
        observations.sort_by_key(|observation| (observation.created_at(), observation.id()));
        Ok(observations)
    }

    async fn last_observed(
        &self,
        company_id: Uuid,
        until: NaiveDate,
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let mut last: HashMap<Uuid, NaiveDate> = HashMap::new();
        for observation in self.observations() {
            if observation.company_id() != company_id || observation.date() > until {
                continue;
            }
            if let Some(sector_id) = observation.sector_id() {
                let date = last.entry(sector_id).or_insert(observation.date());
                *date = (*date).max(observation.date());
            }
        }
        Ok(last)
    }
}

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        let count = |values: usize| values as i64;
        Ok(CompanyDataCounts {
            areas: count(
                self.areas
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|area| area.company_id() == company_id)
                    .count(),
            ),
            sectors: count(
                self.sectors
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|sector| sector.company_id() == company_id)
                    .count(),
            ),
            tasks: count(
                self.tasks()
                    .iter()
                    .filter(|task| task.company_id() == company_id)
                    .count(),
            ),
            observations: count(
                self.observations()
                    .iter()
                    .filter(|observation| observation.company_id() == company_id)
                    .count(),
            ),
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(false);
        }
        self.areas
            .lock()
            .unwrap()
            .retain(|area| area.company_id() != company_id);
        self.sectors
            .lock()
            .unwrap()
            .retain(|sector| sector.company_id() != company_id);
        self.tasks
            .lock()
            .unwrap()
            .retain(|task| task.company_id() != company_id);
        self.observations
            .lock()
            .unwrap()
            .retain(|observation| observation.company_id() != company_id);
        self.sequences.lock().unwrap().remove(&company_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber));
        Ok(())
    }
}
