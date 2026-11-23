mod audit;
mod auth;
mod finance;
mod inventory;
mod party;
mod weighing;

pub use audit::{ActionPerformed, RequestHandled};
pub use auth::{ContactVerified, LoginCodeRequested, UserConfirmed, UserPurgeConfirmed};
pub use finance::{InputPurchaseItem, InputPurchaseRegistered, PurchaseRegistered};
pub use inventory::{
    BalanceChange, MovementRegistered, ProductPurged, PurchaseRejected, TicketStockPosted,
    TicketStockRejected, TicketStockReversalRejected, TicketStockReversed,
};
pub use party::{
    CompanyPurged, CompanyRemoved, MemberAdded, MemberRemoved, PartnerPurged, UserPurgeRequested,
    UserPurged, UserRegistered, UserRemoved,
};
pub use weighing::{
    TicketStockRequested, TicketStockReversalRequested, TicketsAwaitingStockDetected,
};

use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::actor::{CallerKind, Origin};

pub trait Event: Serialize + DeserializeOwned {
    const TYPE: &'static str;
    const SENSITIVE: bool = false;
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub id: Uuid,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub sensitive: bool,
    pub payload: serde_json::Value,
}

impl EventEnvelope {
    pub fn new<E: Event>(origin: &impl Origin, event: &E) -> Self {
        let caller = origin.caller();
        Self::wrap(caller.request_id(), *caller.kind(), event)
    }

    pub fn decode<E: Event>(&self) -> Result<E, serde_json::Error> {
        E::deserialize(&self.payload)
    }

    pub(crate) fn wrap<E: Event>(request_id: Option<Uuid>, actor: CallerKind, event: &E) -> Self {
        Self {
            id: Uuid::now_v7(),
            event_type: E::TYPE.to_string(),
            occurred_at: Utc::now(),
            request_id,
            actor,
            sensitive: E::SENSITIVE,
            payload: serde_json::to_value(event).unwrap_or(serde_json::Value::Null),
        }
    }
}

