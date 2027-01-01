use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::UseCaseError;
use crate::value_objects::permission::{PAY_BESIDE_THE_BILLS, PAY_LISTS};
use crate::value_objects::{IMPLIED_PERMISSIONS, Permission, effective_codes};

const NO_PAY_TO_OPEN: &str = "Estas permissões mostrariam o salário de cada pessoa, e você não tem permissão para ver os salários. Deixe marcado \"Ver\" em Contas a pagar e a receber ou peça a um dono.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum CallerKind {
    Anonymous,
    User(Uuid),
    Integration(Uuid),
    System,
}

/// The assistant confirmation an item is applied under (ADR 0031 D6, the
/// `batch_id` of a stock batch), set by the confirmation gate as a request
/// extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssistantConfirmation(pub Uuid);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    request_id: Option<Uuid>,
    kind: CallerKind,
    assistant_connection_id: Option<Uuid>,
}

impl Caller {
    pub fn new(request_id: Option<Uuid>, kind: CallerKind) -> Self {
        Self {
            request_id,
            kind,
            assistant_connection_id: None,
        }
    }

    pub fn with_assistant_connection(self, connection_id: Uuid) -> Self {
        Self {
            assistant_connection_id: Some(connection_id),
            ..self
        }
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

    pub fn assistant_connection_id(&self) -> Option<Uuid> {
        self.assistant_connection_id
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
pub enum AssistantReach {
    Member,
    Only(BTreeSet<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    caller: Caller,
    company_id: Uuid,
    owner: bool,
    permissions: BTreeSet<String>,
    reach: Option<AssistantReach>,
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
            permissions: derived(&permissions),
            reach: None,
        }
    }

    pub fn assistant(
        request_id: Option<Uuid>,
        user_id: Uuid,
        company_id: Uuid,
        owner: bool,
        effective_permissions: BTreeSet<String>,
        reach: AssistantReach,
        connection_id: Uuid,
    ) -> Self {
        Self {
            caller: Caller::new(request_id, CallerKind::User(user_id))
                .with_assistant_connection(connection_id),
            company_id,
            owner,
            permissions: effective_permissions,
            reach: Some(reach),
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
            permissions: derived(&permissions),
            reach: None,
        }
    }

    pub fn system(request_id: Option<Uuid>, company_id: Uuid) -> Self {
        Self {
            caller: Caller::system(request_id),
            company_id,
            owner: true,
            permissions: BTreeSet::new(),
            reach: None,
        }
    }

    pub fn with_assistant_connection(self, connection_id: Uuid) -> Self {
        Self {
            caller: self.caller.with_assistant_connection(connection_id),
            ..self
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

    /// Each person's pay stays hidden from who sees the bills without "Ver o salário de cada
    /// pessoa" (#158). Never ask for the narrow code instead: the owner and the system have every
    /// code. Nothing is hidden from an assistant here: its own filter finds the payroll by the ids
    /// that a hidden line no longer has.
    pub fn hides_pay(&self) -> bool {
        self.caller.assistant_connection_id().is_none()
            && self.has("title:read")
            && !self.has("salary:read")
    }

    /// Who doesn't see each person's pay opens it to nobody, themself included (#158). Hiding it
    /// needs "Ver" of the bills, so taking that away opens it as much as giving Baixas does.
    /// `before` is what the member or the key had, `None` for a new one: who already saw the pay
    /// keeps it, and who sees one record at a time neither gains nor opens a list of them.
    pub fn require_pay_to_open(
        &self,
        before: Option<&BTreeSet<Permission>>,
        after: &BTreeSet<Permission>,
    ) -> Result<(), UseCaseError> {
        let effective = |granted: &BTreeSet<Permission>| {
            let codes: Vec<&str> = granted.iter().map(Permission::as_str).collect();
            effective_codes(&codes, IMPLIED_PERMISSIONS)
        };
        let after = effective(after);
        let sees_as_much =
            |codes: &BTreeSet<String>| shows_pay(codes) && (lists_pay(codes) || !lists_pay(&after));
        if self.owner
            || !shows_pay(&after)
            || sees_as_much(&self.permissions)
            || before
                .map(effective)
                .is_some_and(|before| sees_as_much(&before))
        {
            return Ok(());
        }
        Err(UseCaseError::ForbiddenBecause {
            permission: "salary:read",
            message: NO_PAY_TO_OPEN.to_string(),
        })
    }

    pub fn scope_allows(&self, permission: &str) -> bool {
        match (&self.reach, self.caller.assistant_connection_id()) {
            _ if self.user_id().is_none() => false,
            (Some(AssistantReach::Member), _) | (None, None) => true,
            (Some(AssistantReach::Only(codes)), _) => codes.contains(permission),
            (None, Some(_)) => false,
        }
    }

    pub fn require(&self, permission: &'static str) -> Result<(), UseCaseError> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden(permission))
        }
    }

    pub fn require_owner(&self) -> Result<(), UseCaseError> {
        if self.owner {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden("owner"))
        }
    }
}

fn derived(permissions: &BTreeSet<String>) -> BTreeSet<String> {
    let granted: Vec<&String> = permissions.iter().collect();
    effective_codes(&granted, IMPLIED_PERMISSIONS)
}

/// Whether these permissions, with everything they imply, show each person's pay.
fn shows_pay(effective: &BTreeSet<String>) -> bool {
    effective.contains("salary:read")
        || (!effective.contains("title:read")
            && PAY_BESIDE_THE_BILLS
                .iter()
                .any(|code| effective.contains(*code)))
}

fn lists_pay(effective: &BTreeSet<String>) -> bool {
    effective.contains("salary:read") || PAY_LISTS.iter().any(|code| effective.contains(*code))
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

    fn assistant(effective: &[&str], reach: AssistantReach) -> Actor {
        Actor::assistant(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(effective),
            reach,
            Uuid::now_v7(),
        )
    }

    #[test]
    fn caller_user_id_is_only_present_for_users() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            Caller::new(None, CallerKind::User(user_id)).user_id(),
            Some(user_id)
        );
        assert_eq!(Caller::new(None, CallerKind::Anonymous).user_id(), None);
        assert_eq!(
            Caller::new(None, CallerKind::Integration(Uuid::now_v7())).user_id(),
            None
        );
        assert_eq!(Caller::system(None).user_id(), None);
    }

