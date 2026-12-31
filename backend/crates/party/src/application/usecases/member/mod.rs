pub mod add_employee_access;
pub mod get;
pub mod list;
pub mod list_names;
pub mod purge;
pub mod register;
pub mod remove;
pub mod remove_employee_access;
pub mod update;

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberAdded, MemberRemoved};
use shared_kernel::value_objects::{
    IMPLIED_PERMISSIONS, OWNER_GRANTED_PERMISSIONS, Permission, effective_codes,
};
use shared_kernel::{Actor, DomainError, Origin, UseCaseError};

use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::member::Member;

pub fn member_json(member: &Member) -> serde_json::Value {
    json!({
        "id": member.id(),
        "company_id": member.company_id(),
        "user_id": member.user_id(),
        "role": member.role().as_str(),
        "permissions": member
            .permissions()
            .iter()
            .map(Permission::as_str)
            .collect::<Vec<_>>(),
        "created_at": member.created_at(),
        "deleted_at": member.deleted_at(),
    })
}

pub fn member_removed(
    origin: &impl Origin,
    member: &Member,
    removed_at: DateTime<Utc>,
) -> EventEnvelope {
    EventEnvelope::new(
        origin,
        &MemberRemoved {
            company_id: member.company_id(),
            user_id: member.user_id(),
            removed_at,
        },
    )
}

/// The audit record and the `MemberAdded` of a membership created in `company`.
fn member_added(
    actor: &Actor,
    company: &Company,
    member: &Member,
) -> (ActionPerformed, EventEnvelope) {
    let action = ActionPerformed::new(actor, "party.member.register", "member", member.id())
        .after(member_json(member))
        .subject_ids([member.user_id()]);
    let event = EventEnvelope::new(
        actor,
        &MemberAdded {
            company_id: company.id(),
            company_name: company.name().to_string(),
            user_id: member.user_id(),
        },
    );
    (action, event)
}

struct EndedMembership {
    member: Member,
    action: ActionPerformed,
    event: Option<EventEnvelope>,
}

/// Ends an active membership in `company`, with the audit record and the `MemberRemoved` that
/// are saved with it.
fn end_membership(
    actor: &Actor,
    company: &mut Company,
    target: &Member,
) -> Result<EndedMembership, DomainError> {
    let member = company.remove_member(target.id())?.clone();
    let action = ActionPerformed::new(actor, "party.member.remove", "member", member.id())
        .before(member_json(target))
        .after(member_json(&member))
        .subject_ids([member.user_id()]);
    let event = member
        .deleted_at()
        .map(|removed_at| member_removed(actor, &member, removed_at));
    Ok(EndedMembership {
        member,
        action,
        event,
    })
}

fn parse_permissions(
    values: &[String],
    catalog: &[&str],
) -> Result<BTreeSet<Permission>, DomainError> {
    values
        .iter()
        .map(|value| Permission::new(value, catalog))
        .collect()
}

pub const OWNER_GRANT_ONLY: &str = "Só um dono pode dar esta permissão.";

