use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberAdded};
use shared_kernel::{Actor, DomainError, UseCaseError};

use super::{ensure_can_grant, member_json, parse_permissions};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::member::Member;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::member::role::Role;

pub struct RegisterMemberRequest {
    pub contact: String,
    pub role: Role,
    pub permissions: Vec<String>,
}

pub struct RegisterMemberResponse {
    pub data: Member,
}

pub struct RegisterMemberUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
    permission_catalog: Arc<[&'static str]>,
}

impl RegisterMemberUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
        permission_catalog: Arc<[&'static str]>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
            permission_catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterMemberRequest,
    ) -> Result<RegisterMemberResponse, UseCaseError> {
        actor.require("member:create")?;
        if request.role == Role::Owner {
            actor.require_owner()?;
        }

        let permissions = parse_permissions(&request.permissions, &self.permission_catalog)?;
        ensure_can_grant(actor, permissions.iter())?;
        let contact = Contact::parse(&request.contact)?;

        let user = self
            .user_repository
            .find_by_contact(&contact)
            .await?
            .filter(|user| user.is_confirmed() && user.proves(&contact))
            .ok_or_else(|| DomainError::Rule {
                code: "user_not_found",
                message: "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.".to_string(),
            })?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        if company.active_member_of(user.id()).is_some() {
            return Err(conflict(
                "member_already_exists",
                "Esta pessoa já é membro da companhia.",
            ));
        }

        let member = company
            .add_member(user.id(), request.role, permissions)?
            .clone();

        let action = ActionPerformed::new(actor, "party.member.register", "member", member.id())
            .after(member_json(&member))
            .subject_ids([user.id()]);
        let event = EventEnvelope::new(
            actor,
            &MemberAdded {
                company_id: company.id(),
                company_name: company.name().to_string(),
                user_id: user.id(),
            },
        );
        self.company_repository
            .save(&company, &action, &[event])
            .await?;

        Ok(RegisterMemberResponse { data: member })
    }
}

