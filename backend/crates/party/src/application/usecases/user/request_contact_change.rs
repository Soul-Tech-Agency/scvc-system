use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, ContactChangeRequested, EventEnvelope};
use shared_kernel::value_objects::{Email, Phone};
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::{CONTACT_CHANGE_PERSONAL_FIELDS, contact_change_json};
use crate::application::repositories::traits::contact_change_repository::ContactChangeRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::contact_change::ContactChange;
use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewContact {
    Email(String),
    Phone(String),
}

pub struct RequestContactChangeRequest {
    pub contact: NewContact,
}

pub struct RequestContactChangeResponse {
    pub data: ContactChange,
}

pub struct RequestContactChangeUseCase {
    user_repository: Arc<dyn UserRepository>,
    contact_change_repository: Arc<dyn ContactChangeRepository>,
}

impl RequestContactChangeUseCase {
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
        request: RequestContactChangeRequest,
    ) -> Result<RequestContactChangeResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let contact = match &request.contact {
            NewContact::Email(value) => Contact::Email(Email::new(value)?),
            NewContact::Phone(value) => Contact::Phone(Phone::new(value)?),
        };

        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        if user.has_contact(&contact) && user.proves(&contact) {
            return Err(rule("contact_unchanged", "Este já é o seu contato atual.").into());
        }
        if self
            .user_repository
            .find_by_contact(&contact)
            .await?
            .is_some_and(|holder| {
                holder.id() != user.id()
                    && (matches!(contact, Contact::Email(_)) || holder.proves(&contact))
            })
        {
            return Err(rule(
                "contact_in_use",
                "Este e-mail ou telefone já está em uso por outra conta.",
            )
            .into());
        }

        let change = ContactChange::new(user.id(), contact)?;
        let action = ActionPerformed::new(
            caller,
            "party.contact_change.register",
            "contact_change",
            change.id(),
        )
        .after(contact_change_json(&change))
        .personal_fields(CONTACT_CHANGE_PERSONAL_FIELDS)
        .subject_ids([user.id()]);
        let event = EventEnvelope::new(
            caller,
            &ContactChangeRequested {
                user_id: user.id(),
                channel: change.channel(),
                destination: change.destination().to_string(),
            },
        );
        self.contact_change_repository
            .register(&change, &action, &[event])
            .await?;

        Ok(RequestContactChangeResponse { data: change })
    }
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::contact_change_repository::FakeContactChangeRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, decode, jose, unconfirmed_user, user_caller,
    };
    use crate::enterprise::entities::user::User;

    struct Setup {
        users: Arc<FakeUserRepository>,
        changes: Arc<FakeContactChangeRepository>,
        usecase: RequestContactChangeUseCase,
    }

    fn setup(users: Vec<User>) -> Setup {
        let users = Arc::new(FakeUserRepository::with(users));
        let changes = Arc::new(FakeContactChangeRepository::new(users.clone()));
        Setup {
            usecase: RequestContactChangeUseCase::new(users.clone(), changes.clone()),
            users,
            changes,
        }
    }

    fn email(value: &str) -> RequestContactChangeRequest {
        RequestContactChangeRequest {
            contact: NewContact::Email(value.to_string()),
        }
    }

    fn phone(value: &str) -> RequestContactChangeRequest {
        RequestContactChangeRequest {
            contact: NewContact::Phone(value.to_string()),
        }
    }

    fn assert_rule(result: Result<RequestContactChangeResponse, UseCaseError>, expected: &str) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => assert_eq!(code, expected),
            Err(other) => panic!("expected {expected}, got {other:?}"),
            Ok(_) => panic!("expected {expected}, got a change"),
        }
    }

    #[tokio::test]
    async fn keeps_a_new_email_pending_without_changing_the_user() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), email(" Nova@Example.com "))
            .await
            .unwrap()
            .data;

        assert_eq!(change.user_id(), user.id());
        assert_eq!(change.channel(), Channel::Email);
        assert_eq!(change.destination(), "nova@example.com");
        assert_eq!(setup.changes.all(), [change]);
        assert_eq!(setup.users.stored(user.id()), Some(user));
    }

    #[tokio::test]
    async fn publishes_contact_change_requested_with_the_new_email() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        setup
            .usecase
            .handle(&user_caller(user.id()), email("nova@example.com"))
            .await
            .unwrap();

        let events = setup.changes.events();
        assert_eq!(events.len(), 1);
        let event: ContactChangeRequested = decode(&events[0]);
        assert_eq!(event.user_id, user.id());
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "nova@example.com");
    }

    #[tokio::test]
    async fn ac5_a_user_without_email_adds_one_and_the_code_goes_to_it() {
        let user = jose();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), email(" Jose@Example.com "))
            .await
            .unwrap()
            .data;

        assert_eq!(change.channel(), Channel::Email);
        assert_eq!(change.destination(), "jose@example.com");
        assert_eq!(setup.users.stored(user.id()), Some(user.clone()));
        let event: ContactChangeRequested = decode(&setup.changes.events()[0]);
        assert_eq!(event.user_id, user.id());
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "jose@example.com");
    }

    #[tokio::test]
    async fn ac5_an_email_of_another_user_is_contact_in_use_for_a_user_without_one() {
        let (user, other) = (jose(), ana());
        let setup = setup(vec![user.clone(), other]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), email("ana@example.com"))
                .await,
            "contact_in_use",
        );
        assert!(setup.changes.all().is_empty());
    }

    #[tokio::test]
    async fn a_new_phone_goes_by_whatsapp_in_e164() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), phone("(14) 97777-6666"))
            .await
            .unwrap()
            .data;

        assert_eq!(change.channel(), Channel::WhatsApp);
        assert_eq!(change.destination(), "+5514977776666");
        let event: ContactChangeRequested = decode(&setup.changes.events()[0]);
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514977776666");
    }

    #[tokio::test]
    async fn the_current_email_is_contact_unchanged_and_writes_nothing() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), email("ANA@example.com"))
                .await,
            "contact_unchanged",
        );
        assert!(setup.changes.all().is_empty());
        assert!(setup.changes.events().is_empty());
        assert!(setup.changes.actions().is_empty());
    }

    fn unproven() -> User {
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "José",
            "jose@exemplo.com",
            "+5514999999999",
            "52998224725",
        );
        user.confirm(chrono::Utc::now(), Some(Channel::WhatsApp));
        user
    }

    #[tokio::test]
    async fn ac14_the_current_unproven_email_gets_a_code_to_prove_it() {
        let user = unproven();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), email("JOSE@exemplo.com"))
            .await
            .unwrap()
            .data;

        assert_eq!(change.channel(), Channel::Email);
        assert_eq!(change.destination(), "jose@exemplo.com");
        assert_eq!(setup.users.stored(user.id()), Some(user));
        let event: ContactChangeRequested = decode(&setup.changes.events()[0]);
        assert_eq!(event.destination, "jose@exemplo.com");
    }

    fn unproven_phone() -> User {
        let mut user = crate::application::usecases::fixtures::unconfirmed_user(
            "Maria",
            "maria@exemplo.com",
            "+5514988887777",
            "52998224725",
        );
        user.confirm(chrono::Utc::now(), Some(Channel::Email));
        user
    }

    #[tokio::test]
    async fn ac21_the_current_unproven_phone_gets_a_code_to_prove_it() {
        let user = unproven_phone();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), phone("(14) 98888-7777"))
            .await
            .unwrap()
            .data;

        assert_eq!(change.channel(), Channel::WhatsApp);
        assert_eq!(change.destination(), "+5514988887777");
        assert_eq!(setup.users.stored(user.id()), Some(user));
        let event: ContactChangeRequested = decode(&setup.changes.events()[0]);
        assert_eq!(event.destination, "+5514988887777");
    }

    #[tokio::test]
    async fn ac21_the_current_unproven_phone_does_not_block_a_proven_email() {
        let user = unproven_phone();
        let setup = setup(vec![user.clone()]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), email("maria@exemplo.com"))
                .await,
            "contact_unchanged",
        );
    }

    #[tokio::test]
    async fn the_current_phone_is_contact_unchanged() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), phone("(14) 99999-9999"))
                .await,
            "contact_unchanged",
        );
    }

    #[tokio::test]
    async fn the_message_of_contact_unchanged_is_in_portuguese() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        match setup
            .usecase
            .handle(&user_caller(user.id()), email("ana@example.com"))
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { message, .. })) => {
                assert_eq!(message, "Este já é o seu contato atual.")
            }
            _ => panic!("expected contact_unchanged"),
        }
    }

    #[tokio::test]
    async fn the_email_of_another_user_is_contact_in_use_and_sends_nothing() {
        let (user, other) = (ana(), bruno());
        let setup = setup(vec![user.clone(), other]);

        let result = setup
            .usecase
            .handle(&user_caller(user.id()), email("bruno@example.com"))
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "contact_in_use");
                assert_eq!(
                    message,
                    "Este e-mail ou telefone já está em uso por outra conta."
                );
            }
            _ => panic!("expected contact_in_use"),
        }
        assert!(setup.changes.all().is_empty());
        assert!(setup.changes.events().is_empty());
    }

    #[tokio::test]
    async fn the_phone_of_another_user_is_contact_in_use() {
        let (user, other) = (ana(), bruno());
        let setup = setup(vec![user.clone(), other]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), phone("+5514988888888"))
                .await,
            "contact_in_use",
        );
    }

    #[tokio::test]
    async fn a_phone_another_account_never_confirmed_is_free() {
        let user = ana();
        let pending = unconfirmed_user("Bia", "bia@example.com", "+5514955555555", "11144477735");
        let setup = setup(vec![user.clone(), pending]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), phone("+5514955555555"))
            .await
            .unwrap()
            .data;

        assert_eq!(change.destination(), "+5514955555555");
    }

    #[tokio::test]
    async fn the_email_of_an_unconfirmed_user_is_in_use_too() {
        let user = ana();
        let pending = unconfirmed_user("Bia", "bia@example.com", "+5514955555555", "11144477735");
        let setup = setup(vec![user.clone(), pending]);

        assert_rule(
            setup
                .usecase
                .handle(&user_caller(user.id()), email("bia@example.com"))
                .await,
            "contact_in_use",
        );
    }

    #[tokio::test]
    async fn the_contact_of_a_removed_user_is_free() {
        let (user, mut gone) = (ana(), bruno());
        gone.remove();
        let setup = setup(vec![user.clone(), gone]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), email("bruno@example.com"))
            .await
            .unwrap()
            .data;

        assert_eq!(change.destination(), "bruno@example.com");
    }

    #[tokio::test]
    async fn a_new_request_replaces_the_pending_change_of_the_same_channel() {
        let user = ana();
        let setup = setup(vec![user.clone()]);
        let caller = user_caller(user.id());

        setup
            .usecase
            .handle(&caller, email("primeira@example.com"))
            .await
            .unwrap();
        let second = setup
            .usecase
            .handle(&caller, email("segunda@example.com"))
            .await
            .unwrap()
            .data;

        assert_eq!(setup.changes.all(), [second]);
        assert_eq!(setup.changes.events().len(), 2);
    }

    #[tokio::test]
    async fn a_pending_email_and_a_pending_phone_are_kept_side_by_side() {
        let user = ana();
        let setup = setup(vec![user.clone()]);
        let caller = user_caller(user.id());

        setup
            .usecase
            .handle(&caller, email("nova@example.com"))
            .await
            .unwrap();
        setup
            .usecase
            .handle(&caller, phone("(14) 97777-6666"))
            .await
            .unwrap();

        let channels: Vec<Channel> = setup
            .changes
            .all()
            .iter()
            .map(ContactChange::channel)
            .collect();
        assert_eq!(channels, [Channel::Email, Channel::WhatsApp]);
    }

    #[tokio::test]
    async fn a_pending_change_of_another_user_does_not_reserve_the_contact() {
        let (user, other) = (ana(), bruno());
        let setup = setup(vec![user.clone(), other.clone()]);

        setup
            .usecase
            .handle(&user_caller(user.id()), email("nova@example.com"))
            .await
            .unwrap();
        let second = setup
            .usecase
            .handle(&user_caller(other.id()), email("nova@example.com"))
            .await
            .unwrap()
            .data;

        assert_eq!(second.user_id(), other.id());
        assert_eq!(setup.changes.all().len(), 2);
        assert_eq!(setup.changes.events().len(), 2);
    }

    #[tokio::test]
    async fn a_request_rejected_by_a_rule_keeps_the_pending_change_it_would_have_replaced() {
        let (user, other) = (ana(), bruno());
        let setup = setup(vec![user.clone(), other]);
        let caller = user_caller(user.id());
        let pending = setup
            .usecase
            .handle(&caller, email("nova@example.com"))
            .await
            .unwrap()
            .data;

        assert_rule(
            setup
                .usecase
                .handle(&caller, email("bruno@example.com"))
                .await,
            "contact_in_use",
        );
        assert_rule(
            setup
                .usecase
                .handle(&caller, email("ana@example.com"))
                .await,
            "contact_unchanged",
        );

        assert_eq!(setup.changes.all(), [pending]);
        assert_eq!(setup.changes.events().len(), 1);
        assert_eq!(setup.changes.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_invalid_email_is_invalid_on_the_email_field() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&user_caller(user.id()), email("nova@"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "email",
                ..
            }))
        ));
        assert!(setup.changes.all().is_empty());
    }

    #[tokio::test]
    async fn an_invalid_phone_or_a_control_character_is_invalid_on_the_phone_field() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        for value in ["123", "(14) 97777\u{0}-6666", "nova@example.com"] {
            assert!(
                matches!(
                    setup
                        .usecase
                        .handle(&user_caller(user.id()), phone(value))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "phone",
                        ..
                    }))
                ),
                "{value:?}"
            );
        }
    }

    #[tokio::test]
    async fn audits_the_request_with_the_destination_as_personal_data() {
        let user = ana();
        let setup = setup(vec![user.clone()]);

        let change = setup
            .usecase
            .handle(&user_caller(user.id()), email("nova@example.com"))
            .await
            .unwrap()
            .data;

        let actions = setup.changes.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "party.contact_change.register");
        assert_eq!(action.entity, "contact_change");
        assert_eq!(action.entity_id, change.id());
        assert_eq!(action.company_id, None);
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["channel"], "email");
        assert_eq!(after["destination"], "nova@example.com");
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn an_anonymous_caller_is_unauthenticated() {
        let setup = setup(vec![ana()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&anonymous(), email("nova@example.com"))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn an_integration_key_is_not_a_user() {
        let setup = setup(vec![ana()]);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
                    email("nova@example.com")
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(setup.changes.all().is_empty());
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let mut gone = ana();
        gone.remove();
        let setup = setup(vec![gone.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&user_caller(gone.id()), email("nova@example.com"))
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert!(setup.changes.all().is_empty());
    }
}
