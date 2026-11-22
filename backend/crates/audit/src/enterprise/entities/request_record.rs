use std::fmt;

use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{MASKED, PurgedSubject, anonymized_month};
use crate::enterprise::value_objects::{ActorKind, SubjectKind};

#[derive(Clone, PartialEq)]
pub(crate) struct RequestRecord {
    id: Uuid,
    request_id: Uuid,
    company_id: Option<Uuid>,
    actor_kind: ActorKind,
    actor_id: Option<Uuid>,
    method: String,
    route: String,
    params: serde_json::Value,
    status: i16,
    duration_ms: i32,
    ip: Option<String>,
    user_agent: Option<String>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

pub(crate) struct RequestRecordFields {
    pub(crate) id: Uuid,
    pub(crate) request_id: Uuid,
    pub(crate) company_id: Option<Uuid>,
    pub(crate) actor_kind: ActorKind,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) method: String,
    pub(crate) route: String,
    pub(crate) params: serde_json::Value,
    pub(crate) status: i16,
    pub(crate) duration_ms: i32,
    pub(crate) ip: Option<String>,
    pub(crate) user_agent: Option<String>,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) anonymized_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for RequestRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestRecord")
            .field("id", &self.id)
            .field("request_id", &self.request_id)
            .field("company_id", &self.company_id)
            .field("actor_kind", &self.actor_kind)
            .field("actor_id", &self.actor_id)
            .field("method", &self.method)
            .field("route", &self.route)
            .field("status", &self.status)
            .field("duration_ms", &self.duration_ms)
            .field("occurred_at", &self.occurred_at)
            .field("anonymized_at", &self.anonymized_at)
            .finish_non_exhaustive()
    }
}

impl RequestRecord {
    pub(crate) fn new(fields: RequestRecordFields) -> Result<Self, DomainError> {
        Self::restore(RequestRecordFields {
            occurred_at: fields.occurred_at.trunc_subsecs(6),
            anonymized_at: None,
            ..fields
        })
    }

    pub(crate) fn restore(fields: RequestRecordFields) -> Result<Self, DomainError> {
        if fields.actor_kind == ActorKind::System {
            return Err(DomainError::invalid(
                "actor_kind",
                "Uma requisição não pode ter o sistema como autor.",
            ));
        }
        if fields.actor_kind.has_id() != fields.actor_id.is_some() {
            return Err(DomainError::invalid(
                "actor_id",
                "O id do autor não combina com o tipo do autor.",
            ));
        }
        if fields.method.trim().is_empty() {
            return Err(DomainError::invalid("method", "Informe o método."));
        }
        if fields.route.trim().is_empty() {
            return Err(DomainError::invalid("route", "Informe a rota."));
        }
        if !(100..=599).contains(&fields.status) {
            return Err(DomainError::invalid("status", "Status HTTP inválido."));
        }
        if fields.duration_ms < 0 {
            return Err(DomainError::invalid(
                "duration_ms",
                "A duração não pode ser negativa.",
            ));
        }
        Ok(Self {
            id: fields.id,
            request_id: fields.request_id,
            company_id: fields.company_id,
            actor_kind: fields.actor_kind,
            actor_id: fields.actor_id,
            method: fields.method,
            route: fields.route,
            params: fields.params,
            status: fields.status,
            duration_ms: fields.duration_ms,
            ip: fields.ip,
            user_agent: fields.user_agent,
            occurred_at: fields.occurred_at,
            anonymized_at: fields.anonymized_at,
        })
    }

    pub(crate) fn checked_ids(&self) -> Vec<Uuid> {
        self.actor_id.into_iter().collect()
    }

    pub(crate) fn apply_purged(&mut self, purged: &[PurgedSubject], now: DateTime<Utc>) {
        for subject in purged {
            self.anonymize(subject, Uuid::new_v4(), now);
        }
    }

    pub(crate) fn anonymize(
        &mut self,
        subject: &PurgedSubject,
        replacement: Uuid,
        now: DateTime<Utc>,
    ) -> bool {
        if subject.kind() != SubjectKind::User || self.actor_id != Some(subject.subject_id()) {
            return false;
        }
        self.actor_id = Some(replacement);
        self.ip = None;
        self.user_agent = None;
        self.anonymized_at = Some(anonymized_month(self.anonymized_at.unwrap_or(now)));
        true
    }

