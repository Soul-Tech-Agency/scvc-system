use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry, UserPurged};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, require_system, user_json};
use crate::application::repositories::traits::user_repository::{Purge, UserRepository};
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::contact::Contact;

pub struct ConfirmUserRequest {
    pub user_id: Uuid,
    pub confirmed_at: DateTime<Utc>,
    pub channel: Option<Channel>,
    pub inbox: InboxEntry,
}

pub struct ConfirmUserResponse {
    pub data: Option<User>,
}

pub struct ConfirmUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl ConfirmUserUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmUserRequest,
    ) -> Result<ConfirmUserResponse, UseCaseError> {
        require_system(caller)?;

        let user = self.user_repository.find_by_id(request.user_id).await?;
        let Some(mut user) = user.filter(|user| !user.is_confirmed()) else {
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(ConfirmUserResponse { data: None });
        };

        let others: Vec<User> = self
            .user_repository
            .list_by_document(user.document())
            .await?
            .into_iter()
            .filter(|other| other.id() != user.id())
            .collect();
        let phone = Contact::Phone(user.phone().clone());
        let phone_taken = request.channel == Some(Channel::WhatsApp)
            && self
                .user_repository
                .find_by_contact(&phone)
                .await?
                .is_some_and(|holder| holder.proves(&phone));
        if phone_taken || others.iter().any(User::is_confirmed) {
            let purge = purge(caller, &user);
            self.user_repository
                .purge_unconfirmed(&user, &purge.action, &purge.events)
                .await?;
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(ConfirmUserResponse { data: None });
        }

        let before = user_json(&user);
        user.confirm(request.confirmed_at, request.channel);
        let action = ActionPerformed::new(caller, "party.user.confirm", "user", user.id())
            .before(before)
            .after(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let purges: Vec<Purge> = others.iter().map(|other| purge(caller, other)).collect();

        let confirmed = self
            .user_repository
            .confirm(&user, &action, &request.inbox, &purges)
            .await?;

        Ok(ConfirmUserResponse {
            data: confirmed.then_some(user),
        })
    }
}

