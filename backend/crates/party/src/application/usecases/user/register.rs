use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged, UserRegistered};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::{PERSONAL_FIELDS, user_json};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::user::User;

const MAX_REPLACEMENTS_PER_HOUR: usize = 3;

pub struct RegisterUserRequest {
    pub name: String,
    pub email: Option<String>,
    pub phone: String,
    pub document: String,
    pub confirmation_channel: Channel,
}

pub struct RegisterUserResponse {
    pub data: User,
}

pub struct RegisterUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl RegisterUserUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterUserRequest,
    ) -> Result<RegisterUserResponse, UseCaseError> {
        let email = request.email.as_deref().map(Email::new).transpose()?;
        if email.is_none() && request.confirmation_channel == Channel::Email {
            return Err(DomainError::Invalid {
                field: "email",
                message: "Informe o e-mail para receber o código por e-mail.".to_string(),
            }
            .into());
        }
        let phone = Phone::new(&request.phone)?;
        let document = Document::new(&request.document)?;
        let mut user = User::new(&request.name, email, phone, document)?;

        let replaced = self
            .user_repository
            .find_by_document(user.document())
            .await?
            .filter(|stored| !stored.is_confirmed());
        if let Some(replaced) = &replaced {
            user.replace(replaced);
            if user.replacements().len() > MAX_REPLACEMENTS_PER_HOUR {
                return Err(UseCaseError::RateLimited {
                    code: "too_many_sign_ups",
                    message: "Muitos cadastros com este CPF ou CNPJ. Tente de novo em uma hora."
                        .to_string(),
                });
            }
        }
        let taken = self
            .user_repository
            .find_taken(
                user.email(),
                user.phone(),
                user.document(),
                replaced.as_ref().map(User::id),
            )
            .await?;
        if taken.email {
            return Err(conflict(
                "email_in_use",
                "Este e-mail já está em uso por outra conta.",
            ));
        }
        if taken.phone {
            return Err(conflict(
                "phone_in_use",
                "Este telefone já está em uso por outra conta.",
            ));
        }
        if taken.document {
            return Err(conflict(
                "document_in_use",
                "Este CPF ou CNPJ já está em uso por outra conta.",
            ));
        }

        let action = ActionPerformed::new(caller, "party.user.register", "user", user.id())
            .after(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let event = EventEnvelope::new(
            caller,
            &UserRegistered {
                user_id: user.id(),
                email: user.email().map(|email| email.as_str().to_string()),
                phone: user.phone().as_str().to_string(),
                confirmation_channel: request.confirmation_channel,
            },
        );

        match replaced {
            None => {
                self.user_repository
                    .register(&user, &action, &[event])
                    .await?;
            }
            Some(replaced) => {
                let purge = ActionPerformed::new(caller, "party.user.purge", "user", replaced.id())
                    .before(user_json(&replaced))
                    .personal_fields(PERSONAL_FIELDS)
                    .subject_ids([replaced.id()]);
                let purged = EventEnvelope::new(
                    caller,
                    &UserPurged {
                        user_id: replaced.id(),
                    },
                );
                self.user_repository
                    .replace_unconfirmed(&replaced, &purge, &[purged], &user, &action, &[event])
                    .await?;
            }
        }

        Ok(RegisterUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, decode, unconfirmed_user, unconfirmed_user_without_email,
    };

    fn request() -> RegisterUserRequest {
        RegisterUserRequest {
            name: " Ana Souza ".to_string(),
            email: Some(" Ana@Example.com".to_string()),
            phone: "(14) 99999-9999".to_string(),
            document: "529.982.247-25".to_string(),
            confirmation_channel: Channel::WhatsApp,
        }
    }

    fn usecase(repository: &Arc<FakeUserRepository>) -> RegisterUserUseCase {
        RegisterUserUseCase::new(repository.clone())
    }

    fn assert_conflict(result: Result<RegisterUserResponse, UseCaseError>, expected: &str) {
        match result {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, expected),
            other => panic!("expected conflict {expected}, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn registers_an_unconfirmed_user_with_normalized_contacts() {
        let repository = Arc::new(FakeUserRepository::default());

        let user = usecase(&repository)
            .handle(&anonymous(), request())
            .await
            .unwrap()
            .data;

        assert_eq!(user.name(), "Ana Souza");
        assert_eq!(user.email().unwrap().as_str(), "ana@example.com");
        assert_eq!(user.phone().as_str(), "+5514999999999");
        assert_eq!(user.document().as_str(), "52998224725");
        assert!(!user.is_confirmed());
        assert_eq!(repository.stored(user.id()), Some(user));
    }

    #[tokio::test]
    async fn publishes_user_registered_with_the_confirmation_channel() {
        let repository = Arc::new(FakeUserRepository::default());

        let user = usecase(&repository)
            .handle(&anonymous(), request())
            .await
            .unwrap()
            .data;

        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<UserRegistered>(&events[0]),
            UserRegistered {
                user_id: user.id(),
                email: Some("ana@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::WhatsApp,
            }
        );
    }

    #[tokio::test]
    async fn audits_the_registration_with_its_personal_fields() {
        let repository = Arc::new(FakeUserRepository::default());

        let user = usecase(&repository)
            .handle(&anonymous(), request())
            .await
            .unwrap()
            .data;

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.user.register");
        assert_eq!(actions[0].entity_id, user.id());
        assert_eq!(actions[0].before, None);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["email"],
            "ana@example.com"
        );
        assert_eq!(
            actions[0].personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert_eq!(actions[0].subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn rejects_an_email_in_use() {
        let existing = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![existing]));
        let mut request = request();
        request.phone = "+5514911111111".to_string();
        request.document = "11144477735".to_string();

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request).await,
            "email_in_use",
        );
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_phone_in_use() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));
        let mut request = request();
        request.email = Some("other@example.com".to_string());
        request.document = "11144477735".to_string();

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request).await,
            "phone_in_use",
        );
    }

    #[tokio::test]
    async fn rejects_a_document_in_use() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));
        let mut request = request();
        request.email = Some("other@example.com".to_string());
        request.phone = "+5514911111111".to_string();

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request).await,
            "document_in_use",
        );
    }

    #[tokio::test]
    async fn the_contacts_of_a_removed_user_are_free() {
        let mut removed = ana();
        removed.remove();
        let repository = Arc::new(FakeUserRepository::with(vec![removed]));

        assert!(
            usecase(&repository)
                .handle(&anonymous(), request())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_email() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.email = Some("ana".to_string());

        assert!(matches!(
            usecase(&repository).handle(&anonymous(), request).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "email",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_invalid_document() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.document = "52998224724".to_string();

        assert!(matches!(
            usecase(&repository).handle(&anonymous(), request).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "document",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_an_invalid_phone() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.phone = "123".to_string();

        assert!(matches!(
            usecase(&repository).handle(&anonymous(), request).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "phone",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.name = "   ".to_string();

        assert!(matches!(
            usecase(&repository).handle(&anonymous(), request).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn reports_the_email_first_when_every_field_is_taken() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));
        let request = RegisterUserRequest {
            name: "Outra Ana".to_string(),
            email: Some("ana@example.com".to_string()),
            phone: "+5514999999999".to_string(),
            document: "52998224725".to_string(),
            confirmation_channel: Channel::Email,
        };

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request).await,
            "email_in_use",
        );
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn an_unconfirmed_user_with_another_document_still_holds_the_contacts() {
        let pending = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "11144477735");
        let repository = Arc::new(FakeUserRepository::with(vec![pending.clone()]));

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request()).await,
            "email_in_use",
        );
        assert_eq!(repository.stored(pending.id()), Some(pending));
    }

    fn without_email(phone: &str) -> RegisterUserRequest {
        RegisterUserRequest {
            name: "José".to_string(),
            email: None,
            phone: phone.to_string(),
            document: "529.982.247-25".to_string(),
            confirmation_channel: Channel::WhatsApp,
        }
    }

    #[tokio::test]
    async fn ac1_registers_a_user_without_email_whose_code_goes_by_whatsapp() {
        let repository = Arc::new(FakeUserRepository::default());

        let user = usecase(&repository)
            .handle(&anonymous(), without_email("(14) 99999-9999"))
            .await
            .unwrap()
            .data;

        assert_eq!(user.email(), None);
        assert_eq!(user.phone().as_str(), "+5514999999999");
        assert!(!user.is_confirmed());
        assert_eq!(repository.stored(user.id()), Some(user.clone()));
        assert_eq!(
            decode::<UserRegistered>(&repository.events()[0]),
            UserRegistered {
                user_id: user.id(),
                email: None,
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::WhatsApp,
            }
        );
        assert!(repository.actions()[0].after.as_ref().unwrap()["email"].is_null());
    }

    #[tokio::test]
    async fn ac2_a_sign_up_without_email_asking_for_the_code_by_email_is_invalid_on_email() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = without_email("(14) 99999-9999");
        request.confirmation_channel = Channel::Email;

        let result = usecase(&repository).handle(&anonymous(), request).await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "email");
                assert_eq!(
                    message,
                    "Informe o e-mail para receber o código por e-mail."
                );
            }
            other => panic!("expected invalid email, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
        assert!(
            repository
                .find_by_document(&Document::new("52998224725").unwrap())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn ac3_two_sign_ups_without_email_are_both_created() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut second = without_email("(14) 98888-8888");
        second.document = "11144477735".to_string();

        let first = usecase(&repository)
            .handle(&anonymous(), without_email("(14) 99999-9999"))
            .await
            .unwrap()
            .data;
        let second = usecase(&repository)
            .handle(&anonymous(), second)
            .await
            .unwrap()
            .data;

        assert!(repository.stored(first.id()).is_some());
        assert!(repository.stored(second.id()).is_some());
        assert_eq!(repository.events().len(), 2);
    }

    #[tokio::test]
    async fn ac3_a_sign_up_without_email_next_to_users_with_one_is_created() {
        let repository = Arc::new(FakeUserRepository::with(vec![bruno()]));

        assert!(
            usecase(&repository)
                .handle(&anonymous(), without_email("(14) 99999-9999"))
                .await
                .is_ok()
        );
    }

    fn wrong_phone() -> User {
        unconfirmed_user_without_email("José", "(14) 99999-9998", "52998224725")
    }

    #[tokio::test]
    async fn ac9a_a_new_sign_up_replaces_the_unconfirmed_user_with_the_same_document() {
        let wrong = wrong_phone();
        let repository = Arc::new(FakeUserRepository::with(vec![wrong.clone()]));

        let user = usecase(&repository)
            .handle(&anonymous(), without_email("(14) 99999-9999"))
            .await
            .unwrap()
            .data;

        assert_ne!(user.id(), wrong.id());
        assert!(repository.stored(wrong.id()).is_none());
        assert_eq!(repository.stored(user.id()), Some(user.clone()));
        assert_eq!(user.phone().as_str(), "+5514999999999");
        let events = repository.events();
        assert_eq!(events.len(), 2);
        assert_eq!(
            decode::<UserPurged>(&events[0]),
            UserPurged {
                user_id: wrong.id()
            }
        );
        let registered = decode::<UserRegistered>(&events[1]);
        assert_eq!(registered.user_id, user.id());
        assert_eq!(registered.phone, "+5514999999999");
        assert_eq!(registered.confirmation_channel, Channel::WhatsApp);
    }

    #[tokio::test]
    async fn ac9a_the_replacement_audits_the_purge_then_the_registration() {
        let wrong = wrong_phone();
        let repository = Arc::new(FakeUserRepository::with(vec![wrong.clone()]));

        let user = usecase(&repository)
            .handle(&anonymous(), without_email("(14) 99999-9999"))
            .await
            .unwrap()
            .data;

        let actions = repository.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "party.user.purge");
        assert_eq!(actions[0].entity_id, wrong.id());
        assert_eq!(actions[0].actor, shared_kernel::CallerKind::Anonymous);
        assert_eq!(actions[0].subject_ids, [wrong.id()]);
        assert_eq!(actions[0].after, None);
        assert_eq!(
            actions[0].before.as_ref().unwrap()["phone"],
            "+5514999999998"
        );
        assert_eq!(
            actions[0].personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert_eq!(actions[1].action, "party.user.register");
        assert_eq!(actions[1].entity_id, user.id());
    }

    #[tokio::test]
    async fn ac9a_the_replaced_user_contacts_do_not_count_against_the_new_sign_up() {
        let pending = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = Arc::new(FakeUserRepository::with(vec![pending.clone()]));

        let user = usecase(&repository)
            .handle(&anonymous(), request())
            .await
            .unwrap()
            .data;

        assert!(repository.stored(pending.id()).is_none());
        assert_eq!(user.email().unwrap().as_str(), "ana@example.com");
    }

    #[tokio::test]
    async fn ac9a_a_confirmed_document_is_still_document_in_use() {
        let mut confirmed = wrong_phone();
        confirmed.confirm(chrono::Utc::now());
        let repository = Arc::new(FakeUserRepository::with(vec![confirmed.clone()]));

        assert_conflict(
            usecase(&repository)
                .handle(&anonymous(), without_email("(14) 99999-9999"))
                .await,
            "document_in_use",
        );
        assert_eq!(repository.stored(confirmed.id()), Some(confirmed));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn ac9a_a_phone_of_another_account_is_still_phone_in_use() {
        let wrong = wrong_phone();
        let other = bruno();
        let repository = Arc::new(FakeUserRepository::with(vec![wrong.clone(), other]));

        assert_conflict(
            usecase(&repository)
                .handle(&anonymous(), without_email("(14) 98888-8888"))
                .await,
            "phone_in_use",
        );
        assert_eq!(repository.stored(wrong.id()), Some(wrong));
        assert!(repository.events().is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn ac9a_an_email_of_another_account_is_still_email_in_use() {
        let wrong = wrong_phone();
        let repository = Arc::new(FakeUserRepository::with(vec![wrong.clone(), bruno()]));
        let mut request = without_email("(14) 99999-9999");
        request.email = Some("bruno@example.com".to_string());

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request).await,
            "email_in_use",
        );
        assert_eq!(repository.stored(wrong.id()), Some(wrong));
    }

    #[tokio::test]
    async fn the_confirmation_channel_travels_in_the_event() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.confirmation_channel = Channel::Email;

        usecase(&repository)
            .handle(&anonymous(), request)
            .await
            .unwrap();

        assert_eq!(
            decode::<UserRegistered>(&repository.events()[0]).confirmation_channel,
            Channel::Email
        );
    }

    #[tokio::test]
    async fn the_audit_record_is_anonymous_and_outside_any_company() {
        let repository = Arc::new(FakeUserRepository::default());

        usecase(&repository)
            .handle(&anonymous(), request())
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::Anonymous);
        assert_eq!(action.company_id, None);
        assert_eq!(action.entity, "user");
    }

    #[tokio::test]
    async fn a_cnpj_user_is_accepted() {
        let repository = Arc::new(FakeUserRepository::default());
        let mut request = request();
        request.document = "11.222.333/0001-81".to_string();

        let user = usecase(&repository)
            .handle(&anonymous(), request)
            .await
            .unwrap()
            .data;

        assert_eq!(user.document().as_str(), "11222333000181");
    }

    #[tokio::test]
    async fn ac9a_refuses_the_fourth_replacement_of_a_document_within_an_hour() {
        let repository = Arc::new(FakeUserRepository::with(vec![wrong_phone()]));
        for _ in 0..3 {
            usecase(&repository)
                .handle(&anonymous(), without_email("(14) 99999-9999"))
                .await
                .unwrap();
        }
        let events = repository.events().len();

        match usecase(&repository)
            .handle(&anonymous(), without_email("(14) 99999-9999"))
            .await
        {
            Err(UseCaseError::RateLimited { code, .. }) => assert_eq!(code, "too_many_sign_ups"),
            other => panic!("expected too_many_sign_ups, got {:?}", other.err()),
        }
        assert_eq!(repository.events().len(), events);
    }
}