    pub(crate) fn clear_client(&mut self, now: DateTime<Utc>) -> bool {
        if self.actor_kind != ActorKind::Anonymous
            || (self.ip.is_none() && self.user_agent.is_none())
        {
            return false;
        }
        self.ip = None;
        self.user_agent = None;
        self.anonymized_at = Some(anonymized_month(self.anonymized_at.unwrap_or(now)));
        true
    }

    pub(crate) fn masked(&self) -> Self {
        let mut masked = self.clone();
        masked.ip = masked.ip.map(|_| MASKED.to_string());
        masked.user_agent = masked.user_agent.map(|_| MASKED.to_string());
        masked
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub(crate) fn company_id(&self) -> Option<Uuid> {
        self.company_id
    }

    pub(crate) fn actor_kind(&self) -> ActorKind {
        self.actor_kind
    }

    pub(crate) fn actor_id(&self) -> Option<Uuid> {
        self.actor_id
    }

    pub(crate) fn method(&self) -> &str {
        &self.method
    }

    pub(crate) fn route(&self) -> &str {
        &self.route
    }

    pub(crate) fn params(&self) -> &serde_json::Value {
        &self.params
    }

    pub(crate) fn status(&self) -> i16 {
        self.status
    }

    pub(crate) fn duration_ms(&self) -> i32 {
        self.duration_ms
    }

    pub(crate) fn ip(&self) -> Option<&str> {
        self.ip.as_deref()
    }

    pub(crate) fn user_agent(&self) -> Option<&str> {
        self.user_agent.as_deref()
    }

    pub(crate) fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub(crate) fn anonymized_at(&self) -> Option<DateTime<Utc>> {
        self.anonymized_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    pub(crate) fn fields(actor_kind: ActorKind, actor_id: Option<Uuid>) -> RequestRecordFields {
        RequestRecordFields {
            id: Uuid::now_v7(),
            request_id: Uuid::now_v7(),
            company_id: Some(Uuid::now_v7()),
            actor_kind,
            actor_id,
            method: "GET".into(),
            route: "/partners/{id}".into(),
            params: json!({ "id": "1" }),
            status: 200,
            duration_ms: 12,
            ip: Some("10.0.0.1".into()),
            user_agent: Some("Firefox".into()),
            occurred_at: Utc::now(),
            anonymized_at: None,
        }
    }

    pub(crate) fn request_fields_of(record: &RequestRecord) -> RequestRecordFields {
        RequestRecordFields {
            id: record.id,
            request_id: record.request_id,
            company_id: record.company_id,
            actor_kind: record.actor_kind,
            actor_id: record.actor_id,
            method: record.method.clone(),
            route: record.route.clone(),
            params: record.params.clone(),
            status: record.status,
            duration_ms: record.duration_ms,
            ip: record.ip.clone(),
            user_agent: record.user_agent.clone(),
            occurred_at: record.occurred_at,
            anonymized_at: record.anonymized_at,
        }
    }

    pub(crate) fn record_by(user_id: Uuid) -> RequestRecord {
        RequestRecord::new(fields(ActorKind::User, Some(user_id))).unwrap()
    }

    #[test]
    fn new_keeps_the_fields_and_starts_not_anonymized() {
        let user_id = Uuid::now_v7();
        let record = RequestRecord::new(RequestRecordFields {
            anonymized_at: Some(Utc::now()),
            ..fields(ActorKind::User, Some(user_id))
        })
        .unwrap();

        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.route(), "/partners/{id}");
        assert_eq!(record.ip(), Some("10.0.0.1"));
        assert!(record.anonymized_at().is_none());
    }

    #[test]
    fn the_actor_id_matches_the_actor_kind() {
        assert!(RequestRecord::new(fields(ActorKind::User, None)).is_err());
        assert!(RequestRecord::new(fields(ActorKind::Anonymous, Some(Uuid::now_v7()))).is_err());
        assert!(RequestRecord::new(fields(ActorKind::Anonymous, None)).is_ok());
        assert!(RequestRecord::new(fields(ActorKind::Integration, Some(Uuid::now_v7()))).is_ok());
    }

    #[test]
    fn a_request_never_has_the_system_as_actor() {
        assert!(RequestRecord::new(fields(ActorKind::System, None)).is_err());
    }

    #[test]
    fn rejects_an_empty_method_or_route_a_bad_status_or_a_negative_duration() {
        let base = || fields(ActorKind::Anonymous, None);

        assert!(
            RequestRecord::new(RequestRecordFields {
                method: " ".into(),
                ..base()
            })
            .is_err()
        );
        assert!(
            RequestRecord::new(RequestRecordFields {
                route: String::new(),
                ..base()
            })
            .is_err()
        );
        assert!(
            RequestRecord::new(RequestRecordFields {
                status: 99,
                ..base()
            })
            .is_err()
        );
        assert!(
            RequestRecord::new(RequestRecordFields {
                status: 600,
                ..base()
            })
            .is_err()
        );
        assert!(
            RequestRecord::new(RequestRecordFields {
                duration_ms: -1,
                ..base()
            })
            .is_err()
        );
    }

    #[test]
    fn anonymizing_the_actor_replaces_the_id_and_clears_ip_and_user_agent() {
        let user_id = Uuid::now_v7();
        let mut record = record_by(user_id);
        let subject = PurgedSubject::new(SubjectKind::User, user_id, Utc::now());
        let replacement = Uuid::now_v7();

        assert!(record.anonymize(&subject, replacement, Utc::now()));

        assert_eq!(record.actor_id(), Some(replacement));
        assert!(record.ip().is_none());
        assert!(record.user_agent().is_none());
        assert!(record.anonymized_at().is_some());
        assert_eq!(record.route(), "/partners/{id}");
    }

    #[test]
    fn anonymizing_keeps_the_first_time() {
        let user_id = Uuid::now_v7();
        let mut record = record_by(user_id);
        let first = PurgedSubject::new(SubjectKind::User, user_id, Utc::now());
        let replacement = Uuid::now_v7();
        record.anonymize(&first, replacement, Utc::now());
        let at = record.anonymized_at();
        let again = PurgedSubject::new(SubjectKind::User, replacement, Utc::now());

        record.anonymize(
            &again,
            Uuid::now_v7(),
            Utc::now() + chrono::Duration::hours(1),
        );

        assert_eq!(record.anonymized_at(), at);
    }

    #[test]
    fn leaves_records_of_other_actors_partners_and_companies_alone() {
        let user_id = Uuid::now_v7();
        let mut record = record_by(user_id);
        let purged = [
            PurgedSubject::new(SubjectKind::User, Uuid::now_v7(), Utc::now()),
            PurgedSubject::new(SubjectKind::Partner, user_id, Utc::now()),
            PurgedSubject::new(
                SubjectKind::Company,
                record.company_id().unwrap(),
                Utc::now(),
            ),
        ];
        let before = record.clone();

        record.apply_purged(&purged, Utc::now());

        assert!(record == before);
    }

    #[test]
    fn late_records_get_a_new_replacement_each() {
        let user_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::User, user_id, Utc::now());
        let mut first = record_by(user_id);
        let mut second = record_by(user_id);

        first.apply_purged(std::slice::from_ref(&subject), Utc::now());
        second.apply_purged(std::slice::from_ref(&subject), Utc::now());

        assert_ne!(first.actor_id(), Some(user_id));
        assert_ne!(second.actor_id(), Some(user_id));
        assert_ne!(first.actor_id(), second.actor_id());
        assert_eq!(first.actor_id().unwrap().get_version_num(), 4);
        assert_eq!(
            first.anonymized_at(),
            Some(anonymized_month(first.anonymized_at().unwrap()))
        );
    }

