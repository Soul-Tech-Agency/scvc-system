pub mod company_data_repository;
pub mod purchase_request_repository;
pub mod settings_repository;

use std::sync::{Mutex, MutexGuard};

use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::Attempt;
use uuid::Uuid;

use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::settings::Settings;

#[derive(Default)]
pub struct State {
    pub requests: Vec<PurchaseRequest>,
    pub settings: Vec<Settings>,
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
    pub inbox: Vec<(Uuid, String)>,
    pub register_conflicts: usize,
    pub attempts: Vec<(Attempt, Uuid)>,
}

impl State {
    fn record_inbox(&mut self, entry: &InboxEntry) -> bool {
        let key = (entry.event_id, entry.subscriber.to_string());
        if self.inbox.contains(&key) {
            return false;
        }
        self.inbox.push(key);
        true
    }
}

#[derive(Default)]
pub struct FakeProcurement {
    state: Mutex<State>,
}

impl FakeProcurement {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn seed(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub fn action_names(&self) -> Vec<String> {
        self.state()
            .actions
            .iter()
            .map(|action| action.action.clone())
            .collect()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<PurchaseRequest> {
        self.state()
            .requests
            .iter()
            .find(|request| request.id() == id)
            .cloned()
    }
}

pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(|character| {
            let plain = match character {
                'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => {
                    'a'
                }
                'É' | 'È' | 'Ê' | 'Ë' | 'é' | 'è' | 'ê' | 'ë' => 'e',
                'Í' | 'Ì' | 'Î' | 'Ï' | 'í' | 'ì' | 'î' | 'ï' => 'i',
                'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'Ú' | 'Ù' | 'Û' | 'Ü' | 'ú' | 'ù' | 'û' | 'ü' => 'u',
                'Ç' | 'ç' => 'c',
                'Ñ' | 'ñ' => 'n',
                'Ý' | 'ý' | 'ÿ' => 'y',
                other => other,
            };
            plain.to_lowercase()
        })
        .collect()
}

pub fn names_matching(names: Vec<String>, search: Option<&str>, limit: i64) -> Vec<String> {
    let term = search.map(fold).unwrap_or_default();
    let mut found: Vec<String> = names
        .into_iter()
        .filter(|name| fold(name).contains(&term))
        .collect();
    found.sort_by(|a, b| fold(a).cmp(&fold(b)).then_with(|| a.cmp(b)));
    found.dedup();
    found.truncate(usize::try_from(limit).unwrap_or(0));
    found
}
