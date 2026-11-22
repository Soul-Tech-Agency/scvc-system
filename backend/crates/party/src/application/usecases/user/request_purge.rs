use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurgeRequested};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::{ensure_not_sole_owner, purge_request_snapshot};
use crate::application::repositories::{
    CompanyRepository, UserPurgeRequestRepository, UserRepository,
};
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

pub(crate) const PURGE_ALREADY_SCHEDULED: &str = "purge_already_scheduled";
const PURGE_ALREADY_SCHEDULED_MESSAGE: &str = "Sua conta já está marcada para ser apagada.";

pub(crate) struct RequestUserPurgeRequest {
    pub(crate) channel: Channel,
}

pub(crate) struct RequestUserPurgeResponse {
    pub(crate) data: UserPurgeRequest,
}

pub(crate) struct RequestUserPurgeUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
}

impl RequestUserPurgeUseCase {
    pub(crate) fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
        purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
            purge_request_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: RequestUserPurgeRequest,
    ) -> Result<RequestUserPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let companies = self.company_repository.find_by_user(user_id).await?;
        ensure_not_sole_owner(user_id, &companies)?;

        let replaced = match self.purge_request_repository.find_open(user_id).await? {
            Some(open) if open.status() == UserPurgeStatus::Scheduled => {
                return Err(DomainError::rule(
                    PURGE_ALREADY_SCHEDULED,
                    PURGE_ALREADY_SCHEDULED_MESSAGE,
                )
                .into());
            }
            Some(open) => Some(open.id()),
            None => None,
        };

        let purge_request = UserPurgeRequest::new(user_id, request.channel);
        let destination = match request.channel {
            Channel::Email => user.email().as_str(),
            Channel::WhatsApp => user.phone().as_str(),
        };
        let action = ActionPerformed::new(
            caller,
            "party.user_purge_request.register",
            "user_purge_request",
            purge_request.id(),
        )
        .after(purge_request_snapshot(&purge_request))
        .subject_ids([user_id]);
        let event = EventEnvelope::new(
            caller,
            &UserPurgeRequested {
                purge_request_id: purge_request.id(),
                user_id,
                channel: request.channel,
                destination: destination.to_string(),
            },
        );
        self.purge_request_repository
            .register(&purge_request, replaced, &action, &[event])
            .await?;

        Ok(RequestUserPurgeResponse {
            data: purge_request,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, is_not_found, rule_code, user_caller};
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::user;
    use crate::enterprise::entities::user_purge_request::tests::scheduled;
    use crate::enterprise::value_objects::Role;

    fn usecase(fake: &Arc<FakeParty>) -> RequestUserPurgeUseCase {
        RequestUserPurgeUseCase::new(fake.clone(), fake.clone(), fake.clone())
    }

    async fn request(
        fake: &Arc<FakeParty>,
        user_id: Uuid,
        channel: Channel,
    ) -> Result<RequestUserPurgeResponse, UseCaseError> {
        usecase(fake)
            .handle(&user_caller(user_id), RequestUserPurgeRequest { channel })
            .await
    }

    #[tokio::test]
    async fn saves_a_request_awaiting_the_code() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());

        let response = request(&fake, user.id(), Channel::Email).await.unwrap();

        assert_eq!(response.data.status(), UserPurgeStatus::AwaitingCode);
        assert_eq!(response.data.channel(), Channel::Email);
        assert_eq!(response.data.user_id(), user.id());
        assert_eq!(fake.purge_request(response.data.id()), Some(response.data));
        assert!(fake.user(user.id()).is_some());
    }

    #[tokio::test]
    async fn publishes_the_request_with_the_users_email() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());

        let response = request(&fake, user.id(), Channel::Email).await.unwrap();

        let event = fake.events()[0].decode::<UserPurgeRequested>().unwrap();
        assert_eq!(event.purge_request_id, response.data.id());
        assert_eq!(event.user_id, user.id());
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, user.email().as_str());
    }

    #[tokio::test]
    async fn sends_to_the_users_phone_by_whatsapp() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());

        request(&fake, user.id(), Channel::WhatsApp).await.unwrap();

        let event = fake.events()[0].decode::<UserPurgeRequested>().unwrap();
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, user.phone().as_str());
    }

    #[tokio::test]
    async fn records_the_register_action_about_the_user() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());

        request(&fake, user.id(), Channel::Email).await.unwrap();

        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user_purge_request.register");
        assert_eq!(action.subject_ids, vec![user.id()]);
        assert!(action.before.is_none());
    }

    #[tokio::test]
    async fn replaces_the_request_awaiting_the_code() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let first = request(&fake, user.id(), Channel::Email).await.unwrap();

        let second = request(&fake, user.id(), Channel::WhatsApp).await.unwrap();

        assert!(fake.purge_request(first.data.id()).is_none());
        let requests = fake.purge_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].id(), second.data.id());
    }

    #[tokio::test]
    async fn rejects_when_a_purge_is_already_scheduled() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_purge_request(scheduled(user.id(), Utc::now()));

        let result = request(&fake, user.id(), Channel::Email).await;

        assert_eq!(rule_code(&result), Some("purge_already_scheduled"));
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn purge_already_scheduled_has_the_provisional_text() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_purge_request(scheduled(user.id(), Utc::now()));

        let result = request(&fake, user.id(), Channel::Email).await;

        assert_eq!(
            result.err().map(|error| error.to_string()),
            Some("Sua conta já está marcada para ser apagada.".to_string())
        );
    }

    #[tokio::test]
    async fn rejects_the_sole_owner_of_a_company() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));

        let result = request(&fake, user.id(), Channel::Email).await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
        assert!(fake.purge_requests().is_empty());
    }

    #[tokio::test]
    async fn accepts_a_member_who_is_not_the_sole_owner() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(with_member(
            company(Uuid::now_v7()),
            user.id(),
            Role::Restricted,
        ));

        assert!(request(&fake, user.id(), Channel::Email).await.is_ok());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let fake = FakeParty::new();

        let result = usecase(&fake)
            .handle(
                &anonymous(),
                RequestUserPurgeRequest {
                    channel: Channel::Email,
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let fake = FakeParty::new();
        let mut user = user();
        user.remove(Utc::now());
        fake.add_user(user.clone());

        let result = request(&fake, user.id(), Channel::Email).await;

        assert!(is_not_found(&result));
    }
}
