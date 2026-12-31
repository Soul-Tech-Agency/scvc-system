use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use shared_kernel::value_objects::Channel;
use shared_kernel::{DomainError, UseCaseError};

use super::{TIMEOUT, failed};
use crate::application::gateways::message_gateway::{Message, MessageGateway, SendFailure};

const SERVICE: &str = "smtp";
const IMPLICIT_TLS_PORT: u16 = 465;

#[derive(Clone)]
pub struct SmtpSettings {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

impl fmt::Debug for SmtpSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SmtpSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Security {
    ImplicitTls,
    StartTls,
}

impl Security {
    fn of_port(port: u16) -> Self {
        if port == IMPLICIT_TLS_PORT {
            Security::ImplicitTls
        } else {
            Security::StartTls
        }
    }
}

pub struct SmtpGateway {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    timeout: Duration,
}

impl SmtpGateway {
    pub fn new(settings: SmtpSettings) -> Result<Self, UseCaseError> {
        let security = Security::of_port(settings.port);
        Self::build(settings, security, TIMEOUT)
    }

    fn build(
        settings: SmtpSettings,
        security: Security,
        timeout: Duration,
    ) -> Result<Self, UseCaseError> {
        let from: Mailbox = settings
            .from
            .trim()
            .parse()
            .map_err(|_| DomainError::Invalid {
                field: "smtp_from",
                message: "Remetente de e-mail inválido.".to_string(),
            })?;
        let builder = match security {
            Security::ImplicitTls => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host),
            Security::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)
            }
        }
        .map_err(|error| failed(SERVICE, describe(&error)))?;
        let transport = builder
            .port(settings.port)
            .credentials(Credentials::new(settings.username, settings.password))
            .timeout(Some(timeout))
            .build();

        Ok(Self {
            transport,
            from,
            timeout,
        })
    }

    fn email(&self, message: &Message) -> Result<lettre::Message, UseCaseError> {
        let to: Mailbox = message
            .destination
            .parse()
            .map_err(|_| failed(SERVICE, "the recipient is not an e-mail address"))?;

        lettre::Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(message.subject.clone().unwrap_or_default())
            .header(ContentType::TEXT_PLAIN)
            .body(message.body.clone())
            .map_err(|_| failed(SERVICE, "could not build the e-mail"))
    }
}

fn describe(error: &lettre::transport::smtp::Error) -> String {
    let kinds: Vec<&str> = [
        (error.is_timeout(), "timeout"),
        (error.is_tls(), "tls"),
        (error.is_transient(), "transient"),
        (error.is_permanent(), "permanent"),
    ]
    .into_iter()
    .filter_map(|(matches, kind)| matches.then_some(kind))
    .collect();
    let kinds = if kinds.is_empty() {
        "other".to_string()
    } else {
        kinds.join(", ")
    };
    let status = error
        .status()
        .map(|code| format!(", status {code}"))
        .unwrap_or_default();

    format!("SMTP error: {kinds}{status}")
}

/// 550, 551, and 553 say that the mailbox doesn't exist or can't receive.
fn send_failure(error: &lettre::transport::smtp::Error) -> Option<SendFailure> {
    if error.is_timeout() {
        return Some(SendFailure::TimedOut);
    }
    let status = error.status()?.to_string();
    matches!(status.as_str(), "550" | "551" | "553").then_some(SendFailure::Refused)
}

