use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use uuid::Uuid;

use crate::application::ports::time_clock_limits::{NameShown, TimeClockLimits};

#[derive(Default)]
pub struct FakeTimeClockLimits {
    refuses: AtomicBool,
    asked: Mutex<Vec<&'static str>>,
    released: Mutex<Vec<(Uuid, Uuid)>>,
    linked: Mutex<Vec<(Uuid, Option<Uuid>)>>,
}

impl FakeTimeClockLimits {
    pub fn refuse(&self) {
        self.refuses.store(true, Ordering::SeqCst);
    }

    pub fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().unwrap().clone()
    }

    pub fn released_names(&self) -> Vec<(Uuid, Uuid)> {
        self.released.lock().unwrap().clone()
    }

    pub fn links(&self) -> Vec<(Uuid, Option<Uuid>)> {
        self.linked.lock().unwrap().clone()
    }

    fn ask(&self, what: &'static str) -> bool {
        self.asked.lock().unwrap().push(what);
        !self.refuses.load(Ordering::SeqCst)
    }
}

impl TimeClockLimits for FakeTimeClockLimits {
    fn invite(&self, _member_id: Uuid, _company_id: Uuid) -> bool {
        self.ask("invite")
    }

    fn read_state(&self, _member_id: Uuid, _company_id: Uuid) -> bool {
        self.ask("state")
    }

    fn show_name(&self, member_id: Uuid, company_id: Uuid) -> Option<NameShown> {
        self.ask("name").then(|| NameShown {
            member_id,
            company_id,
            at: Instant::now(),
        })
    }

    fn released(&self, _shown: NameShown, employee_id: Uuid, user_id: Uuid) {
        self.released.lock().unwrap().push((employee_id, user_id));
    }

    fn linked(&self, _company_id: Uuid, employee_id: Uuid, user_id: Option<Uuid>) {
        self.linked.lock().unwrap().push((employee_id, user_id));
    }
}