fn purge(caller: &Caller, user: &User) -> Purge {
    Purge {
        user_id: user.id(),
        action: ActionPerformed::new(caller, "party.user.purge", "user", user.id())
            .before(user_json(user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]),
        events: vec![EventEnvelope::new(
            caller,
            &UserPurged { user_id: user.id() },
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, confirmed_user, decode, unconfirmed_user, unconfirmed_user_without_email, user_caller,
    };

    fn request(user_id: Uuid) -> ConfirmUserRequest {
        ConfirmUserRequest {
            user_id,
            confirmed_at: Utc::now(),
            channel: Some(Channel::WhatsApp),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.UserConfirmed",
            },
        }
    }

    fn pending() -> User {
        unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725")
    }

    #[tokio::test]
    async fn sets_confirmed_at_and_records_the_inbox_entry() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = request(user.id());
        let (at, inbox) = (request.confirmed_at, request.inbox);

        let confirmed = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(confirmed.confirmed_at(), Some(at));
        assert_eq!(
            repository.stored(user.id()).unwrap().confirmed_at(),
            Some(at)
        );
        assert_eq!(repository.inbox(), [inbox]);
        assert_eq!(repository.actions()[0].action, "party.user.confirm");
        assert_eq!(repository.actions()[0].subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn the_same_event_twice_confirms_once() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let usecase = ConfirmUserUseCase::new(repository.clone());
        let first = request(user.id());
        let again = ConfirmUserRequest {
            user_id: first.user_id,
            confirmed_at: first.confirmed_at + chrono::Duration::minutes(1),
            channel: first.channel,
            inbox: first.inbox,
        };

        usecase.handle(&Caller::system(None), first).await.unwrap();
        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_already_confirmed_user_only_records_the_inbox_entry() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = request(user.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.actions().is_empty());
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn an_unknown_user_only_records_the_inbox_entry() {
        let repository = Arc::new(FakeUserRepository::default());
        let request = request(Uuid::now_v7());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn a_whatsapp_sign_up_whose_phone_was_confirmed_by_another_account_is_purged() {
        let user = unconfirmed_user_without_email("José", "+5514999999999", "11144477735");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone(), ana()]));
        let request = request(user.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.stored(user.id()), None);
        assert_eq!(repository.inbox(), [inbox]);
        assert_eq!(
            decode::<UserPurged>(&repository.events()[0]).user_id,
            user.id()
        );
    }

    #[tokio::test]
    async fn an_email_sign_up_is_confirmed_even_when_another_account_has_its_phone() {
        let user = unconfirmed_user("José", "jose@example.com", "+5514999999999", "11144477735");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone(), ana()]));
        let request = ConfirmUserRequest {
            channel: Some(Channel::Email),
            ..request(user.id())
        };

        let confirmed = ConfirmUserUseCase::new(repository)
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(confirmed.phone(), user.phone());
        assert!(confirmed.phone_proven_at().is_none());
    }

    #[tokio::test]
    async fn only_system_can_confirm() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            ConfirmUserUseCase::new(repository.clone())
                .handle(&user_caller(user.id()), request(user.id()))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(!repository.stored(user.id()).unwrap().is_confirmed());
    }

    #[tokio::test]
    async fn a_removed_user_only_records_the_inbox_entry() {
        let mut gone = pending();
        gone.remove();
        let repository = Arc::new(FakeUserRepository::with(vec![gone.clone()]));
        let request = request(gone.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(!repository.stored(gone.id()).unwrap().is_confirmed());
        assert_eq!(repository.inbox(), [inbox]);
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn another_event_for_a_confirmed_user_changes_nothing() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let usecase = ConfirmUserUseCase::new(repository.clone());
        let first = request(user.id());
        let first_at = first.confirmed_at;
        usecase.handle(&Caller::system(None), first).await.unwrap();

        let response = usecase
            .handle(&Caller::system(None), request(user.id()))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(
            repository.stored(user.id()).unwrap().confirmed_at(),
            Some(first_at)
        );
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(repository.inbox().len(), 2);
    }

    #[tokio::test]
    async fn audits_the_confirmation_as_the_system_with_the_user_as_subject() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        ConfirmUserUseCase::new(repository.clone())
            .handle(
                &Caller::system(Some(uuid::Uuid::now_v7())),
                request(user.id()),
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::System);
        assert!(action.before.as_ref().unwrap()["confirmed_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["confirmed_at"].is_null());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn an_anonymous_caller_cannot_confirm() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            ConfirmUserUseCase::new(repository.clone())
                .handle(
                    &crate::application::usecases::fixtures::anonymous(),
                    request(user.id())
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.inbox().is_empty());
    }

    fn jose(phone: &str) -> User {
        unconfirmed_user_without_email("José", phone, "52998224725")
    }

    #[tokio::test]
    async fn ac9a_confirming_purges_the_other_pending_users_of_the_document() {
        let (wrong, user) = (jose("+5514999999998"), jose("+5514999999999"));
        let repository = Arc::new(FakeUserRepository::with(vec![wrong.clone(), user.clone()]));

        let confirmed = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(user.id()))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(confirmed.id(), user.id());
        assert!(repository.stored(user.id()).unwrap().is_confirmed());
        assert!(repository.stored(wrong.id()).is_none());
        let actions = repository.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "party.user.confirm");
        assert_eq!(actions[1].action, "party.user.purge");
        assert_eq!(actions[1].entity_id, wrong.id());
        assert_eq!(actions[1].actor, shared_kernel::CallerKind::System);
        assert_eq!(actions[1].subject_ids, [wrong.id()]);
        assert_eq!(
            actions[1].before.as_ref().unwrap()["phone"],
            "+5514999999998"
        );
        assert_eq!(actions[1].after, None);
        assert_eq!(
            actions[1].personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert_eq!(
            repository
                .events()
                .iter()
                .map(decode::<UserPurged>)
                .collect::<Vec<_>>(),
            [UserPurged {
                user_id: wrong.id()
            }]
        );
    }

    #[tokio::test]
    async fn ac9b_a_late_confirmation_of_a_purged_claim_only_records_the_inbox_entry() {
        let (pedro, jose) = (jose("+5514988888888"), jose("+5514999999999"));
        let repository = Arc::new(FakeUserRepository::with(vec![pedro.clone(), jose.clone()]));
        let usecase = ConfirmUserUseCase::new(repository.clone());
        usecase
            .handle(&Caller::system(None), request(jose.id()))
            .await
            .unwrap();

        let response = usecase
            .handle(&Caller::system(None), request(pedro.id()))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.stored(pedro.id()).is_none());
        assert!(repository.stored(jose.id()).unwrap().is_confirmed());
        assert_eq!(repository.inbox().len(), 2);
    }

    #[tokio::test]
    async fn ac9b_a_user_whose_document_another_confirmed_first_is_purged() {
        let pedro = confirmed_user(
            "Pedro",
            "pedro@example.com",
            "+5514988888888",
            "52998224725",
        );
        let late = jose("+5514999999999");
        let repository = Arc::new(FakeUserRepository::with(vec![pedro.clone(), late.clone()]));
        let request = request(late.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.stored(late.id()).is_none());
        assert_eq!(repository.stored(pedro.id()), Some(pedro));
        assert_eq!(repository.inbox(), [inbox]);
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.user.purge");
        assert_eq!(actions[0].subject_ids, [late.id()]);
        assert_eq!(
            decode::<UserPurged>(&repository.events()[0]),
            UserPurged { user_id: late.id() }
        );
    }

    #[tokio::test]
    async fn ac15_a_sign_up_confirmed_by_an_email_code_has_its_email_proven() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = ConfirmUserRequest {
            channel: Some(Channel::Email),
            ..request(user.id())
        };
        let at = request.confirmed_at;

        ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(
            repository.stored(user.id()).unwrap().email_proven_at(),
            Some(at)
        );
        assert!(!repository.actions()[0].after.as_ref().unwrap()["email_proven_at"].is_null());
    }

    #[tokio::test]
    async fn ac11_a_sign_up_confirmed_by_whatsapp_keeps_its_email_unproven() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(user.id()))
            .await
            .unwrap();

        let stored = repository.stored(user.id()).unwrap();
        assert!(stored.is_confirmed());
        assert_eq!(stored.email().unwrap().as_str(), "ana@example.com");
        assert_eq!(stored.email_proven_at(), None);
    }

    #[tokio::test]
    async fn an_event_without_the_channel_leaves_the_email_unproven() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = ConfirmUserRequest {
            channel: None,
            ..request(user.id())
        };

        ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(
            repository.stored(user.id()).unwrap().email_proven_at(),
            None
        );
    }

    #[tokio::test]
    async fn ac22_a_sign_up_confirmed_by_a_whatsapp_code_has_its_phone_proven() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = request(user.id());
        let at = request.confirmed_at;

        ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(
            repository.stored(user.id()).unwrap().phone_proven_at(),
            Some(at)
        );
        assert!(!repository.actions()[0].after.as_ref().unwrap()["phone_proven_at"].is_null());
    }

    #[tokio::test]
    async fn ac18_a_sign_up_confirmed_by_an_email_code_keeps_its_phone_unproven() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = ConfirmUserRequest {
            channel: Some(Channel::Email),
            ..request(user.id())
        };

        ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let stored = repository.stored(user.id()).unwrap();
        assert!(stored.is_confirmed());
        assert_eq!(stored.phone().as_str(), user.phone().as_str());
        assert_eq!(stored.phone_proven_at(), None);
    }
}
