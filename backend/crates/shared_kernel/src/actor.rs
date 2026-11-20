use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum CallerKind {
    Anonymous,
    User(Uuid),
    Integration(Uuid),
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    request_id: Option<Uuid>,
    kind: CallerKind,
}

impl Caller {
    pub fn new(request_id: Option<Uuid>, kind: CallerKind) -> Self {
        Self { request_id, kind }
    }

    pub fn system(request_id: Option<Uuid>) -> Self {
        Self::new(request_id, CallerKind::System)
    }

    pub fn request_id(&self) -> Option<Uuid> {
        self.request_id
    }

    pub fn kind(&self) -> &CallerKind {
        &self.kind
    }

    pub fn user_id(&self) -> Option<Uuid> {
        match self.kind {
            CallerKind::User(user_id) => Some(user_id),
            _ => None,
        }
    }

    pub fn require_user(&self) -> Result<Uuid, UseCaseError> {
        match self.kind {
            CallerKind::User(user_id) => Ok(user_id),
            CallerKind::Anonymous => Err(UseCaseError::Unauthenticated),
            CallerKind::Integration(_) | CallerKind::System => Err(UseCaseError::Forbidden("user")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    caller: Caller,
    company_id: Uuid,
    owner: bool,
    permissions: BTreeSet<String>,
}

impl Actor {
    pub fn user(
        request_id: Option<Uuid>,
        user_id: Uuid,
        company_id: Uuid,
        owner: bool,
        permissions: BTreeSet<String>,
    ) -> Self {
        Self {
            caller: Caller::new(request_id, CallerKind::User(user_id)),
            company_id,
            owner,
            permissions,
        }
    }

    pub fn integration(
        request_id: Option<Uuid>,
        key_id: Uuid,
        company_id: Uuid,
        permissions: BTreeSet<String>,
    ) -> Self {
        Self {
            caller: Caller::new(request_id, CallerKind::Integration(key_id)),
            company_id,
            owner: false,
            permissions,
        }
    }

    pub fn system(request_id: Option<Uuid>, company_id: Uuid) -> Self {
        Self {
            caller: Caller::system(request_id),
            company_id,
            owner: true,
            permissions: BTreeSet::new(),
        }
    }

    pub fn caller(&self) -> &Caller {
        &self.caller
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn user_id(&self) -> Option<Uuid> {
        self.caller.user_id()
    }

    pub fn is_owner(&self) -> bool {
        self.owner
    }

    pub fn has(&self, permission: &str) -> bool {
        self.owner || self.permissions.contains(permission)
    }

    pub fn require(&self, permission: &'static str) -> Result<(), UseCaseError> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden(permission))
        }
    }

    pub fn require_owner(&self) -> Result<(), UseCaseError> {
        if self.is_owner() {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden("owner"))
        }
    }
}

pub trait Origin {
    fn caller(&self) -> &Caller;
    fn company(&self) -> Option<Uuid>;
}

impl Origin for Caller {
    fn caller(&self) -> &Caller {
        self
    }

    fn company(&self) -> Option<Uuid> {
        None
    }
}

impl Origin for Actor {
    fn caller(&self) -> &Caller {
        &self.caller
    }

    fn company(&self) -> Option<Uuid> {
        Some(self.company_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn permissions(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn owner_has_every_permission() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

        assert!(actor.is_owner());
        assert!(actor.has("partner:create"));
        assert!(actor.require("partner:create").is_ok());
        assert!(actor.require_owner().is_ok());
    }

    #[test]
    fn restricted_user_has_only_granted_permissions() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:read"]),
        );

        assert!(!actor.is_owner());
        assert!(actor.has("partner:read"));
        assert!(!actor.has("partner:create"));
    }

    #[test]
    fn require_returns_forbidden_with_the_missing_permission() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, BTreeSet::new());

        assert!(matches!(
            actor.require("partner:create"),
            Err(UseCaseError::Forbidden("partner:create"))
        ));
    }

