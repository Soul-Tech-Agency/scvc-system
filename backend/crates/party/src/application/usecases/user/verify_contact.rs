use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::UserRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::User;

pub(crate) struct VerifyContactRequest {
    pub(crate) user_id: Uuid,
    pub(crate) channel: Channel,
    pub(crate) destination: String,
    pub(crate) at: DateTime<Utc>,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct VerifyContactResponse {
    pub(crate) data: Option<User>,
}

pub(crate) struct VerifyContactUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl VerifyContactUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: VerifyContactRequest,
    ) -> Result<VerifyContactResponse, UseCaseError> {
        require_system(caller)?;

        let Some(mut user) = self.user_repository.find_by_id(request.user_id).await? else {
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(VerifyContactResponse { data: None });
        };
        if !user.verify_contact(request.channel, &request.destination, request.at) {
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(VerifyContactResponse { data: None });
        }

        let action = ActionPerformed::new(caller, "party.user.verify_contact", "user", user.id())
            .after(json!({
                "channel": request.channel.as_str(),
                "verified_at": request.at,
            }))
            .subject_ids([user.id()]);
        self.user_repository
            .verify_contact(&user, request.channel, &request.inbox, &action)
            .await?;

        Ok(VerifyContactResponse { data: Some(user) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::user::tests::user;

    fn request(user_id: Uuid, channel: Channel, destination: &str) -> VerifyContactRequest {
        VerifyContactRequest {
            user_id,
            channel,
            destination: destination.into(),
            at: Utc::now(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.ContactVerified",
            },
        }
    }

    #[tokio::test]
    async fn marks_the_current_email_verified() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = VerifyContactUseCase::new(fake.clone());
        let request = request(user.id(), Channel::Email, "ana@example.com");
        let at = request.at;

        usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let stored = fake.user(user.id()).unwrap();
        assert_eq!(stored.email_verified_at(), Some(at));
        assert_eq!(stored.phone_verified_at(), None);
        let actions = fake.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.user.verify_contact");
        assert_eq!(actions[0].subject_ids, vec![user.id()]);
        let after = actions[0].after.as_ref().unwrap();
        assert_eq!(after["channel"], json!("email"));
        assert!(!after.to_string().contains("ana@example.com"));
    }

    #[tokio::test]
    async fn marks_the_current_phone_verified() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = VerifyContactUseCase::new(fake.clone());

        usecase
            .handle(
                &Caller::system(None),
                request(user.id(), Channel::WhatsApp, "+5514999999999"),
            )
            .await
            .unwrap();

        let stored = fake.user(user.id()).unwrap();
        assert!(stored.phone_verified_at().is_some());
        assert_eq!(stored.email_verified_at(), None);
    }

    #[tokio::test]
    async fn a_destination_no_longer_the_users_records_only_the_inbox() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = VerifyContactUseCase::new(fake.clone());

        let response = usecase
            .handle(
                &Caller::system(None),
                request(user.id(), Channel::Email, "old@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(fake.user(user.id()).unwrap().email_verified_at(), None);
        assert!(fake.actions().is_empty());
        assert_eq!(fake.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn an_unknown_user_records_only_the_inbox() {
        let fake = FakeParty::new();
        let usecase = VerifyContactUseCase::new(fake.clone());

        let response = usecase
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "ana@example.com"),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(fake.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_verifies_a_contact() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = VerifyContactUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &user_caller(user.id()),
                request(user.id(), Channel::Email, "ana@example.com"),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
