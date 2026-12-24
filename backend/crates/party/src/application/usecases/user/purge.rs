use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, user_json};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::member::member_removed;
use crate::enterprise::entities::user::User;

pub struct PurgeUserRequest;

pub struct PurgeUserResponse {
    pub data: User,
}

pub struct PurgeUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl PurgeUserUseCase {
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
        _request: PurgeUserRequest,
    ) -> Result<PurgeUserResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;

        let purged_at = Utc::now();
        let mut changed = Vec::new();
        let mut events = vec![EventEnvelope::new(
            caller,
            &UserPurged { user_id: user.id() },
        )];
        for mut company in self.company_repository.list_with_user(user_id).await? {
            let purged = company.purge_members_of(user_id)?;
            if !purged.is_empty() {
                events.extend(
                    purged
                        .iter()
                        .filter(|member| member.is_active())
                        .map(|member| member_removed(caller, member, purged_at)),
                );
                changed.push(company);
            }
        }

        let action = ActionPerformed::new(caller, "party.user.purge", "user", user.id())
            .before(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        self.user_repository
            .purge(&user, &changed, &action, &events)
            .await?;

        Ok(PurgeUserResponse { data: user })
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
    ) -> PurgeUserUseCase {
        PurgeUserUseCase::new(users.clone(), companies.clone())
    }

    #[tokio::test]
    async fn deletes_the_user_and_every_membership_row() {
        let (ana, bruno) = (ana(), bruno());
        let mut company = company_owned_by(bruno.id());
        let first = company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(first).unwrap();
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), bruno]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let before = Utc::now();

        let purged = usecase(&users, &companies)
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(purged, ana);
        assert!(users.stored(ana.id()).is_none());
        let written = users.companies();
        assert_eq!(written.len(), 1);
        assert!(
            written[0]
                .members()
                .iter()
                .all(|member| member.user_id() != ana.id())
        );
        let events = users.events();
        assert_eq!(events.len(), 2);
        let removed = decode::<MemberRemoved>(&events[1]);
        assert_eq!(removed.company_id, company.id());
        assert_eq!(removed.user_id, ana.id());
        assert!(removed.removed_at >= before && removed.removed_at <= Utc::now());
    }

    #[tokio::test]
    async fn publishes_one_member_removed_per_active_membership() {
        let (ana, bruno) = (ana(), bruno());
        let mut joined = Vec::new();
        for _ in 0..2 {
            let mut company = company_owned_by(bruno.id());
            company
                .add_member(ana.id(), Role::Restricted, BTreeSet::new())
                .unwrap();
            joined.push(company);
        }
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), bruno]));
        let companies = Arc::new(FakeCompanyRepository::with(joined.clone()));

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap();

        let events = users.events();
        assert_eq!(events.len(), 3);
        let published: BTreeSet<_> = events[1..]
            .iter()
            .map(|event| decode::<MemberRemoved>(event).company_id)
            .collect();
        assert_eq!(published, joined.iter().map(Company::id).collect());
    }

    #[tokio::test]
    async fn publishes_user_purged_and_audits_without_after() {
        let ana = ana();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap();

        assert_eq!(
            decode::<UserPurged>(&users.events()[0]),
            UserPurged { user_id: ana.id() }
        );
        let actions = users.actions();
        assert_eq!(actions[0].action, "party.user.purge");
        assert!(actions[0].before.is_some());
        assert_eq!(actions[0].after, None);
        assert_eq!(actions[0].subject_ids, [ana.id()]);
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
                .handle(&user_caller(ana.id()), PurgeUserRequest)
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
        assert!(users.stored(ana.id()).is_some());
        assert!(users.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let users = Arc::new(FakeUserRepository::with(vec![ana()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&anonymous(), PurgeUserRequest)
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn drops_a_membership_that_was_already_removed() {
        let (ana, bruno) = (ana(), bruno());
        let mut company = company_owned_by(bruno.id());
        let membership = company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(membership).unwrap();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), bruno]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap();

        let written = users.companies();
        assert_eq!(written.len(), 1);
        assert!(written[0].member(membership).is_none());
        assert_eq!(users.events().len(), 1);
        decode::<UserPurged>(&users.events()[0]);
    }

    #[tokio::test]
    async fn is_blocked_for_the_only_owner_of_a_removed_company() {
        let ana = ana();
        let mut company = company_owned_by(ana.id());
        company.remove();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));

        assert!(matches!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), PurgeUserRequest)
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
        assert!(users.stored(ana.id()).is_some());
    }

    #[tokio::test]
    async fn an_owner_is_purged_when_another_owner_remains() {
        let (ana, bruno) = (ana(), bruno());
        let mut company = company_owned_by(bruno.id());
        company
            .add_member(ana.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone(), bruno]));
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));

        assert!(
            usecase(&users, &companies)
                .handle(&user_caller(ana.id()), PurgeUserRequest)
                .await
                .is_ok()
        );
        assert!(users.stored(ana.id()).is_none());
    }

    #[tokio::test]
    async fn the_audit_record_keeps_the_personal_fields_of_the_user() {
        let ana = ana();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::default());

        usecase(&users, &companies)
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap();

        let action = &users.actions()[0];
        assert_eq!(
            action.personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert_eq!(action.before.as_ref().unwrap()["email"], "ana@example.com");
        assert_eq!(action.company_id, None);
    }

    #[tokio::test]
    async fn a_purged_user_cannot_be_purged_again() {
        let ana = ana();
        let users = Arc::new(FakeUserRepository::with(vec![ana.clone()]));
        let companies = Arc::new(FakeCompanyRepository::default());
        let usecase = usecase(&users, &companies);
        usecase
            .handle(&user_caller(ana.id()), PurgeUserRequest)
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(&user_caller(ana.id()), PurgeUserRequest)
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert_eq!(users.events().len(), 1);
    }
}
