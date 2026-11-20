use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, UserRegistered};
use shared_kernel::value_objects::{Channel, Document, DocumentKind, Email, Phone};
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::UserRepository;
use crate::enterprise::entities::User;

const EMAIL_IN_USE: &str =
    "Este e-mail já está cadastrado. Entre com o código que enviaremos para ele.";
const PHONE_IN_USE: &str =
    "Este telefone já está cadastrado. Entre com o código que enviaremos para ele por WhatsApp.";
const DOCUMENT_IN_USE: &str = "já está cadastrado. Se a conta é sua, entre com o e-mail ou telefone dela. Se não reconhece este cadastro, fale com o suporte.";

pub(crate) struct RegisterUserRequest {
    pub(crate) name: String,
    pub(crate) email: String,
    pub(crate) phone: String,
    pub(crate) document: String,
    pub(crate) confirmation_channel: Channel,
}

pub(crate) struct RegisterUserResponse {
    pub(crate) data: User,
}

pub(crate) struct RegisterUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl RegisterUserUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: RegisterUserRequest,
    ) -> Result<RegisterUserResponse, UseCaseError> {
        let email = Email::new(&request.email)?;
        let phone = Phone::new(&request.phone)?;
        let document = Document::new(&request.document)?;
        let user = User::new(&request.name, email, phone, document)?;

        if self.user_repository.exists_email(user.email()).await? {
            return Err(DomainError::rule("email_in_use", EMAIL_IN_USE).into());
        }
        if self.user_repository.exists_phone(user.phone()).await? {
            return Err(DomainError::rule("phone_in_use", PHONE_IN_USE).into());
        }
        if self
            .user_repository
            .exists_document(user.document())
            .await?
        {
            let kind = match user.document().kind() {
                DocumentKind::Cpf => "CPF",
                DocumentKind::Cnpj => "CNPJ",
            };
            return Err(DomainError::rule(
                "document_in_use",
                format!("Este {kind} {DOCUMENT_IN_USE}"),
            )
            .into());
        }

        let action = ActionPerformed::new(caller, "party.user.register", "user", user.id())
            .after(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let event = EventEnvelope::new(
            caller,
            &UserRegistered {
                user_id: user.id(),
                email: user.email().as_str().to_string(),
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
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, rule_code};
    use crate::enterprise::entities::user::tests::user_with;

    fn request() -> RegisterUserRequest {
        RegisterUserRequest {
            name: "Ana".into(),
            email: "Ana@Example.com".into(),
            phone: "(14) 99999-9999".into(),
            document: "529.982.247-25".into(),
            confirmation_channel: Channel::WhatsApp,
        }
    }

    #[tokio::test]
    async fn registers_an_unconfirmed_user() {
        let fake = FakeParty::new();
        let usecase = RegisterUserUseCase::new(fake.clone());

        let user = usecase.handle(&anonymous(), request()).await.unwrap().data;

        assert!(!user.is_confirmed());
        assert_eq!(user.email().as_str(), "ana@example.com");
        assert!(fake.user(user.id()).is_some());
    }

    #[tokio::test]
    async fn publishes_user_registered_with_the_channel() {
        let fake = FakeParty::new();
        let usecase = RegisterUserUseCase::new(fake.clone());

        let user = usecase.handle(&anonymous(), request()).await.unwrap().data;

        let events = fake.events();
        assert_eq!(events.len(), 1);
        let event = events[0].decode::<UserRegistered>().unwrap();
        assert_eq!(event.user_id, user.id());
        assert_eq!(event.email, "ana@example.com");
        assert_eq!(event.phone, "+5514999999999");
        assert_eq!(event.confirmation_channel, Channel::WhatsApp);
    }

    #[tokio::test]
    async fn records_the_action_with_personal_fields() {
        let fake = FakeParty::new();
        let usecase = RegisterUserUseCase::new(fake.clone());

        let user = usecase.handle(&anonymous(), request()).await.unwrap().data;

        let actions = fake.actions();
        assert_eq!(actions[0].action, "party.user.register");
        assert_eq!(actions[0].subject_ids, vec![user.id()]);
        assert!(actions[0].before.is_none());
        assert_eq!(actions[0].personal_fields.len(), 4);
    }

    #[tokio::test]
    async fn rejects_an_email_in_use() {
        let fake = FakeParty::new();
        fake.add_user(user_with(
            "ana@example.com",
            "+5511988887777",
            "11222333000181",
        ));
        let usecase = RegisterUserUseCase::new(fake.clone());

        let result = usecase.handle(&anonymous(), request()).await;

        assert_eq!(rule_code(&result), Some("email_in_use"));
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_phone_in_use() {
        let fake = FakeParty::new();
        fake.add_user(user_with(
            "bia@example.com",
            "+5514999999999",
            "11222333000181",
        ));
        let usecase = RegisterUserUseCase::new(fake.clone());

        let result = usecase.handle(&anonymous(), request()).await;

        assert_eq!(rule_code(&result), Some("phone_in_use"));
    }

    #[tokio::test]
    async fn rejects_a_document_in_use() {
        let fake = FakeParty::new();
        fake.add_user(user_with(
            "bia@example.com",
            "+5511988887777",
            "52998224725",
        ));
        let usecase = RegisterUserUseCase::new(fake.clone());

        let result = usecase.handle(&anonymous(), request()).await;

        assert_eq!(rule_code(&result), Some("document_in_use"));
        let Err(UseCaseError::Domain(error)) = result else {
            panic!("expected a rule error");
        };
        assert_eq!(
            error.to_string(),
            "Este CPF já está cadastrado. Se a conta é sua, entre com o e-mail ou telefone dela. Se não reconhece este cadastro, fale com o suporte."
        );
    }

    #[tokio::test]
    async fn a_cnpj_in_use_is_named_cnpj() {
        let fake = FakeParty::new();
        fake.add_user(user_with(
            "bia@example.com",
            "+5511988887777",
            "11222333000181",
        ));
        let usecase = RegisterUserUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &anonymous(),
                RegisterUserRequest {
                    document: "11.222.333/0001-81".into(),
                    ..request()
                },
            )
            .await;

        let Err(UseCaseError::Domain(error)) = result else {
            panic!("expected a rule error");
        };
        assert!(
            error
                .to_string()
                .starts_with("Este CNPJ já está cadastrado.")
        );
        assert!(!error.to_string().contains("bia@example.com"));
    }

    #[tokio::test]
    async fn a_removed_user_frees_the_email() {
        let fake = FakeParty::new();
        let mut removed = user_with("ana@example.com", "+5514999999999", "52998224725");
        removed.remove(chrono::Utc::now());
        fake.add_user(removed);
        let usecase = RegisterUserUseCase::new(fake.clone());

        assert!(usecase.handle(&anonymous(), request()).await.is_ok());
    }

    #[tokio::test]
    async fn rejects_an_invalid_email() {
        let usecase = RegisterUserUseCase::new(FakeParty::new());

        let result = usecase
            .handle(
                &anonymous(),
                RegisterUserRequest {
                    email: "not-an-email".into(),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "email",
                ..
            }))
        ));
    }
}
