use chrono::{DateTime, Utc};
use shared_kernel::{CallerKind, DomainError};
use uuid::Uuid;

use crate::enterprise::value_objects::actor_kind::{ActorKind, actor_id};
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

#[derive(Debug, Clone, PartialEq)]
pub struct RequestRecord {
    id: Uuid,
    request_id: Uuid,
    company_id: Option<Uuid>,
    actor: CallerKind,
    method: String,
    route: String,
    params: serde_json::Value,
    status: i16,
    duration_ms: i32,
    ip: Option<String>,
    user_agent: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

pub struct RequestRecordFields {
    pub id: Uuid,
    pub request_id: Uuid,
    pub company_id: Option<Uuid>,
    pub actor: CallerKind,
    pub method: String,
    pub route: String,
    pub params: serde_json::Value,
    pub status: i16,
    pub duration_ms: i32,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub assistant_connection_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
}

impl RequestRecord {
    pub fn new(fields: RequestRecordFields) -> Result<Self, DomainError> {
        Self::restore(fields, None)
    }

    pub fn restore(
        fields: RequestRecordFields,
        anonymized_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        if fields.actor == CallerKind::System {
            return Err(invalid(
                "actor_kind",
                "Uma requisição é feita por uma pessoa, uma chave de integração ou sem login.",
            ));
        }
        if fields.method.trim().is_empty() {
            return Err(invalid("method", "Informe o método da requisição."));
        }
        if fields.route.trim().is_empty() {
            return Err(invalid("route", "Informe a rota da requisição."));
        }
        if !(100..=999).contains(&fields.status) {
            return Err(invalid("status", "Código de resposta inválido."));
        }
        if fields.duration_ms < 0 {
            return Err(invalid("duration_ms", "A duração não pode ser negativa."));
        }

        Ok(Self {
            id: fields.id,
            request_id: fields.request_id,
            company_id: fields.company_id,
            actor: fields.actor,
            method: fields.method,
            route: fields.route,
            params: fields.params,
            status: fields.status,
            duration_ms: fields.duration_ms,
            ip: fields.ip,
            user_agent: fields.user_agent,
            assistant_connection_id: fields.assistant_connection_id,
            occurred_at: fields.occurred_at,
            anonymized_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn company_id(&self) -> Option<Uuid> {
        self.company_id
    }

    pub fn actor(&self) -> &CallerKind {
        &self.actor
    }

    pub fn actor_kind(&self) -> ActorKind {
        ActorKind::of(&self.actor)
    }

    pub fn actor_id(&self) -> Option<Uuid> {
        actor_id(&self.actor)
    }

    pub fn method(&self) -> &str {
        &self.method
    }

    /// A finance document's record, which an assistant connection never reads.
    pub fn is_about_a_document(&self) -> bool {
        self.route() == "/documents" || self.route().starts_with("/documents/")
    }

    pub fn route(&self) -> &str {
        &self.route
    }

    pub fn params(&self) -> &serde_json::Value {
        &self.params
    }

    pub fn status(&self) -> i16 {
        self.status
    }

    pub fn duration_ms(&self) -> i32 {
        self.duration_ms
    }

    pub fn ip(&self) -> Option<&str> {
        self.ip.as_deref()
    }

    pub fn user_agent(&self) -> Option<&str> {
        self.user_agent.as_deref()
    }

    pub fn assistant_connection_id(&self) -> Option<Uuid> {
        self.assistant_connection_id
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub fn anonymized_at(&self) -> Option<DateTime<Utc>> {
        self.anonymized_at
    }

    pub fn referenced_ids(&self) -> Vec<Uuid> {
        match self.actor {
            CallerKind::User(user_id) => vec![user_id],
            _ => Vec::new(),
        }
    }

    pub fn apply_purge(&mut self, purged: &PurgedSubject, at: DateTime<Utc>) -> bool {
        let PurgedSubject::User {
            user_id,
            replacement_id,
        } = *purged
        else {
            return false;
        };
        if self.actor != CallerKind::User(user_id) {
            return false;
        }

        self.actor = CallerKind::User(replacement_id);
        self.ip = None;
        self.user_agent = None;
        self.anonymized_at = Some(at);
        true
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fields(actor: CallerKind) -> RequestRecordFields {
        RequestRecordFields {
            id: Uuid::now_v7(),
            request_id: Uuid::now_v7(),
            company_id: Some(Uuid::now_v7()),
            actor,
            method: "GET".to_string(),
            route: "/partners/{id}".to_string(),
            params: json!({ "path": { "id": "1" }, "query": {} }),
            status: 200,
            duration_ms: 12,
            ip: Some("203.0.113.7".to_string()),
            user_agent: Some("Mozilla/5.0".to_string()),
            assistant_connection_id: None,
            occurred_at: Utc::now(),
        }
    }

    fn invalid_field(fields: RequestRecordFields) -> &'static str {
        match RequestRecord::new(fields) {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn keeps_what_the_request_handled_carries() {
        let user_id = Uuid::now_v7();
        let fields = fields(CallerKind::User(user_id));
        let (id, occurred_at) = (fields.id, fields.occurred_at);

        let record = RequestRecord::new(fields).unwrap();

        assert_eq!(record.id(), id);
        assert_eq!(record.actor_kind(), ActorKind::User);
        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.route(), "/partners/{id}");
        assert_eq!(record.status(), 200);
        assert_eq!(record.ip(), Some("203.0.113.7"));
        assert_eq!(record.occurred_at(), occurred_at);
        assert_eq!(record.anonymized_at(), None);
    }

    #[test]
    fn an_anonymous_request_has_no_actor_id() {
        let record = RequestRecord::new(fields(CallerKind::Anonymous)).unwrap();

        assert_eq!(record.actor_kind(), ActorKind::Anonymous);
        assert_eq!(record.actor_id(), None);
        assert!(record.referenced_ids().is_empty());
    }

    #[test]
    fn the_system_does_not_make_requests() {
        assert_eq!(invalid_field(fields(CallerKind::System)), "actor_kind");
    }

    #[test]
    fn requires_a_method_a_route_a_valid_status_and_a_duration() {
        let mut no_method = fields(CallerKind::Anonymous);
        no_method.method = " ".to_string();
        let mut no_route = fields(CallerKind::Anonymous);
        no_route.route = String::new();
        let mut status = fields(CallerKind::Anonymous);
        status.status = 99;
        let mut duration = fields(CallerKind::Anonymous);
        duration.duration_ms = -1;

        assert_eq!(invalid_field(no_method), "method");
        assert_eq!(invalid_field(no_route), "route");
        assert_eq!(invalid_field(status), "status");
        assert_eq!(invalid_field(duration), "duration_ms");
    }

    #[test]
    fn a_purged_user_is_replaced_and_their_ip_and_user_agent_cleared() {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let at = Utc::now();
        let mut record = RequestRecord::new(fields(CallerKind::User(user_id))).unwrap();

        assert!(record.apply_purge(&purged, at));

        assert_eq!(record.actor_id(), purged.replacement_id());
        assert_eq!(record.actor_kind(), ActorKind::User);
        assert_eq!(record.ip(), None);
        assert_eq!(record.user_agent(), None);
        assert_eq!(record.anonymized_at(), Some(at));
        assert_eq!(record.route(), "/partners/{id}");
    }

    #[test]
    fn accepts_the_response_codes_from_100_to_999_and_nothing_else() {
        for status in [100, 200, 599, 999] {
            let mut accepted = fields(CallerKind::Anonymous);
            accepted.status = status;
            assert!(RequestRecord::new(accepted).is_ok(), "{status}");
        }
        for status in [0, 99, 1000, -200] {
            let mut refused = fields(CallerKind::Anonymous);
            refused.status = status;
            assert_eq!(invalid_field(refused), "status", "{status}");
        }
    }

    #[test]
    fn a_request_of_an_integration_key_keeps_its_ip_and_user_agent_and_its_id() {
        let key_id = Uuid::now_v7();

        let record = RequestRecord::new(fields(CallerKind::Integration(key_id))).unwrap();

        assert_eq!(record.actor_kind(), ActorKind::Integration);
        assert_eq!(record.actor_id(), Some(key_id));
        assert_eq!(record.ip(), Some("203.0.113.7"));
        assert!(record.referenced_ids().is_empty());
    }

    #[test]
    fn applying_the_same_purge_twice_changes_nothing_the_second_time() {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let mut record = RequestRecord::new(fields(CallerKind::User(user_id))).unwrap();

        assert!(record.apply_purge(&purged, Utc::now()));
        let after_the_first = record.clone();

        assert!(!record.apply_purge(&purged, Utc::now()));
        assert_eq!(record, after_the_first);
    }

    #[test]
    fn another_actor_or_subject_kind_leaves_the_record_untouched() {
        let user_id = Uuid::now_v7();
        let original = RequestRecord::new(fields(CallerKind::Integration(Uuid::now_v7()))).unwrap();

        for purged in [
            PurgedSubject::user(user_id),
            PurgedSubject::partner(user_id),
            PurgedSubject::company(original.company_id().unwrap()),
        ] {
            let mut record = original.clone();
            assert!(!record.apply_purge(&purged, Utc::now()));
            assert_eq!(record, original);
        }
    }
}
