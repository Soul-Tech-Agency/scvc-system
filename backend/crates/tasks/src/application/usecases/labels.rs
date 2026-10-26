use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::member_directory::{MemberDirectory, Person};
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::attachment_repository::AttachmentRepository;
use crate::application::repositories::traits::sector_repository::SectorRepository;
use crate::application::repositories::traits::task_repository::TaskRepository;
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::attachment::Attachment;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::task_origin::TaskOrigin;

#[derive(Debug, Clone)]
pub struct Labels {
    today: NaiveDate,
    areas: HashMap<Uuid, Area>,
    sectors: HashMap<Uuid, Sector>,
    tasks: HashMap<Uuid, Task>,
    opened: HashMap<Uuid, Task>,
    attachments: HashMap<Uuid, Vec<Attachment>>,
    people: HashMap<Uuid, Person>,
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
}

#[derive(Debug, Clone, Default)]
pub struct Needs {
    areas: BTreeSet<Uuid>,
    sectors: BTreeSet<Uuid>,
    tasks: BTreeSet<Uuid>,
    opened_by: BTreeSet<Uuid>,
    people: BTreeSet<Uuid>,
}

impl Needs {
    pub fn area(&mut self, area_id: Uuid) -> &mut Self {
        self.areas.insert(area_id);
        self
    }

    pub fn person(&mut self, user_id: Uuid) -> &mut Self {
        self.people.insert(user_id);
        self
    }

    pub fn task(&mut self, task: &Task) -> &mut Self {
        self.areas.insert(task.area_id());
        self.sectors.extend(task.sector_id());
        self.people.insert(task.requester_id());
        self.people.extend(task.responsible_ids());
        self
    }

    pub fn sector_id(&mut self, sector_id: Uuid) -> &mut Self {
        self.sectors.insert(sector_id);
        self
    }

    pub fn sector(&mut self, sector: &Sector) -> &mut Self {
        self.sectors.insert(sector.id());
        self.areas.insert(sector.area_id());
        self.people.extend(sector.caretaker_ids());
        self
    }

    pub fn observation(&mut self, observation: &Observation) -> &mut Self {
        self.sectors.extend(observation.sector_id());
        self.tasks.extend(observation.record_of().task_id());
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
    pub members: Arc<dyn MemberDirectory>,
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
            opened,
            attachments,
            people,
        })
    }
}