#[cfg(test)]
mod tests {
    use crate::enterprise::entities::user::User;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, bruno, catalog, company_owned_by, decode, jose, owner_of, permissions, restricted_in,
        unconfirmed_user,
    };
    use crate::enterprise::entities::company::Company;

    struct Setup {
        owner: User,
        ana: User,
        company: Company,
        companies: Arc<FakeCompanyRepository>,
        usecase: RegisterMemberUseCase,
    }

    fn setup_with(users: Vec<User>, extra_companies: Vec<Company>) -> Setup {
        let owner = bruno();
        let ana = ana();
        let company = company_owned_by(owner.id());
        let mut all_users = vec![owner.clone(), ana.clone()];
        all_users.extend(users);
        let mut all_companies = vec![company.clone()];
        all_companies.extend(extra_companies);
        let companies = Arc::new(FakeCompanyRepository::with(all_companies));
        let usecase = RegisterMemberUseCase::new(
            Arc::new(FakeUserRepository::with(all_users)),
            companies.clone(),
            catalog(),
        );
        Setup {
            owner,
            ana,
            company,
            companies,
            usecase,
        }
    }

    fn setup() -> Setup {
        setup_with(vec![], vec![])
    }

    fn request(contact: &str, role: Role, granted: &[&str]) -> RegisterMemberRequest {
        RegisterMemberRequest {
            contact: contact.to_string(),
            role,
            permissions: granted.iter().map(|value| value.to_string()).collect(),
        }
    }

    fn assert_user_not_found(result: Result<RegisterMemberResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "user_not_found");
                assert_eq!(
                    message,
                    "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."
                );
            }
            other => panic!("expected user_not_found, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn adds_a_confirmed_user_by_email_with_exactly_the_given_permissions() {
        let s = setup();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Restricted, &["ticket:read"]),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.user_id(), s.ana.id());
        assert_eq!(member.company_id(), s.company.id());
        assert_eq!(member.role(), Role::Restricted);
        assert_eq!(member.permissions(), &permissions(&["ticket:read"]));
        let stored = s.companies.stored(s.company.id()).unwrap();
        assert_eq!(stored.active_member_of(s.ana.id()), Some(&member));
    }

    #[tokio::test]
    async fn finds_the_user_by_a_masked_phone() {
        let s = setup();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("(14) 99999-9999", Role::Restricted, &[]),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.user_id(), s.ana.id());
    }

    #[tokio::test]
    async fn ac6_adds_a_user_without_email_by_his_phone_and_tells_him() {
        let jose = jose();
        let s = setup_with(vec![jose.clone()], vec![]);

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("(14) 96666-6666", Role::Restricted, &[]),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.user_id(), jose.id());
        let stored = s.companies.stored(s.company.id()).unwrap();
        assert_eq!(stored.active_member_of(jose.id()), Some(&member));
        let added = decode::<MemberAdded>(&s.companies.events()[0]);
        assert_eq!(added.user_id, jose.id());
    }

    #[tokio::test]
    async fn a_contact_without_an_account_is_user_not_found_and_writes_nothing() {
        let s = setup();

        assert_user_not_found(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("nobody@example.com", Role::Restricted, &[]),
                )
                .await,
        );
        assert!(s.companies.actions().is_empty());
        assert!(s.companies.events().is_empty());
    }

    fn confirmed_by(channel: shared_kernel::value_objects::Channel, document: &str) -> User {
        let mut user = unconfirmed_user("Maria", "maria@example.com", "+5514988887777", document);
        user.confirm(chrono::Utc::now(), Some(channel));
        user
    }

    #[tokio::test]
    async fn ac27_an_unproven_email_is_user_not_found_and_the_phone_still_adds_the_user() {
        let unproven = confirmed_by(
            shared_kernel::value_objects::Channel::WhatsApp,
            "39053344705",
        );
        let s = setup_with(vec![unproven.clone()], vec![]);
        let owner = owner_of(&s.company, s.owner.id());

        assert_user_not_found(
            s.usecase
                .handle(&owner, request("maria@example.com", Role::Restricted, &[]))
                .await,
        );
        assert!(s.companies.actions().is_empty());
        let added = s
            .usecase
            .handle(&owner, request("(14) 98888-7777", Role::Restricted, &[]))
            .await
            .unwrap();
        assert_eq!(added.data.user_id(), unproven.id());
    }

    #[tokio::test]
    async fn ac34_an_unproven_phone_is_user_not_found_and_the_email_still_adds_the_user() {
        let unproven = confirmed_by(shared_kernel::value_objects::Channel::Email, "39053344705");
        let s = setup_with(vec![unproven.clone()], vec![]);
        let owner = owner_of(&s.company, s.owner.id());

        assert_user_not_found(
            s.usecase
                .handle(&owner, request("(14) 98888-7777", Role::Restricted, &[]))
                .await,
        );
        assert!(s.companies.actions().is_empty());
        let added = s
            .usecase
            .handle(&owner, request("maria@example.com", Role::Restricted, &[]))
            .await
            .unwrap();
        assert_eq!(added.data.user_id(), unproven.id());
    }

    #[tokio::test]
    async fn an_unconfirmed_user_is_user_not_found() {
        let pending = unconfirmed_user("Dora", "dora@example.com", "+5514955555555", "39053344705");
        let s = setup_with(vec![pending], vec![]);

        assert_user_not_found(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("dora@example.com", Role::Restricted, &[]),
                )
                .await,
        );
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_user_is_user_not_found() {
        let mut removed = crate::application::usecases::fixtures::confirmed_user(
            "Dora",
            "dora@example.com",
            "+5514955555555",
            "39053344705",
        );
        removed.remove();
        let s = setup_with(vec![removed], vec![]);

        assert_user_not_found(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("dora@example.com", Role::Restricted, &[]),
                )
                .await,
        );
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_grant_a_permission_they_do_not_hold() {
        let s = setup();
        let actor = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &["member:create", "ticket:read"],
        );

        assert!(matches!(
            s.usecase
                .handle(
                    &actor,
                    request("ana@example.com", Role::Restricted, &["ticket:update"])
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn a_restricted_member_grants_permissions_they_hold() {
        let s = setup();
        let actor = restricted_in(
            &s.company,
            Uuid::now_v7(),
            &["member:create", "ticket:read"],
        );

        let member = s
            .usecase
            .handle(
                &actor,
                request("ana@example.com", Role::Restricted, &["ticket:read"]),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.permissions(), &permissions(&["ticket:read"]));
    }

    #[tokio::test]
    async fn only_an_owner_registers_a_member_with_the_shareholder_account() {
        for code in ["shareholder_account:read", "shareholder_account:post"] {
            let s = setup();
            let manager = restricted_in(
                &s.company,
                Uuid::now_v7(),
                &[
                    "member:create",
                    "shareholder_account:read",
                    "shareholder_account:post",
                ],
            );

            let refused = s
                .usecase
                .handle(
                    &manager,
                    request("ana@example.com", Role::Restricted, &["ticket:read", code]),
                )
                .await;
            let accepted = s
                .usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("ana@example.com", Role::Restricted, &["ticket:read", code]),
                )
                .await
                .unwrap()
                .data;

            assert!(
                matches!(
                    refused,
                    Err(UseCaseError::ForbiddenBecause { permission, .. }) if permission == code
                ),
                "{code}"
            );
            assert_eq!(
                accepted.permissions(),
                &permissions(&["ticket:read", code]),
                "{code}"
            );
        }
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_add_an_owner() {
        let s = setup();
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:create"]);

        assert!(matches!(
            s.usecase
                .handle(&actor, request("ana@example.com", Role::Owner, &[]))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(s.companies.actions().is_empty());
    }

    #[tokio::test]
    async fn the_owner_adds_another_owner() {
        let s = setup();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Owner, &[]),
            )
            .await
            .unwrap()
            .data;

        assert!(member.is_owner());
        assert!(member.permissions().is_empty());
    }

    #[tokio::test]
    async fn an_owner_cannot_be_given_permissions() {
        let s = setup();

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("ana@example.com", Role::Owner, &["ticket:read"]),
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permissions",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_existing_member_is_a_conflict_and_nothing_changes() {
        let s = setup();
        let actor = owner_of(&s.company, s.owner.id());
        s.usecase
            .handle(
                &actor,
                request("ana@example.com", Role::Restricted, &["ticket:read"]),
            )
            .await
            .unwrap();
        let before = s.companies.stored(s.company.id());

        match s
            .usecase
            .handle(
                &actor,
                request("ana@example.com", Role::Restricted, &["ticket:update"]),
            )
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "member_already_exists"),
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert_eq!(s.companies.stored(s.company.id()), before);
        assert_eq!(s.companies.actions().len(), 1);
    }

    #[tokio::test]
    async fn audits_the_registration_with_the_user_as_subject() {
        let s = setup();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Restricted, &["ticket:read"]),
            )
            .await
            .unwrap()
            .data;

        let action = &s.companies.actions()[0];
        assert_eq!(action.action, "party.member.register");
        assert_eq!(action.entity, "member");
        assert_eq!(action.entity_id, member.id());
        assert_eq!(action.subject_ids, [s.ana.id()]);
        assert_eq!(
            action.after.as_ref().unwrap()["permissions"],
            serde_json::json!(["ticket:read"])
        );
    }

    #[tokio::test]
    async fn publishes_member_added_with_the_company_name() {
        let s = setup();

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Restricted, &[]),
            )
            .await
            .unwrap();

        assert_eq!(
            decode::<MemberAdded>(&s.companies.events()[0]),
            MemberAdded {
                company_id: s.company.id(),
                company_name: "Cerealista Boa Safra".to_string(),
                user_id: s.ana.id(),
            }
        );
    }

    #[tokio::test]
    async fn requires_member_create() {
        let s = setup();
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:read"]);

        assert!(matches!(
            s.usecase
                .handle(&actor, request("ana@example.com", Role::Restricted, &[]))
                .await,
            Err(UseCaseError::Forbidden("member:create"))
        ));
    }

    #[tokio::test]
    async fn rejects_a_permission_outside_the_catalog() {
        let s = setup();

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("ana@example.com", Role::Restricted, &["rocket:launch"]),
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "permission",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_an_invalid_contact() {
        let s = setup();

        assert!(matches!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("ana@", Role::Restricted, &[]),
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "contact",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn adds_the_member_only_to_the_active_company() {
        let other = company_owned_by(Uuid::now_v7());
        let s = setup_with(vec![], vec![other.clone()]);

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Restricted, &[]),
            )
            .await
            .unwrap();

        assert_eq!(s.companies.stored(other.id()), Some(other));
    }

    #[tokio::test]
    async fn a_member_who_left_can_be_added_again() {
        let s = setup();
        let actor = owner_of(&s.company, s.owner.id());
        let first = s
            .usecase
            .handle(&actor, request("ana@example.com", Role::Restricted, &[]))
            .await
            .unwrap()
            .data;
        let mut company = s.companies.stored(s.company.id()).unwrap();
        company.remove_member(first.id()).unwrap();
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));
        let usecase = RegisterMemberUseCase::new(
            Arc::new(FakeUserRepository::with(vec![s.ana.clone()])),
            companies,
            catalog(),
        );

        let again = usecase
            .handle(&actor, request("ana@example.com", Role::Restricted, &[]))
            .await
            .unwrap()
            .data;

        assert_ne!(again.id(), first.id());
    }

    #[tokio::test]
    async fn a_restricted_member_adds_a_member_without_permissions() {
        let s = setup();
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:create"]);

        let member = s
            .usecase
            .handle(&actor, request("ana@example.com", Role::Restricted, &[]))
            .await
            .unwrap()
            .data;

        assert!(member.permissions().is_empty());
        assert_eq!(s.companies.events().len(), 1);
    }

    #[tokio::test]
    async fn an_integration_key_adds_a_restricted_member_but_never_an_owner() {
        let s = setup();
        let key_id = Uuid::now_v7();
        let key = Actor::integration(
            None,
            key_id,
            s.company.id(),
            ["member:create".to_string()].into_iter().collect(),
        );

        assert!(matches!(
            s.usecase
                .handle(&key, request("ana@example.com", Role::Owner, &[]))
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(s.companies.actions().is_empty());

        s.usecase
            .handle(&key, request("ana@example.com", Role::Restricted, &[]))
            .await
            .unwrap();
        assert_eq!(
            s.companies.actions()[0].actor,
            shared_kernel::CallerKind::Integration(key_id)
        );
    }

    #[tokio::test]
    async fn a_conflict_publishes_no_second_event_and_no_second_audit_record() {
        let s = setup();
        let actor = owner_of(&s.company, s.owner.id());
        s.usecase
            .handle(&actor, request("ana@example.com", Role::Restricted, &[]))
            .await
            .unwrap();

        let again = s
            .usecase
            .handle(&actor, request("(14) 99999-9999", Role::Restricted, &[]))
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::Conflict {
                code: "member_already_exists",
                ..
            })
        ));
        assert_eq!(s.companies.events().len(), 1);
        assert_eq!(s.companies.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let owner = bruno();
        let mut company = company_owned_by(owner.id());
        company.remove();
        let usecase = RegisterMemberUseCase::new(
            Arc::new(FakeUserRepository::with(vec![ana()])),
            Arc::new(FakeCompanyRepository::with(vec![company.clone()])),
            catalog(),
        );

        assert!(matches!(
            usecase
                .handle(
                    &owner_of(&company, owner.id()),
                    request("ana@example.com", Role::Restricted, &[])
                )
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }

    #[tokio::test]
    async fn the_audit_record_names_the_actor_and_the_company() {
        let s = setup();

        s.usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request("ana@example.com", Role::Restricted, &["ticket:read"]),
            )
            .await
            .unwrap();

        let action = &s.companies.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::User(s.owner.id()));
        assert_eq!(action.company_id, Some(s.company.id()));
        assert_eq!(action.before, None);
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn repeated_permissions_are_granted_once() {
        let s = setup();

        let member = s
            .usecase
            .handle(
                &owner_of(&s.company, s.owner.id()),
                request(
                    "ana@example.com",
                    Role::Restricted,
                    &["ticket:read", "ticket:read"],
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(member.permissions().len(), 1);
    }

    #[tokio::test]
    async fn a_user_who_belongs_to_another_company_can_be_added() {
        let other = company_owned_by(ana().id());
        let s = setup_with(vec![], vec![other]);

        assert!(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("ana@example.com", Role::Restricted, &[]),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_unknown_contact_is_reported_before_the_conflict_check() {
        let s = setup();

        assert_user_not_found(
            s.usecase
                .handle(
                    &owner_of(&s.company, s.owner.id()),
                    request("+5514900000000", Role::Restricted, &[]),
                )
                .await,
        );
    }
}
