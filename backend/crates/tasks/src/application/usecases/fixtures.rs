use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{Days, NaiveDate};
use shared_kernel::Actor;
use shared_kernel::events::InboxEntry;
use shared_kernel::storage::{InMemoryFileStorage, MediaType};
use uuid::Uuid;

use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::repositories::fakes::store::FakeStore;
use crate::application::usecases::labels::Lookups;
use crate::enterprise::entities::area::Area;
use crate::enterprise::entities::attachment::{Attachment, AttachmentUpload};
use crate::enterprise::entities::observation::{NewObservation, Observation};
use crate::enterprise::entities::routine::{ItemInput, NewRoutine, Routine};
use crate::enterprise::entities::routine_run::{Conclusion, RoutineRun};
use crate::enterprise::entities::sector::{NewSector, Sector};
use crate::enterprise::entities::task::{NewTask, Task, UnnumberedTask};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::people::{CARETAKERS, RESPONSIBLES};
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::recurrence::{Recurrence, RecurrenceKind};
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::text::TASK_TITLE;

pub fn granted(permissions: &[&str]) -> BTreeSet<String> {
    permissions
        .iter()
        .map(|permission| permission.to_string())
        .collect()
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn integration(company_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted(permissions),
    )
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn days_from_today(days: i64) -> NaiveDate {
    let today = today();
    if days >= 0 {
        today + Days::new(days.unsigned_abs())
    } else {
        today - Days::new(days.unsigned_abs())
    }
}

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub members: Arc<FakeMemberDirectory>,
    pub employees: Arc<FakeEmployeeDirectory>,
    pub companies: Arc<FakeCompanyDirectory>,
    pub storage: Arc<InMemoryFileStorage>,
    pub ana: Uuid,
    pub joao: Uuid,
    pub pedro: Uuid,
}

impl World {
    pub fn new() -> Self {
        let world = Self {
            company_id: Uuid::now_v7(),
            store: Arc::new(FakeStore::default()),
            members: Arc::new(FakeMemberDirectory::default()),
            employees: Arc::new(FakeEmployeeDirectory::default()),
            companies: Arc::new(FakeCompanyDirectory::default()),
            storage: Arc::new(InMemoryFileStorage::default()),
            ana: Uuid::now_v7(),
            joao: Uuid::now_v7(),
            pedro: Uuid::now_v7(),
        };
        world.members.add(world.company_id, world.ana, "Ana");
        world.members.add(world.company_id, world.joao, "João");
        world.members.add(world.company_id, world.pedro, "Pedro");
        world
    }

    pub fn lookups(&self) -> Lookups {
        Lookups {
            areas: self.store.clone(),
            sectors: self.store.clone(),
            tasks: self.store.clone(),
            attachments: self.store.clone(),
            steps: self.store.clone(),
            routines: self.store.clone(),
            runs: self.store.clone(),
            members: self.members.clone(),
            employees: self.employees.clone(),
        }
    }

