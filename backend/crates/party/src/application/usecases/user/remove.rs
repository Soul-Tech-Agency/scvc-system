use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberRemoved, UserRemoved};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, ensure_not_sole_owner, snapshot};
use crate::application::repositories::{CompanyRepository, UserRepository};
use crate::enterprise::entities::User;

pub(crate) struct RemoveUserRequest;

pub(crate) struct RemoveUserResponse {
    pub(crate) data: User,
}

pub(crate) struct RemoveUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveUserUseCase {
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
        _request: RemoveUserRequest,
    ) -> Result<RemoveUserResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let mut user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let companies = self.company_repository.find_by_user(user_id).await?;
        ensure_not_sole_owner(user_id, &companies)?;

        let now = Utc::now();
        let mut changed = Vec::new();
        let mut removed_member_ids = Vec::new();
        for mut company in companies {
            let removed = company.remove_user(user_id, now)?;
            if !removed.is_empty() {
                removed_member_ids.extend(removed);
                changed.push(company);
            }
        }
        let before = snapshot(&user);
        user.remove(now);

        let mut after = snapshot(&user);
        after["removed_member_ids"] = json!(removed_member_ids);
        let action = ActionPerformed::new(caller, "party.user.remove", "user", user.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let events: Vec<EventEnvelope> =
            std::iter::once(EventEnvelope::new(caller, &UserRemoved { user_id }))
                .chain(changed.iter().map(|company| {
                    EventEnvelope::new(
                        caller,
                        &MemberRemoved {
                            company_id: company.id(),
                            user_id,
                        },
                    )
                }))
                .collect();
        self.user_repository
            .remove(&user, &changed, &action, &events)
            .await?;

        Ok(RemoveUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{rule_code, user_caller};
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::user;
    use crate::enterprise::value_objects::Role;

    #[tokio::test]
    async fn removes_the_user_and_their_memberships() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let owned = with_member(company(uuid::Uuid::now_v7()), user.id(), Role::Restricted);
        fake.add_company(owned.clone());
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        let removed = usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        let stored = fake.company(owned.id()).unwrap();
        assert!(
            !stored
                .members()
                .iter()
                .any(|m| m.user_id() == user.id() && m.is_active())
        );
        assert_eq!(stored.version(), owned.version() + 1);
    }

    #[tokio::test]
    async fn publishes_member_removed_for_each_membership_removed() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let first = with_member(company(uuid::Uuid::now_v7()), user.id(), Role::Restricted);
        let second = with_member(company(uuid::Uuid::now_v7()), user.id(), Role::Restricted);
        let elsewhere = company(uuid::Uuid::now_v7());
        let mut left = with_member(company(uuid::Uuid::now_v7()), user.id(), Role::Restricted);
        let left_member = left
            .members()
            .iter()
            .find(|m| m.user_id() == user.id())
            .unwrap()
            .id();
        left.remove_member(left_member, chrono::Utc::now()).unwrap();
        for company in [&first, &second, &elsewhere, &left] {
            fake.add_company(company.clone());
        }
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await
            .unwrap();

        let events = fake.events();
        assert_eq!(
            events[0].decode::<UserRemoved>().unwrap().user_id,
            user.id()
        );
        let mut removed: Vec<(uuid::Uuid, uuid::Uuid)> = events
            .iter()
            .filter(|e| e.event_type == "MemberRemoved")
            .map(|e| {
                let event = e.decode::<MemberRemoved>().unwrap();
                (event.company_id, event.user_id)
            })
            .collect();
        removed.sort();
        let mut expected = vec![(first.id(), user.id()), (second.id(), user.id())];
        expected.sort();
        assert_eq!(removed, expected);
    }

    #[tokio::test]
    async fn publishes_user_removed() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await
            .unwrap();

        let events = fake.events();
        assert_eq!(
            events[0].decode::<UserRemoved>().unwrap().user_id,
            user.id()
        );
        assert_eq!(fake.actions()[0].action, "party.user.remove");
    }

    #[tokio::test]
    async fn rejects_the_sole_owner_of_a_company() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
        assert!(fake.user(user.id()).unwrap().deleted_at().is_none());
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn rejects_the_sole_owner_of_a_removed_company() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let mut removed = company(user.id());
        removed.remove(Utc::now());
        fake.add_company(removed);
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
    }

    #[tokio::test]
    async fn an_owner_with_another_owner_can_leave() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(with_member(
            company(user.id()),
            uuid::Uuid::now_v7(),
            Role::Owner,
        ));
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn records_the_action_with_personal_fields_and_removed_memberships() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let owned = with_member(company(uuid::Uuid::now_v7()), user.id(), Role::Restricted);
        let member_id = owned
            .members()
            .iter()
            .find(|m| m.user_id() == user.id())
            .map(|m| m.id())
            .unwrap();
        fake.add_company(owned);
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await
            .unwrap();

        let action = &fake.actions()[0];
        assert_eq!(action.entity, "user");
        assert_eq!(action.entity_id, user.id());
        assert_eq!(action.subject_ids, vec![user.id()]);
        assert_eq!(
            action.personal_fields,
            vec!["/name", "/email", "/phone", "/document"]
        );
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        let after = action.after.as_ref().unwrap();
        assert!(!after["deleted_at"].is_null());
        assert_eq!(after["removed_member_ids"], serde_json::json!([member_id]));
    }

    #[tokio::test]
    async fn the_sole_owner_check_writes_nothing() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), RemoveUserRequest)
            .await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
        assert!(fake.actions().is_empty());
        assert!(fake.events().is_empty());
        assert!(fake.user(user.id()).unwrap().deleted_at().is_none());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_remove_a_user() {
        let fake = FakeParty::new();
        let usecase = RemoveUserUseCase::new(fake.clone(), fake.clone());
        let caller = shared_kernel::Caller::new(
            None,
            shared_kernel::CallerKind::Integration(uuid::Uuid::now_v7()),
        );

        let result = usecase.handle(&caller, RemoveUserRequest).await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("user"))));
    }
}
