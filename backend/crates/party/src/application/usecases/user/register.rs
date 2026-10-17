use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserRegistered};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, user_json};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::user::User;

pub struct RegisterUserRequest {
    pub name: String,
    pub email: String,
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
        let email = Email::new(&request.email)?;
        let phone = Phone::new(&request.phone)?;
        let document = Document::new(&request.document)?;
        let user = User::new(&request.name, email, phone, document)?;

        let taken = self
            .user_repository
            .find_taken(user.email(), user.phone(), user.document())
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
                email: Some(user.email().as_str().to_string()),
                phone: user.phone().as_str().to_string(),
                confirmation_channel: request.confirmation_channel,
            },
        );
        self.user_repository
            .register(&user, &action, &[event])
            .await?;

        Ok(RegisterUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, decode};

    fn request() -> RegisterUserRequest {
        RegisterUserRequest {
            name: " Ana Souza ".to_string(),
            email: " Ana@Example.com".to_string(),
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
        assert_eq!(user.email().as_str(), "ana@example.com");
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
        request.email = "other@example.com".to_string();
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
        request.email = "other@example.com".to_string();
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
        request.email = "ana".to_string();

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
            email: "ana@example.com".to_string(),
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
    async fn an_unconfirmed_user_already_holds_the_contacts() {
        let pending = crate::application::usecases::fixtures::unconfirmed_user(
            "Ana",
            "ana@example.com",
            "+5514999999999",
            "52998224725",
        );
        let repository = Arc::new(FakeUserRepository::with(vec![pending]));

        assert_conflict(
            usecase(&repository).handle(&anonymous(), request()).await,
            "email_in_use",
        );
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
}
