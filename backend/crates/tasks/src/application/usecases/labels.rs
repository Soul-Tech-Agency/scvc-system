use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::employee_directory::{EmployeeDirectory, EmployeePerson};
use crate::application::ports::member_directory::{MemberDirectory, Person};
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::attachment_repository::AttachmentRepository;
use crate::application::repositories::traits::routine_repository::RoutineRepository;
use crate::application::repositories::traits::routine_run_repository::RoutineRunRepository;
use crate::application::repositories::traits::sector_repository::SectorRepository;
use crate::application::repositories::traits::task_repository::TaskRepository;
use crate::application::repositories::traits::task_step_repository::TaskStepRepository;
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::attachment::Attachment;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::routine::Routine;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::task_origin::TaskOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponsibleStatus {
    Active,
    Terminated,
    Removed,
}

impl ResponsibleStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Terminated => "terminated",
            Self::Removed => "removed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Responsible {
    pub person: PersonRef,
    pub name: Option<String>,
    pub member: bool,
    pub access: bool,
    pub status: ResponsibleStatus,
}

#[derive(Debug, Clone)]
pub struct Labels {
    today: NaiveDate,
    areas: HashMap<Uuid, Area>,
    sectors: HashMap<Uuid, Sector>,
    tasks: HashMap<Uuid, Task>,
    runs: HashMap<Uuid, RoutineRun>,
    opened: HashMap<Uuid, Task>,
    attachments: HashMap<Uuid, Vec<Attachment>>,
    people: HashMap<Uuid, Person>,
    employees: HashMap<Uuid, EmployeePerson>,
    partner_of: HashMap<Uuid, Uuid>,
    caller: Option<Uuid>,
    new: HashSet<Uuid>,
}

impl Labels {
    pub fn today(&self) -> NaiveDate {
        self.today
    }

    pub fn area(&self, id: Uuid) -> Option<&Area> {
        self.areas.get(&id)
    }

    pub fn sector(&self, id: Uuid) -> Option<&Sector> {
        self.sectors.get(&id)
    }

    pub fn task(&self, id: Uuid) -> Option<&Task> {
        self.tasks.get(&id)
    }

    pub fn run(&self, id: Uuid) -> Option<&RoutineRun> {
        self.runs.get(&id)
    }

    pub fn opened_by(&self, observation_id: Uuid) -> Option<&Task> {
        self.opened.get(&observation_id)
    }

    pub fn attachments_of(&self, observation_id: Uuid) -> &[Attachment] {
        self.attachments
            .get(&observation_id)
            .map_or(&[], Vec::as_slice)
    }

    pub fn person(&self, user_id: Uuid) -> Person {
        self.people.get(&user_id).cloned().unwrap_or_default()
    }

    pub fn normalized(&self, person: PersonRef) -> PersonRef {
        match person {
            PersonRef::Member(user_id) => self
                .partner_of
                .get(&user_id)
                .map_or(person, |partner_id| PersonRef::Employee(*partner_id)),
            PersonRef::Employee(_) => person,
        }
    }

    pub fn normalized_all(&self, people: &[PersonRef]) -> Vec<PersonRef> {
        let mut seen = HashSet::with_capacity(people.len());
        people
            .iter()
            .map(|person| self.normalized(*person))
            .filter(|person| seen.insert(*person))
            .collect()
    }

    pub fn responsible(&self, person: PersonRef) -> Responsible {
        match person {
            PersonRef::Member(user_id) => {
                let found = self.person(user_id);
                Responsible {
                    person,
                    status: if found.member {
                        ResponsibleStatus::Active
                    } else {
                        ResponsibleStatus::Removed
                    },
                    name: found.name,
                    member: found.member,
                    access: found.member,
                }
            }
            PersonRef::Employee(partner_id) => {
                let found = self.employees.get(&partner_id).cloned().unwrap_or_default();
                let status = match (found.current, &found.name) {
                    (true, _) => ResponsibleStatus::Active,
                    (false, None) => ResponsibleStatus::Removed,
                    (false, Some(_)) => ResponsibleStatus::Terminated,
                };
                let access = found.current
                    && found
                        .user_id
                        .is_some_and(|user_id| self.person(user_id).member);
                Responsible {
                    person,
                    name: found.name,
                    member: found.current,
                    access,
                    status,
                }
            }
        }
    }

