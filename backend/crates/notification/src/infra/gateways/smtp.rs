use std::error::Error;
use std::fmt;

use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use shared_kernel::UseCaseError;

use super::{TIMEOUT, gateway_error};
use crate::application::gateways::message_gateway::{Message, MessageGateway};

const SERVICE: &str = "smtp";
const IMPLICIT_TLS_PORT: u16 = 465;

pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

impl fmt::Debug for SmtpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

pub struct SmtpGateway {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpGateway {
    pub fn new(config: SmtpConfig) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let from: Mailbox = config.from.parse()?;
        let builder = if config.port == IMPLICIT_TLS_PORT {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)?
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)?
        };
        let transport = builder
            .port(config.port)
            .credentials(Credentials::new(config.username, config.password))
            .timeout(Some(TIMEOUT))
            .build();
        Ok(Self { transport, from })
    }

    fn email(&self, message: &Message) -> Result<lettre::Message, Box<dyn Error + Send + Sync>> {
        let to: Mailbox = message.destination.parse()?;
        Ok(lettre::Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(message.subject.clone().unwrap_or_default())
            .header(ContentType::TEXT_PLAIN)
            .body(message.body.clone())?)
    }
}

#[async_trait]
impl MessageGateway for SmtpGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        let email = self
            .email(message)
            .map_err(|error| gateway_error(SERVICE, error))?;
        self.transport
            .send(email)
            .await
            .map_err(|error| gateway_error(SERVICE, error))?;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::enterprise::value_objects::Template;

    fn config(port: u16) -> SmtpConfig {
        SmtpConfig {
            host: "smtp.example.com".into(),
            port,
            username: "mailer".into(),
            password: "s3cret-password".into(),
            from: "Armazém <no-reply@example.com>".into(),
        }
    }

    fn message(destination: &str) -> Message {
        Message {
            channel: Channel::Email,
            destination: destination.into(),
            template: Template::LoginCode,
            subject: Some("Seu código de acesso: 123456".into()),
            body: "Use o código 123456 para entrar no Armazém.".into(),
        }
    }

    #[test]
    fn new_accepts_implicit_tls_and_starttls_ports() {
        assert!(SmtpGateway::new(config(465)).is_ok());
        assert!(SmtpGateway::new(config(587)).is_ok());
    }

    #[test]
    fn new_rejects_an_invalid_sender() {
        let mut config = config(587);
        config.from = "not an address".into();

        assert!(SmtpGateway::new(config).is_err());
    }

    #[test]
    fn builds_a_plain_text_utf8_email() {
        let gateway = SmtpGateway::new(config(587)).unwrap();

        let email = gateway.email(&message("ana@example.com")).unwrap();
        let raw = String::from_utf8(email.formatted()).unwrap();

        assert!(raw.contains("To: ana@example.com"));
        assert!(raw.contains("Content-Type: text/plain; charset=utf-8"));
    }

    #[tokio::test]
    async fn an_invalid_destination_is_a_gateway_error() {
        let gateway = SmtpGateway::new(config(587)).unwrap();

        let result = gateway.send(&message("not an address")).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "smtp",
                ..
            })
        ));
    }

    #[test]
    fn config_debug_hides_the_credentials() {
        let output = format!("{:?}", config(587));

        assert!(!output.contains("s3cret-password"));
        assert!(!output.contains("mailer"));
    }
}

#[cfg(test)]
mod qa_tests {
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::enterprise::value_objects::Template;
    use crate::infra::gateways::error_chain;

    fn gateway() -> SmtpGateway {
        SmtpGateway::new(SmtpConfig {
            host: "smtp.example.com".into(),
            port: 587,
            username: "mailer".into(),
            password: "s3cret-password".into(),
            from: "Armazém <no-reply@example.com>".into(),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn an_invalid_destination_error_never_carries_the_destination_or_the_code() {
        let message = Message {
            channel: Channel::Email,
            destination: "ana-at-example.com 999".into(),
            template: Template::LoginCode,
            subject: Some("Seu código de acesso: 654321".into()),
            body: "Use o código 654321.".into(),
        };

        let error = gateway().send(&message).await.unwrap_err();

        let chain = error_chain(&error);
        assert_eq!(error.to_string(), "smtp failed");
        assert!(!chain.contains("ana-at-example.com"));
        assert!(!chain.contains("654321"));
        assert!(!chain.contains("s3cret-password"));
    }

    #[test]
    fn an_email_without_subject_still_builds() {
        let message = Message {
            channel: Channel::Email,
            destination: "ana@example.com".into(),
            template: Template::MemberAdded,
            subject: None,
            body: "Você foi adicionado à empresa Armazém São José.".into(),
        };

        let raw = String::from_utf8(gateway().email(&message).unwrap().formatted()).unwrap();

        assert!(raw.contains("To: ana@example.com"));
    }
}
