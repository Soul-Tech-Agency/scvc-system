use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use super::{AssistantPolicy, CONSENT_PATH, redirect};
use crate::application::gateways::client_metadata::ClientMetadataGateway;
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_authorization::{
    AssistantAuthorization, AuthorizationParams,
};
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::redirect_allow_list;

const MAX_CLIENT_NAME: usize = 100;

#[derive(Debug, Default)]
pub struct StartAuthorizationRequest {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub scope: Option<String>,
    pub resource: Option<String>,
}

pub struct StartAuthorizationResponse {
    pub data: String,
}

pub struct StartAuthorizationUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    client_metadata: Arc<dyn ClientMetadataGateway>,
    policy: AssistantPolicy,
}

fn client_name(name: Option<&str>, client_id: &str) -> String {
    name.map(str::trim)
        .filter(|name| !name.is_empty() && !name.chars().any(char::is_control))
        .map(|name| name.chars().take(MAX_CLIENT_NAME).collect())
        .unwrap_or_else(|| {
            client_id
                .trim_start_matches("https://")
                .split('/')
                .next()
                .unwrap_or_default()
                .to_string()
        })
}

impl StartAuthorizationUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        client_metadata: Arc<dyn ClientMetadataGateway>,
        policy: AssistantPolicy,
    ) -> Self {
        Self {
            assistant_repository,
            client_metadata,
            policy,
        }
    }

    fn not_valid(&self) -> StartAuthorizationResponse {
        StartAuthorizationResponse {
            data: format!("{}{CONSENT_PATH}?request=invalid", self.policy.app_url),
        }
    }

    fn refuse(
        &self,
        redirect_uri: &str,
        error: &str,
        state: Option<&str>,
    ) -> StartAuthorizationResponse {
        let mut pairs = vec![("error", error), ("iss", self.policy.issuer.as_str())];
        if let Some(state) = state {
            pairs.push(("state", state));
        }
        StartAuthorizationResponse {
            data: redirect(redirect_uri, &pairs),
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: StartAuthorizationRequest,
    ) -> Result<StartAuthorizationResponse, UseCaseError> {
        let (Some(client_id), Some(redirect_uri)) = (
            request.client_id.as_deref(),
            request.redirect_uri.as_deref(),
        ) else {
            return Ok(self.not_valid());
        };
        if !self.policy.redirects.allows_client_id(client_id)
            || !self.policy.redirects.allows(redirect_uri)
        {
            return Ok(self.not_valid());
        }
        let Ok(metadata) = self.client_metadata.fetch(client_id).await else {
            return Ok(self.not_valid());
        };
        if metadata.client_id != client_id
            || !metadata
                .redirect_uris
                .iter()
                .any(|uri| redirect_allow_list::matches(uri, redirect_uri))
            || metadata
                .token_endpoint_auth_method
                .as_deref()
                .is_some_and(|method| method != "none")
        {
            return Ok(self.not_valid());
        }

        let state = request.state.as_deref();
        if request.response_type.as_deref() != Some("code") {
            return Ok(self.refuse(redirect_uri, "unsupported_response_type", state));
        }
        if request.code_challenge_method.as_deref() != Some("S256") {
            return Ok(self.refuse(redirect_uri, "invalid_request", state));
        }
        let Ok(scopes) = AssistantScope::parse_requested(request.scope.as_deref()) else {
            return Ok(self.refuse(redirect_uri, "invalid_scope", state));
        };
        if request
            .resource
            .as_deref()
            .is_some_and(|resource| resource != self.policy.resource)
        {
            return Ok(self.refuse(redirect_uri, "invalid_target", state));
        }
        let Ok(authorization) = AssistantAuthorization::new(
            AuthorizationParams {
                client_id: client_id.to_string(),
                client_name: client_name(metadata.client_name.as_deref(), client_id),
                redirect_uri: redirect_uri.to_string(),
                state: request.state.clone(),
                code_challenge: request.code_challenge.unwrap_or_default(),
                scopes,
                resource: self.policy.resource.clone(),
            },
            Utc::now(),
        ) else {
            return Ok(self.refuse(redirect_uri, "invalid_request", state));
        };

        let action = ActionPerformed::new(
            caller,
            "auth.assistant_authorization.register",
            "assistant_authorization",
            authorization.id(),
        )
        .after(json!({
            "client_id": client_id,
            "redirect_uri": redirect_uri,
            "scopes": authorization.params().scopes.iter().map(AssistantScope::as_str).collect::<Vec<_>>(),
        }));
        self.assistant_repository
            .register_authorization(&authorization, &action)
            .await?;

        Ok(StartAuthorizationResponse {
            data: format!(
                "{}{CONSENT_PATH}?request={}",
                self.policy.app_url,
                authorization.id()
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::client_metadata::ClientMetadata;
    use crate::application::gateways::fakes::client_metadata::FakeClientMetadataGateway;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{
        CHALLENGE, CLIENT_ID, REDIRECT_URI, RESOURCE, anonymous, client_metadata, policy,
    };

    fn request() -> StartAuthorizationRequest {
        StartAuthorizationRequest {
            response_type: Some("code".to_string()),
            client_id: Some(CLIENT_ID.to_string()),
            redirect_uri: Some(REDIRECT_URI.to_string()),
            state: Some("xyz".to_string()),
            code_challenge: Some(CHALLENGE.to_string()),
            code_challenge_method: Some("S256".to_string()),
            scope: Some("read".to_string()),
            resource: Some(RESOURCE.to_string()),
        }
    }

    async fn start(
        metadata: ClientMetadata,
        request: StartAuthorizationRequest,
    ) -> (String, Arc<FakeAssistantRepository>) {
        let repository = Arc::new(FakeAssistantRepository::default());
        let response = StartAuthorizationUseCase::new(
            repository.clone(),
            Arc::new(FakeClientMetadataGateway::with(vec![metadata])),
            policy(),
        )
        .handle(&anonymous(), request)
        .await
        .unwrap();
        (response.data, repository)
    }

    #[tokio::test]
    async fn a_valid_request_is_stored_and_sends_the_member_to_the_consent_page() {
        let (to, repository) = start(client_metadata(), request()).await;

        let id = to
            .strip_prefix("https://app.example.com/conectar-assistente?request=")
            .unwrap()
            .parse()
            .unwrap();
        let stored = repository.authorization(id).unwrap();
        assert_eq!(stored.params().client_name, "Claude");
        assert_eq!(stored.params().resource, RESOURCE);
        assert_eq!(stored.params().state.as_deref(), Some("xyz"));
        assert_eq!(
            repository.actions()[0].action,
            "auth.assistant_authorization.register"
        );
    }

    #[tokio::test]
    async fn without_scope_or_resource_it_asks_to_read_the_configured_server() {
        let (to, repository) = start(
            client_metadata(),
            StartAuthorizationRequest {
                scope: None,
                resource: None,
                ..request()
            },
        )
        .await;

        let id = to.rsplit('=').next().unwrap().parse().unwrap();
        let stored = repository.authorization(id).unwrap();
        assert_eq!(stored.params().scopes, [AssistantScope::Read]);
        assert_eq!(stored.params().resource, RESOURCE);
    }

    #[tokio::test]
    async fn a_loopback_redirect_on_any_port_matches_the_portless_one_of_the_document() {
        let (to, _) = start(
            client_metadata(),
            StartAuthorizationRequest {
                redirect_uri: Some("http://localhost:53682/callback".to_string()),
                ..request()
            },
        )
        .await;

        assert!(to.starts_with("https://app.example.com/conectar-assistente?request="));
        assert!(!to.ends_with("=invalid"));
    }

    #[tokio::test]
    async fn an_untrusted_client_or_redirect_never_goes_back_to_the_client() {
        let foreign = ClientMetadata {
            redirect_uris: vec!["https://evil.com/cb".to_string()],
            ..client_metadata()
        };
        for (metadata, request) in [
            (
                client_metadata(),
                StartAuthorizationRequest {
                    redirect_uri: Some("https://evil.com/cb".to_string()),
                    ..request()
                },
            ),
            (
                client_metadata(),
                StartAuthorizationRequest {
                    client_id: Some("https://evil.com/metadata".to_string()),
                    ..request()
                },
            ),
            (
                ClientMetadata {
                    redirect_uris: vec!["http://localhost/callback".to_string()],
                    ..client_metadata()
                },
                request(),
            ),
            (
                ClientMetadata {
                    redirect_uris: vec![REDIRECT_URI.to_string()],
                    ..client_metadata()
                },
                StartAuthorizationRequest {
                    redirect_uri: Some("http://localhost:53682/callback".to_string()),
                    ..request()
                },
            ),
            (
                ClientMetadata {
                    token_endpoint_auth_method: Some("client_secret_basic".to_string()),
                    ..client_metadata()
                },
                request(),
            ),
            (
                ClientMetadata {
                    client_id: "https://claude.ai/other".to_string(),
                    ..foreign
                },
                request(),
            ),
            (
                client_metadata(),
                StartAuthorizationRequest {
                    client_id: None,
                    ..request()
                },
            ),
        ] {
            let (to, repository) = start(metadata, request).await;

            assert_eq!(
                to,
                "https://app.example.com/conectar-assistente?request=invalid"
            );
            assert!(repository.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_bad_parameter_goes_back_to_the_client_with_its_error() {
        for (request, error) in [
            (
                StartAuthorizationRequest {
                    response_type: Some("token".to_string()),
                    ..request()
                },
                "unsupported_response_type",
            ),
            (
                StartAuthorizationRequest {
                    code_challenge_method: Some("plain".to_string()),
                    ..request()
                },
                "invalid_request",
            ),
            (
                StartAuthorizationRequest {
                    code_challenge: None,
                    ..request()
                },
                "invalid_request",
            ),
            (
                StartAuthorizationRequest {
                    scope: Some("read staff".to_string()),
                    ..request()
                },
                "invalid_scope",
            ),
            (
                StartAuthorizationRequest {
                    resource: Some("https://other.example.com/mcp".to_string()),
                    ..request()
                },
                "invalid_target",
            ),
        ] {
            let (to, repository) = start(client_metadata(), request).await;

            assert_eq!(
                to,
                format!("{REDIRECT_URI}?error={error}&iss=https%3A%2F%2Fapi.example.com&state=xyz")
            );
            assert!(repository.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn the_client_name_falls_back_to_its_host() {
        let (to, repository) = start(
            ClientMetadata {
                client_name: Some("\u{7}".to_string()),
                ..client_metadata()
            },
            request(),
        )
        .await;

        let id = to.rsplit('=').next().unwrap().parse().unwrap();
        assert_eq!(
            repository.authorization(id).unwrap().params().client_name,
            "claude.ai"
        );
    }
}
