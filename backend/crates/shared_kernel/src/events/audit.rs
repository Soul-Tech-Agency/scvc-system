use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Event, EventEnvelope};
use crate::actor::{CallerKind, Origin};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionPerformed {
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub personal_fields: Vec<String>,
    pub subject_ids: Vec<Uuid>,
}

impl Event for ActionPerformed {
    const TYPE: &'static str = "ActionPerformed";
}

impl ActionPerformed {
    pub fn new(origin: &impl Origin, action: &str, entity: &str, entity_id: Uuid) -> Self {
        let caller = origin.caller();
        Self {
            request_id: caller.request_id(),
            actor: *caller.kind(),
            company_id: origin.company(),
            action: action.to_string(),
            entity: entity.to_string(),
            entity_id,
            before: None,
            after: None,
            personal_fields: Vec::new(),
            subject_ids: Vec::new(),
        }
    }

    pub fn before(mut self, state: serde_json::Value) -> Self {
        self.before = Some(state);
        self
    }

    pub fn after(mut self, state: serde_json::Value) -> Self {
        self.after = Some(state);
        self
    }

    pub fn personal_fields<S: Into<String>>(mut self, paths: impl IntoIterator<Item = S>) -> Self {
        self.personal_fields = paths.into_iter().map(Into::into).collect();
        self
    }

    pub fn subject_ids(mut self, ids: impl IntoIterator<Item = Uuid>) -> Self {
        self.subject_ids = ids.into_iter().collect();
        self
    }

    pub fn envelope(&self) -> EventEnvelope {
        EventEnvelope::wrap(self.request_id, self.actor, self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestHandled {
    pub request_id: Uuid,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub method: String,
    pub route: String,
    pub params: serde_json::Value,
    pub status: u16,
    pub duration_ms: u64,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

impl Event for RequestHandled {
    const TYPE: &'static str = "RequestHandled";
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::actor::{Actor, Caller};

    #[test]
    fn new_takes_request_actor_and_company_from_an_actor() {
        let request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let entity_id = Uuid::now_v7();
        let actor = Actor::user(Some(request_id), user_id, company_id, true, BTreeSet::new());

        let action = ActionPerformed::new(&actor, "party.partner.update", "partner", entity_id);

        assert_eq!(action.request_id, Some(request_id));
        assert_eq!(action.actor, CallerKind::User(user_id));
        assert_eq!(action.company_id, Some(company_id));
        assert_eq!(action.action, "party.partner.update");
        assert_eq!(action.entity, "partner");
        assert_eq!(action.entity_id, entity_id);
        assert_eq!(action.before, None);
        assert_eq!(action.after, None);
    }

    #[test]
    fn new_from_a_caller_has_no_company() {
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.user.register",
            "user",
            Uuid::now_v7(),
        );

        assert_eq!(action.company_id, None);
        assert_eq!(action.actor, CallerKind::System);
    }

    #[test]
    fn builders_set_states_fields_and_subjects() {
        let subject = Uuid::now_v7();

        let action = ActionPerformed::new(&Caller::system(None), "a.b.c", "b", subject)
            .before(json!({ "name": "A" }))
            .after(json!({ "name": "B" }))
            .personal_fields(["/name"])
            .subject_ids([subject]);

        assert_eq!(action.before, Some(json!({ "name": "A" })));
        assert_eq!(action.after, Some(json!({ "name": "B" })));
        assert_eq!(action.personal_fields, vec!["/name".to_string()]);
        assert_eq!(action.subject_ids, vec![subject]);
    }

    #[test]
    fn envelope_wraps_with_its_own_request_and_actor() {
        let request_id = Uuid::now_v7();
        let key_id = Uuid::now_v7();
        let actor = Actor::integration(Some(request_id), key_id, Uuid::now_v7(), BTreeSet::new());
        let action =
            ActionPerformed::new(&actor, "weighing.ticket.register", "ticket", Uuid::now_v7());

        let envelope = action.envelope();

        assert_eq!(envelope.event_type, "ActionPerformed");
        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::Integration(key_id));
        assert!(!envelope.sensitive);
        assert_eq!(envelope.decode::<ActionPerformed>().ok(), Some(action));
    }
}
