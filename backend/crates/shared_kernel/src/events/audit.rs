use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actor::{CallerKind, Origin};
use crate::events::EventEnvelope;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_permission: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_connection_id: Option<Uuid>,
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
            read_permission: None,
            assistant_connection_id: caller.assistant_connection_id(),
        }
    }

    pub fn before(self, state: serde_json::Value) -> Self {
        Self {
            before: Some(state),
            ..self
        }
    }

    pub fn after(self, state: serde_json::Value) -> Self {
        Self {
            after: Some(state),
            ..self
        }
    }

    pub fn personal_fields<S: Into<String>>(self, paths: impl IntoIterator<Item = S>) -> Self {
        Self {
            personal_fields: paths.into_iter().map(Into::into).collect(),
            ..self
        }
    }

    pub fn subject_ids(self, ids: impl IntoIterator<Item = Uuid>) -> Self {
        Self {
            subject_ids: ids.into_iter().collect(),
            ..self
        }
    }

    pub fn read_permission(self, permission: &str) -> Self {
        Self {
            read_permission: Some(permission.to_string()),
            ..self
        }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_connection_id: Option<Uuid>,
}

impl_event!(ActionPerformed, RequestHandled);

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::actor::{Actor, Caller};
    use crate::events::Event;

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
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert_eq!(action.read_permission, None);
        assert_eq!(action.assistant_connection_id, None);
    }

    #[test]
    fn new_copies_the_assistant_connection_of_the_actor() {
        let connection_id = Uuid::now_v7();
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, BTreeSet::new())
            .with_assistant_connection(connection_id);

        let action =
            ActionPerformed::new(&actor, "party.partner.update", "partner", Uuid::now_v7());

        assert_eq!(action.assistant_connection_id, Some(connection_id));
        assert_eq!(
            action.envelope().payload["assistant_connection_id"],
            json!(connection_id)
        );
        assert_eq!(
            action.envelope().decode::<ActionPerformed>().unwrap(),
            action
        );
    }

    #[test]
    fn an_action_without_assistant_connection_omits_it_and_an_older_payload_decodes_as_none() {
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.partner.update",
            "partner",
            Uuid::now_v7(),
        );
        let older = action.envelope().payload;
        let mut with_null = older.clone();
        with_null["assistant_connection_id"] = serde_json::Value::Null;

        assert!(older.get("assistant_connection_id").is_none());
        for payload in [older, with_null] {
            let decoded: ActionPerformed = serde_json::from_value(payload).unwrap();
            assert_eq!(decoded.assistant_connection_id, None);
            assert_eq!(decoded, action);
        }
    }

    #[test]
    fn an_older_request_handled_payload_decodes_without_assistant_connection() {
        let older = json!({
            "request_id": Uuid::now_v7(),
            "actor": { "kind": "user", "id": Uuid::now_v7() },
            "company_id": null,
            "method": "GET",
            "route": "/partners",
            "params": {},
            "status": 200,
            "duration_ms": 3,
            "ip": null,
            "user_agent": null
        });

        let decoded: RequestHandled = serde_json::from_value(older).unwrap();

        assert_eq!(decoded.assistant_connection_id, None);
        assert!(
            serde_json::to_value(&decoded)
                .unwrap()
                .get("assistant_connection_id")
                .is_none()
        );
    }

    #[test]
    fn read_permission_names_the_permission_that_shows_the_personal_values() {
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.partner_payment_account.update",
            "partner_payment_account",
            Uuid::now_v7(),
        )
        .read_permission("partner_payment_account:read");

        assert_eq!(
            action.read_permission.as_deref(),
            Some("partner_payment_account:read")
        );
        assert_eq!(
            action.envelope().payload["read_permission"],
            "partner_payment_account:read"
        );
    }

    #[test]
    fn an_action_without_read_permission_keeps_its_payload_and_an_older_one_decodes_as_none() {
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.partner.update",
            "partner",
            Uuid::now_v7(),
        );
        let older = action.envelope().payload;
        let mut with_null = older.clone();
        with_null["read_permission"] = serde_json::Value::Null;

        assert!(older.get("read_permission").is_none());
        for payload in [older, with_null] {
            let decoded: ActionPerformed = serde_json::from_value(payload).unwrap();
            assert_eq!(decoded, action);
        }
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
    fn builder_sets_states_personal_fields_and_subjects() {
        let partner_id = Uuid::now_v7();

        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.partner.update",
            "partner",
            partner_id,
        )
        .before(json!({ "name": "Antigo" }))
        .after(json!({ "name": "Novo" }))
        .personal_fields(["/name"])
        .subject_ids([partner_id]);

        assert_eq!(action.before, Some(json!({ "name": "Antigo" })));
        assert_eq!(action.after, Some(json!({ "name": "Novo" })));
        assert_eq!(action.personal_fields, vec!["/name".to_string()]);
        assert_eq!(action.subject_ids, vec![partner_id]);
    }

    #[test]
    fn envelope_wraps_the_action_with_its_own_request_and_actor() {
        let request_id = Uuid::now_v7();
        let key_id = Uuid::now_v7();
        let actor = Actor::integration(Some(request_id), key_id, Uuid::now_v7(), BTreeSet::new());
        let action =
            ActionPerformed::new(&actor, "weighing.ticket.register", "ticket", Uuid::now_v7());

        let envelope = action.envelope();

        assert_eq!(envelope.event_type, ActionPerformed::TYPE);
        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::Integration(key_id));
        assert!(!envelope.sensitive);
        assert_eq!(envelope.decode::<ActionPerformed>().unwrap(), action);
    }

    #[test]
    fn request_handled_round_trips_through_an_envelope() {
        let event = RequestHandled {
            request_id: Uuid::now_v7(),
            actor: CallerKind::Anonymous,
            company_id: None,
            method: "GET".to_string(),
            route: "/partners/{id}".to_string(),
            params: json!({ "id": Uuid::now_v7() }),
            status: 200,
            duration_ms: 12,
            ip: Some("203.0.113.7".to_string()),
            user_agent: None,
            assistant_connection_id: Some(Uuid::now_v7()),
        };

        let envelope = EventEnvelope::new(&Caller::system(Some(event.request_id)), &event);

        assert_eq!(envelope.event_type, "RequestHandled");
        assert_eq!(envelope.decode::<RequestHandled>().unwrap(), event);
    }
}