    #[test]
    fn clearing_the_client_only_touches_anonymous_records_with_a_client() {
        let mut anonymous = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let mut by_user = record_by(Uuid::now_v7());

        assert!(anonymous.clear_client(Utc::now()));
        assert!(!anonymous.clear_client(Utc::now()));
        assert!(!by_user.clear_client(Utc::now()));

        assert!(anonymous.ip().is_none());
        assert!(anonymous.user_agent().is_none());
        assert!(anonymous.anonymized_at().is_some());
        assert!(by_user.ip().is_some());
    }

    #[test]
    fn masked_hides_the_ip_and_the_user_agent_only() {
        let record = record_by(Uuid::now_v7());

        let masked = record.masked();

        assert_eq!(masked.ip(), Some("[masked]"));
        assert_eq!(masked.user_agent(), Some("[masked]"));
        assert_eq!(masked.actor_id(), record.actor_id());
        assert_ne!(record.ip(), Some("[masked]"));
    }

    #[test]
    fn debug_hides_the_ip_the_user_agent_and_the_params() {
        let record = record_by(Uuid::now_v7());

        let output = format!("{record:?}");

        assert!(output.contains(&record.id().to_string()));
        assert!(!output.contains("10.0.0.1"));
        assert!(!output.contains("Firefox"));
        assert!(!output.contains("params"));
    }
}
