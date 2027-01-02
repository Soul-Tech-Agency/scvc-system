use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{
    CONTACT_CHANGE_PERSONAL_FIELDS, PERSONAL_FIELDS, contact_change_json, require_system, user_json,
};
use crate::application::repositories::traits::contact_change_repository::ContactChangeRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::contact::Contact;

pub struct ApplyContactChangeRequest {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub inbox: InboxEntry,
}

pub struct ApplyContactChangeResponse {
    pub data: Option<User>,
}

pub struct ApplyContactChangeUseCase {
    user_repository: Arc<dyn UserRepository>,
    contact_change_repository: Arc<dyn ContactChangeRepository>,
}

impl ApplyContactChangeUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        contact_change_repository: Arc<dyn ContactChangeRepository>,
    ) -> Self {
        Self {
            user_repository,
            contact_change_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ApplyContactChangeRequest,
    ) -> Result<ApplyContactChangeResponse, UseCaseError> {
        require_system(caller)?;

        let change = self
            .contact_change_repository
            .find(request.user_id, request.channel)
            .await?
            .filter(|change| change.destination() == request.destination);
        let user = match &change {
            Some(_) => self.user_repository.find_by_id(request.user_id).await?,
            None => None,
        };
        let (Some(change), Some(mut user)) = (change, user) else {
            self.contact_change_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(ApplyContactChangeResponse { data: None });
        };

        let taken = self
            .user_repository
            .find_by_contact(change.contact())
            .await?
            .is_some_and(|holder| {
                holder.id() != user.id()
                    && (matches!(change.contact(), Contact::Email(_))
                        || holder.proves(change.contact()))
            });
        if taken {
            let action = ActionPerformed::new(
                caller,
                "party.contact_change.remove",
                "contact_change",
                change.id(),
            )
            .before(contact_change_json(&change))
            .personal_fields(CONTACT_CHANGE_PERSONAL_FIELDS)
            .subject_ids([user.id()]);
            self.contact_change_repository
                .remove(&change, &action, &request.inbox)
                .await?;
            return Ok(ApplyContactChangeResponse { data: None });
        }

        let before = user_json(&user);
        user.change_contact(change.contact());
        let action = ActionPerformed::new(caller, "party.user.change_contact", "user", user.id())
            .before(before)
            .after(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let applied = self
            .contact_change_repository
            .apply(&change, &action, &request.inbox)
            .await?;

        Ok(ApplyContactChangeResponse {
            data: applied.then_some(user),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::contact_change_repository::FakeContactChangeRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, bruno, jose, user_caller};
    use crate::enterprise::entities::contact_change::ContactChange;

    struct Setup {
        users: Arc<FakeUserRepository>,
        changes: Arc<FakeContactChangeRepository>,
        usecase: ApplyContactChangeUseCase,
    }

    fn setup(users: Vec<User>, changes: Vec<ContactChange>) -> Setup {
        let users = Arc::new(FakeUserRepository::with(users));
        let changes = Arc::new(FakeContactChangeRepository::with(users.clone(), changes));
        Setup {
            usecase: ApplyContactChangeUseCase::new(users.clone(), changes.clone()),
            users,
            changes,
        }
    }

    fn pending(user: &User, contact: &str) -> ContactChange {
        ContactChange::new(user.id(), Contact::parse(contact).unwrap()).unwrap()
    }

    fn confirmed(change: &ContactChange) -> ApplyContactChangeRequest {
        ApplyContactChangeRequest {
            user_id: change.user_id(),
            channel: change.channel(),
            destination: change.destination().to_string(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.ContactChangeConfirmed",
            },
        }
    }

    #[tokio::test]
    async fn sets_the_new_email_and_deletes_the_pending_change() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);
        let request = confirmed(&change);
        let inbox = request.inbox;

        let applied = setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(applied.email().unwrap().as_str(), "nova@example.com");
        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.email().unwrap().as_str(), "nova@example.com");
        assert_eq!(stored.phone(), user.phone());
        assert!(setup.changes.all().is_empty());
        assert_eq!(setup.changes.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn ac5_sets_the_first_email_of_a_user_without_one() {
        let user = jose();
        let change = pending(&user, "jose@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        let applied = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(applied.email().unwrap().as_str(), "jose@example.com");
        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.email().unwrap().as_str(), "jose@example.com");
        assert_eq!(stored.phone(), user.phone());
        assert!(setup.changes.all().is_empty());
        let action = setup.changes.actions().pop().unwrap();
        assert_eq!(action.action, "party.user.change_contact");
        assert!(action.before.as_ref().unwrap()["email"].is_null());
        assert_eq!(action.after.as_ref().unwrap()["email"], "jose@example.com");
    }

    #[tokio::test]
    async fn ac14_applying_the_current_unproven_email_proves_it() {
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "José",
            "jose@exemplo.com",
            "+5514999999999",
            "52998224725",
        );
        user.confirm(
            chrono::Utc::now(),
            Some(shared_kernel::value_objects::Channel::WhatsApp),
        );
        let change = pending(&user, "jose@exemplo.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        let applied = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap()
            .data
            .unwrap();

        assert!(applied.email_proven_at().is_some());
        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.email(), user.email());
        assert!(stored.email_proven_at().is_some());
        assert!(setup.changes.all().is_empty());
        let action = setup.changes.actions().pop().unwrap();
        assert!(action.before.as_ref().unwrap()["email_proven_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["email_proven_at"].is_null());
    }

    #[tokio::test]
    async fn ac21_applying_the_current_unproven_phone_proves_it() {
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "Maria",
            "maria@exemplo.com",
            "+5514988887777",
            "52998224725",
        );
        user.confirm(
            chrono::Utc::now(),
            Some(shared_kernel::value_objects::Channel::Email),
        );
        let change = pending(&user, "(14) 98888-7777");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        let applied = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap()
            .data
            .unwrap();

        assert!(applied.phone_proven_at().is_some());
        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.phone(), user.phone());
        assert!(stored.phone_proven_at().is_some());
        assert_eq!(stored.email_proven_at(), user.email_proven_at());
        let action = setup.changes.actions().pop().unwrap();
        assert!(action.before.as_ref().unwrap()["phone_proven_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["phone_proven_at"].is_null());
    }

    #[tokio::test]
    async fn sets_the_new_phone_and_keeps_the_email() {
        let user = ana();
        let change = pending(&user, "(14) 97777-6666");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap();

        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.phone().as_str(), "+5514977776666");
        assert_eq!(stored.email(), user.email());
        assert_eq!(stored.email_proven_at(), user.email_proven_at());
    }

    #[tokio::test]
    async fn audits_the_user_before_and_after_with_its_personal_fields() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        setup
            .usecase
            .handle(&Caller::system(Some(Uuid::now_v7())), confirmed(&change))
            .await
            .unwrap();

        let actions = setup.changes.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "party.user.change_contact");
        assert_eq!(action.entity, "user");
        assert_eq!(action.entity_id, user.id());
        assert_eq!(action.before.as_ref().unwrap()["email"], "ana@example.com");
        assert_eq!(action.after.as_ref().unwrap()["email"], "nova@example.com");
        assert_eq!(
            action.personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert_eq!(action.subject_ids, [user.id()]);
        assert_eq!(action.actor, shared_kernel::CallerKind::System);
        assert!(setup.changes.events().is_empty());
    }

    #[tokio::test]
    async fn without_a_pending_change_it_only_records_the_inbox_entry() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![]);
        let request = confirmed(&change);
        let inbox = request.inbox;

        let response = setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(setup.users.stored(user.id()), Some(user));
        assert_eq!(setup.changes.inbox(), [inbox]);
        assert!(setup.changes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_change_replaced_by_a_newer_request_only_records_the_inbox_entry() {
        let user = ana();
        let older = pending(&user, "primeira@example.com");
        let newer = pending(&user, "segunda@example.com");
        let setup = setup(vec![user.clone()], vec![newer.clone()]);

        let response = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&older))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(setup.users.stored(user.id()), Some(user));
        assert_eq!(setup.changes.all(), [newer]);
        assert_eq!(setup.changes.inbox().len(), 1);
        assert!(setup.changes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_confirmation_of_the_other_channel_does_not_touch_the_pending_change() {
        let user = ana();
        let email_change = pending(&user, "nova@example.com");
        let phone_change = pending(&user, "(14) 97777-6666");
        let setup = setup(vec![user.clone()], vec![email_change.clone()]);

        setup
            .usecase
            .handle(&Caller::system(None), confirmed(&phone_change))
            .await
            .unwrap();

        assert_eq!(setup.changes.all(), [email_change]);
        assert_eq!(setup.users.stored(user.id()), Some(user));
    }

    #[tokio::test]
    async fn a_removed_user_only_records_the_inbox_entry() {
        let mut gone = ana();
        let change = pending(&gone, "nova@example.com");
        gone.remove();
        let setup = setup(vec![gone.clone()], vec![change.clone()]);

        let response = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(
            setup
                .users
                .stored(gone.id())
                .unwrap()
                .email()
                .unwrap()
                .as_str(),
            "ana@example.com"
        );
        assert_eq!(setup.changes.inbox().len(), 1);
        assert!(setup.changes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_phone_goes_to_who_confirms_it_first_and_the_other_account_keeps_its_own() {
        let (user, mut typed) = (
            ana(),
            crate::application::usecases::fixtures::unconfirmed_user(
                "Bia",
                "bia@example.com",
                "+5514955555555",
                "11144477735",
            ),
        );
        typed.confirm(chrono::Utc::now(), Some(Channel::Email));
        let (first, second) = (
            pending(&user, "+5514955555555"),
            pending(&typed, "+5514955555555"),
        );
        let setup = setup(
            vec![typed.clone(), user.clone()],
            vec![first.clone(), second.clone()],
        );

        for change in [&first, &second] {
            setup
                .usecase
                .handle(&Caller::system(None), confirmed(change))
                .await
                .unwrap();
        }

        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.phone().as_str(), "+5514955555555");
        assert_eq!(setup.users.stored(typed.id()), Some(typed));
        assert!(setup.changes.all().is_empty());
        assert_eq!(
            setup.changes.actions()[1].action,
            "party.contact_change.remove"
        );
    }

    #[tokio::test]
    async fn a_contact_taken_after_the_request_drops_the_change_and_keeps_the_old_one() {
        let (user, other) = (ana(), bruno());
        let change = pending(&user, "bruno@example.com");
        let setup = setup(vec![user.clone(), other], vec![change.clone()]);
        let request = confirmed(&change);
        let inbox = request.inbox;

        let response = setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(setup.users.stored(user.id()), Some(user.clone()));
        assert!(setup.changes.all().is_empty());
        assert_eq!(setup.changes.inbox(), [inbox]);
        let actions = setup.changes.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.contact_change.remove");
        assert_eq!(actions[0].entity_id, change.id());
        assert_eq!(
            actions[0].before.as_ref().unwrap()["destination"],
            "bruno@example.com"
        );
        assert!(actions[0].after.is_none());
        assert_eq!(actions[0].personal_fields, ["/destination"]);
        assert_eq!(actions[0].subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn the_same_event_twice_applies_once() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);
        let first = confirmed(&change);
        let again = ApplyContactChangeRequest {
            user_id: first.user_id,
            channel: first.channel,
            destination: first.destination.clone(),
            inbox: first.inbox,
        };

        setup
            .usecase
            .handle(&Caller::system(None), first)
            .await
            .unwrap();
        let response = setup
            .usecase
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(setup.changes.actions().len(), 1);
        assert_eq!(setup.changes.inbox().len(), 1);
    }

    #[tokio::test]
    async fn an_integration_key_does_not_apply_a_change() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);
        let key = Caller::new(None, shared_kernel::CallerKind::Integration(Uuid::now_v7()));

        assert!(matches!(
            setup.usecase.handle(&key, confirmed(&change)).await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert_eq!(setup.users.stored(user.id()), Some(user));
        assert_eq!(setup.changes.all(), [change]);
    }

    #[tokio::test]
    async fn a_phone_confirmed_while_an_email_is_also_pending_changes_only_the_phone() {
        let user = ana();
        let email_change = pending(&user, "nova@example.com");
        let phone_change = pending(&user, "(14) 97777-6666");
        let setup = setup(
            vec![user.clone()],
            vec![email_change.clone(), phone_change.clone()],
        );

        setup
            .usecase
            .handle(&Caller::system(None), confirmed(&phone_change))
            .await
            .unwrap();

        let stored = setup.users.stored(user.id()).unwrap();
        assert_eq!(stored.phone().as_str(), "+5514977776666");
        assert_eq!(stored.email(), user.email());
        assert_eq!(setup.changes.all(), [email_change]);
    }

    #[tokio::test]
    async fn the_contact_of_a_removed_user_is_free_to_take() {
        let (user, mut gone) = (ana(), bruno());
        let change = pending(&user, "bruno@example.com");
        gone.remove();
        let setup = setup(vec![user.clone(), gone], vec![change.clone()]);

        let applied = setup
            .usecase
            .handle(&Caller::system(None), confirmed(&change))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(applied.email().unwrap().as_str(), "bruno@example.com");
        assert!(setup.changes.all().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_applies_a_change() {
        let user = ana();
        let change = pending(&user, "nova@example.com");
        let setup = setup(vec![user.clone()], vec![change.clone()]);

        for caller in [user_caller(user.id()), anonymous()] {
            assert!(matches!(
                setup.usecase.handle(&caller, confirmed(&change)).await,
                Err(UseCaseError::Forbidden("system"))
            ));
        }
        assert_eq!(setup.changes.all(), [change]);
        assert!(setup.changes.inbox().is_empty());
    }
}
