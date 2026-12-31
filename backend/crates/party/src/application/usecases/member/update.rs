use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{ensure_can_grant, member_json, parse_permissions};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::member::Member;
use crate::enterprise::value_objects::member::role::Role;

pub struct UpdateMemberRequest {
    pub id: Uuid,
    pub role: Option<Role>,
    pub permissions: Option<Vec<String>>,
    pub current_role: Option<Role>,
    pub current_permissions: Option<Vec<String>>,
}

pub struct UpdateMemberResponse {
    pub data: Member,
}

pub struct UpdateMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    permission_catalog: Arc<[&'static str]>,
}

impl UpdateMemberUseCase {
    pub fn new(
        company_repository: Arc<dyn CompanyRepository>,
        permission_catalog: Arc<[&'static str]>,
    ) -> Self {
        Self {
            company_repository,
            permission_catalog,
        }
    }

    pub async fn handle(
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
        let current = company
            .active_member(request.id)
            .ok_or(UseCaseError::NotFound("member"))?
            .clone();

        let role = request.role.unwrap_or(current.role());
        if current.is_owner() || role == Role::Owner {
            actor.require_owner()?;
        }
        if changed_since(&current, &request) {
            return Err(RepositoryError::Conflict("party.members".to_string()).into());
        }

        let permissions = match &request.permissions {
            Some(values) => parse_permissions(values, &self.permission_catalog)?,
            None if role == Role::Owner => BTreeSet::new(),
            None => current.permissions().clone(),
        };
        ensure_can_grant(actor, permissions.difference(current.permissions()))?;
        actor.require_pay_to_open(Some(current.permissions()), &permissions)?;

        let member = company
            .change_member_access(request.id, role, permissions)?
            .clone();
        let before = member_json(&current);
        let after = member_json(&member);
        if before == after {
            return Ok(UpdateMemberResponse { data: member });
        }

        let action = ActionPerformed::new(actor, "party.member.update", "member", member.id())
            .before(before)
            .after(after)
            .subject_ids([member.user_id()]);
        self.company_repository.save(&company, &action, &[]).await?;

        Ok(UpdateMemberResponse { data: member })
    }
}

fn changed_since(member: &Member, request: &UpdateMemberRequest) -> bool {
    request
        .current_role
        .is_some_and(|role| role != member.role())
        || request.current_permissions.as_ref().is_some_and(|seen| {
            let seen: BTreeSet<&str> = seen.iter().map(String::as_str).collect();
            let stored: BTreeSet<&str> = member.permissions().iter().map(|p| p.as_str()).collect();
            seen != stored
        })
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::Permission;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        catalog, company_owned_by, owner_of, permissions, restricted_in,
    };
    use crate::enterprise::entities::company::Company;

    struct Setup {
        owner_id: Uuid,
        member: Member,
        company: Company,
        companies: Arc<FakeCompanyRepository>,
        usecase: UpdateMemberUseCase,
    }

    fn setup(role: Role, granted: &[&str]) -> Setup {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let member = company
            .add_member(Uuid::now_v7(), role, permissions(granted))
            .unwrap()
            .clone();
        let companies = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = UpdateMemberUseCase::new(companies.clone(), catalog());
        Setup {
            owner_id,
            member,
            company,
            companies,
            usecase,
        }
    }

    fn request(id: Uuid, role: Option<Role>, granted: Option<&[&str]>) -> UpdateMemberRequest {
        UpdateMemberRequest {
            id,
            role,
            permissions: granted
                .map(|values| values.iter().map(|value| value.to_string()).collect()),
            current_role: None,
            current_permissions: None,
        }
    }

    #[tokio::test]
    async fn a_non_owner_never_adds_the_shared_account_permission_but_may_remove_it() {
        let s = setup(Role::Restricted, &["ticket:read"]);
        let manager = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &["member:update", "shared_account:use", "ticket:read"],
        );

