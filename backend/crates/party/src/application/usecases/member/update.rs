use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Permission, PermissionKinds};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{snapshot, visible_to};
use crate::application::repositories::{CompanyRepository, MemberDetails, MemberRepository};
use crate::enterprise::value_objects::Role;

pub(crate) struct UpdateMemberRequest {
    pub(crate) id: Uuid,
    pub(crate) role: Option<Role>,
    pub(crate) permissions: Option<Vec<String>>,
}

pub(crate) struct UpdateMemberResponse {
    pub(crate) data: MemberDetails,
}

pub(crate) struct UpdateMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    member_repository: Arc<dyn MemberRepository>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
}

impl UpdateMemberUseCase {
    pub(crate) fn new(
        company_repository: Arc<dyn CompanyRepository>,
        member_repository: Arc<dyn MemberRepository>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
    ) -> Self {
        Self {
            company_repository,
            member_repository,
            permission_catalog,
            permission_kinds,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateMemberRequest,
    ) -> Result<UpdateMemberResponse, UseCaseError> {
        actor.require("member:update")?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let target = company
            .active_member(request.id)
            .ok_or(UseCaseError::NotFound("member"))?
            .clone();

        let role = request.role.unwrap_or(target.role());
        let permissions = match request.permissions {
            Some(values) => values
                .iter()
                .map(|value| Permission::new(value, &self.permission_catalog))
                .collect::<Result<Vec<_>, _>>()?,
            None => target.permissions().to_vec(),
        };
        self.permission_kinds.check_new_grants(
            &permissions,
            target.permissions(),
            company.kind(),
        )?;

        if !actor.is_owner() {
            if target.role() == Role::Owner || role == Role::Owner {
                return Err(UseCaseError::Forbidden("owner"));
            }
            let grants_unheld = permissions
                .iter()
                .filter(|permission| !target.permissions().contains(permission))
                .any(|permission| !actor.has(permission.as_str()));
            if grants_unheld {
                return Err(UseCaseError::Forbidden("permission"));
            }
        }

        company.change_member_access(target.id(), role, permissions)?;
        let updated = company
            .member(target.id())
            .ok_or(UseCaseError::NotFound("member"))?
            .clone();
        if updated == target {
            return self.details(actor, target.id()).await;
        }

        let action = ActionPerformed::new(actor, "party.member.update", "member", target.id())
            .before(snapshot(&target))
            .after(snapshot(&updated))
            .subject_ids([target.user_id()]);
        self.company_repository.save(&company, &action, &[]).await?;

        self.details(actor, target.id()).await
    }

    async fn details(
        &self,
        actor: &Actor,
        member_id: Uuid,
    ) -> Result<UpdateMemberResponse, UseCaseError> {
        let details = self
            .member_repository
            .find_by_id(actor.company_id(), member_id)
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;
        Ok(UpdateMemberResponse {
            data: visible_to(actor, details),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::member::tests::{Setup, setup};
    use crate::application::usecases::support::{
        CATALOG, is_forbidden, is_not_found, owner, restricted, rule_code,
    };

    const GRAIN_MERCHANT_ONLY: &str = "scale:read";

    fn usecase(setup: &Setup) -> UpdateMemberUseCase {
        let kinds = PermissionKinds::new(
            CATALOG
                .iter()
                .map(|value| {
                    (
                        *value,
                        &[
                            shared_kernel::value_objects::CompanyKind::Farm,
                            shared_kernel::value_objects::CompanyKind::GrainMerchant,
                        ][..],
                    )
                })
                .chain([(
                    GRAIN_MERCHANT_ONLY,
                    &[shared_kernel::value_objects::CompanyKind::GrainMerchant][..],
                )]),
        );
        UpdateMemberUseCase::new(
            setup.fake.clone(),
            setup.fake.clone(),
            CATALOG
                .iter()
                .copied()
                .chain([GRAIN_MERCHANT_ONLY])
                .collect(),
            kinds,
        )
    }

    fn grant(setup: &Setup, permissions: &[&str]) -> UpdateMemberRequest {
        UpdateMemberRequest {
            id: setup.member_id,
            role: None,
            permissions: Some(permissions.iter().map(|p| p.to_string()).collect()),
        }
    }

    fn promote(id: Uuid) -> UpdateMemberRequest {
        UpdateMemberRequest {
            id,
            role: Some(Role::Owner),
            permissions: None,
        }
    }

    fn demote(id: Uuid) -> UpdateMemberRequest {
        UpdateMemberRequest {
            id,
            role: Some(Role::Restricted),
            permissions: None,
        }
    }

    fn owner_actor(setup: &Setup) -> Actor {
        owner(setup.company.id(), setup.owner_user_id)
    }

    #[tokio::test]
    async fn an_owner_grants_permissions() {
        let setup = setup(Role::Restricted);

        let details = usecase(&setup)
            .handle(&owner_actor(&setup), grant(&setup, &["partner:read"]))
            .await
            .unwrap()
            .data;

        assert_eq!(details.member.permissions()[0].as_str(), "partner:read");
        let stored = setup.stored();
        assert_eq!(
            stored.member(setup.member_id).unwrap().permissions().len(),
            1
        );
        assert_eq!(stored.version(), setup.company.version() + 1);
        let action = &setup.fake.actions()[0];
        assert_eq!(action.action, "party.member.update");
        assert_eq!(action.subject_ids, vec![setup.user_id]);
    }

    #[tokio::test]
    async fn rejects_a_permission_outside_the_catalog() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(&owner_actor(&setup), grant(&setup, &["ticket:read"]))
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
    }

    #[tokio::test]
    async fn requires_member_update() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), Uuid::now_v7(), &["partner:read"]);

        let result = usecase(&setup)
            .handle(&actor, grant(&setup, &["partner:read"]))
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_restricted_member_grants_only_what_they_hold() {
        let setup = setup(Role::Restricted);
        let actor = restricted(
            setup.company.id(),
            Uuid::now_v7(),
            &["member:update", "partner:read"],
        );

        let allowed = usecase(&setup)
            .handle(&actor, grant(&setup, &["partner:read"]))
            .await;
        let escalated = usecase(&setup)
            .handle(&actor, grant(&setup, &["partner:read", "partner:delete"]))
            .await;

        assert!(allowed.is_ok());
        assert!(is_forbidden(&escalated));
        assert_eq!(
            setup
                .stored()
                .member(setup.member_id)
                .unwrap()
                .permissions()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_make_an_owner() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), Uuid::now_v7(), &["member:update"]);

        let result = usecase(&setup)
            .handle(&actor, promote(setup.member_id))
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_change_an_owner() {
        let setup = setup(Role::Owner);
        let actor = restricted(setup.company.id(), Uuid::now_v7(), crate::PERMISSIONS);

        let result = usecase(&setup)
            .handle(&actor, demote(setup.member_id))
            .await;

        assert!(is_forbidden(&result));
        assert!(setup.stored().is_owner(setup.user_id));
    }

    #[tokio::test]
    async fn an_owner_makes_someone_an_owner() {
        let setup = setup(Role::Restricted);

        usecase(&setup)
            .handle(&owner_actor(&setup), promote(setup.member_id))
            .await
            .unwrap();

        assert!(setup.stored().is_owner(setup.user_id));
    }

    #[tokio::test]
    async fn demoting_the_last_owner_is_rejected() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(&owner_actor(&setup), demote(setup.owner_member_id))
            .await;

        assert_eq!(rule_code(&result), Some("last_owner"));
        assert!(setup.stored().is_owner(setup.owner_user_id));
    }