    #[test]
    fn require_user_returns_the_user_id() {
        let user_id = Uuid::now_v7();
        let caller = Caller::new(None, CallerKind::User(user_id));

        assert_eq!(caller.require_user().unwrap(), user_id);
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
    fn require_user_forbids_integrations() {
        let caller = Caller::new(None, CallerKind::Integration(Uuid::now_v7()));

        assert!(matches!(
            caller.require_user(),
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[test]
    fn require_user_forbids_system() {
        assert!(matches!(
            Caller::system(None).require_user(),
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[test]
    fn caller_keeps_the_request_id() {
        let request_id = Uuid::now_v7();

        assert_eq!(
            Caller::system(Some(request_id)).request_id(),
            Some(request_id)
        );
    }

    #[test]
    fn a_caller_has_no_assistant_connection_unless_one_is_set() {
        let connection_id = Uuid::now_v7();
        let caller = Caller::new(None, CallerKind::User(Uuid::now_v7()));

        assert_eq!(caller.assistant_connection_id(), None);
        assert_eq!(
            caller
                .with_assistant_connection(connection_id)
                .assistant_connection_id(),
            Some(connection_id)
        );
    }

    #[test]
    fn an_actor_carries_its_assistant_connection_in_its_caller() {
        let user_id = Uuid::now_v7();
        let connection_id = Uuid::now_v7();
        let actor = Actor::user(None, user_id, Uuid::now_v7(), false, BTreeSet::new());

        assert_eq!(actor.caller().assistant_connection_id(), None);

        let actor = actor.with_assistant_connection(connection_id);

        assert_eq!(
            actor.caller().assistant_connection_id(),
            Some(connection_id)
        );
        assert_eq!(actor.caller().kind(), &CallerKind::User(user_id));
        assert!(!actor.is_owner());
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
    fn require_forbids_a_missing_permission() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:read"]),
        );

        assert!(matches!(
            actor.require("partner:create"),
            Err(UseCaseError::Forbidden("partner:create"))
        ));
    }

    #[test]
    fn require_owner_forbids_a_restricted_user() {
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
    fn integration_is_never_owner_and_has_only_its_permissions() {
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
        assert!(actor.has("anything:delete"));
        assert!(actor.require("partner:delete").is_ok());
        assert!(actor.require_owner().is_ok());
    }

    #[test]
    fn actor_exposes_its_company_and_user() {
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let request_id = Uuid::now_v7();
        let actor = Actor::user(Some(request_id), user_id, company_id, true, BTreeSet::new());

        assert_eq!(actor.company_id(), company_id);
        assert_eq!(actor.user_id(), Some(user_id));
        assert_eq!(actor.caller().request_id(), Some(request_id));
        assert_eq!(actor.caller().kind(), &CallerKind::User(user_id));
    }

    #[test]
    fn origin_of_a_caller_has_no_company() {
        let caller = Caller::system(None);

        assert_eq!(Origin::company(&caller), None);
    }

    #[test]
    fn origin_of_an_actor_is_its_company() {
        let company_id = Uuid::now_v7();
        let actor = Actor::system(None, company_id);

        assert_eq!(Origin::company(&actor), Some(company_id));
    }

    #[test]
    fn caller_kind_serializes_with_snake_case_tag() {
        let user_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(CallerKind::User(user_id)).unwrap(),
            serde_json::json!({ "kind": "user", "id": user_id })
        );
        assert_eq!(
            serde_json::to_value(CallerKind::System).unwrap(),
            serde_json::json!({ "kind": "system" })
        );
    }

    #[test]
    fn caller_kind_serializes_anonymous_and_integration_with_the_same_shape() {
        let key_id = Uuid::now_v7();

        assert_eq!(
            serde_json::to_value(CallerKind::Anonymous).unwrap(),
            serde_json::json!({ "kind": "anonymous" })
        );
        assert_eq!(
            serde_json::to_value(CallerKind::Integration(key_id)).unwrap(),
            serde_json::json!({ "kind": "integration", "id": key_id })
        );
    }

    #[test]
    fn system_actor_is_not_a_user_and_keeps_its_company_and_request() {
        let company_id = Uuid::now_v7();
        let request_id = Uuid::now_v7();
        let actor = Actor::system(Some(request_id), company_id);

        assert_eq!(actor.user_id(), None);
        assert_eq!(actor.company_id(), company_id);
        assert_eq!(actor.caller().kind(), &CallerKind::System);
        assert_eq!(actor.caller().request_id(), Some(request_id));
    }

    #[test]
    fn restricted_user_passes_require_for_exactly_the_granted_permission() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:read"]),
        );

        assert!(actor.require("partner:read").is_ok());
        assert!(matches!(
            actor.require("partner:update"),
            Err(UseCaseError::Forbidden("partner:update"))
        ));
    }

    #[test]
    fn permissions_are_matched_exactly_without_prefixes_or_wildcards() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["partner:read"]),
        );

        assert!(!actor.has("partner"));
        assert!(!actor.has("partner:*"));
        assert!(!actor.has("partner:rea"));
        assert!(!actor.has("Partner:read"));
        assert!(!actor.has(""));
    }

    #[test]
    fn watching_cameras_lets_a_restricted_user_read_them() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["camera:watch"]),
        );

        assert!(actor.has("camera:read"));
        assert!(actor.require("camera:read").is_ok());
        assert!(actor.has("camera:watch"));
    }

    #[test]
    fn reading_cameras_does_not_let_a_restricted_user_watch_them() {
        let actor = Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["camera:read"]),
        );

        assert!(!actor.has("camera:watch"));
        assert!(matches!(
            actor.require("camera:watch"),
            Err(UseCaseError::Forbidden("camera:watch"))
        ));
    }

    /// As when the bills without the pay open (`effective_codes`).
    fn opening_the_bills(mut actor: Actor) -> Actor {
        if actor.has("title_without_salary:read") {
            actor.permissions.insert("title:read".to_string());
        }
        actor
    }

    #[test]
    fn the_pay_is_hidden_from_a_person_or_a_key_that_sees_the_bills_without_it() {
        let hides = |granted: &[&str]| {
            let (id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
            [
                Actor::user(None, id, company_id, false, permissions(granted)),
                Actor::integration(None, id, company_id, permissions(granted)),
            ]
            .map(|actor| opening_the_bills(actor).hides_pay())
        };

        assert_eq!(hides(&["title_without_salary:read"]), [true, true]);
        for pay in [
            "title:read",
            "employee_payment:read",
            "payroll:read",
            "salary:read",
        ] {
            assert_eq!(
                hides(&["title_without_salary:read", pay]),
                [false, false],
                "{pay}"
            );
        }
        assert_eq!(
            hides(&["settlement:read", "transaction:read"]),
            [false, false]
        );
    }

    #[test]
    fn the_pay_is_never_hidden_from_an_owner_the_system_or_an_assistant() {
        let owner = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

        assert!(!owner.hides_pay());
        assert!(!Actor::system(None, Uuid::now_v7()).hides_pay());
        for reach in [
            AssistantReach::Member,
            AssistantReach::Only(permissions(&["title:read"])),
        ] {
            assert!(!assistant(&["title:read"], reach).hides_pay());
        }
    }

    const WITHOUT_PAY: [&str; 4] = [
        "title_without_salary:read",
        "transaction:read",
        "settlement:read",
        "change_record:read",
    ];

    fn granted(codes: &[&str]) -> BTreeSet<Permission> {
        codes
            .iter()
            .map(|code| Permission::new(code, codes).unwrap())
            .collect()
    }

    fn may_save(actor: &Actor, before: Option<&[&str]>, after: &[&str]) -> bool {
        match actor.require_pay_to_open(before.map(granted).as_ref(), &granted(after)) {
            Ok(()) => true,
            Err(UseCaseError::ForbiddenBecause { permission, .. }) => {
                assert_eq!(permission, "salary:read");
                false
            }
            Err(other) => panic!("{other}"),
        }
    }

    fn who_holds(codes: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(codes),
        )
    }

    #[test]
    fn who_does_not_see_the_pay_opens_it_to_nobody() {
        for actor in [who_holds(&WITHOUT_PAY), who_holds(&["member:update"])] {
            for beside in PAY_BESIDE_THE_BILLS {
                let hidden = ["title_without_salary:read", beside];

                assert!(!may_save(&actor, None, &[beside]), "{beside}");
                assert!(!may_save(&actor, Some(&hidden), &[beside]), "{beside}");
                assert!(may_save(&actor, None, &hidden), "{beside}");
                assert!(may_save(&actor, Some(&[beside]), &[beside]), "{beside}");
            }
            assert!(!may_save(&actor, None, &["title:read"]));
            assert!(may_save(&actor, None, &["partner:read"]));
            assert!(may_save(
                &actor,
                Some(&["title:read", "settlement:read"]),
                &["settlement:read"]
            ));
        }
    }

    #[test]
    fn who_saw_one_record_at_a_time_gains_no_list_of_the_pay() {
        let actor = who_holds(&["member:update"]);

        for list in PAY_LISTS {
            for one in ["settlement:delete", "employee_payment:delete"] {
                assert!(
                    !may_save(&actor, Some(&[one]), &[one, list]),
                    "{one} {list}"
                );
            }
            assert!(may_save(
                &actor,
                Some(&["settlement:read"]),
                &["settlement:read", list]
            ));
            assert!(may_save(&actor, Some(&["title:read"]), &[list]), "{list}");
        }
        assert!(may_save(
            &actor,
            Some(&["settlement:delete"]),
            &["settlement:delete", "title:delete"]
        ));
    }

    #[test]
    fn who_sees_one_record_at_a_time_opens_no_list_of_the_pay() {
        for one in ["settlement:delete", "employee_payment:delete"] {
            let actor = who_holds(&["member:update", one]);

            for list in PAY_LISTS {
                let hidden = ["title_without_salary:read", list];

                assert!(!may_save(&actor, None, &[list]), "{one} {list}");
                assert!(!may_save(&actor, Some(&hidden), &[list]), "{one} {list}");
                assert!(may_save(&actor, Some(&[list]), &[list]), "{one} {list}");
            }
            assert!(!may_save(&actor, None, &["title:read"]), "{one}");
            assert!(may_save(&actor, None, &["title:delete"]), "{one}");
        }
    }

    #[test]
    fn who_sees_a_list_of_the_pay_opens_the_others() {
        for seen in PAY_LISTS {
            let actor = who_holds(&["member:update", seen]);

            for list in PAY_LISTS {
                assert!(may_save(&actor, None, &[list]), "{seen} {list}");
            }
        }
    }

    #[test]
    fn who_sees_the_pay_opens_it() {
        let owner = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

        for actor in [
            owner,
            Actor::system(None, Uuid::now_v7()),
            who_holds(&["title:read"]),
            who_holds(&["payroll:read"]),
            who_holds(&["settlement:read"]),
        ] {
            assert!(may_save(&actor, None, &["settlement:read"]), "{actor:?}");
            assert!(
                may_save(&actor, Some(&WITHOUT_PAY), &["change_record:read"]),
                "{actor:?}"
            );
        }
    }

    #[test]
    fn an_assistant_actor_checks_its_list_without_deriving_again() {
        let connection_id = Uuid::now_v7();
        let actor = Actor::assistant(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions(&["camera:watch"]),
            AssistantReach::Member,
            connection_id,
        );

        assert!(actor.has("camera:watch"));
        assert!(!actor.has("camera:read"));
        assert_eq!(
            actor.caller().assistant_connection_id(),
            Some(connection_id)
        );
    }

    #[test]
    fn a_user_in_person_has_no_scope_to_stop_him() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, BTreeSet::new());

        assert!(actor.scope_allows("quote:read"));
        assert!(!actor.has("quote:read"));
    }

    #[test]
    fn a_connection_that_follows_the_member_lets_everything_through_and_grants_nothing() {
        let actor = assistant(&[], AssistantReach::Member);

        assert!(actor.scope_allows("quote:read"));
        assert!(!actor.has("quote:read"));
    }

    #[test]
    fn a_narrowed_connection_lets_only_its_scope_through() {
        let actor = assistant(&[], AssistantReach::Only(permissions(&["quote:read"])));

        assert!(actor.scope_allows("quote:read"));
        assert!(!actor.has("quote:read"));
        assert!(!actor.scope_allows("quote:create"));
    }

    #[test]
    fn an_empty_scope_lets_nothing_through() {
        let actor = assistant(&["quote:read"], AssistantReach::Only(BTreeSet::new()));

        assert!(!actor.scope_allows("quote:read"));
    }

    #[test]
    fn a_connection_with_no_known_reach_lets_nothing_through() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new())
            .with_assistant_connection(Uuid::now_v7());

        assert!(!actor.scope_allows("quote:read"));
    }

    #[test]
    fn a_key_and_the_system_are_no_one_the_scope_could_let_through() {
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            permissions(&["quote:read"]),
        );

        assert!(!key.scope_allows("quote:read"));
        assert!(!Actor::system(None, Uuid::now_v7()).scope_allows("quote:read"));
    }

    #[test]
    fn restricted_user_without_permissions_has_none() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, BTreeSet::new());

        assert!(!actor.has("partner:read"));
        assert!(matches!(
            actor.require("partner:read"),
            Err(UseCaseError::Forbidden("partner:read"))
        ));
    }

    #[test]
    fn integration_passes_require_for_its_own_permissions_only() {
        let actor = Actor::integration(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            permissions(&["ticket:create"]),
        );

        assert!(actor.require("ticket:create").is_ok());
        assert!(matches!(
            actor.require("ticket:read"),
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }

    #[test]
    fn caller_kind_round_trips_through_json() {
        let kinds = [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
            CallerKind::System,
        ];

        for kind in kinds {
            let json = serde_json::to_value(kind).unwrap();
            assert_eq!(serde_json::from_value::<CallerKind>(json).unwrap(), kind);
        }
    }
}
