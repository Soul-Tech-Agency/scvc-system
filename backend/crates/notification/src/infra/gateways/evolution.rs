use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::HeaderValue;
use reqwest::{Client, Response, StatusCode, Url, redirect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::value_objects::Channel;
use shared_kernel::{DomainError, UseCaseError};

use super::{TIMEOUT, failed};
use crate::application::gateways::message_gateway::{Message, MessageGateway, SendFailure};

const SERVICE: &str = "evolution";

#[derive(Clone)]
pub struct EvolutionSettings {
    pub api_url: String,
    pub instance: String,
    pub instance_token: String,
}

impl fmt::Debug for EvolutionSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EvolutionSettings")
            .field("api_url", &self.api_url)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize)]
struct SendText<'a> {
    number: &'a str,
    text: &'a str,
}

#[derive(Deserialize)]
struct Sent {
    key: Option<SentKey>,
}

#[derive(Deserialize)]
struct SentKey {
    id: Option<String>,
}

pub struct EvolutionGateway {
    client: Client,
    endpoint: Url,
    token: HeaderValue,
}

impl EvolutionGateway {
    pub fn new(settings: EvolutionSettings) -> Result<Self, UseCaseError> {
        Self::build(settings, TIMEOUT)
    }

    fn build(settings: EvolutionSettings, timeout: Duration) -> Result<Self, UseCaseError> {
        let endpoint = endpoint(&settings.api_url, &settings.instance)?;
        let mut token = HeaderValue::from_str(settings.instance_token.trim())
            .ok()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| invalid("evolution_instance_token", "Token da instância inválido."))?;
        token.set_sensitive(true);
        let client = Client::builder()
            .timeout(timeout)
            .connect_timeout(timeout)
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|error| failed(SERVICE, error))?;

        Ok(Self {
            client,
            endpoint,
            token,
        })
    }
}