    pub fn responsibles(&self, task: &Task) -> Vec<Responsible> {
        self.people_of(task.responsibles())
    }

    /// A sector's caretakers, read-normalized and in stored order (ADR 0021 Erratum 2).
    pub fn caretakers(&self, sector: &Sector) -> Vec<Responsible> {
        self.people_of(sector.caretakers())
    }

    /// Read-normalized and in stored order.
    pub fn people_of(&self, people: &[PersonRef]) -> Vec<Responsible> {
        self.normalized_all(people)
            .into_iter()
            .map(|person| self.responsible(person))
            .collect()
    }

    pub fn me(&self) -> Option<Me> {
        self.caller.map(|user_id| Me {
            user_id,
            partner_id: self.partner_of.get(&user_id).copied(),
        })
    }

    pub fn caller_is_responsible(&self, task: &Task) -> bool {
        self.me().is_some_and(|me| task.is_responsible(&me))
    }

    /// Someone else gave the caller this task and he hasn't opened it.
    pub fn is_new(&self, task: &Task) -> bool {
        self.new.contains(&task.id())
    }

    pub fn mark_new(&mut self, task_ids: HashSet<Uuid>) {
        self.new = task_ids;
    }
}

#[derive(Debug, Clone, Default)]
pub struct Needs {
    areas: BTreeSet<Uuid>,
    sectors: BTreeSet<Uuid>,
    tasks: BTreeSet<Uuid>,
    runs: BTreeSet<Uuid>,
    opened_by: BTreeSet<Uuid>,
    people: BTreeSet<Uuid>,
    responsible_users: BTreeSet<Uuid>,
    partners: BTreeSet<Uuid>,
    caller: Option<Uuid>,
}

impl Needs {
    pub fn person(&mut self, user_id: Uuid) -> &mut Self {
        self.people.insert(user_id);
        self
    }

    pub fn responsible(&mut self, person: PersonRef) -> &mut Self {
        match person {
            PersonRef::Member(user_id) => {
                self.people.insert(user_id);
                self.responsible_users.insert(user_id);
            }
            PersonRef::Employee(partner_id) => {
                self.partners.insert(partner_id);
            }
        }
        self
    }

    pub fn caller(&mut self, user_id: Option<Uuid>) -> &mut Self {
        self.caller = user_id;
        self
    }

    pub fn task(&mut self, task: &Task) -> &mut Self {
        self.areas.extend(task.area_id());
        self.sectors.extend(task.sector_id());
        self.people.insert(task.requester_id());
        for person in task.responsibles() {
            self.responsible(*person);
        }
        self
    }

    fn place(
        &mut self,
        area_id: Uuid,
        sector_id: Option<Uuid>,
        responsibles: &[PersonRef],
    ) -> &mut Self {
        self.areas.insert(area_id);
        self.sectors.extend(sector_id);
        for person in responsibles {
            self.responsible(*person);
        }
        self
    }

    pub fn routine(&mut self, routine: &Routine) -> &mut Self {
        self.place(
            routine.area_id(),
            routine.sector_id(),
            routine.responsibles(),
        )
    }

    pub fn run(&mut self, run: &RoutineRun) -> &mut Self {
        self.people
            .extend(run.conclusion.map(|conclusion| conclusion.by));
        self.place(run.area_id, run.sector_id, &run.responsibles)
    }

    pub fn sector_id(&mut self, sector_id: Uuid) -> &mut Self {
        self.sectors.insert(sector_id);
        self
    }

    pub fn sector(&mut self, sector: &Sector) -> &mut Self {
        self.sectors.insert(sector.id());
        self.areas.insert(sector.area_id());
        for person in sector.caretakers() {
            self.responsible(*person);
        }
        self
    }