    pub fn owner(&self) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            self.ana,
            self.company_id,
            true,
            BTreeSet::new(),
        )
    }

    pub fn member(&self, user_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            user_id,
            self.company_id,
            false,
            granted(permissions),
        )
    }

    pub fn stranger(&self) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            self.ana,
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        )
    }

    pub fn area(&self, name: &str) -> Area {
        let area = Area::new(self.company_id, name).unwrap();
        self.store.add_area(area.clone());
        area
    }

    pub fn removed_area(&self, name: &str) -> Area {
        let mut area = Area::new(self.company_id, name).unwrap();
        area.remove(shared_kernel::now());
        self.store.add_area(area.clone());
        area
    }

    pub fn sector(
        &self,
        area: &Area,
        name: &str,
        frequency_days: i32,
        caretakers: &[Uuid],
    ) -> Sector {
        let people: Vec<PersonRef> = caretakers.iter().copied().map(PersonRef::Member).collect();
        self.sector_of(area, name, frequency_days, &people)
    }

    pub fn sector_of(
        &self,
        area: &Area,
        name: &str,
        frequency_days: i32,
        caretakers: &[PersonRef],
    ) -> Sector {
        let sector = Sector::new(NewSector {
            company_id: self.company_id,
            area_id: area.id(),
            name,
            rules: &CARETAKERS,
            caretakers,
            what_to_look_at: None,
            frequency_days: Some(frequency_days),
        })
        .unwrap();
        self.store.add_sector(sector.clone());
        sector
    }

    pub fn task_with(
        &self,
        area: &Area,
        responsibles: &[Uuid],
        deadline: Option<NaiveDate>,
        priority: Priority,
    ) -> Task {
        let number = self
            .store
            .tasks()
            .iter()
            .filter(|task| task.company_id() == self.company_id)
            .count() as i64
            + 1;
        let task = UnnumberedTask::new(NewTask {
            company_id: self.company_id,
            title: &TASK_TITLE,
            title_text: "Trocar lâmpada da moega",
            description: None,
            notes: None,
            area_id: Some(area.id()),
            sector_id: None,
            requester_id: self.ana,
            rules: &RESPONSIBLES,
            responsibles: &PersonRef::members(responsibles),
            priority,
            deadline,
            origin: TaskOrigin::Manual,
        })
        .unwrap()
        .numbered(number);
        self.store.add_task(task.clone());
        task
    }

    pub fn task(&self, area: &Area, responsibles: &[Uuid]) -> Task {
        self.task_with(area, responsibles, None, Priority::Medium)
    }

    fn daily_routine(
        &self,
        title: &str,
        area: &Area,
        responsibles: &[PersonRef],
        items: &[&str],
        created_on: NaiveDate,
    ) -> Routine {
        let items: Vec<ItemInput> = items
            .iter()
            .map(|text| ItemInput {
                id: None,
                text: text.to_string(),
            })
            .collect();
        Routine::new(
            NewRoutine {
                company_id: self.company_id,
                title,
                area_id: area.id(),
                sector_id: None,
                responsibles,
                recurrence: Recurrence::new(RecurrenceKind::Daily, None, &[]).unwrap(),
                start_date: None,
                items: &items,
            },
            created_on,
        )
        .unwrap()
    }

    /// A daily routine registered today, without its run of today.
    pub fn routine(&self, area: &Area, responsibles: &[PersonRef], items: &[&str]) -> Routine {
        let routine = self.daily_routine("Tratar as galinhas", area, responsibles, items, today());
        self.store.add_routine(routine.clone());
        routine
    }

    pub fn titled_routine(&self, title: &str, area: &Area, responsibles: &[PersonRef]) -> Routine {
        let routine = self.daily_routine(title, area, responsibles, &[], today());
        self.store.add_routine(routine.clone());
        routine
    }

    /// A daily routine registered, and due, since `day`.
    pub fn routine_since(
        &self,
        area: &Area,
        responsibles: &[PersonRef],
        day: NaiveDate,
    ) -> Routine {
        let routine = self.daily_routine("Tratar as galinhas", area, responsibles, &[], day);
        self.store.add_routine(routine.clone());
        routine
    }

    pub fn removed_routine(&self, area: &Area, responsibles: &[PersonRef]) -> Routine {
        let mut routine =
            self.daily_routine("Tratar as galinhas", area, responsibles, &[], today());
        routine.remove(shared_kernel::now());
        self.store.add_routine(routine.clone());
        routine
    }

    pub fn run(&self, routine: &Routine, day: NaiveDate) -> RoutineRun {
        let run = RoutineRun::of(routine, day);
        self.store.add_run(run.clone());
        run
    }

    /// Concluded now, with nothing checked.
    pub fn concluded_run(&self, routine: &Routine, day: NaiveDate, by: Uuid) -> RoutineRun {
        let mut run = RoutineRun::of(routine, day);
        let at = shared_kernel::now();
        run.conclude(&[], Conclusion { by, at }).unwrap();
        self.store.add_run(run.clone());
        run
    }

    pub fn observation(
        &self,
        sector: &Sector,
        date: NaiveDate,
        situation: ObservationSituation,
    ) -> Observation {
        let observation = Observation::new(
            NewObservation {
                company_id: self.company_id,
                date: Some(date),
                record_of: RecordOf::Inspection,
                sector_id: Some(sector.id()),
                point: None,
                text: "Visto na ronda",
                situation,
                author_id: self.ana,
            },
            date,
        )
        .unwrap();
        self.store.add_observation(observation.clone());
        observation
    }

    /// Recorded today by Ana.
    pub fn observation_on(&self, record_of: RecordOf, sector: &Sector) -> Observation {
        let observation = Observation::new(
            NewObservation {
                company_id: self.company_id,
                date: None,
                record_of,
                sector_id: Some(sector.id()),
                point: None,
                text: "Limpo",
                situation: ObservationSituation::Done,
                author_id: self.ana,
            },
            today(),
        )
        .unwrap();
        self.store.add_observation(observation.clone());
        observation
    }

    pub fn attachment(&self, observation: &Observation, media: MediaType, by: Uuid) -> Attachment {
        let upload = AttachmentUpload::new(self.company_id, observation.id(), media, by).unwrap();
        let attachment = upload
            .stored(
                4,
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
            )
            .unwrap();
        self.storage.insert(&attachment.key(), b"file");
        if let Some(preview) = attachment.preview_key() {
            self.storage.insert(&preview, b"preview");
        }
        self.store.add_attachment(attachment.clone());
        attachment
    }

    pub fn photo(&self, observation: &Observation, by: Uuid) -> Attachment {
        self.attachment(observation, MediaType::Jpeg, by)
    }
}
