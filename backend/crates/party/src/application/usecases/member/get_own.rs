use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::value_objects::{CompanyKind, Permission, PermissionKinds};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::queries::NamedMembership;
use crate::application::repositories::MemberRepository;
use crate::enterprise::value_objects::Role;

pub(crate) struct GetOwnMembershipRequest;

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
    member_repository: Arc<dyn MemberRepository>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
}

impl GetOwnMembershipUseCase {
    pub(crate) fn new(
        member_repository: Arc<dyn MemberRepository>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
    ) -> Self {
        Self {
            member_repository,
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

        let NamedMembership {
            membership,
            company_name,
        } = self
            .member_repository
            .find_membership(actor.company_id(), user_id)
            .await?
            .ok_or(UseCaseError::Forbidden("member"))?;

        let kind = membership.kind;
        let permissions: BTreeSet<String> = self
            .permission_catalog
            .iter()
            .filter(|value| membership.owner || membership.permissions.contains(**value))
            .filter_map(|value| Permission::new(value, &self.permission_catalog).ok())
            .filter(|permission| self.permission_kinds.applies_to(permission, kind))
            .map(|permission| permission.as_str().to_string())
            .collect();

        Ok(GetOwnMembershipResponse {
            data: OwnMembership {
                company_id: actor.company_id(),
                company_name,
                company_kind: kind,
                role: if membership.owner {
                    Role::Owner
                } else {
                    Role::Restricted
                },
                permissions: permissions.into_iter().collect(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::Utc;
    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::{Company, Member};

    const BOTH: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
    const MERCHANT: &[CompanyKind] = &[CompanyKind::GrainMerchant];

    fn catalog() -> Arc<[&'static str]> {
        crate::PERMISSIONS
            .iter()
            .chain(&["ticket:read", "title:read", "stock_balance:read"])
            .copied()
            .collect()
    }

    fn kinds() -> PermissionKinds {
        PermissionKinds::new(
            crate::PERMISSIONS
                .iter()
                .map(|value| (*value, BOTH))
                .chain([
                    ("ticket:read", MERCHANT),
                    ("title:read", BOTH),
                    ("stock_balance:read", BOTH),
                ]),
        )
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
        let company_id = Uuid::now_v7();
        let catalog = catalog();
        let permissions = granted
            .iter()
            .map(|value| Permission::new(value, &catalog).unwrap())
            .collect();
        let company = Company::restore(
            company_id,
            "Cerealista Boa Safra".into(),
            Document::new("11222333000181").unwrap(),
            kind,
            0,
            Utc::now(),
            None,
            vec![
                Member::new(company_id, owner_user_id, Role::Owner, Vec::new()),
                Member::new(company_id, member_user_id, Role::Restricted, permissions),
            ],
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

    async fn membership(setup: &Setup, actor: &Actor) -> OwnMembership {
        usecase(&setup.fake)
            .handle(actor, GetOwnMembershipRequest)
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn a_restricted_member_reads_their_role_permissions_and_company_kind() {
        let setup = setup(
            CompanyKind::GrainMerchant,
            &["title:read", "ticket:read", "stock_balance:read"],
        );
        let actor = restricted(
            setup.company.id(),
            setup.member_user_id,
            &["title:read", "ticket:read", "stock_balance:read"],
        );

        let data = membership(&setup, &actor).await;

        assert_eq!(data.company_id, setup.company.id());
        assert_eq!(data.company_name, "Cerealista Boa Safra");
        assert_eq!(data.company_kind, CompanyKind::GrainMerchant);
        assert_eq!(data.role, Role::Restricted);
        assert_eq!(
            data.permissions,
            vec!["stock_balance:read", "ticket:read", "title:read"]
        );
    }

    #[tokio::test]
    async fn needs_no_member_read() {
        let setup = setup(CompanyKind::Farm, &[]);
        let actor = restricted(setup.company.id(), setup.member_user_id, &[]);

        let data = membership(&setup, &actor).await;

        assert_eq!(data.role, Role::Restricted);
        assert!(data.permissions.is_empty());
    }

    #[tokio::test]
    async fn a_farm_never_holds_a_grain_merchant_permission() {
        let setup = setup(CompanyKind::Farm, &["ticket:read", "title:read"]);
        let member = restricted(
            setup.company.id(),
            setup.member_user_id,
            &["ticket:read", "title:read"],
        );
        let owner_actor = owner(setup.company.id(), setup.owner_user_id);

        let member_data = membership(&setup, &member).await;
        let owner_data = membership(&setup, &owner_actor).await;

        assert_eq!(member_data.permissions, vec!["title:read"]);
        assert_eq!(owner_data.role, Role::Owner);
        assert!(!owner_data.permissions.iter().any(|p| p == "ticket:read"));
        assert!(owner_data.permissions.iter().any(|p| p == "title:read"));
    }

    #[tokio::test]
    async fn an_owner_holds_every_permission_that_applies_to_the_kind_sorted() {
        let setup = setup(CompanyKind::GrainMerchant, &[]);
        let actor = owner(setup.company.id(), setup.owner_user_id);

        let data = membership(&setup, &actor).await;

        let mut expected: Vec<String> = catalog().iter().map(|p| p.to_string()).collect();
        expected.sort();
        assert_eq!(data.role, Role::Owner);
        assert_eq!(data.permissions, expected);
    }

    #[tokio::test]
    async fn the_permissions_are_exactly_those_a_request_would_pass() {
        for kind in [CompanyKind::Farm, CompanyKind::GrainMerchant] {
            let granted = ["member:read", "ticket:read", "title:read"];
            let setup = setup(kind, &granted);
            let actors = [
                owner(setup.company.id(), setup.owner_user_id),
                restricted(setup.company.id(), setup.member_user_id, &granted),
            ];
            for caller in actors {
                let data = membership(&setup, &caller).await;
                let stored = setup
                    .fake
                    .find_membership(setup.company.id(), caller.user_id().unwrap())
                    .await
                    .unwrap()
                    .unwrap()
                    .membership;
                let actor = Actor::user(
                    None,
                    caller.user_id().unwrap(),
                    setup.company.id(),
                    stored.owner,
                    stored.permissions,
                );
                let catalog = catalog();
                for value in catalog.iter() {
                    let permission = Permission::new(value, &catalog).unwrap();
                    let passes = actor.has(value) && kinds().applies_to(&permission, kind);
                    assert_eq!(
                        data.permissions.iter().any(|p| p == value),
                        passes,
                        "{value} for {kind:?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn an_integration_key_or_the_system_is_refused() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company.id(),
            BTreeSet::from(["title:read".to_string()]),
        );
        let system = Actor::system(None, setup.company.id());

        let by_key = usecase(&setup.fake)
            .handle(&key, GetOwnMembershipRequest)
            .await;
        let by_system = usecase(&setup.fake)
            .handle(&system, GetOwnMembershipRequest)
            .await;

        assert!(matches!(by_key, Err(UseCaseError::Forbidden("user"))));
        assert!(matches!(by_system, Err(UseCaseError::Forbidden("user"))));
    }

    #[tokio::test]
    async fn reads_only_the_active_company_and_the_caller_membership() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let other = setup_other(&setup.fake);

        let not_member = usecase(&setup.fake)
            .handle(
                &restricted(other, setup.member_user_id, &["title:read"]),
                GetOwnMembershipRequest,
            )
            .await;
        let stranger = usecase(&setup.fake)
            .handle(
                &restricted(setup.company.id(), Uuid::now_v7(), &["title:read"]),
                GetOwnMembershipRequest,
            )
            .await;

        assert!(is_forbidden(&not_member));
        assert!(is_forbidden(&stranger));
    }

    #[tokio::test]
    async fn a_removed_membership_or_company_is_refused() {
        let setup = setup(CompanyKind::GrainMerchant, &["title:read"]);
        let mut company = setup.company.clone();
        let member_id = company
            .members()
            .iter()
            .find(|m| m.user_id() == setup.member_user_id)
            .unwrap()
            .id();
        company.remove_member(member_id, Utc::now()).unwrap();
        setup.fake.state().companies = vec![company.clone()];

        let removed_member = usecase(&setup.fake)
            .handle(
                &restricted(setup.company.id(), setup.member_user_id, &["title:read"]),
                GetOwnMembershipRequest,
            )
            .await;

        company.remove(Utc::now());
        setup.fake.state().companies = vec![company];
        let removed_company = usecase(&setup.fake)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                GetOwnMembershipRequest,
            )
            .await;

        assert!(is_forbidden(&removed_member));
        assert!(is_forbidden(&removed_company));
    }

    #[tokio::test]
    async fn a_stored_permission_outside_the_catalog_is_not_listed() {
        let setup = setup(CompanyKind::GrainMerchant, &["ticket:read", "partner:read"]);
        let usecase =
            GetOwnMembershipUseCase::new(setup.fake.clone(), crate::PERMISSIONS.into(), kinds());

        let data = usecase
            .handle(
                &restricted(setup.company.id(), setup.member_user_id, &[]),
                GetOwnMembershipRequest,
            )
            .await
            .unwrap()
            .data;

        assert_eq!(data.permissions, vec!["partner:read"]);
    }

    fn setup_other(fake: &Arc<FakeParty>) -> Uuid {
        let company = crate::enterprise::entities::company::tests::company(Uuid::now_v7());
        fake.add_company(company.clone());
        company.id()
    }
}
