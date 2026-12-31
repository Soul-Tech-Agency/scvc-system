use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{CallerKind, Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::attachment_repository::{
    Added, AttachmentRepository,
};
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::repositories::traits::observation_repository::{
    ObservationFilter, ObservationRepository, RecordKind,
};
use crate::application::repositories::traits::routine_repository::{
    RoutineFilter, RoutineRepository,
};
use crate::application::repositories::traits::routine_run_repository::{
    RoutineRunFilter, RoutineRunRepository,
};
use crate::application::repositories::traits::sector_repository::{SectorFilter, SectorRepository};
use crate::application::repositories::traits::task_repository::{
    TaskFilter, TaskNotice, TaskRepository,
};
use crate::application::repositories::traits::task_step_repository::TaskStepRepository;
use crate::application::repositories::traits::unit_of_work::{
    Changes, ROUTINE_LIMIT_CONFLICT, Stored, UnitOfWork,
};
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::attachment::Attachment;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::routine::{MAX_ACTIVE_ROUTINES, Routine};
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;
use crate::enterprise::entities::task_step::{MAX_STEPS, StepMove, TaskStep, moved};
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::person_ref::Me;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::task_status::TaskStatus;

/// A responsible given to a task through `commit`; one added by a fixture has none.
struct Assignment {
    task_id: Uuid,
    person: PersonRef,
    by: Option<Uuid>,
    seen: bool,
}

#[derive(Default)]
pub struct FakeStore {
    assignments: Mutex<Vec<Assignment>>,
    areas: Mutex<Vec<Area>>,
    sectors: Mutex<Vec<Sector>>,
    tasks: Mutex<Vec<Task>>,
    observations: Mutex<Vec<Observation>>,
    attachments: Mutex<Vec<Attachment>>,
    steps: Mutex<Vec<TaskStep>>,
    routines: Mutex<Vec<Routine>>,
    runs: Mutex<Vec<RoutineRun>>,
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

    pub fn add_attachment(&self, attachment: Attachment) {
        self.attachments.lock().unwrap().push(attachment);
    }

    pub fn attachments(&self) -> Vec<Attachment> {
        self.attachments.lock().unwrap().clone()
    }

    pub fn add_step(&self, step: TaskStep) {
        self.steps.lock().unwrap().push(step);
    }

    pub fn steps(&self) -> Vec<TaskStep> {
        self.steps.lock().unwrap().clone()
    }

    pub fn add_routine(&self, routine: Routine) {
        self.routines.lock().unwrap().push(routine);
    }

    pub fn routines(&self) -> Vec<Routine> {
        self.routines.lock().unwrap().clone()
    }

    pub fn routine(&self, id: Uuid) -> Option<Routine> {
        self.routines()
            .into_iter()
            .find(|routine| routine.id() == id)
    }

    pub fn add_run(&self, run: RoutineRun) {
        self.runs.lock().unwrap().push(run);
    }

    pub fn runs(&self) -> Vec<RoutineRun> {
        self.runs.lock().unwrap().clone()
    }

    pub fn run(&self, id: Uuid) -> Option<RoutineRun> {
        self.runs().into_iter().find(|run| run.id == id)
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

    fn assign(&self, task: &Task, people: &[PersonRef], by: Option<Uuid>, without_login: &[Uuid]) {
        self.assignments.lock().unwrap().extend(
            people
                .iter()
                .filter(|person| {
                    person
                        .partner_id()
                        .is_none_or(|id| !without_login.contains(&id))
                })
                .map(|person| Assignment {
                    task_id: task.id(),
                    person: *person,
                    by,
                    seen: false,
                }),
        );
    }

    fn reassign(
        &self,
        task: &Task,
        by: Option<Uuid>,
        linked: &[(Uuid, Uuid)],
        without_login: &[Uuid],
    ) {
        let now = |person: PersonRef| match person {
            PersonRef::Member(id) if !task.responsibles().contains(&person) => linked
                .iter()
                .find(|(user_id, _)| *user_id == id)
                .map_or(person, |(_, partner_id)| PersonRef::Employee(*partner_id)),
            _ => person,
        };
        let stored: Vec<PersonRef> = self
            .task(task.id())
            .iter()
            .flat_map(|task| task.responsibles().iter().copied().map(now))
            .collect();
        self.assignments.lock().unwrap().retain_mut(|assignment| {
            if assignment.task_id != task.id() {
                return true;
            }
            assignment.person = now(assignment.person);
            task.responsibles().contains(&assignment.person)
        });
        let added: Vec<PersonRef> = task
            .responsibles()
            .iter()
            .filter(|person| !stored.contains(person))
            .copied()
            .collect();
        self.assign(task, &added, by, without_login);
    }

    fn unseen_by(&self, me: &Me) -> HashSet<Uuid> {
        self.assignments
            .lock()
            .unwrap()
            .iter()
            .filter(|assignment| {
                !assignment.seen && assignment.by != Some(me.user_id) && me.is(assignment.person)
            })
            .map(|assignment| assignment.task_id)
            .collect()
    }

    fn open_tasks_of(&self, company_id: Uuid, me: &Me) -> Vec<Task> {
        self.tasks()
            .into_iter()
            .filter(|task| {
                task.company_id() == company_id
                    && task.status().is_open()
                    && task.is_responsible(me)
            })
            .collect()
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
                .and_then(|task| task.area_id()),
        }
    }

    fn check_areas_and_sectors(&self, changes: &Changes) -> Result<(), RepositoryError> {
        let mut areas = self.areas.lock().unwrap().clone();
        let mut sectors = self.sectors.lock().unwrap().clone();
        for change in &changes.areas {
            let area = match change {
                Stored::New(area) => {
                    areas.push(area.clone());
                    area
                }
                Stored::Changed(area) => {
                    let stored = areas.iter_mut().find(|stored| stored.id() == area.id());
                    match stored {
                        Some(stored) if !stored.is_removed() => *stored = area.clone(),
                        _ => return Err(conflict("areas")),
                    }
                    if area.is_removed()
                        && sectors
                            .iter()
                            .any(|sector| sector.area_id() == area.id() && !sector.is_removed())
                    {
                        return Err(conflict("sectors_area_id_active"));
                    }
                    area
                }
            };
            let repeated = areas.iter().any(|other| {
                other.id() != area.id()
                    && other.company_id() == area.company_id()
                    && !other.is_removed()
                    && !area.is_removed()
                    && other.name().to_lowercase() == area.name().to_lowercase()
            });
            if repeated {
                return Err(conflict("areas_name_key"));
            }
        }
        for change in &changes.sectors {
            let sector = match change {
                Stored::New(sector) => {
                    sectors.push(sector.clone());
                    sector
                }
                Stored::Changed(sector) => {
                    match sectors.iter_mut().find(|stored| stored.id() == sector.id()) {
                        Some(stored) if stored.version() == sector.version() => {
                            *stored = sector.clone()
                        }
                        _ => return Err(conflict("sectors")),
                    }
                    sector
                }
            };
            if sector.is_removed() {
                continue;
            }
            let area_is_active = areas.iter().any(|area| {
                area.id() == sector.area_id()
                    && area.company_id() == sector.company_id()
                    && !area.is_removed()
            });
            if !area_is_active {
                return Err(conflict("areas_active"));
            }
            let repeated = sectors.iter().any(|other| {
                other.id() != sector.id()
                    && other.company_id() == sector.company_id()
                    && !other.is_removed()
                    && other.name().to_lowercase() == sector.name().to_lowercase()
            });
            if repeated {
                return Err(conflict("sectors_name_key"));
            }
        }
        Ok(())
    }

    fn check(&self, changes: &Changes) -> Result<(), RepositoryError> {
        self.check_areas_and_sectors(changes)?;
        let mut origins: Vec<TaskOrigin> = self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .map(Task::origin)
            .filter(|origin| matches!(origin, TaskOrigin::Observation(_)))
            .collect();
        for new in &changes.new_tasks {
            let origin = new.task.origin();
            if matches!(origin, TaskOrigin::Observation(_)) {
                if origins.contains(&origin) {
                    return Err(conflict("tasks_origin_id_key"));
                }
                origins.push(origin);
            }
        }
        for task in &changes.tasks {
            let stored = self.task(task.id()).ok_or_else(|| conflict("tasks"))?;
            if stored.version() != task.version() {
                return Err(conflict("tasks"));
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
        for change in &changes.routines {
            let routine = change.entity();
            let stored = self.routine(routine.id());
            if matches!(change, Stored::Changed(_))
                && stored.as_ref().map(Routine::version) != Some(routine.version())
            {
                return Err(conflict("routines"));
            }
            let place = |routine: &Routine| (routine.area_id(), routine.sector_id());
            if stored.as_ref().map(place) != Some(place(routine)) {
                self.check_place(routine)?;
            }
            if matches!(change, Stored::New(_)) {
                self.check_limit(routine.company_id())?;
            }
        }
        for run in &changes.runs {
            if self.run(run.id).map(|stored| stored.version) != Some(run.version) {
                return Err(conflict("routine_runs"));
            }
        }
        Ok(())
    }

    fn check_limit(&self, company_id: Uuid) -> Result<(), RepositoryError> {
        let active = self
            .routines()
            .iter()
            .filter(|routine| routine.company_id() == company_id && !routine.is_removed())
            .count();
        if active as i64 >= MAX_ACTIVE_ROUTINES {
            return Err(conflict(ROUTINE_LIMIT_CONFLICT));
        }
        Ok(())
    }

    fn check_place(&self, routine: &Routine) -> Result<(), RepositoryError> {
        let area = self
            .area(routine.area_id())
            .filter(|area| area.company_id() == routine.company_id() && !area.is_removed());
        if area.is_none() {
            return Err(conflict("areas_active"));
        }
        let fits = routine.sector_id().is_none_or(|id| {
            self.sector(id)
                .is_some_and(|sector| sector.area_id() == routine.area_id() && !sector.is_removed())
        });
        if fits {
            Ok(())
        } else {
            Err(conflict("sectors_active"))
        }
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
    async fn saved_by(
        &self,
        _attempt: &shared_kernel::idempotency::Attempt,
    ) -> Result<Option<shared_kernel::idempotency::Stored>, RepositoryError> {
        Ok(None)
    }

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
            for change in changes.sectors {
                let change = match change {
                    Stored::Changed(mut sector) => {
                        sector.bump_version();
                        Stored::Changed(sector)
                    }
                    new => new,
                };
                upsert(&mut sectors, &change, Sector::id);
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
        let mut actions = changes.actions;
        for new in changes.new_tasks {
            let number = {
                let mut sequences = self.sequences.lock().unwrap();
                let last = sequences.entry(new.task.company_id()).or_default();
                *last += 1;
                *last
            };
            let (task, action) = new.numbered(number);
            let by = match action.actor {
                CallerKind::User(user_id) => Some(user_id),
                _ => None,
            };
            self.assign(&task, task.responsibles(), by, &changes.without_login);
            self.tasks.lock().unwrap().push(task);
            actions.push(action);
        }
        for mut task in changes.tasks {
            self.reassign(
                &task,
                changes.assigned_by,
                &changes.linked,
                &changes.without_login,
            );
            task.bump_version();
            upsert(
                &mut self.tasks.lock().unwrap(),
                &Stored::Changed(task),
                Task::id,
            );
        }
        let (changed, new): (Vec<_>, Vec<_>) = changes
            .routines
            .into_iter()
            .partition(|change| matches!(change, Stored::Changed(_)));
        for change in &new {
            upsert(&mut self.routines.lock().unwrap(), change, Routine::id);
        }
        for run in changes.new_runs {
            let made = self
                .runs()
                .iter()
                .any(|stored| (stored.routine_id, stored.day) == (run.routine_id, run.day));
            let active = self
                .routine(run.routine_id)
                .is_some_and(|routine| !routine.is_removed());
            if active && !made {
                self.add_run(run);
            }
        }
        for change in changed {
            let mut routine = change.entity().clone();
            routine.bump_version();
            upsert(
                &mut self.routines.lock().unwrap(),
                &Stored::Changed(routine),
                Routine::id,
            );
        }
        for mut run in changes.runs {
            run.version += 1;
            upsert(
                &mut self.runs.lock().unwrap(),
                &Stored::Changed(run),
                |run| run.id,
            );
        }
        self.actions.lock().unwrap().extend(actions);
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
        && filter.area_id.is_none_or(|id| task.area_id() == Some(id))
        && (!filter.without_area || task.area_id().is_none())
        && filter
            .sector_id
            .is_none_or(|id| task.sector_id() == Some(id))
        && filter.responsible_of.as_ref().is_none_or(|people| {
            task.responsibles()
                .iter()
                .any(|person| people.contains(person))
        })
        && filter
            .requester_id
            .is_none_or(|id| task.requester_id() == id)
        && filter
            .priority
            .is_none_or(|priority| task.priority() == priority)
        && filter.any_responsible_of.as_ref().is_none_or(|people| {
            task.responsibles()
                .iter()
                .any(|person| people.contains(person))
        })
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
        me: &Me,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError> {
        let mut tasks = self.open_tasks_of(company_id, me);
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

    async fn responsibles(&self, company_id: Uuid) -> Result<Vec<PersonRef>, RepositoryError> {
        let mut ids: Vec<PersonRef> = self
            .tasks()
            .iter()
            .filter(|task| task.company_id() == company_id)
            .flat_map(|task| task.responsibles().to_vec())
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

    async fn notice(
        &self,
        company_id: Uuid,
        me: &Me,
        today: NaiveDate,
    ) -> Result<TaskNotice, RepositoryError> {
        let unseen = self.unseen_by(me);
        let mut notice = TaskNotice::default();
        for task in self.open_tasks_of(company_id, me) {
            let new = unseen.contains(&task.id());
            let due_today = task.deadline() == Some(today);
            let overdue = task.deadline().is_some_and(|deadline| deadline < today);
            notice.new += i64::from(new);
            notice.due_today += i64::from(due_today);
            notice.overdue += i64::from(overdue);
            notice.total += i64::from(new || due_today || overdue);
        }
        Ok(notice)
    }

    async fn new_among(
        &self,
        company_id: Uuid,
        me: &Me,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let unseen = self.unseen_by(me);
        Ok(self
            .open_tasks_of(company_id, me)
            .iter()
            .map(Task::id)
            .filter(|id| ids.contains(id) && unseen.contains(id))
            .collect())
    }

    async fn mark_seen(
        &self,
        company_id: Uuid,
        id: Uuid,
        me: &Me,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let his = TaskRepository::find(self, company_id, id).await?.is_some()
            && self.unseen_by(me).contains(&id);
        if his {
            for assignment in self.assignments.lock().unwrap().iter_mut() {
                if assignment.task_id == id && me.is(assignment.person) {
                    assignment.seen = true;
                }
            }
            self.actions.lock().unwrap().push(action);
        }
        Ok(())
    }
}

#[async_trait]
impl AttachmentRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Attachment>, RepositoryError> {
        Ok(self.attachments().into_iter().find(|attachment| {
            attachment.company_id() == company_id
                && attachment.observation_id() == observation_id
                && attachment.id() == id
        }))
    }

    async fn of_observations(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Attachment>, RepositoryError> {
        let mut found: Vec<Attachment> = self
            .attachments()
            .into_iter()
            .filter(|attachment| {
                attachment.company_id() == company_id
                    && observation_ids.contains(&attachment.observation_id())
            })
            .collect();
        found.sort_by_key(|attachment| (attachment.uploaded_at(), attachment.id()));
        Ok(found)
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(
            AttachmentRepository::find(self, company_id, observation_id, id)
                .await?
                .is_some(),
        )
    }

    async fn add(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut attachments = self.attachments.lock().unwrap();
        let taken = attachments
            .iter()
            .filter(|other| {
                other.observation_id() == attachment.observation_id()
                    && other.kind() == attachment.kind()
                    && !other.is_removed()
            })
            .count();
        if taken >= attachment.kind().limit() {
            return Ok(false);
        }
        attachments.push(attachment.clone());
        self.actions.lock().unwrap().push(action);
        Ok(true)
    }

    async fn add_once(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        let same = self.attachments().into_iter().find(|other| {
            other.observation_id() == attachment.observation_id()
                && other.sha256() == attachment.sha256()
                && !other.is_removed()
        });
        if let Some(same) = same {
            return Ok(Added::Same(same));
        }
        let saved = AttachmentRepository::add(self, attachment, action).await?;
        Ok(if saved { Added::Saved } else { Added::Full })
    }

    async fn mark_removed(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut attachments = self.attachments.lock().unwrap();
        let Some(stored) = attachments
            .iter_mut()
            .find(|stored| stored.id() == attachment.id() && !stored.is_removed())
        else {
            return Ok(false);
        };
        *stored = attachment.clone();
        self.actions.lock().unwrap().push(action);
        Ok(true)
    }
}

#[async_trait]
impl TaskStepRepository for FakeStore {
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskStep>, RepositoryError> {
        Ok(self
            .steps()
            .into_iter()
            .filter(|step| step.company_id() == company_id && step.task_id() == task_id)
            .collect())
    }

    async fn saved_by(
        &self,
        _attempt: &shared_kernel::idempotency::Attempt,
    ) -> Result<Option<shared_kernel::idempotency::Stored>, RepositoryError> {
        Ok(None)
    }

    async fn add(
        &self,
        step: &TaskStep,
        action: ActionPerformed,
        _attempt: Option<&shared_kernel::idempotency::Attempt>,
    ) -> Result<bool, RepositoryError> {
        let taken = self.of_task(step.company_id(), step.task_id()).await?.len();
        if taken >= MAX_STEPS {
            return Ok(false);
        }
        self.add_step(step.clone());
        self.actions.lock().unwrap().push(action);
        Ok(true)
    }

    async fn update(
        &self,
        step: &TaskStep,
        step_move: Option<StepMove>,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut steps = self.steps.lock().unwrap();
        let ids: Vec<Uuid> = steps
            .iter()
            .filter(|other| other.task_id() == step.task_id())
            .map(TaskStep::id)
            .collect();
        if step_move.is_some_and(|step_move| !step_move.still_holds(&ids, step.id())) {
            return Err(conflict("task_steps"));
        }
        let stored = steps
            .iter_mut()
            .find(|stored| stored.id() == step.id() && stored.version() == step.version())
            .ok_or_else(|| conflict("task_steps"))?;
        *stored = step.clone();
        stored.bump_version();
        if let Some(step_move) = step_move {
            let order = moved(&ids, step.id(), step_move.place);
            steps.sort_by_key(|step| order.iter().position(|id| *id == step.id()));
        }
        self.actions.lock().unwrap().push(action);
        Ok(())
    }

    async fn remove(
        &self,
        step: &TaskStep,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut steps = self.steps.lock().unwrap();
        let index = steps
            .iter()
            .position(|stored| stored.id() == step.id() && stored.version() == step.version())
            .ok_or_else(|| conflict("task_steps"))?;
        steps.remove(index);
        self.actions.lock().unwrap().push(action);
        Ok(())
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
                    && filter
                        .routine_run_id
                        .is_none_or(|id| observation.record_of() == RecordOf::RoutineRun(id))
                    && filter.record_of.is_none_or(|kind| match kind {
                        RecordKind::Inspection => observation.record_of() == RecordOf::Inspection,
                        RecordKind::Task => observation.record_of().task_id().is_some(),
                        RecordKind::RoutineRun => observation.record_of().run_id().is_some(),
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

fn is_among(responsibles: &[PersonRef], filter: Option<&[PersonRef]>) -> bool {
    filter.is_none_or(|people| responsibles.iter().any(|person| people.contains(person)))
}

#[async_trait]
impl RoutineRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Routine>, RepositoryError> {
        Ok(self
            .routine(id)
            .filter(|routine| routine.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineFilter,
        page: &PageRequest,
    ) -> Result<Page<Routine>, RepositoryError> {
        let mut found: Vec<Routine> = self
            .routines()
            .into_iter()
            .filter(|routine| {
                routine.company_id() == company_id
                    && filter.area_id.is_none_or(|id| routine.area_id() == id)
                    && filter
                        .sector_id
                        .is_none_or(|id| routine.sector_id() == Some(id))
                    && is_among(routine.responsibles(), filter.responsible_of.as_deref())
                    && (filter.include_removed || !routine.is_removed())
            })
            .collect();
        found.sort_by_key(|routine| (routine.title().to_lowercase(), routine.id()));
        Ok(page_of(found, page))
    }

    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError> {
        let companies: HashSet<Uuid> = self
            .routines()
            .iter()
            .filter(|routine| !routine.is_removed())
            .map(Routine::company_id)
            .collect();
        let runs = self.runs();
        let newest = |company_id: Uuid| {
            runs.iter()
                .filter(|run| run.company_id == company_id)
                .map(|run| run.day)
                .max()
        };
        let mut companies: Vec<Uuid> = companies.into_iter().collect();
        companies.sort_by_key(|company_id| (newest(*company_id), *company_id));
        Ok(companies)
    }

    async fn active(&self, company_id: Uuid) -> Result<Vec<Routine>, RepositoryError> {
        Ok(self
            .routines()
            .into_iter()
            .filter(|routine| routine.company_id() == company_id && !routine.is_removed())
            .collect())
    }
}

#[async_trait]
impl RoutineRunRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RoutineRun>, RepositoryError> {
        Ok(self.run(id).filter(|run| run.company_id == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RoutineRun>, RepositoryError> {
        Ok(self
            .runs()
            .into_iter()
            .filter(|run| run.company_id == company_id && ids.contains(&run.id))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineRunFilter,
        page: &PageRequest,
    ) -> Result<Page<RoutineRun>, RepositoryError> {
        let mut found: Vec<RoutineRun> = self
            .runs()
            .into_iter()
            .filter(|run| {
                run.company_id == company_id
                    && filter.routine_id.is_none_or(|id| run.routine_id == id)
                    && filter.from.is_none_or(|from| run.day >= from)
                    && filter.to.is_none_or(|to| run.day <= to)
                    && filter
                        .situation
                        .is_none_or(|situation| run.situation(filter.today) == situation)
                    && is_among(&run.responsibles, filter.responsible_of.as_deref())
            })
            .collect();
        found.sort_by_key(|run| (Reverse(run.day), run.title.to_lowercase(), run.id));
        Ok(page_of(found, page))
    }

    async fn on_day(
        &self,
        company_id: Uuid,
        day: NaiveDate,
    ) -> Result<Vec<RoutineRun>, RepositoryError> {
        let mut runs: Vec<RoutineRun> = self
            .runs()
            .into_iter()
            .filter(|run| run.company_id == company_id && run.day == day)
            .collect();
        runs.sort_by_key(|run| (run.title.to_lowercase(), run.id));
        Ok(runs)
    }

    async fn made(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<HashSet<(Uuid, NaiveDate)>, RepositoryError> {
        Ok(self
            .runs()
            .iter()
            .filter(|run| run.company_id == company_id && run.day >= from)
            .map(|run| (run.routine_id, run.day))
            .collect())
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
            attachments: count(
                self.attachments()
                    .iter()
                    .filter(|attachment| attachment.company_id() == company_id)
                    .count(),
            ),
            steps: count(
                self.steps()
                    .iter()
                    .filter(|step| step.company_id() == company_id)
                    .count(),
            ),
            comments: 0,
            task_events: 0,
            files: 0,
            routines: count(
                self.routines()
                    .iter()
                    .filter(|routine| routine.company_id() == company_id)
                    .count(),
            ),
            routine_runs: count(
                self.runs()
                    .iter()
                    .filter(|run| run.company_id == company_id)
                    .count(),
            ),
            write_idempotency: 0,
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
        self.attachments
            .lock()
            .unwrap()
            .retain(|attachment| attachment.company_id() != company_id);
        self.steps
            .lock()
            .unwrap()
            .retain(|step| step.company_id() != company_id);
        self.runs
            .lock()
            .unwrap()
            .retain(|run| run.company_id != company_id);
        self.routines
            .lock()
            .unwrap()
            .retain(|routine| routine.company_id() != company_id);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::unit_of_work::TaskToNumber;
    use crate::application::usecases::fixtures::World;
    use crate::application::usecases::task::task_state;
    use crate::enterprise::entities::sector::NewSector;
    use crate::enterprise::entities::task::{NewTask, UnnumberedTask};
    use crate::enterprise::value_objects::people::RESPONSIBLES;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::text::TASK_TITLE;

    fn conflicts(result: Result<(), RepositoryError>) -> bool {
        matches!(result, Err(RepositoryError::Conflict(_)))
    }

    fn task_of(world: &World, origin: TaskOrigin) -> TaskToNumber {
        let task = UnnumberedTask::new(NewTask {
            company_id: world.company_id,
            title: &TASK_TITLE,
            title_text: "Fixar a escada",
            description: None,
            notes: None,
            area_id: Some(Uuid::now_v7()),
            sector_id: None,
            requester_id: world.ana,
            rules: &RESPONSIBLES,
            responsibles: &PersonRef::members(&[world.joao]),
            priority: Priority::High,
            deadline: None,
            origin,
        })
        .unwrap();
        TaskToNumber {
            action: ActionPerformed::new(&world.owner(), "tasks.task.register", "task", task.id()),
            task,
            state: task_state,
        }
    }

    #[tokio::test]
    async fn one_observation_opens_one_task_as_the_unique_index_demands() {
        let world = World::new();
        let observation = Uuid::now_v7();
        world
            .store
            .commit(Changes {
                new_tasks: vec![task_of(&world, TaskOrigin::Observation(observation))],
                ..Changes::default()
            })
            .await
            .unwrap();

        let second = world
            .store
            .commit(Changes {
                new_tasks: vec![task_of(&world, TaskOrigin::Observation(observation))],
                ..Changes::default()
            })
            .await;
        let in_one_commit = world
            .store
            .commit(Changes {
                new_tasks: vec![
                    task_of(&world, TaskOrigin::Observation(Uuid::now_v7())),
                    task_of(&world, TaskOrigin::Manual),
                    task_of(&world, TaskOrigin::Manual),
                ],
                ..Changes::default()
            })
            .await;

        assert!(conflicts(second));
        assert!(in_one_commit.is_ok());
        let mut numbers: Vec<i64> = world.store.tasks().iter().map(Task::number).collect();
        numbers.sort();
        assert_eq!(numbers, [1, 2, 3, 4]);
        let actions = world.store.actions();
        assert_eq!(actions.len(), 4);
        assert_eq!(actions[3].after.as_ref().unwrap()["number"], 4);
    }

    #[tokio::test]
    async fn a_failed_commit_writes_nothing_at_all() {
        let world = World::new();
        let observation = Uuid::now_v7();
        world
            .store
            .commit(Changes {
                new_tasks: vec![task_of(&world, TaskOrigin::Observation(observation))],
                ..Changes::default()
            })
            .await
            .unwrap();
        let nova = Area::new(world.company_id, "Nova").unwrap();
        let action = ActionPerformed::new(&world.owner(), "tasks.test", "test", nova.id());

        let result = world
            .store
            .commit(Changes {
                areas: vec![Stored::New(nova.clone())],
                new_tasks: vec![task_of(&world, TaskOrigin::Observation(observation))],
                actions: vec![action],
                ..Changes::default()
            })
            .await;

        assert!(conflicts(result));
        assert!(world.store.area(nova.id()).is_none());
        assert_eq!(world.store.tasks().len(), 1);
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn area_and_sector_names_are_unique_among_the_active_ones_without_case() {
        let world = World::new();
        let barracao = world.area("Barracão");
        let mut old = world.sector(&barracao, "Oficina", 7, &[]);

        let repeated_area = world
            .store
            .commit(Changes {
                areas: vec![Stored::New(
                    Area::new(world.company_id, "BARRACÃO").unwrap(),
                )],
                ..Changes::default()
            })
            .await;
        let repeated_sector = world
            .store
            .commit(Changes {
                sectors: vec![Stored::New(sector_named(&world, &barracao, "oficina"))],
                ..Changes::default()
            })
            .await;
        old.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(old)],
                ..Changes::default()
            })
            .await
            .unwrap();
        let after_removal = world
            .store
            .commit(Changes {
                sectors: vec![Stored::New(sector_named(&world, &barracao, "Oficina"))],
                ..Changes::default()
            })
            .await;
        let elsewhere = World::new();
        let other_company = elsewhere
            .store
            .commit(Changes {
                areas: vec![Stored::New(
                    Area::new(elsewhere.company_id, "Barracão").unwrap(),
                )],
                ..Changes::default()
            })
            .await;

        assert!(conflicts(repeated_area));
        assert!(conflicts(repeated_sector));
        assert!(after_removal.is_ok());
        assert!(other_company.is_ok());
    }

    fn sector_named(world: &World, area: &Area, name: &str) -> Sector {
        Sector::new(NewSector {
            company_id: world.company_id,
            area_id: area.id(),
            name,
            rules: &crate::enterprise::value_objects::people::CARETAKERS,
            caretakers: &[],
            what_to_look_at: None,
            frequency_days: Some(7),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_sector_needs_an_active_area_and_an_area_with_active_sectors_is_not_removed() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let mut removed_area = area.clone();
        removed_area.remove(chrono::Utc::now());

        let area_in_use = world
            .store
            .commit(Changes {
                areas: vec![Stored::Changed(removed_area.clone())],
                ..Changes::default()
            })
            .await;
        let mut gone = sector.clone();
        gone.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(gone)],
                ..Changes::default()
            })
            .await
            .unwrap();
        world
            .store
            .commit(Changes {
                areas: vec![Stored::Changed(removed_area)],
                ..Changes::default()
            })
            .await
            .unwrap();
        let in_removed_area = world
            .store
            .commit(Changes {
                sectors: vec![Stored::New(sector_named(&world, &area, "Depósito"))],
                ..Changes::default()
            })
            .await;
        let missing_area = world
            .store
            .commit(Changes {
                sectors: vec![Stored::New(
                    Sector::new(NewSector {
                        company_id: world.company_id,
                        area_id: Uuid::now_v7(),
                        name: "Solto",
                        rules: &crate::enterprise::value_objects::people::CARETAKERS,
                        caretakers: &[],
                        what_to_look_at: None,
                        frequency_days: Some(7),
                    })
                    .unwrap(),
                )],
                ..Changes::default()
            })
            .await;
        let nova = Area::new(world.company_id, "Nova").unwrap();
        let galpao = sector_named(&world, &nova, "Galpão");
        let area_and_its_sector_together = world
            .store
            .commit(Changes {
                areas: vec![Stored::New(nova)],
                sectors: vec![Stored::New(galpao)],
                ..Changes::default()
            })
            .await;

        assert!(conflicts(area_in_use));
        assert!(conflicts(in_removed_area));
        assert!(conflicts(missing_area));
        assert!(area_and_its_sector_together.is_ok());
    }

    #[tokio::test]
    async fn an_area_already_removed_is_not_removed_or_renamed_again() {
        let world = World::new();
        let mut area = world.area("Antiga");
        area.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                areas: vec![Stored::Changed(area.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();
        let mut renamed = area.clone();
        renamed.rename("Nova").unwrap();

        let result = world
            .store
            .commit(Changes {
                areas: vec![Stored::Changed(renamed)],
                ..Changes::default()
            })
            .await;

        assert!(conflicts(result));
    }
}
