pub mod assistant_confirmation_repository;
pub mod assistant_repository;
pub mod credential_repository;
pub mod integration_key_repository;
pub mod login_activity_repository;
pub mod login_code_repository;
pub mod session_repository;

use std::collections::HashSet;
use std::sync::Mutex;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest};
use uuid::Uuid;

fn paginate<T>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();

    Page {
        items: items.into_iter().skip(offset).take(limit).collect(),
        total,
    }
}

#[derive(Default)]
pub struct Inbox(Mutex<HashSet<(Uuid, &'static str)>>);

impl Inbox {
    pub fn record(&self, entry: &InboxEntry) -> bool {
        self.0
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }

    pub fn contains(&self, entry: &InboxEntry) -> bool {
        self.0
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }
}