    #[test]
    fn require_owner_rejects_restricted_user() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:read"]),
        );

        assert!(matches!(
            actor.require_owner(),
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[test]
    fn integration_is_never_owner() {
        let actor = Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            permissions(&["ticket:create"]),
        );

        assert!(!actor.is_owner());
        assert!(actor.has("ticket:create"));
        assert!(!actor.has("ticket:delete"));
        assert!(matches!(
            actor.require_owner(),
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert_eq!(actor.user_id(), None);
    }

    #[test]
    fn system_passes_every_check() {
        let actor = Actor::system(None, Uuid::now_v7());

        assert!(actor.is_owner());
        assert!(actor.has("partner:delete"));
        assert!(actor.require("partner:delete").is_ok());
        assert!(actor.require_owner().is_ok());
        assert_eq!(actor.caller().kind(), &CallerKind::System);
    }

    #[test]
    fn actor_keeps_request_user_and_company() {
        let request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let actor = Actor::user(
            Some(request_id),
            user_id,
            company_id,
            false,
            BTreeSet::new(),
        );

        assert_eq!(actor.caller().request_id(), Some(request_id));
        assert_eq!(actor.user_id(), Some(user_id));
        assert_eq!(actor.company_id(), company_id);
    }

    #[test]
    fn require_user_returns_the_user_id() {
        let user_id = Uuid::now_v7();
        let caller = Caller::new(None, CallerKind::User(user_id));

        assert_eq!(caller.require_user().ok(), Some(user_id));
        assert_eq!(caller.user_id(), Some(user_id));
    }

    #[test]
    fn require_user_rejects_anonymous_as_unauthenticated() {
        let caller = Caller::new(None, CallerKind::Anonymous);

        assert!(matches!(
            caller.require_user(),
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[test]
    fn require_user_rejects_integration_and_system_as_forbidden() {
        let integration = Caller::new(None, CallerKind::Integration(Uuid::now_v7()));
        let system = Caller::system(None);

        assert!(matches!(
            integration.require_user(),
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            system.require_user(),
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[test]
    fn caller_origin_has_no_company() {
        let caller = Caller::system(None);

        assert_eq!(Origin::company(&caller), None);
    }

    #[test]
    fn actor_origin_has_its_company() {
        let company_id = Uuid::now_v7();
        let actor = Actor::system(None, company_id);

        assert_eq!(Origin::company(&actor), Some(company_id));
    }

    #[test]
    fn caller_kind_serializes_with_type_and_id() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(CallerKind::User(user_id)).ok(),
            Some(serde_json::json!({ "type": "user", "id": user_id }))
        );
        assert_eq!(
            serde_json::to_value(CallerKind::Anonymous).ok(),
            Some(serde_json::json!({ "type": "anonymous" }))
        );
    }

    #[test]
    fn require_accepts_a_granted_permission() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:create"]),
        );

        assert!(actor.require("partner:create").is_ok());
    }

    #[test]
    fn integration_without_the_permission_is_forbidden() {
        let actor = Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            permissions(&["ticket:create"]),
        );

        assert!(matches!(
            actor.require("ticket:delete"),
            Err(UseCaseError::Forbidden("ticket:delete"))
        ));
    }

    #[test]
    fn system_actor_has_no_user() {
        let actor = Actor::system(Some(Uuid::now_v7()), Uuid::now_v7());

        assert_eq!(actor.user_id(), None);
        assert!(matches!(
            actor.caller().require_user(),
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[test]
    fn system_caller_keeps_the_request_id() {
        let request_id = Uuid::now_v7();

        let caller = Caller::system(Some(request_id));

        assert_eq!(caller.request_id(), Some(request_id));
        assert_eq!(caller.user_id(), None);
    }

    #[test]
    fn caller_kind_round_trips_through_json() {
        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
            CallerKind::System,
        ] {
            let restored = serde_json::to_value(kind)
                .ok()
                .and_then(|value| serde_json::from_value::<CallerKind>(value).ok());

            assert_eq!(restored, Some(kind));
        }
    }
}
