use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::ticket_codes::TicketCodes;

#[derive(Default)]
pub struct FakeTicketCodes {
    codes: HashMap<(Uuid, Uuid), String>,
    asked: Mutex<Vec<(Uuid, Vec<Uuid>)>>,
}

impl FakeTicketCodes {
    pub fn with(mut self, company_id: Uuid, ticket_id: Uuid, code: &str) -> Self {
        self.codes.insert((company_id, ticket_id), code.to_string());
        self
    }

    pub fn asked(&self) -> Vec<(Uuid, Vec<Uuid>)> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl TicketCodes for FakeTicketCodes {
    async fn codes(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.asked
            .lock()
            .unwrap()
            .push((company_id, ticket_ids.to_vec()));
        Ok(ticket_ids
            .iter()
            .filter_map(|id| Some((*id, self.codes.get(&(company_id, *id))?.clone())))
            .collect())
    }
}
