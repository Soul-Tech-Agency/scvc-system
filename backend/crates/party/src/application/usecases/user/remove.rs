use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserRemoved};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, user_json};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::member::member_removed;
use crate::enterprise::entities::user::User;

pub struct RemoveUserRequest;

pub struct RemoveUserResponse {
    pub data: User,
}

pub struct RemoveUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveUserUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RemoveUserRequest,
    ) -> Result<RemoveUserResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let mut user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let before = user_json(&user);

        let mut changed = Vec::new();
        let mut events = vec![EventEnvelope::new(
            caller,
            &UserRemoved { user_id: user.id() },
        )];
        for mut company in self.company_repository.list_with_user(user_id).await? {
            if let Some(member) = company.remove_member_of(user_id)? {
                events.extend(
                    member
                        .deleted_at()
                        .map(|removed_at| member_removed(caller, member, removed_at)),
                );
                changed.push(company);
            }
        }
        user.remove();

        let action = ActionPerformed::new(caller, "party.user.remove", "user", user.id())
            .before(before)
            .after(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        self.user_repository
            .remove(&user, &changed, &action, &events)
            .await?;

        Ok(RemoveUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::events::MemberRemoved;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, decode, user_caller,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::value_objects::member::role::Role;

    fn usecase(
        users: &Arc<FakeUserRepository>,
        companies: &Arc<FakeCompanyRepository>,
    ) -> RemoveUserUseCase {
        RemoveUserUseCase::new(users.clone(), companies.clone())
    }

    fn company_with(owner: &User, member: &User, role: Role) -> Company {
        let mut company = company_owned_by(owner.id());
        company
            .add_member(member.id(), role, BTreeSet::new())
            .unwrap();
        company
    }

    #[tokio::test]
    async fn removes_the_user_and_their_memberships() {
        let (owner, ana) = (bruno(), ana());
        let company = company_with(&owner, &ana, Role::Restricted);
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), owner]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let removed = usecase(&users, &companies)
            .handle(&user_caller(ana.id()), RemoveUserRequest)
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        let written = users.companies();
        assert_eq!(written.len(), 1);
        assert!(written[0].active_member_of(ana.id()).is_none());
        assert!(written[0].active_member_of(removed.id()).is_none());
    }

    #[tokio::test]
    async fn publishes_user_removed_and_audits() {
        let ana = ana();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), RemoveUserRequest)
            .await
            .unwrap();

        assert_eq!(
            decode::<UserRemoved>(&users.events()[0]),
            UserRemoved { user_id: ana.id() }
        );
        assert_eq!(users.events().len(), 1);
        let actions = users.actions();
        assert_eq!(actions[0].action, "party.user.remove");
        assert!(actions[0].before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!actions[0].after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(actions[0].subject_ids, [ana.id()]);
    }

    #[tokio::test]
    async fn publishes_one_member_removed_per_company_beside_user_removed() {
        let (owner, ana) = (bruno(), ana());
        let first = company_with(&owner, &ana, Role::Restricted);
        let second = company_with(&owner, &ana, Role::Owner);
        let mut left = company_with(&owner, &ana, Role::Restricted);
        left.remove_member_of(ana.id()).unwrap();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), owner]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![
            first.clone(),
            second.clone(),
            left,
        ]));

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), RemoveUserRequest)
            .await
            .unwrap();

        let events = users.events();
        assert_eq!(events.len(), 3);
        assert_eq!(
            decode::<UserRemoved>(&events[0]),
            UserRemoved { user_id: ana.id() }
        );
        let written = users.companies();
        for company in [first, second] {
            let removed: Vec<MemberRemoved> = events[1..]
                .iter()
                .map(decode::<MemberRemoved>)
                .filter(|event| event.company_id == company.id())
                .collect();
            let member = written
                .iter()
                .find(|written| written.id() == company.id())
                .unwrap()
                .members()
                .iter()
                .find(|member| member.user_id() == ana.id())
                .unwrap();
            assert_eq!(
                removed,
                [MemberRemoved {
                    company_id: company.id(),
                    user_id: ana.id(),
                    removed_at: member.deleted_at().unwrap(),
                }]
            );
        }
    }

    #[tokio::test]
    async fn is_blocked_for_the_only_owner_of_a_company() {
        let ana = ana();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company_owned_by(
            ana.id(),
        )]));

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), RemoveUserRequest)
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
        assert!(users.actions().is_empty());
        assert!(users.stored(ana.id()).unwrap().deleted_at().is_none());
    }

    #[tokio::test]
    async fn is_blocked_for_the_only_owner_of_a_removed_company() {
        let ana = ana();
        let mut company = company_owned_by(ana.id());
        company.remove();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));

        assert!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), RemoveUserRequest)
                .await
                .is_err()
        );
        assert!(users.actions().is_empty());
    }

    #[tokio::test]
    async fn an_owner_leaves_when_another_owner_remains() {
        let (ana, bruno) = (ana(), bruno());
        let company = company_with(&bruno, &ana, Role::Owner);
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), bruno]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));

        assert!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), RemoveUserRequest)
                .await
                .is_ok()
        );
        assert!(users.companies()[0].active_member_of(ana.id()).is_none());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let users = Arc::new(FakeUserRepository::with(vec![ana()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&anonymous(), RemoveUserRequest)
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn a_removed_user_cannot_be_removed_again() {
        let mut gone = ana();
        gone.remove();
        let users = Arc::new(FakeUserRepository::with(vec![gone.clone()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&user_caller(gone.id()), RemoveUserRequest)
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert!(users.events().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_remove_a_user() {
        let users = Arc::new(FakeUserRepository::with(vec![ana()]));
        let companies = Arc::new(FakeCompanyRepository::default());
        let key = shared_kernel::Caller::new(
            None,
            shared_kernel::CallerKind::Integration(uuid::Uuid::now_v7()),
        );

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&key, RemoveUserRequest)
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn writes_only_the_companies_where_the_user_was_an_active_member() {
        let (owner, ana) = (bruno(), ana());
        let joined = company_with(&owner, &ana, Role::Restricted);
        let mut left = company_owned_by(owner.id());
        let membership = left
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        left.remove_member(membership).unwrap();
        let unrelated = company_owned_by(owner.id());
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), owner]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![
            joined.clone(),
            left,
            unrelated,
        ]));

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), RemoveUserRequest)
            .await
            .unwrap();

        let written = users.companies();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].id(), joined.id());
    }

    #[tokio::test]
    async fn a_block_in_one_company_writes_nothing_in_the_others() {
        let (owner, ana) = (bruno(), ana());
        let fine = company_with(&owner, &ana, Role::Restricted);
        let sole = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            ana.id(),
        )
        .unwrap();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), owner]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![fine, sole]));

        assert!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), RemoveUserRequest)
                .await
                .is_err()
        );
        assert!(users.companies().is_empty());
        assert!(users.actions().is_empty());
        assert!(users.events().is_empty());
    }
}
