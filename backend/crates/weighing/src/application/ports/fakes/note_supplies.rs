use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::ports::note_supplies::{NoteSupplies, TicketNote};

#[derive(Default)]
pub struct FakeNoteSupplies {
    notes: Mutex<HashMap<(Uuid, Uuid), TicketNote>>,
    asked: Mutex<Vec<Uuid>>,
    failing: AtomicBool,
}

impl FakeNoteSupplies {
    pub fn tie(&self, company_id: Uuid, ticket_id: Uuid, number: &str) -> Uuid {
        let id = Uuid::now_v7();
        let note = TicketNote {
            id,
            number: number.to_string(),
        };
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, ticket_id), note);
        id
    }

    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    pub fn asked(&self) -> Vec<Uuid> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl NoteSupplies for FakeNoteSupplies {
    fn lock_key(&self, ticket_id: Uuid) -> String {
        format!("note-of:{ticket_id}")
    }

    async fn note_of(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<TicketNote>, RepositoryError> {
        self.asked.lock().unwrap().push(ticket_id);
        if self.failing.load(Ordering::SeqCst) {
            return Err(RepositoryError::Unexpected("the notes are away".into()));
        }
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(&(company_id, ticket_id))
            .cloned())
    }
}
