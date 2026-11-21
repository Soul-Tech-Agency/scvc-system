use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, ensure_not_sole_owner, snapshot};
use crate::application::repositories::{CompanyRepository, UserRepository};
use crate::enterprise::entities::User;

pub(crate) struct PurgeUserRequest;

pub(crate) struct PurgeUserResponse {
    pub(crate) data: User,
}

pub(crate) struct PurgeUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl PurgeUserUseCase {
    pub(crate) fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
        }
    }

    pub(crate) async fn handle(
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
        let mut companies = self.company_repository.find_by_user(user_id).await?;
        ensure_not_sole_owner(user_id, &companies)?;

        for company in &mut companies {
            company.purge_user(user_id)?;
        }

        let action = ActionPerformed::new(caller, "party.user.purge", "user", user.id())
            .before(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let event = EventEnvelope::new(caller, &UserPurged { user_id });
        self.user_repository
            .purge(&user, &companies, &action, &[event])
            .await?;

        Ok(PurgeUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{rule_code, user_caller};
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::user;
    use crate::enterprise::value_objects::Role;

    #[tokio::test]
    async fn deletes_the_user_and_every_membership() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let mut other = with_member(company(Uuid::now_v7()), user.id(), Role::Restricted);
        other.remove_user(user.id(), Utc::now()).unwrap();
        fake.add_company(other.clone());
        let usecase = PurgeUserUseCase::new(fake.clone(), fake.clone());

        usecase
            .handle(&user_caller(user.id()), PurgeUserRequest)
            .await
            .unwrap();

        assert!(fake.user(user.id()).is_none());
        let stored = fake.company(other.id()).unwrap();
        assert!(!stored.members().iter().any(|m| m.user_id() == user.id()));
    }

    #[tokio::test]
    async fn publishes_user_purged() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = PurgeUserUseCase::new(fake.clone(), fake.clone());

        usecase
            .handle(&user_caller(user.id()), PurgeUserRequest)
            .await
            .unwrap();

        assert_eq!(
            fake.events()[0].decode::<UserPurged>().unwrap().user_id,
            user.id()
        );
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn rejects_the_sole_owner() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));
        let usecase = PurgeUserUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), PurgeUserRequest)
            .await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
        assert!(fake.user(user.id()).is_some());
    }
}
