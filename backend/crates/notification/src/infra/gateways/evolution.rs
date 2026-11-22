use std::error::Error;
use std::fmt;

use async_trait::async_trait;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use url::Host;

use super::{TIMEOUT, gateway_error};
use crate::application::gateways::message_gateway::{Message, MessageGateway};

const SERVICE: &str = "evolution";

pub struct EvolutionConfig {
    pub api_url: String,
    pub instance: String,
    pub instance_token: String,
}

impl fmt::Debug for EvolutionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = Url::parse(&self.api_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string));
        f.debug_struct("EvolutionConfig")
            .field("api_host", &host)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

pub struct EvolutionGateway {
    client: Client,
    url: Url,
    instance_token: String,
}

#[derive(Serialize)]
struct SendText<'a> {
    number: String,
    text: &'a str,
}

#[derive(Deserialize)]
struct SendTextResponse {
    key: Option<SendTextKey>,
}

#[derive(Deserialize)]
struct SendTextKey {
    id: Option<String>,
}

impl EvolutionGateway {
    pub fn new(config: EvolutionConfig) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let url =
            Url::parse(&config.api_url).map_err(|_| "EVOLUTION_API_URL is not a valid URL")?;
        let allowed = match url.scheme() {
            "https" => true,
            "http" => is_internal_host(&url),
            _ => false,
        };
        if !allowed {
            return Err(
                "EVOLUTION_API_URL must use https, or http only for an internal network host"
                    .into(),
            );
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err("EVOLUTION_API_URL must not carry a user or password".into());
        }
        Self::with_url(url, config.instance, config.instance_token)
    }

    fn with_url(
        mut url: Url,
        instance: String,
        instance_token: String,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        url.path_segments_mut()
            .map_err(|_| "EVOLUTION_API_URL cannot be a base URL")?
            .pop_if_empty()
            .extend(["message", "sendText", instance.as_str()]);
        let client = Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            url,
            instance_token,
        })
    }
}

fn is_internal_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => !name.contains('.'),
        Some(Host::Ipv4(address)) => address.is_loopback() || address.is_private(),
        Some(Host::Ipv6(_)) | None => false,
    }
}