    #[tokio::test]
    async fn an_owner_demotes_another_owner() {
        let setup = setup(Role::Owner);

        usecase(&setup)
            .handle(&owner_actor(&setup), demote(setup.member_id))
            .await
            .unwrap();

        assert!(!setup.stored().is_owner(setup.user_id));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let setup = setup(Role::Restricted);
        let other = crate::enterprise::entities::company::tests::company(setup.owner_user_id);
        setup.fake.add_company(other.clone());

        let result = usecase(&setup)
            .handle(
                &owner(other.id(), setup.owner_user_id),
                grant(&setup, &["partner:read"]),
            )
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn records_the_permissions_before_and_after() {
        let setup = setup(Role::Restricted);

        usecase(&setup)
            .handle(&owner_actor(&setup), grant(&setup, &["partner:read"]))
            .await
            .unwrap();

        let action = &setup.fake.actions()[0];
        assert_eq!(action.entity, "member");
        assert_eq!(action.entity_id, setup.member_id);
        assert_eq!(
            action.before.as_ref().unwrap()["permissions"],
            serde_json::json!([])
        );
        assert_eq!(
            action.after.as_ref().unwrap()["permissions"],
            serde_json::json!(["partner:read"])
        );
    }

    #[tokio::test]
    async fn the_same_access_writes_nothing() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(&owner_actor(&setup), grant(&setup, &[]))
            .await;

        assert!(result.is_ok());
        assert!(setup.fake.actions().is_empty());
        assert_eq!(setup.stored().version(), setup.company.version());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_make_an_owner() {
        let setup = setup(Role::Restricted);
        let key = shared_kernel::Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company.id(),
            CATALOG.iter().map(|p| p.to_string()).collect(),
        );

        let result = usecase(&setup).handle(&key, promote(setup.member_id)).await;

        assert!(is_forbidden(&result));
        assert!(setup.fake.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_grants_a_permission_they_hold() {
        let setup = setup(Role::Restricted);
        let actor = restricted(
            setup.company.id(),
            Uuid::now_v7(),
            &["member:update", "partner:read"],
        );

        let result = usecase(&setup)
            .handle(&actor, grant(&setup, &["partner:read"]))
            .await;

        assert!(result.is_ok());
        let stored = setup.stored();
        let member = stored.member(setup.member_id).unwrap();
        assert_eq!(member.permissions().len(), 1);
    }

    #[tokio::test]
    async fn a_removed_member_is_not_found() {
        let setup = setup(Role::Restricted);
        let mut company = setup.stored();
        company
            .remove_member(setup.member_id, chrono::Utc::now())
            .unwrap();
        setup.fake.state().companies = vec![company];

        let result = usecase(&setup)
            .handle(&owner_actor(&setup), grant(&setup, &["partner:read"]))
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn rejects_a_new_permission_of_another_company_kind() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(
                &owner_actor(&setup),
                grant(&setup, &["partner:read", GRAIN_MERCHANT_ONLY]),
            )
            .await;

        assert_eq!(rule_code(&result), Some("permission_not_for_company_kind"));
        assert!(setup.fake.actions().is_empty());
        assert!(
            setup
                .stored()
                .member(setup.member_id)
                .unwrap()
                .permissions()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn accepts_a_stored_permission_of_another_company_kind_when_resent() {
        let setup = setup(Role::Restricted);
        let mut company = setup.stored();
        company
            .change_member_access(
                setup.member_id,
                Role::Restricted,
                vec![Permission::new(GRAIN_MERCHANT_ONLY, &[GRAIN_MERCHANT_ONLY]).unwrap()],
            )
            .unwrap();
        setup.fake.state().companies = vec![company];

        let details = usecase(&setup)
            .handle(
                &owner_actor(&setup),
                grant(&setup, &[GRAIN_MERCHANT_ONLY, "partner:read"]),
            )
            .await
            .unwrap()
            .data;

        let granted: Vec<&str> = details
            .member
            .permissions()
            .iter()
            .map(Permission::as_str)
            .collect();
        assert!(granted.contains(&GRAIN_MERCHANT_ONLY));
        assert!(granted.contains(&"partner:read"));
    }
}