/// The actor must hold every permission it grants and everything they imply (#158), and only an
/// owner grants the owner-granted ones (ADR 0025 D1.2). `granted` is what is added: removing a
/// permission is never refused here.
fn ensure_can_grant<'a>(
    actor: &Actor,
    granted: impl Iterator<Item = &'a Permission>,
) -> Result<(), UseCaseError> {
    let granted: Vec<&Permission> = granted.collect();
    if !actor.is_owner()
        && let Some(permission) = granted.iter().find_map(|permission| {
            OWNER_GRANTED_PERMISSIONS
                .iter()
                .find(|owner_granted| **owner_granted == permission.as_str())
        })
    {
        return Err(UseCaseError::ForbiddenBecause {
            permission,
            message: OWNER_GRANT_ONLY.to_string(),
        });
    }
    let codes: Vec<&str> = granted
        .iter()
        .map(|permission| permission.as_str())
        .collect();
    if codes.iter().all(|code| actor.has(code))
        && effective_codes(&codes, IMPLIED_PERMISSIONS)
            .iter()
            .all(|code| actor.has(code))
    {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("permission"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        CATALOG, ana, company_owned_by, owner_of, permissions, restricted_in,
    };
    use crate::enterprise::value_objects::member::role::Role;

    #[test]
    fn the_audited_member_lists_its_permissions_sorted() {
        let mut company = company_owned_by(uuid::Uuid::now_v7());
        let member = company
            .add_member(
                ana().id(),
                Role::Restricted,
                permissions(&["partner:read", "member:read"]),
            )
            .unwrap()
            .clone();

        let json = member_json(&member);

        assert_eq!(
            json["permissions"],
            serde_json::json!(["member:read", "partner:read"])
        );
        assert_eq!(json["role"], "restricted");
        assert!(json["deleted_at"].is_null());
    }

    #[test]
    fn parse_permissions_validates_every_value_against_the_catalog() {
        assert_eq!(
            parse_permissions(
                &["partner:read".to_string(), "partner:read".to_string()],
                CATALOG
            )
            .unwrap()
            .len(),
            1
        );
        assert!(parse_permissions(&["partner:purge".to_string()], CATALOG).is_err());
        assert!(parse_permissions(&["Partner:Read".to_string()], CATALOG).is_err());
        assert!(parse_permissions(&[], CATALOG).unwrap().is_empty());
    }

    #[test]
    fn ensure_can_grant_needs_every_permission_in_the_actors_hands() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &["partner:read"]);
        let both = permissions(&["partner:read", "partner:update"]);
        let one = permissions(&["partner:read"]);

        assert!(ensure_can_grant(&actor, one.iter()).is_ok());
        assert!(matches!(
            ensure_can_grant(&actor, both.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
        assert!(ensure_can_grant(&actor, std::iter::empty()).is_ok());
        let owner = owner_of(&company, uuid::Uuid::now_v7());
        assert!(ensure_can_grant(&owner, both.iter()).is_ok());
    }

    #[test]
    fn only_an_owner_grants_the_shared_account_permission() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["shared_account:use", "member:update"];
        let shared = BTreeSet::from([Permission::new("shared_account:use", &catalog).unwrap()]);
        let holder = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["shared_account:use", "member:update"],
        );
        let owner = owner_of(&company, uuid::Uuid::now_v7());

        assert!(matches!(
            ensure_can_grant(&holder, shared.iter()),
            Err(UseCaseError::ForbiddenBecause { permission: "shared_account:use", message })
                if message == OWNER_GRANT_ONLY
        ));
        assert!(ensure_can_grant(&owner, shared.iter()).is_ok());
        assert!(ensure_can_grant(&holder, std::iter::empty()).is_ok());
    }

    #[test]
    fn only_an_owner_grants_the_manual_ticket_permission() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["manual_ticket:create", "member:update"];
        let manual = BTreeSet::from([Permission::new("manual_ticket:create", &catalog).unwrap()]);
        let holder = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["manual_ticket:create", "member:update"],
        );
        let owner = owner_of(&company, uuid::Uuid::now_v7());

        assert!(matches!(
            ensure_can_grant(&holder, manual.iter()),
            Err(UseCaseError::ForbiddenBecause { permission: "manual_ticket:create", message })
                if message == OWNER_GRANT_ONLY
        ));
        assert!(ensure_can_grant(&owner, manual.iter()).is_ok());
    }

    #[test]
    fn only_an_owner_grants_the_fiscal_changes_and_the_fiscal_profile() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let owner = owner_of(&company, uuid::Uuid::now_v7());

        for code in [
            "tax_rule:create",
            "tax_rule:update",
            "tax_rule:delete",
            "fiscal_profile:read",
            "product_tax:update",
            "tax_profile:create",
            "tax_profile:update",
            "tax_profile:delete",
            "partner_tax_profile:update",
            "withholding_tax:create",
            "withholding_tax:update",
            "withholding_tax:delete",
        ] {
            let catalog = [code, "member:update"];
            let granted = BTreeSet::from([Permission::new(code, &catalog).unwrap()]);
            let holder = restricted_in(&company, uuid::Uuid::now_v7(), &catalog);

            assert!(
                matches!(
                    ensure_can_grant(&holder, granted.iter()),
                    Err(UseCaseError::ForbiddenBecause { permission, message })
                        if permission == code && message == OWNER_GRANT_ONLY
                ),
                "{code}"
            );
            assert!(ensure_can_grant(&owner, granted.iter()).is_ok());
        }
    }

    #[test]
    fn reading_the_withheld_taxes_is_given_by_a_member_who_holds_it() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["withholding_tax:read", "member:update"];
        let read = BTreeSet::from([Permission::new("withholding_tax:read", &catalog).unwrap()]);
        let holder = restricted_in(&company, uuid::Uuid::now_v7(), &catalog);

        assert!(ensure_can_grant(&holder, read.iter()).is_ok());
    }

    #[test]
    fn receiving_inputs_is_not_given_by_who_only_buys_them() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["input_receipt:create"];
        let receive = BTreeSet::from([Permission::new("input_receipt:create", &catalog).unwrap()]);
        let owner = owner_of(&company, uuid::Uuid::now_v7());
        let buyer = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["input_purchase:create", "member:update"],
        );

        assert!(ensure_can_grant(&owner, receive.iter()).is_ok());
        assert!(matches!(
            ensure_can_grant(&buyer, receive.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
    }

    #[test]
    fn the_price_permission_is_given_by_an_owner_or_by_a_member_who_holds_it() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["price:negotiate"];
        let negotiate = BTreeSet::from([Permission::new("price:negotiate", &catalog).unwrap()]);
        let owner = owner_of(&company, uuid::Uuid::now_v7());
        let holder = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["price:negotiate", "member:update"],
        );
        let buyer = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["purchase:create", "harvest_closing:create", "member:update"],
        );

        assert!(ensure_can_grant(&owner, negotiate.iter()).is_ok());
        assert!(ensure_can_grant(&holder, negotiate.iter()).is_ok());
        assert!(matches!(
            ensure_can_grant(&buyer, negotiate.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
    }

    #[test]
    fn a_permission_held_through_an_implication_counts_as_held_one_way() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["camera:read", "camera:watch", "member:update"];
        let read = BTreeSet::from([Permission::new("camera:read", &catalog).unwrap()]);
        let watch = BTreeSet::from([Permission::new("camera:watch", &catalog).unwrap()]);
        let watcher = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["camera:watch", "member:update"],
        );
        let reader = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["camera:read", "member:update"],
        );

        assert!(ensure_can_grant(&watcher, read.iter()).is_ok());
        assert!(matches!(
            ensure_can_grant(&reader, watch.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
    }

    #[test]
    fn who_sees_the_bills_without_the_pay_grants_only_the_same() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["title:read", "title_without_salary:read", "member:update"];
        let with_pay = BTreeSet::from([Permission::new("title:read", &catalog).unwrap()]);
        let without =
            BTreeSet::from([Permission::new("title_without_salary:read", &catalog).unwrap()]);
        let carla = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["title_without_salary:read", "member:update"],
        );
        let rita = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["title:read", "member:update"],
        );

        assert!(matches!(
            ensure_can_grant(&carla, with_pay.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
        assert!(ensure_can_grant(&carla, without.iter()).is_ok());
        assert!(ensure_can_grant(&rita, with_pay.iter()).is_ok());
        assert!(ensure_can_grant(&rita, without.iter()).is_ok());
    }

    #[test]
    fn every_code_given_is_asked_even_one_the_bills_without_the_pay_leave_closed() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let catalog = ["settlement:read", "title_without_salary:read"];
        let both = catalog.map(|code| Permission::new(code, &catalog).unwrap());
        let carla = restricted_in(
            &company,
            uuid::Uuid::now_v7(),
            &["title_without_salary:read", "member:update"],
        );

        assert!(matches!(
            ensure_can_grant(&carla, both.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
        assert!(ensure_can_grant(&carla, both[1..].iter()).is_ok());
    }
}
