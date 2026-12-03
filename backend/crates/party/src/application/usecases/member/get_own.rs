use std::sync::Arc;

use shared_kernel::value_objects::{CompanyKind, Permission, PermissionKinds};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::CompanyRepository;
use crate::enterprise::value_objects::Role;

pub(crate) struct GetOwnMembershipRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnMembership {
    pub(crate) company_id: Uuid,
    pub(crate) company_name: String,
    pub(crate) company_kind: CompanyKind,
    pub(crate) role: Role,
    pub(crate) permissions: Vec<String>,
}

pub(crate) struct GetOwnMembershipResponse {
    pub(crate) data: OwnMembership,
}

pub(crate) struct GetOwnMembershipUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
}

impl GetOwnMembershipUseCase {
    pub(crate) fn new(
        company_repository: Arc<dyn CompanyRepository>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
    ) -> Self {
        Self {
            company_repository,
            permission_catalog,
            permission_kinds,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: GetOwnMembershipRequest,
    ) -> Result<GetOwnMembershipResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;

        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let member = company
            .members()
            .iter()
            .find(|m| m.user_id() == user_id && m.is_active())
            .ok_or(UseCaseError::NotFound("member"))?;

        let kind = company.kind();
        let catalog = &self.permission_catalog;
        let held: Vec<Permission> = match member.role() {
            Role::Owner => catalog
                .iter()
                .filter_map(|value| Permission::new(value, catalog).ok())
                .collect(),
            Role::Restricted => member
                .permissions()
                .iter()
                .filter(|permission| catalog.contains(&permission.as_str()))
                .cloned()
                .collect(),
        };
        let mut permissions: Vec<String> = held
            .iter()
            .filter(|permission| self.permission_kinds.applies_to(permission, kind))
            .map(|permission| permission.as_str().to_string())
            .collect();
        permissions.sort();
        permissions.dedup();

        Ok(GetOwnMembershipResponse {
            data: OwnMembership {
                company_id: company.id(),
                company_name: company.name().to_string(),
                company_kind: kind,
                role: member.role(),
                permissions,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::{Company, Member};

    const BOTH: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
    const MERCHANT: &[CompanyKind] = &[CompanyKind::GrainMerchant];
    const STORED: &[&str] = &[
        "member:read",
        "partner:read",
        "ticket:read",
        "title:read",
        "old:read",
    ];

    fn catalog() -> Arc<[&'static str]> {
        Arc::from(&["member:read", "partner:read", "ticket:read", "title:read"][..])
    }

    fn kinds() -> PermissionKinds {
        PermissionKinds::new([
            ("member:read", BOTH),
            ("partner:read", BOTH),
            ("ticket:read", MERCHANT),
            ("title:read", BOTH),
        ])
    }

    fn permissions(values: &[&str]) -> Vec<Permission> {
        values
            .iter()
            .map(|value| Permission::new(value, STORED).unwrap())
            .collect()
    }

    struct Setup {
        fake: Arc<FakeParty>,
        company: Company,
        owner_user_id: Uuid,
        member_user_id: Uuid,
    }

    fn setup(kind: CompanyKind, granted: &[&str]) -> Setup {
        let fake = FakeParty::new();
        let owner_user_id = Uuid::now_v7();
        let member_user_id = Uuid::now_v7();
        let created = Company::new(
            "Cerealista Boa Safra",
            Document::new("11222333000181").unwrap(),
            kind,
            owner_user_id,
        )
        .unwrap();
        let mut members = created.members().to_vec();
        members.push(Member::new(
            created.id(),
            member_user_id,
            Role::Restricted,
            permissions(granted),
        ));
        let company = Company::restore(
            created.id(),
            created.name().to_string(),
            created.document().clone(),
            created.kind(),
            created.version(),
            created.created_at(),
            created.deleted_at(),
            members,
        )
        .unwrap();
        fake.add_company(company.clone());
        Setup {
            fake,
            company,
            owner_user_id,
            member_user_id,
        }
    }

    fn usecase(fake: &Arc<FakeParty>) -> GetOwnMembershipUseCase {
        GetOwnMembershipUseCase::new(fake.clone(), catalog(), kinds())
    }

    async fn own(setup: &Setup, actor: &Actor) -> Result<OwnMembership, UseCaseError> {
        usecase(&setup.fake)
            .handle(actor, GetOwnMembershipRequest)
            .await
            .map(|response| response.data)
    }

    fn passes(actor: &Actor, permission: &str, kind: CompanyKind) -> bool {
        let catalog = catalog();
        actor.has(permission)
            && kinds().applies_to(&Permission::new(permission, &catalog).unwrap(), kind)
    }

    #[tokio::test]
    async fn returns_the_company_and_the_role_of_the_caller() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let actor = restricted(setup.company.id(), setup.member_user_id, &["title:read"]);

        let found = own(&setup, &actor).await.unwrap();

        assert_eq!(found.company_id, setup.company.id());
        assert_eq!(found.company_name, "Cerealista Boa Safra");
        assert_eq!(found.company_kind, CompanyKind::GrainMerchant);
        assert_eq!(found.role, Role::Restricted);
        assert_eq!(found.permissions, vec!["title:read"]);
    }

    #[tokio::test]
    async fn an_owner_holds_the_whole_catalog_that_applies_to_the_company_kind() {
        let merchant = setup(CompanyKind::GrainMerchant, &[]);
        let farm = setup(CompanyKind::Farm, &[]);

        let of_merchant = own(
            &merchant,
            &owner(merchant.company.id(), merchant.owner_user_id),
        )
        .await
        .unwrap();
        let of_farm = own(&farm, &owner(farm.company.id(), farm.owner_user_id))
            .await
            .unwrap();

        assert_eq!(of_merchant.role, Role::Owner);
        assert_eq!(
            of_merchant.permissions,
            vec!["member:read", "partner:read", "ticket:read", "title:read"]
        );
        assert_eq!(
            of_farm.permissions,
            vec!["member:read", "partner:read", "title:read"]
        );
    }

    #[tokio::test]
    async fn a_restricted_member_never_holds_a_permission_of_a_module_that_doesnt_serve_the_kind() {
        let setup = setup(CompanyKind::Farm, &["ticket:read", "title:read"]);
        let actor = restricted(
            setup.company.id(),
            setup.member_user_id,
            &["ticket:read", "title:read"],
        );

        let found = own(&setup, &actor).await.unwrap();

        assert_eq!(found.permissions, vec!["title:read"]);
    }

    #[tokio::test]
    async fn a_stored_permission_out_of_the_catalog_is_left_out() {
        let setup = setup(CompanyKind::GrainMerchant, &["old:read", "partner:read"]);
        let actor = restricted(
            setup.company.id(),
            setup.member_user_id,
            &["old:read", "partner:read"],
        );

        let found = own(&setup, &actor).await.unwrap();

        assert_eq!(found.permissions, vec!["partner:read"]);
    }

    #[tokio::test]
    async fn the_permissions_are_exactly_those_that_pass_the_check_and_the_kind_gate() {
        for kind in [CompanyKind::Farm, CompanyKind::GrainMerchant] {
            let granted = ["ticket:read", "title:read", "old:read"];
            let setup = setup(kind, &granted);
            let actors = [
                restricted(setup.company.id(), setup.member_user_id, &granted),
                owner(setup.company.id(), setup.owner_user_id),
            ];
            for actor in actors {
                let found = own(&setup, &actor).await.unwrap();
                for permission in catalog().iter() {
                    assert_eq!(
                        found.permissions.iter().any(|p| p == permission),
                        passes(&actor, permission, kind),
                        "{permission} in {kind:?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn reads_only_the_callers_own_membership() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let actor = owner(setup.company.id(), setup.owner_user_id);

        let found = own(&setup, &actor).await.unwrap();

        assert_eq!(found.role, Role::Owner);
    }

    #[tokio::test]
    async fn needs_no_member_read() {
        let setup = setup(CompanyKind::GrainMerchant, &[]);
        let actor = restricted(setup.company.id(), setup.member_user_id, &[]);

        let found = own(&setup, &actor).await.unwrap();

        assert!(found.permissions.is_empty());
    }

    #[tokio::test]
    async fn refuses_an_integration_key() {
        let setup = setup(CompanyKind::GrainMerchant, &[]);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company.id(),
            BTreeSet::from(["title:read".to_string()]),
        );

        let result = own(&setup, &key).await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn refuses_the_system() {
        let setup = setup(CompanyKind::GrainMerchant, &[]);

        let result = own(&setup, &Actor::system(None, setup.company.id())).await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_user_who_isnt_a_member_of_the_active_company_gets_not_found() {
        let active = setup(CompanyKind::GrainMerchant, &[]);
        let other = setup(CompanyKind::Farm, &[]);
        let outsider = owner(active.company.id(), other.owner_user_id);

        let result = own(&active, &outsider).await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn a_removed_membership_gets_not_found() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let mut company = setup.company.clone();
        let member_id = company
            .members()
            .iter()
            .find(|m| m.user_id() == setup.member_user_id)
            .unwrap()
            .id();
        company
            .remove_member(member_id, chrono::Utc::now())
            .unwrap();
        setup.fake.state().companies.clear();
        setup.fake.add_company(company);
        let actor = restricted(setup.company.id(), setup.member_user_id, &["title:read"]);

        let result = own(&setup, &actor).await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn a_removed_company_gets_not_found() {
        let setup = setup(CompanyKind::GrainMerchant, &[]);
        let mut company = setup.company.clone();
        company.remove(chrono::Utc::now());
        setup.fake.state().companies.clear();
        setup.fake.add_company(company);

        let result = own(&setup, &owner(setup.company.id(), setup.owner_user_id)).await;

        assert!(is_not_found(&result));
    }
}