#[async_trait]
impl MessageGateway for EvolutionGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        let body = SendText {
            number: message
                .destination
                .chars()
                .filter(char::is_ascii_digit)
                .collect(),
            text: &message.body,
        };
        let response = self
            .client
            .post(self.url.clone())
            .header("apikey", &self.instance_token)
            .json(&body)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| gateway_error(SERVICE, error.without_url()))?;
        if !response.status().is_success() {
            return Err(gateway_error(
                SERVICE,
                format!("unexpected status {}", response.status().as_u16()),
            ));
        }
        let id = response
            .json::<SendTextResponse>()
            .await
            .ok()
            .and_then(|r| r.key)
            .and_then(|k| k.id);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;
    use crate::enterprise::value_objects::Template;

    fn local(url: &str) -> EvolutionGateway {
        EvolutionGateway::with_url(
            Url::parse(url).unwrap(),
            "armazem".into(),
            "instance-token-123".into(),
        )
        .unwrap()
    }

    fn config(api_url: String) -> EvolutionConfig {
        EvolutionConfig {
            api_url,
            instance: "armazem".into(),
            instance_token: "instance-token-123".into(),
        }
    }

    fn message() -> Message {
        Message {
            channel: Channel::WhatsApp,
            destination: "+5514999999999".into(),
            template: Template::LoginCode,
            subject: None,
            body: "123456 é o seu código de acesso ao Armazém.".into(),
        }
    }

    async fn server(status: &'static str, body: &'static str) -> (String, JoinHandle<String>) {
        responder(status, String::new(), body).await
    }

    async fn responder(
        status: &'static str,
        headers: String,
        body: &'static str,
    ) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\n{headers}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        (format!("http://{address}"), handle)
    }

    #[tokio::test]
    async fn posts_the_text_to_the_instance_and_returns_the_key_id() {
        let (url, handle) = server("201 Created", r#"{"key":{"id":"BAE5F0"}}"#).await;
        let gateway = local(&format!("{url}/"));

        let id = gateway.send(&message()).await.unwrap();

        let request = handle.await.unwrap();
        assert_eq!(id.as_deref(), Some("BAE5F0"));
        assert!(request.starts_with("POST /message/sendText/armazem HTTP/1.1"));
        assert!(request.contains("apikey: instance-token-123"));
        let body: serde_json::Value =
            serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "number": "5514999999999",
                "text": "123456 é o seu código de acesso ao Armazém."
            })
        );
    }

    #[tokio::test]
    async fn a_redirect_is_a_failed_send_and_is_never_followed() {
        let elsewhere = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let location = format!(
            "location: http://{}/message/sendText/armazem\r\n",
            elsewhere.local_addr().unwrap()
        );
        let (url, handle) = responder("302 Found", location, "").await;
        let gateway = local(&url);

        let result = gateway.send(&message()).await;

        handle.await.unwrap();
        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "evolution",
                ..
            })
        ));
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(200), elsewhere.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_response_without_a_key_has_no_provider_id() {
        let (url, handle) = server("200 OK", r#"{"status":"PENDING"}"#).await;
        let gateway = local(&url);

        let id = gateway.send(&message()).await.unwrap();

        handle.await.unwrap();
        assert_eq!(id, None);
    }

    #[tokio::test]
    async fn an_error_status_is_a_gateway_error() {
        let (url, handle) = server("401 Unauthorized", r#"{"error":"Unauthorized"}"#).await;
        let gateway = local(&url);

        let result = gateway.send(&message()).await;

        handle.await.unwrap();
        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "evolution",
                ..
            })
        ));
    }

    #[test]
    fn new_accepts_an_https_url() {
        assert!(EvolutionGateway::new(config("https://evolution.example.com/".into())).is_ok());
    }

    #[test]
    fn new_rejects_an_invalid_url() {
        assert!(EvolutionGateway::new(config("not a url".into())).is_err());
    }

    #[test]
    fn new_accepts_http_for_an_internal_network_host() {
        for url in [
            "http://evolution:8080",
            "http://localhost:8080",
            "http://127.0.0.1:8080",
            "http://127.255.0.1",
            "http://10.0.0.5:8080",
            "http://172.16.0.1",
            "http://172.31.255.254",
            "http://192.168.1.20:8080",
        ] {
            assert!(
                EvolutionGateway::new(config(url.into())).is_ok(),
                "{url} should be accepted"
            );
        }
    }

    #[test]
    fn http_judges_the_address_the_url_resolves_to_not_how_it_is_written() {
        for url in [
            "http://0x7f.1:8080",
            "http://2130706433",
            "http://0xA000001",
            "http://EVOLUTION:8080",
            "http://LOCALHOST",
        ] {
            assert!(
                EvolutionGateway::new(config(url.into())).is_ok(),
                "{url} should be accepted"
            );
        }
        for url in [
            "http://134744072",
            "http://0.0.0.0",
            "http://169.254.169.254",
            "http://100.64.0.1",
            "http://[fd00::1]",
            "http://user:pass@evolution:8080",
        ] {
            assert!(
                EvolutionGateway::new(config(url.into())).is_err(),
                "{url} should be rejected"
            );
        }
    }

    #[test]
    fn new_rejects_a_url_that_is_not_https() {
        for url in [
            "http://evolution.example.com",
            "http://evolution.local",
            "http://localhost.",
            "http://172.32.0.1",
            "http://172.15.255.255",
            "http://192.169.0.1",
            "http://11.0.0.1",
            "http://8.8.8.8",
            "http://[::1]:8080",
            "ftp://evolution.example.com",
            "ftp://evolution",
        ] {
            let error = EvolutionGateway::new(config(url.into())).err().unwrap();

            assert_eq!(
                error.to_string(),
                "EVOLUTION_API_URL must use https, or http only for an internal network host",
                "{url} should be rejected"
            );
        }
    }

    #[test]
    fn new_rejects_a_url_with_credentials() {
        for url in [
            "https://admin:secret@evolution.example.com",
            "https://admin@evolution.example.com",
        ] {
            let error = EvolutionGateway::new(config(url.into())).err().unwrap();

            assert_eq!(
                error.to_string(),
                "EVOLUTION_API_URL must not carry a user or password"
            );
        }
    }

    #[test]
    fn config_debug_shows_only_the_host() {
        let output = format!(
            "{:?}",
            config("https://admin:secret@evolution.example.com/api/v2?key=abc".into())
        );

        assert!(output.contains("evolution.example.com"));
        assert!(!output.contains("instance-token-123"));
        assert!(!output.contains("secret"));
        assert!(!output.contains("admin"));
        assert!(!output.contains("/api/v2"));
        assert!(!output.contains("key=abc"));
    }
}

#[cfg(test)]
mod qa_tests {
    use shared_kernel::value_objects::Channel;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;
    use crate::enterprise::value_objects::Template;
    use crate::infra::gateways::error_chain;

    const TOKEN: &str = "instance-token-xyz";

    fn message() -> Message {
        Message {
            channel: Channel::WhatsApp,
            destination: "+55 (14) 99999-9999".into(),
            template: Template::LoginCode,
            subject: None,
            body: "654321 é o seu código.".into(),
        }
    }

    async fn server(status: &'static str) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            let body = r#"{"error":"bad number 5514999999999"}"#;
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        (format!("http://{address}"), handle)
    }

    fn gateway(api_url: String) -> EvolutionGateway {
        EvolutionGateway::with_url(
            Url::parse(&api_url).unwrap(),
            "armazem".into(),
            TOKEN.into(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn keeps_a_path_prefix_and_sends_only_the_phones_digits() {
        let (url, handle) = server("200 OK").await;

        gateway(format!("{url}/evolution"))
            .send(&message())
            .await
            .unwrap();

        let request = handle.await.unwrap();
        assert!(request.starts_with("POST /evolution/message/sendText/armazem HTTP/1.1"));
        assert!(request.contains(r#""number":"5514999999999""#));
    }

    #[tokio::test]
    async fn an_error_never_carries_the_token_the_phone_the_text_or_the_url() {
        let (url, handle) = server("500 Internal Server Error").await;

        let error = gateway(url.clone()).send(&message()).await.unwrap_err();

        handle.await.unwrap();
        let chain = error_chain(&error);
        assert_eq!(error.to_string(), "evolution failed");
        for secret in [TOKEN, "5514999999999", "654321", url.as_str(), "armazem"] {
            assert!(!chain.contains(secret), "{secret} leaked in {chain}");
        }
    }

    #[tokio::test]
    async fn an_unreachable_provider_is_a_gateway_error_without_the_url() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);

        let error = gateway(url.clone()).send(&message()).await.unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "evolution",
                ..
            }
        ));
        assert!(!error_chain(&error).contains(&url));
    }
}