#[async_trait]
impl MessageGateway for SmtpGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        if message.channel != Channel::Email {
            return Err(failed(SERVICE, "the SMTP gateway only sends e-mail"));
        }
        let email = self.email(message)?;

        match tokio::time::timeout(self.timeout, self.transport.send(email)).await {
            Ok(Ok(_)) => Ok(None),
            Ok(Err(error)) => {
                tracing::warn!(
                    service = SERVICE,
                    timeout = error.is_timeout(),
                    tls = error.is_tls(),
                    transient = error.is_transient(),
                    permanent = error.is_permanent(),
                    status = ?error.status().map(|code| code.to_string()),
                    "e-mail not sent"
                );
                Err(match send_failure(&error) {
                    Some(failure) => failed(SERVICE, failure),
                    None => failed(SERVICE, describe(&error)),
                })
            }
            Err(_) => {
                tracing::warn!(service = SERVICE, timeout = true, "e-mail not sent");
                Err(failed(SERVICE, SendFailure::TimedOut))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    use super::*;
    use crate::enterprise::value_objects::delivery::template::Template;

    fn settings(port: u16) -> SmtpSettings {
        SmtpSettings {
            host: "127.0.0.1".to_string(),
            port,
            username: "sender".to_string(),
            password: "secret-password".to_string(),
            from: "Safra <nao-responda@example.com>".to_string(),
        }
    }

    fn message() -> Message {
        Message {
            channel: Channel::Email,
            destination: "ana@example.com".to_string(),
            template: Template::MemberAdded,
            subject: Some("Você foi adicionado à companhia Cerealista Boa Safra".to_string()),
            body: "Você foi adicionado à companhia Cerealista Boa Safra no Safra.".to_string(),
        }
    }

    #[test]
    fn port_465_uses_implicit_tls_and_any_other_port_starttls() {
        assert_eq!(Security::of_port(465), Security::ImplicitTls);
        for port in [25, 587, 2525] {
            assert_eq!(Security::of_port(port), Security::StartTls);
        }
    }

    #[test]
    fn builds_a_plain_text_utf8_email_from_the_sender_to_the_destination() {
        let gateway = SmtpGateway::new(settings(587)).unwrap();

        let formatted = String::from_utf8(gateway.email(&message()).unwrap().formatted()).unwrap();

        assert!(formatted.contains("From: Safra <nao-responda@example.com>"));
        assert!(formatted.contains("To: ana@example.com"));
        assert!(formatted.contains("Content-Type: text/plain; charset=utf-8"));
        assert!(formatted.contains("Subject: "));
    }

    #[test]
    fn rejects_a_sender_that_is_not_an_address() {
        assert!(matches!(
            SmtpGateway::new(SmtpSettings {
                from: "nobody".to_string(),
                ..settings(587)
            }),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "smtp_from",
                ..
            }))
        ));
    }

    #[test]
    fn debug_output_hides_the_credentials() {
        let debug = format!("{:?}", settings(587));

        assert!(!debug.contains("secret-password"));
        assert!(!debug.contains("sender"));
    }

    #[tokio::test]
    async fn only_sends_email() {
        let gateway = SmtpGateway::new(settings(587)).unwrap();

        let result = gateway
            .send(&Message {
                channel: Channel::WhatsApp,
                ..message()
            })
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "smtp",
                ..
            })
        ));
    }

    async fn fake_server(
        greet: bool,
        advertise: &'static str,
    ) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let received = Arc::new(Mutex::new(Vec::new()));
        let lines = received.clone();
        tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let (reader, mut writer) = stream.into_split();
            if !greet {
                tokio::time::sleep(Duration::from_secs(5)).await;
                return;
            }
            let _ = writer.write_all(b"220 fake ESMTP\r\n").await;
            let mut reader = BufReader::new(reader);
            let mut line = String::new();
            while let Ok(read) = reader.read_line(&mut line).await {
                if read == 0 {
                    break;
                }
                lines.lock().unwrap().push(line.trim_end().to_string());
                let reply = if line.starts_with("EHLO") {
                    format!("250-fake\r\n{advertise}250 8BITMIME\r\n")
                } else if line.starts_with("QUIT") {
                    "221 bye\r\n".to_string()
                } else {
                    "250 ok\r\n".to_string()
                };
                if writer.write_all(reply.as_bytes()).await.is_err() {
                    break;
                }
                line.clear();
            }
        });
        (address, received)
    }

    fn received_commands(received: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        received.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn never_sends_through_a_server_that_does_not_offer_starttls() {
        let (address, received) = fake_server(true, "250-AUTH PLAIN LOGIN\r\n").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_secs(5),
        )
        .unwrap();

        let result = gateway.send(&message()).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "smtp",
                ..
            })
        ));
        let commands = received_commands(&received);
        assert!(commands.iter().any(|command| command.starts_with("EHLO")));
        assert!(
            commands
                .iter()
                .all(|command| !command.starts_with("AUTH") && !command.starts_with("MAIL"))
        );
    }

    #[tokio::test]
    async fn implicit_tls_never_talks_in_plain_text() {
        let (address, received) = fake_server(true, "").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::ImplicitTls,
            Duration::from_secs(5),
        )
        .unwrap();

        let result = gateway.send(&message()).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(
            received_commands(&received)
                .iter()
                .all(|command| !command.starts_with("EHLO") && !command.starts_with("MAIL"))
        );
    }

    #[tokio::test]
    async fn gives_up_when_the_server_does_not_answer_in_time() {
        let (address, _) = fake_server(false, "").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_millis(200),
        )
        .unwrap();

        let started = std::time::Instant::now();
        let error = gateway.send(&message()).await.unwrap_err();

        assert_eq!(SendFailure::of(&error), Some(SendFailure::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn a_server_that_refuses_the_connection_is_a_gateway_error() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };
        let gateway =
            SmtpGateway::build(settings(port), Security::StartTls, Duration::from_secs(2)).unwrap();

        assert!(matches!(
            gateway.send(&message()).await,
            Err(UseCaseError::Gateway {
                service: "smtp",
                ..
            })
        ));
    }

    #[test]
    fn gives_up_after_ten_seconds_by_default() {
        assert_eq!(TIMEOUT, Duration::from_secs(10));
        assert_eq!(SmtpGateway::new(settings(587)).unwrap().timeout, TIMEOUT);
    }

    fn whole_chain(error: &UseCaseError) -> String {
        let mut text = format!("{error} {error:?}");
        let mut source = std::error::Error::source(error);
        while let Some(cause) = source {
            text.push_str(&format!(" {cause} {cause:?}"));
            source = cause.source();
        }
        text
    }

    #[test]
    fn a_subject_with_line_breaks_cannot_add_a_header() {
        let gateway = SmtpGateway::new(settings(587)).unwrap();

        let formatted = String::from_utf8(
            gateway
                .email(&Message {
                    subject: Some("Olá\r\nBcc: spy@example.com".to_string()),
                    ..message()
                })
                .unwrap()
                .formatted(),
        )
        .unwrap();

        let headers = formatted.split("\r\n\r\n").next().unwrap();
        assert!(!headers.lines().any(|line| line.starts_with("Bcc")));
        assert_eq!(
            headers
                .lines()
                .filter(|line| line.starts_with("To:"))
                .count(),
            1
        );
    }

    #[test]
    fn a_destination_that_is_not_an_address_is_a_gateway_error_that_does_not_echo_it() {
        let gateway = SmtpGateway::new(settings(587)).unwrap();

        let error = gateway
            .email(&Message {
                destination: "not-an-address-9988".to_string(),
                ..message()
            })
            .unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "smtp",
                ..
            }
        ));
        assert!(!whole_chain(&error).contains("not-an-address-9988"));
    }

    #[tokio::test]
    async fn a_refused_connection_never_shows_the_destination_or_the_password() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };
        let gateway =
            SmtpGateway::build(settings(port), Security::StartTls, Duration::from_secs(2)).unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(!chain.contains("ana@example.com"));
        assert!(!chain.contains("secret-password"));
        assert!(!chain.contains("sender"));
    }

    #[tokio::test]
    async fn a_timeout_never_shows_the_destination_or_the_password() {
        let (address, _) = fake_server(false, "").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_millis(200),
        )
        .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(!chain.contains("ana@example.com"));
        assert!(!chain.contains("secret-password"));
    }

    async fn rejecting_server(reply: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let (reader, mut writer) = stream.into_split();
            let _ = writer.write_all(b"220 fake ESMTP\r\n").await;
            let mut reader = BufReader::new(reader);
            let mut line = String::new();
            while let Ok(read) = reader.read_line(&mut line).await {
                if read == 0 || writer.write_all(reply.as_bytes()).await.is_err() {
                    break;
                }
                line.clear();
            }
        });
        address
    }

    #[tokio::test]
    async fn a_server_reply_that_echoes_the_recipient_stays_out_of_the_error() {
        let address =
            rejecting_server("554 5.7.1 <ana@example.com>: Recipient address rejected\r\n").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_secs(5),
        )
        .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(!chain.contains("ana@example.com"));
        assert!(!chain.contains("Recipient address rejected"));
        assert!(chain.contains("SMTP error: permanent, status 554"));
    }

    #[tokio::test]
    async fn only_an_address_that_cannot_receive_is_refused_for_good() {
        for (reply, failure) in [
            (
                "550 5.1.1 <ana@example.com>: unknown\r\n",
                Some(SendFailure::Refused),
            ),
            (
                "551 5.1.6 <ana@example.com>: moved\r\n",
                Some(SendFailure::Refused),
            ),
            (
                "553 5.1.3 <ana@example.com>: invalid\r\n",
                Some(SendFailure::Refused),
            ),
            ("554 5.7.1 <ana@example.com>: rejected\r\n", None),
            ("451 4.3.0 <ana@example.com>: later\r\n", None),
        ] {
            let address = rejecting_server(reply).await;
            let gateway = SmtpGateway::build(
                settings(address.port()),
                Security::StartTls,
                Duration::from_secs(5),
            )
            .unwrap();

            let error = gateway.send(&message()).await.unwrap_err();

            assert_eq!(SendFailure::of(&error), failure, "{reply}");
            assert!(!whole_chain(&error).contains("ana@example.com"));
        }
    }

    #[tokio::test]
    async fn a_temporary_refusal_is_reported_as_transient_with_its_status_only() {
        let address = rejecting_server("451 4.3.0 <ana@example.com>: try again later\r\n").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_secs(5),
        )
        .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(chain.contains("SMTP error: transient, status 451"));
        assert!(!chain.contains("ana@example.com"));
        assert!(!chain.contains("try again later"));
    }

    #[tokio::test]
    async fn a_destination_that_is_not_an_email_address_never_appears_in_the_error() {
        let gateway = SmtpGateway::new(settings(587)).unwrap();
        let wrong = Message {
            destination: "+5514999999999".to_string(),
            ..message()
        };

        let error = gateway.send(&wrong).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(chain.contains("the recipient is not an e-mail address"));
        assert!(!chain.contains("5514999999999"));
    }

    #[tokio::test]
    async fn a_server_without_starttls_gets_neither_the_message_nor_the_credentials() {
        let (address, received) = fake_server(true, "250-AUTH PLAIN LOGIN\r\n").await;
        let gateway = SmtpGateway::build(
            settings(address.port()),
            Security::StartTls,
            Duration::from_secs(5),
        )
        .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let wire = received_commands(&received).join("\n");
        assert!(!wire.contains("ana@example.com"));
        assert!(!wire.contains("Cerealista"));
        assert!(!wire.contains("AUTH"));
        assert!(!whole_chain(&error).contains("secret-password"));
    }
}