impl fmt::Debug for EventEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventEnvelope")
            .field("id", &self.id)
            .field("event_type", &self.event_type)
            .field("occurred_at", &self.occurred_at)
            .field("request_id", &self.request_id)
            .field("actor", &self.actor)
            .field("sensitive", &self.sensitive)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait EventSubscriber: Send + Sync {
    fn name(&self) -> &'static str;
    fn event_type(&self) -> &'static str;
    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxEntry {
    pub event_id: Uuid,
    pub subscriber: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::{Actor, Caller};
    use crate::value_objects::{Channel, LoginCodePurpose};

    #[test]
    fn new_copies_request_and_actor_from_a_caller() {
        let request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let caller = Caller::new(Some(request_id), CallerKind::User(user_id));

        let envelope = EventEnvelope::new(&caller, &UserConfirmed { user_id });

        assert_eq!(envelope.event_type, "UserConfirmed");
        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::User(user_id));
        assert!(!envelope.sensitive);
    }

    #[test]
    fn new_copies_request_and_actor_from_an_actor() {
        let request_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let actor = Actor::system(Some(request_id), company_id);

        let envelope = EventEnvelope::new(&actor, &CompanyRemoved { company_id });

        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::System);
    }

    #[test]
    fn new_generates_a_distinct_id_per_envelope() {
        let caller = Caller::system(None);
        let event = UserPurged {
            user_id: Uuid::now_v7(),
        };

        let first = EventEnvelope::new(&caller, &event);
        let second = EventEnvelope::new(&caller, &event);

        assert_ne!(first.id, second.id);
    }

    #[test]
    fn decode_returns_the_payload() {
        let event = PartnerPurged {
            partner_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
        };
        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.decode::<PartnerPurged>().ok(), Some(event));
    }

    #[test]
    fn decode_fails_for_another_payload() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &CompanyRemoved {
                company_id: Uuid::now_v7(),
            },
        );

        assert!(envelope.decode::<PartnerPurged>().is_err());
    }

    #[test]
    fn sensitive_event_marks_the_envelope() {
        let event = LoginCodeRequested {
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            channel: Channel::WhatsApp,
            destination: "+5514999999999".into(),
            code: "012345".into(),
            expires_at: Utc::now(),
        };

        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert!(envelope.sensitive);
        assert_eq!(envelope.event_type, "LoginCodeRequested");
    }

    #[test]
    fn debug_never_prints_the_payload() {
        let event = LoginCodeRequested {
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            channel: Channel::Email,
            destination: "ana@example.com".into(),
            code: "654321".into(),
            expires_at: Utc::now(),
        };
        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        let output = format!("{envelope:?}");

        assert!(!output.contains("654321"));
        assert!(!output.contains("ana@example.com"));
        assert!(!output.contains("payload"));
        assert!(output.contains(&envelope.id.to_string()));
        assert!(output.contains("LoginCodeRequested"));
    }

    #[test]
    fn envelope_round_trips_through_json() {
        let envelope = EventEnvelope::new(
            &Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous),
            &UserRemoved {
                user_id: Uuid::now_v7(),
            },
        );

        let json = serde_json::to_value(&envelope).ok();
        let restored = json.and_then(|value| serde_json::from_value::<EventEnvelope>(value).ok());

        assert_eq!(restored, Some(envelope));
    }

    #[test]
    fn new_sets_occurred_at_to_now_and_a_v7_id() {
        let before = Utc::now();

        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        let after = Utc::now();
        assert!(envelope.occurred_at >= before && envelope.occurred_at <= after);
        assert_eq!(envelope.id.get_version_num(), 7);
    }

    #[test]
    fn new_serializes_the_event_as_the_payload() {
        let company_id = Uuid::now_v7();

        let envelope = EventEnvelope::new(&Caller::system(None), &CompanyRemoved { company_id });

        assert_eq!(
            envelope.payload,
            serde_json::json!({ "company_id": company_id })
        );
    }

    #[test]
    fn every_event_type_is_its_name() {
        assert_eq!(UserRegistered::TYPE, "UserRegistered");
        assert_eq!(UserConfirmed::TYPE, "UserConfirmed");
        assert_eq!(ContactVerified::TYPE, "ContactVerified");
        assert_eq!(UserRemoved::TYPE, "UserRemoved");
        assert_eq!(UserPurged::TYPE, "UserPurged");
        assert_eq!(CompanyRemoved::TYPE, "CompanyRemoved");
        assert_eq!(PartnerPurged::TYPE, "PartnerPurged");
        assert_eq!(MemberRemoved::TYPE, "MemberRemoved");
        assert_eq!(CompanyPurged::TYPE, "CompanyPurged");
        assert_eq!(LoginCodeRequested::TYPE, "LoginCodeRequested");
        assert_eq!(ActionPerformed::TYPE, "ActionPerformed");
        assert_eq!(RequestHandled::TYPE, "RequestHandled");
    }

    #[test]
    fn only_login_code_requested_is_sensitive() {
        let sensitive = [
            (LoginCodeRequested::TYPE, LoginCodeRequested::SENSITIVE),
            (UserRegistered::TYPE, UserRegistered::SENSITIVE),
            (UserConfirmed::TYPE, UserConfirmed::SENSITIVE),
            (ContactVerified::TYPE, ContactVerified::SENSITIVE),
            (UserRemoved::TYPE, UserRemoved::SENSITIVE),
            (UserPurged::TYPE, UserPurged::SENSITIVE),
            (CompanyRemoved::TYPE, CompanyRemoved::SENSITIVE),
            (PartnerPurged::TYPE, PartnerPurged::SENSITIVE),
            (MemberRemoved::TYPE, MemberRemoved::SENSITIVE),
            (CompanyPurged::TYPE, CompanyPurged::SENSITIVE),
            (ActionPerformed::TYPE, ActionPerformed::SENSITIVE),
            (RequestHandled::TYPE, RequestHandled::SENSITIVE),
        ];

        let flagged: Vec<&str> = sensitive
            .iter()
            .filter(|(_, sensitive)| *sensitive)
            .map(|(name, _)| *name)
            .collect();

        assert_eq!(flagged, vec!["LoginCodeRequested"]);
    }

    #[test]
    fn envelope_serializes_its_fields_in_snake_case() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        let value = serde_json::to_value(&envelope).ok();
        let keys: Option<Vec<String>> = value
            .as_ref()
            .and_then(|v| v.as_object())
            .map(|object| object.keys().cloned().collect());

        assert_eq!(
            keys,
            Some(
                [
                    "actor",
                    "event_type",
                    "id",
                    "occurred_at",
                    "payload",
                    "request_id",
                    "sensitive"
                ]
                .map(String::from)
                .to_vec()
            )
        );
    }
}