    pub fn observation(&mut self, observation: &Observation) -> &mut Self {
        self.sectors.extend(observation.sector_id());
        self.tasks.extend(observation.record_of().task_id());
        self.runs.extend(observation.record_of().run_id());
        self.opened_by.insert(observation.id());
        self.people.insert(observation.author_id());
        self
    }
}

fn ids(set: &BTreeSet<Uuid>) -> Vec<Uuid> {
    set.iter().copied().collect()
}

#[derive(Clone)]
pub struct Lookups {
    pub areas: Arc<dyn AreaRepository>,
    pub sectors: Arc<dyn SectorRepository>,
    pub tasks: Arc<dyn TaskRepository>,
    pub attachments: Arc<dyn AttachmentRepository>,
    pub steps: Arc<dyn TaskStepRepository>,
    pub routines: Arc<dyn RoutineRepository>,
    pub runs: Arc<dyn RoutineRunRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub employees: Arc<dyn EmployeeDirectory>,
}

impl Lookups {
    pub async fn labels(
        &self,
        company_id: Uuid,
        needs: &Needs,
        today: NaiveDate,
    ) -> Result<Labels, UseCaseError> {
        let mut needs = needs.clone();
        let mut opened = HashMap::new();
        if !needs.opened_by.is_empty() {
            for task in self
                .tasks
                .opened_by(company_id, &ids(&needs.opened_by))
                .await?
            {
                if let TaskOrigin::Observation(observation_id) = task.origin() {
                    needs.task(&task);
                    opened.insert(observation_id, task);
                }
            }
        }
        let mut attachments: HashMap<Uuid, Vec<Attachment>> = HashMap::new();
        if !needs.opened_by.is_empty() {
            for attachment in self
                .attachments
                .of_observations(company_id, &ids(&needs.opened_by))
                .await?
            {
                needs.people.insert(attachment.uploaded_by());
                needs
                    .people
                    .extend(attachment.removal().map(|removal| removal.removed_by));
                attachments
                    .entry(attachment.observation_id())
                    .or_default()
                    .push(attachment);
            }
        }
        let mut tasks = HashMap::new();
        if !needs.tasks.is_empty() {
            for task in self.tasks.find_many(company_id, &ids(&needs.tasks)).await? {
                needs.task(&task);
                tasks.insert(task.id(), task);
            }
        }
        let runs = if needs.runs.is_empty() {
            HashMap::new()
        } else {
            self.runs
                .find_many(company_id, &ids(&needs.runs))
                .await?
                .into_iter()
                .map(|run| (run.id, run))
                .collect()
        };
        let mut sectors = HashMap::new();
        if !needs.sectors.is_empty() {
            for sector in self
                .sectors
                .find_many(company_id, &ids(&needs.sectors))
                .await?
            {
                needs.areas.insert(sector.area_id());
                sectors.insert(sector.id(), sector);
            }
        }
        let areas = if needs.areas.is_empty() {
            HashMap::new()
        } else {
            self.areas
                .find_many(company_id, &ids(&needs.areas))
                .await?
                .into_iter()
                .map(|area| (area.id(), area))
                .collect()
        };
        let mut users = needs.responsible_users.clone();
        users.extend(needs.caller);
        let partner_of = if users.is_empty() {
            HashMap::new()
        } else {
            self.employees
                .partners_of_users(company_id, &ids(&users), today)
                .await?
        };
        needs.partners.extend(partner_of.values());
        let employees = if needs.partners.is_empty() {
            HashMap::new()
        } else {
            self.employees
                .people(company_id, &ids(&needs.partners), today)
                .await?
        };
        needs
            .people
            .extend(employees.values().filter_map(|employee| employee.user_id));
        let people = if needs.people.is_empty() {
            HashMap::new()
        } else {
            self.members.people(company_id, &ids(&needs.people)).await?
        };
        Ok(Labels {
            today,
            areas,
            sectors,
            tasks,
            runs,
            opened,
            attachments,
            people,
            employees,
            partner_of,
            caller: needs.caller,
            new: HashSet::new(),
        })
    }
}