fn endpoint(api_url: &str, instance: &str) -> Result<Url, UseCaseError> {
    let rejected = || invalid("evolution_api_url", "Endereço da Evolution API inválido.");
    let instance = instance.trim();
    if instance.is_empty() {
        return Err(invalid(
            "evolution_instance",
            "Instância da Evolution API inválida.",
        ));
    }

    let mut endpoint = Url::parse(api_url.trim()).map_err(|_| rejected())?;
    if !matches!(endpoint.scheme(), "http" | "https")
        || endpoint.host_str().is_none()
        || endpoint.query().is_some()
    {
        return Err(rejected());
    }
    endpoint
        .path_segments_mut()
        .map_err(|_| rejected())?
        .pop_if_empty()
        .extend(["message", "sendText", instance]);
    Ok(endpoint)
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

/// The Evolution API answers 400 to other failures too, such as an instance connecting again: only
/// this answer says that the number isn't on WhatsApp.
async fn not_on_whatsapp(response: Response) -> bool {
    response
        .json::<Value>()
        .await
        .is_ok_and(|body| body["response"]["message"][0]["exists"] == false)
}

#[async_trait]
impl MessageGateway for EvolutionGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        if message.channel != Channel::WhatsApp {
            return Err(failed(SERVICE, "the Evolution gateway only sends WhatsApp"));
        }

        let response = self
            .client
            .post(self.endpoint.clone())
            .header("apikey", self.token.clone())
            .json(&SendText {
                number: message.destination.trim_start_matches('+'),
                text: &message.body,
            })
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(
                    service = SERVICE,
                    timeout = error.is_timeout(),
                    connect = error.is_connect(),
                    "WhatsApp not sent"
                );
                if error.is_timeout() {
                    return failed(SERVICE, SendFailure::TimedOut);
                }
                failed(SERVICE, error.without_url())
            })?;

        let status = response.status();
        if !status.is_success() {
            let refused = status == StatusCode::BAD_REQUEST && not_on_whatsapp(response).await;
            tracing::warn!(
                service = SERVICE,
                status = status.as_u16(),
                refused,
                "WhatsApp not sent"
            );
            if refused {
                return Err(failed(SERVICE, SendFailure::Refused));
            }
            return Err(failed(SERVICE, format!("answered {status}")));
        }

        Ok(response
            .json::<Sent>()
            .await
            .ok()
            .and_then(|sent| sent.key)
            .and_then(|key| key.id)
            .filter(|id| !id.trim().is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode, Uri};
    use axum::response::{IntoResponse, Redirect, Response};
    use axum::routing::{any, post};
    use axum::{Json, Router};
    use serde_json::{Value, json};

    use super::*;
    use crate::enterprise::value_objects::delivery::template::Template;

    #[derive(Debug, Clone)]
    struct Received {
        path: String,
        apikey: Option<String>,
        body: Value,
    }

    type Log = Arc<Mutex<Vec<Received>>>;

    async fn serve(router: Router) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        address
    }

    async fn fake_evolution(answer: fn() -> Response) -> (SocketAddr, Log) {
        let log: Log = Arc::default();
        let router = Router::new()
            .route(
                "/{*path}",
                post(
                    move |State(log): State<Log>,
                          uri: Uri,
                          headers: HeaderMap,
                          Json(body): Json<Value>| async move {
                        log.lock().unwrap().push(Received {
                            path: uri.path().to_string(),
                            apikey: headers
                                .get("apikey")
                                .and_then(|value| value.to_str().ok())
                                .map(str::to_string),
                            body,
                        });
                        answer()
                    },
                ),
            )
            .with_state(log.clone());
        (serve(router).await, log)
    }

    fn settings(address: SocketAddr, instance: &str) -> EvolutionSettings {
        EvolutionSettings {
            api_url: format!("http://{address}"),
            instance: instance.to_string(),
            instance_token: "instance-token".to_string(),
        }
    }

    fn message() -> Message {
        Message {
            channel: Channel::WhatsApp,
            destination: "+5514999999999".to_string(),
            template: Template::MemberAdded,
            subject: None,
            body: "Você foi adicionado à companhia Cerealista Boa Safra no Safra.".to_string(),
        }
    }

    fn sent_with_id() -> Response {
        (
            StatusCode::CREATED,
            Json(json!({ "key": { "remoteJid": "5514999999999@s.whatsapp.net", "fromMe": true, "id": "3EB0C767D26A" }, "status": "PENDING" })),
        )
            .into_response()
    }

    #[tokio::test]
    async fn posts_the_text_to_the_instance_with_its_token_and_returns_the_message_id() {
        let (address, log) = fake_evolution(sent_with_id).await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        let id = gateway.send(&message()).await.unwrap();

        assert_eq!(id.as_deref(), Some("3EB0C767D26A"));
        let received = log.lock().unwrap()[0].clone();
        assert_eq!(received.path, "/message/sendText/fazenda");
        assert_eq!(received.apikey.as_deref(), Some("instance-token"));
        assert_eq!(
            received.body,
            json!({
                "number": "5514999999999",
                "text": "Você foi adicionado à companhia Cerealista Boa Safra no Safra."
            })
        );
    }

    #[tokio::test]
    async fn keeps_the_base_path_and_encodes_the_instance_name() {
        let (address, log) = fake_evolution(sent_with_id).await;
        let gateway = EvolutionGateway::new(EvolutionSettings {
            api_url: format!("http://{address}/evolution/"),
            ..settings(address, "minha instância")
        })
        .unwrap();

        gateway.send(&message()).await.unwrap();

        assert_eq!(
            log.lock().unwrap()[0].path,
            "/evolution/message/sendText/minha%20inst%C3%A2ncia"
        );
    }

    #[tokio::test]
    async fn a_success_without_a_message_id_has_no_provider_id() {
        let (address, _) = fake_evolution(|| {
            (StatusCode::CREATED, Json(json!({ "status": "PENDING" }))).into_response()
        })
        .await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        assert_eq!(gateway.send(&message()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn an_error_status_is_a_gateway_error() {
        let (address, _) = fake_evolution(|| {
            (StatusCode::BAD_REQUEST, Json(json!({ "error": "bad" }))).into_response()
        })
        .await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "evolution",
                ..
            }
        ));
        assert_eq!(SendFailure::of(&error), None);
    }

    #[tokio::test]
    async fn only_a_number_that_is_not_on_whatsapp_is_refused_for_good() {
        type Case = (fn() -> Response, Option<SendFailure>);
        let unknown = || {
            let body = json!({ "status": 400, "error": "Bad Request", "response": { "message": [
                { "jid": "5514999999999@s.whatsapp.net", "exists": false, "number": "5514999999999" },
            ] } });
            (StatusCode::BAD_REQUEST, Json(body)).into_response()
        };
        let connecting = || {
            let body = json!({ "status": 400, "error": "Bad Request", "response": {
                "message": ["Error: Connection Closed"],
            } });
            (StatusCode::BAD_REQUEST, Json(body)).into_response()
        };
        let cases: [Case; 2] = [(unknown, Some(SendFailure::Refused)), (connecting, None)];
        for (answer, failure) in cases {
            let (address, _) = fake_evolution(answer).await;
            let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

            let error = gateway.send(&message()).await.unwrap_err();

            assert_eq!(SendFailure::of(&error), failure);
            assert!(!whole_chain(&error).contains("5514999999999"));
        }
    }

    #[tokio::test]
    async fn does_not_follow_a_redirect_with_the_token() {
        let followed: Log = Arc::default();
        let router = Router::new()
            .route(
                "/message/sendText/fazenda",
                post(|| async { Redirect::temporary("/elsewhere") }),
            )
            .route(
                "/elsewhere",
                any(
                    |State(followed): State<Log>, headers: HeaderMap| async move {
                        followed.lock().unwrap().push(Received {
                            path: "/elsewhere".to_string(),
                            apikey: headers
                                .get("apikey")
                                .and_then(|value| value.to_str().ok())
                                .map(str::to_string),
                            body: Value::Null,
                        });
                        StatusCode::CREATED
                    },
                ),
            )
            .with_state(followed.clone());
        let address = serve(router).await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        assert!(gateway.send(&message()).await.is_err());
        assert!(followed.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn gives_up_when_the_api_does_not_answer_in_time() {
        let router = Router::new().route(
            "/message/sendText/fazenda",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                StatusCode::CREATED
            }),
        );
        let address = serve(router).await;
        let gateway =
            EvolutionGateway::build(settings(address, "fazenda"), Duration::from_millis(200))
                .unwrap();

        let started = std::time::Instant::now();
        let error = gateway.send(&message()).await.unwrap_err();

        assert_eq!(SendFailure::of(&error), Some(SendFailure::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn only_sends_whatsapp() {
        let (address, log) = fake_evolution(sent_with_id).await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        let result = gateway
            .send(&Message {
                channel: Channel::Email,
                destination: "ana@example.com".to_string(),
                ..message()
            })
            .await;

        assert!(result.is_err());
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn rejects_an_api_url_that_is_not_http() {
        for api_url in [
            "",
            "evolution.local",
            "ftp://evolution.local",
            "http://",
            "https://x.com?a=1",
        ] {
            assert!(
                matches!(
                    EvolutionGateway::new(EvolutionSettings {
                        api_url: api_url.to_string(),
                        instance: "fazenda".to_string(),
                        instance_token: "token".to_string(),
                    }),
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "evolution_api_url",
                        ..
                    }))
                ),
                "{api_url}"
            );
        }
    }

    #[test]
    fn rejects_an_empty_instance_or_token() {
        let valid = EvolutionSettings {
            api_url: "https://evolution.example.com".to_string(),
            instance: "fazenda".to_string(),
            instance_token: "token".to_string(),
        };

        assert!(
            EvolutionGateway::new(EvolutionSettings {
                instance: " ".to_string(),
                ..valid.clone()
            })
            .is_err()
        );
        assert!(
            EvolutionGateway::new(EvolutionSettings {
                instance_token: String::new(),
                ..valid.clone()
            })
            .is_err()
        );
        assert!(EvolutionGateway::new(valid).is_ok());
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

    #[tokio::test]
    async fn an_error_status_never_shows_the_destination_the_text_or_the_token() {
        let (address, _) = fake_evolution(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "number 5514999999999 token instance-token" })),
            )
                .into_response()
        })
        .await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(!chain.contains("5514999999999"));
        assert!(!chain.contains("instance-token"));
        assert!(!chain.contains("Cerealista"));
    }

    #[tokio::test]
    async fn a_refused_connection_never_shows_the_destination_the_text_or_the_token() {
        let port = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };
        let gateway = EvolutionGateway::new(EvolutionSettings {
            api_url: format!("http://127.0.0.1:{port}/secret-path"),
            instance: "fazenda".to_string(),
            instance_token: "instance-token".to_string(),
        })
        .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(matches!(error, UseCaseError::Gateway { .. }));
        assert!(!chain.contains("5514999999999"));
        assert!(!chain.contains("instance-token"));
        assert!(!chain.contains("Cerealista"));
        assert!(!chain.contains("sendText"));
        assert!(!chain.contains("secret-path"));
    }

    #[tokio::test]
    async fn a_timeout_never_shows_the_destination_or_the_token() {
        let router = Router::new().route(
            "/message/sendText/fazenda",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                StatusCode::CREATED
            }),
        );
        let address = serve(router).await;
        let gateway =
            EvolutionGateway::build(settings(address, "fazenda"), Duration::from_millis(200))
                .unwrap();

        let error = gateway.send(&message()).await.unwrap_err();

        let chain = whole_chain(&error);
        assert!(!chain.contains("5514999999999"));
        assert!(!chain.contains("instance-token"));
        assert!(!chain.contains("sendText"));
    }

    #[tokio::test]
    async fn an_unreadable_success_answer_has_no_provider_id() {
        let (address, _) =
            fake_evolution(|| (StatusCode::CREATED, "not json").into_response()).await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        assert_eq!(gateway.send(&message()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_blank_message_id_is_no_provider_id() {
        let (address, _) = fake_evolution(|| {
            (StatusCode::CREATED, Json(json!({ "key": { "id": "  " } }))).into_response()
        })
        .await;
        let gateway = EvolutionGateway::new(settings(address, "fazenda")).unwrap();

        assert_eq!(gateway.send(&message()).await.unwrap(), None);
    }

    #[test]
    fn debug_output_hides_the_token() {
        let debug = format!(
            "{:?}",
            EvolutionSettings {
                api_url: "https://evolution.example.com".to_string(),
                instance: "fazenda".to_string(),
                instance_token: "instance-token".to_string(),
            }
        );

        assert!(!debug.contains("instance-token"));
    }
}