        let added = s
            .usecase
            .handle(
                &manager,
                request(
                    s.member.id(),
                    None,
                    Some(&["ticket:read", "shared_account:use"]),
                ),
            )
            .await;
        assert!(matches!(
            added,
            Err(UseCaseError::ForbiddenBecause {
                permission: "shared_account:use",
                ..
            })
        ));
        assert!(s.companies.actions().is_empty());

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(
                    s.member.id(),
                    None,
                    Some(&["ticket:read", "shared_account:use"]),
                ),
            )
            .await
            .unwrap();
        let narrowed = s
            .usecase
            .handle(
                &manager,
                request(s.member.id(), None, Some(&["ticket:read"])),
            )
            .await
            .unwrap()
            .data;
        assert_eq!(narrowed.permissions(), &permissions(&["ticket:read"]));
    }

    #[tokio::test]
    async fn a_non_owner_never_adds_the_shareholder_account_but_keeps_or_removes_it() {
        let s = setup(Role::Restricted, &["ticket:read"]);
        let manager = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &[
                "member:update",
                "shareholder_account:read",
                "shareholder_account:post",
                "ticket:read",
                "ticket:update",
            ],
        );

        for code in ["shareholder_account:read", "shareholder_account:post"] {
            let added = s
                .usecase
                .handle(
                    &manager,
                    request(s.member.id(), None, Some(&["ticket:read", code])),
                )
                .await;
            assert!(
                matches!(
                    added,
                    Err(UseCaseError::ForbiddenBecause { permission, .. }) if permission == code
                ),
                "{code}"
            );
        }
        assert!(s.companies.actions().is_empty());

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(
                    s.member.id(),
                    None,
                    Some(&[
                        "ticket:read",
                        "shareholder_account:read",
                        "shareholder_account:post",
                    ]),
                ),
            )
            .await
            .unwrap();
        let kept = s
            .usecase
            .handle(
                &manager,
                request(
                    s.member.id(),
                    None,
                    Some(&[
                        "ticket:read",
                        "ticket:update",
                        "shareholder_account:read",
                        "shareholder_account:post",
                    ]),
                ),
            )
            .await
            .unwrap()
            .data;
        assert_eq!(
            kept.permissions(),
            &permissions(&[
                "ticket:read",
                "ticket:update",
                "shareholder_account:read",
                "shareholder_account:post",
            ])
        );
        let narrowed = s
            .usecase
            .handle(
                &manager,
                request(s.member.id(), None, Some(&["ticket:read"])),
            )
            .await
            .unwrap()
            .data;
        assert_eq!(narrowed.permissions(), &permissions(&["ticket:read"]));
    }

    #[tokio::test]
    async fn who_does_not_see_the_pay_does_not_open_it_to_herself() {
        const HERS: &[&str] = &[
            "member:update",
            "settlement:read",
            "title_without_salary:read",
        ];
        let (owner_id, carla_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut company = company_owned_by(owner_id);
        let granted = HERS
            .iter()
            .map(|code| Permission::new(code, HERS).unwrap())
            .collect();
        let member_id = company
            .add_member(carla_id, Role::Restricted, granted)
            .unwrap()
            .id();
        let companies = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = UpdateMemberUseCase::new(companies.clone(), HERS.into());
        let without_the_bills =
            || request(member_id, None, Some(&["member:update", "settlement:read"]));

        assert!(matches!(
            usecase
                .handle(
                    &restricted_in(&company, carla_id, HERS),
                    without_the_bills()
                )
                .await,
            Err(UseCaseError::ForbiddenBecause {
                permission: "salary:read",
                ..
            })
        ));
        assert!(companies.actions().is_empty());
        assert!(
            usecase
                .handle(&owner_of(&company, owner_id), without_the_bills())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_owner_replaces_the_permissions_and_it_is_audited() {
        let s = setup(Role::Restricted, &["ticket:read"]);

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(
                    s.member.id(),
                    None,
                    Some(&["partner:read", "ticket:update"]),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            member.permissions(),
            &permissions(&["partner:read", "ticket:update"])
        );
        let stored = s.companies.stored(s.company.id()).unwrap();
        assert_eq!(stored.active_member(s.member.id()), Some(&member));
        let action = &s.companies.actions()[0];
        assert_eq!(action.action, "party.member.update");
        assert_eq!(
            action.before.as_ref().unwrap()["permissions"],
            serde_json::json!(["ticket:read"])
        );
        assert_eq!(action.subject_ids, [s.member.user_id()]);
    }

    #[tokio::test]
    async fn the_owner_makes_a_member_an_owner_and_drops_their_permissions() {
        let s = setup(Role::Restricted, &["ticket:read"]);

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(s.member.id(), Some(Role::Owner), None),
            )
            .await
            .unwrap()
            .data;

        assert!(member.is_owner());
        assert!(member.permissions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_grants_only_permissions_they_hold() {
        let s = setup(Role::Restricted, &[]);
        let actor = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &["member:update", "ticket:read"],
        );

        assert!(matches!(
            s.usecase
                .handle(
                    &actor,
                    request(s.member.id(), None, Some(&["ticket:update"]))
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(
            s.usecase
                .handle(&actor, request(s.member.id(), None, Some(&["ticket:read"])))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_restricted_member_may_keep_a_permission_already_granted_that_they_do_not_hold() {
        let s = setup(Role::Restricted, &["ticket:update"]);
        let actor = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &["member:update", "ticket:read"],
        );

        let member = s
            .usecase
            .handle(
                &actor,
                request(s.member.id(), None, Some(&["ticket:update", "ticket:read"])),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            member.permissions(),
            &permissions(&["ticket:read", "ticket:update"])
        );
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_change_an_owner() {
        let s = setup(Role::Owner, &[]);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:update"]);

        assert!(matches!(
            s.usecase
                .handle(&actor, request(s.member.id(), Some(Role::Restricted), None))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_make_an_owner() {
        let s = setup(Role::Restricted, &[]);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:update"]);

        assert!(matches!(
            s.usecase
                .handle(&actor, request(s.member.id(), Some(Role::Owner), None))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn the_last_owner_cannot_be_demoted() {
        let s = setup(Role::Restricted, &[]);
        let owner = s.company.active_member_of(s.owner_id).unwrap().id();

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(owner, Some(Role::Restricted), None)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_member_update() {
        let s = setup(Role::Restricted, &[]);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:read"]);

        assert!(matches!(
            s.usecase
                .handle(&actor, request(s.member.id(), None, Some(&[])))
                .await,
            Err(UseCaseError::Forbidden("member:update"))
        ));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let s = setup(Role::Restricted, &[]);
        let mut other = company_owned_by(Uuid::now_v7());
        let stranger = other
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(stranger, None, Some(&[]))
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let s = setup(Role::Restricted, &["ticket:read"]);
        let before = s.companies.stored(s.company.id()).unwrap();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(
                    s.member.id(),
                    Some(Role::Restricted),
                    Some(&["ticket:read"]),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member, s.member);
        assert!(s.companies.actions().is_empty());
        assert_eq!(s.companies.stored(s.company.id()).unwrap(), before);
    }

    #[tokio::test]
    async fn an_empty_request_keeps_the_role_and_the_permissions() {
        let s = setup(Role::Restricted, &["ticket:read"]);

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(s.member.id(), None, None),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.permissions(), &permissions(&["ticket:read"]));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn an_unknown_member_is_not_found() {
        let s = setup(Role::Restricted, &[]);

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(Uuid::now_v7(), None, Some(&[]))
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }

    #[tokio::test]
    async fn a_removed_member_is_not_found() {
        let s = setup(Role::Restricted, &[]);
        let mut company = s.companies.stored(s.company.id()).unwrap();
        company.remove_member(s.member.id()).unwrap();
        let usecase = UpdateMemberUseCase::new(
            Arc::new(FakeCompanyRepository::with(vec![company])),
            catalog(),
        );

        assert!(matches!(
            usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(s.member.id(), None, Some(&["ticket:read"]))
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }

    #[tokio::test]
    async fn the_owner_demotes_another_owner_while_one_remains() {
        let s = setup(Role::Owner, &[]);

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(
                    s.member.id(),
                    Some(Role::Restricted),
                    Some(&["ticket:read"]),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.role(), Role::Restricted);
        assert_eq!(member.permissions(), &permissions(&["ticket:read"]));
        let action = &s.companies.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["role"], "owner");
        assert_eq!(action.after.as_ref().unwrap()["role"], "restricted");
        assert_eq!(action.company_id, Some(s.company.id()));
    }

    #[tokio::test]
    async fn an_owner_cannot_be_given_permissions() {
        let s = setup(Role::Restricted, &[]);

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(s.member.id(), Some(Role::Owner), Some(&["ticket:read"]))
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_permission_outside_the_catalog() {
        let s = setup(Role::Restricted, &[]);

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    request(s.member.id(), None, Some(&["rocket:launch"]))
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permission",
                ..
            }))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn an_older_version_never_drops_a_permission_it_does_not_know() {
        let newer = "linked_ticket:manage";
        assert!(!catalog().contains(&newer));
        let mut s = setup(Role::Restricted, &["ticket:read"]);
        let held = BTreeSet::from(
            ["ticket:read", newer].map(|code| Permission::new(code, &[code]).unwrap()),
        );
        s.company
            .change_member_access(s.member.id(), Role::Restricted, held.clone())
            .unwrap();
        let companies = Arc::new(FakeCompanyRepository::with(vec![s.company.clone()]));
        let usecase = UpdateMemberUseCase::new(companies.clone(), catalog());
        let owner = owner_of(&s.company, s.owner_id);

        let refused = usecase
            .handle(
                &owner,
                request(
                    s.member.id(),
                    None,
                    Some(&["ticket:read", "partner:read", newer]),
                ),
            )
            .await;
        let kept = usecase
            .handle(&owner, request(s.member.id(), Some(Role::Restricted), None))
            .await
            .unwrap()
            .data;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permission",
                ..
            }))
        ));
        assert_eq!(kept.permissions(), &held);
        assert_eq!(companies.stored(s.company.id()), Some(s.company.clone()));
        assert!(companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_escalate_their_own_permissions() {
        let s = setup(Role::Restricted, &["member:update", "ticket:read"]);
        let actor = restricted_in(
            &s.company,
            s.member.user_id(),
            &["member:update", "ticket:read"],
        );

        assert!(matches!(
            s.usecase
                .handle(
                    &actor,
                    request(
                        s.member.id(),
                        None,
                        Some(&["member:update", "ticket:read", "ticket:update"])
                    )
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_may_take_a_permission_away() {
        let s = setup(Role::Restricted, &["ticket:update", "ticket:read"]);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:update"]);

        let member = s
            .usecase
            .handle(&actor, request(s.member.id(), None, Some(&["ticket:read"])))
            .await
            .unwrap()
            .data;

        assert_eq!(member.permissions(), &permissions(&["ticket:read"]));
    }

    #[tokio::test]
    async fn an_integration_key_never_makes_an_owner() {
        let s = setup(Role::Restricted, &[]);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            s.company.id(),
            ["member:update".to_string()].into_iter().collect(),
        );

        assert!(matches!(
            s.usecase
                .handle(&key, request(s.member.id(), Some(Role::Owner), None))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn an_update_publishes_no_event() {
        let s = setup(Role::Restricted, &[]);

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                request(s.member.id(), None, Some(&["ticket:read"])),
            )
            .await
            .unwrap();

        assert!(s.companies.events().is_empty());
        assert_eq!(s.companies.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_last_owner_cannot_be_demoted_even_when_another_owner_was_removed() {
        let s = setup(Role::Owner, &[]);
        let mut company = s.companies.stored(s.company.id()).unwrap();
        company.remove_member(s.member.id()).unwrap();
        let owner = company.active_member_of(s.owner_id).unwrap().id();
        let usecase = UpdateMemberUseCase::new(
            Arc::new(FakeCompanyRepository::with(vec![company.clone()])),
            catalog(),
        );

        assert!(matches!(
            usecase
                .handle(
                    &owner_of(&company, s.owner_id),
                    request(owner, Some(Role::Restricted), None)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_save_over_a_changed_member_conflicts_and_writes_nothing() {
        for (role, granted) in [
            (None, Some(["ticket:read", "partner:read"].as_slice())),
            (Some(Role::Owner), None),
            (None, Some(["partner:read"].as_slice())),
        ] {
            let s = setup(Role::Restricted, &["partner:read"]);

            let result = s
                .usecase
                .handle(
                    &owner_of(&s.company, s.owner_id),
                    UpdateMemberRequest {
                        current_role: Some(Role::Restricted),
                        current_permissions: Some(vec![
                            "partner:read".to_string(),
                            "ticket:read".to_string(),
                        ]),
                        ..request(s.member.id(), role, granted)
                    },
                )
                .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
            assert_eq!(s.companies.stored(s.company.id()), Some(s.company.clone()));
            assert!(s.companies.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_save_over_a_changed_role_conflicts() {
        let s = setup(Role::Restricted, &[]);

        let result = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                UpdateMemberRequest {
                    current_role: Some(Role::Owner),
                    ..request(s.member.id(), None, Some(&["partner:read"]))
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn the_values_still_stored_are_accepted_in_any_order() {
        let s = setup(Role::Restricted, &["partner:read", "ticket:read"]);

        let updated = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner_id),
                UpdateMemberRequest {
                    current_role: Some(Role::Restricted),
                    current_permissions: Some(vec![
                        "ticket:read".to_string(),
                        "partner:read".to_string(),
                    ]),
                    ..request(s.member.id(), None, Some(&["partner:read"]))
                },
            )
            .await
            .unwrap();

        assert_eq!(updated.data.permissions(), &permissions(&["partner:read"]));
        assert_eq!(s.companies.actions().len(), 1);
    }
}
