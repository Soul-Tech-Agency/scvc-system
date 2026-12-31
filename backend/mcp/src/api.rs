use std::sync::Arc;
use std::time::Duration;

use reqwest::header::RETRY_AFTER;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::privacy::Employees;

pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const SEFAZ_TIMEOUT: Duration = Duration::from_secs(170);

#[derive(Debug, Clone, Deserialize)]
pub struct CompanyScope {
    pub company_id: Uuid,
    pub scope: String,
}

#[derive(Clone)]
pub struct Identity {
    pub token: String,
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub connection_id: Uuid,
    pub scope: String,
    pub companies: Arc<Vec<CompanyScope>>,
}

impl Identity {
    pub fn in_company(&self, company_id: Uuid) -> Option<Self> {
        let company = self
            .companies
            .iter()
            .find(|company| company.company_id == company_id)?;
        Some(Self {
            company_id,
            scope: company.scope.clone(),
            ..self.clone()
        })
    }

    pub fn has_company(&self) -> bool {
        !self.company_id.is_nil()
    }
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Identity")
            .field("token", &"[redacted]")
            .field("user_id", &self.user_id)
            .field("company_id", &self.company_id)
            .field("connection_id", &self.connection_id)
            .field("scope", &self.scope)
            .field("companies", &self.companies.len())
            .finish()
    }
}

#[derive(Debug)]
pub enum ApiError {
    Unreachable(reqwest::Error),
    TooLarge,
}

impl From<reqwest::Error> for ApiError {
    fn from(error: reqwest::Error) -> Self {
        Self::Unreachable(error)
    }
}

#[derive(Debug)]
pub struct ApiResponse {
    pub status: StatusCode,
    pub request_id: Option<String>,
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

#[derive(Deserialize)]
struct Introspection {
    active: bool,
    sub: Option<Uuid>,
    connection_id: Option<Uuid>,
    companies: Option<Vec<CompanyScope>>,
    #[serde(default)]
    aud: Audience,
}

#[derive(Deserialize, Default)]
#[serde(untagged)]
enum Audience {
    #[default]
    None,
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, resource: &str) -> bool {
        match self {
            Self::None => false,
            Self::One(value) => value == resource,
            Self::Many(values) => values.iter().any(|value| value == resource),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    base: String,
    introspection_secret: String,
}

impl Api {
    pub fn new(base: &Url, introspection_secret: String) -> Result<Self, reqwest::Error> {
        Ok(Self {
            client: Client::builder().timeout(TIMEOUT).build()?,
            base: base.as_str().trim_end_matches('/').to_owned(),
            introspection_secret,
        })
    }

    pub async fn introspect(
        &self,
        token: &str,
        resource: &str,
    ) -> Result<Option<Identity>, reqwest::Error> {
        let answer: Introspection = self
            .client
            .post(format!("{}/oauth/introspect", self.base))
            .bearer_auth(&self.introspection_secret)
            .form(&[("token", token)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if !answer.active || !answer.aud.contains(resource) {
            return Ok(None);
        }
        let (Some(user_id), Some(connection_id), Some(companies)) =
            (answer.sub, answer.connection_id, answer.companies)
        else {
            return Ok(None);
        };
        if companies.is_empty() {
            return Ok(None);
        }
        Ok(Some(Identity {
            token: token.to_owned(),
            user_id,
            company_id: Uuid::nil(),
            connection_id,
            scope: String::new(),
            companies: Arc::new(companies),
        }))
    }

    pub async fn get(
        &self,
        identity: &Identity,
        path: &str,
        query: &[(String, String)],
    ) -> Result<ApiResponse, ApiError> {
        let request = self.client.get(format!("{}{path}", self.base)).query(query);
        self.send(identity, request).await
    }

    pub async fn post(
        &self,
        identity: &Identity,
        path: &str,
        body: &Value,
    ) -> Result<ApiResponse, ApiError> {
        let request = self.client.post(format!("{}{path}", self.base)).json(body);
        self.send(identity, request).await
    }

    pub async fn write(
        &self,
        identity: &Identity,
        method: Method,
        path: &str,
        body: &Value,
        confirmation: &str,
        timeout: Duration,
    ) -> Result<ApiResponse, ApiError> {
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.base))
            .timeout(timeout)
            .header("assistant-confirmation", confirmation);
        if !body.is_null() {
            request = request.json(body);
        }
        self.send(identity, request).await
    }

    pub async fn post_json(
        &self,
        identity: &Identity,
        path: &str,
        body: &Value,
    ) -> Result<Value, ToolFailure> {
        let request = self.client.post(format!("{}{path}", self.base)).json(body);
        self.send(identity, request).await?.json()
    }

    async fn send(
        &self,
        identity: &Identity,
        request: RequestBuilder,
    ) -> Result<ApiResponse, ApiError> {
        let mut request = request
            .bearer_auth(&identity.token)
            .header("x-mcp-secret", &self.introspection_secret);
        if identity.has_company() {
            request = request.header("x-company-id", identity.company_id.to_string());
        }
        let mut response = request.send().await?;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(ApiError::TooLarge);
        }
        let status = response.status();
        let request_id = response
            .headers()
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.trim().parse().ok());
        tracing::info!(
            connection_id = %identity.connection_id,
            api_request_id = request_id.as_deref().unwrap_or("-"),
            status = status.as_u16(),
            "api call"
        );
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(ApiError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(ApiResponse {
            status,
            request_id,
            retry_after,
            body,
        })
    }

    pub async fn get_json(&self, identity: &Identity, path: &str) -> Result<Value, ToolFailure> {
        let response = self
            .get(identity, path, &[])
            .await
            .map_err(ToolFailure::from)?;
        response.json()
    }
}

#[derive(Debug)]
pub struct ToolFailure {
    pub status: Option<StatusCode>,
    pub message: String,
}

impl ToolFailure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
        }
    }

    /// The same refusal without an employee's name or document in its text (AC-8c).
    pub fn masked(self, employees: &Employees) -> Self {
        Self {
            message: employees.masked(&self.message),
            ..self
        }
    }
}

impl From<ApiError> for ToolFailure {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::TooLarge => Self::new(TOO_LARGE),
            ApiError::Unreachable(error) => {
                tracing::error!(error = %error.without_url(), "api unreachable");
                Self::new("O sistema não respondeu. Tente novamente em instantes.")
            }
        }
    }
}

pub const TOO_LARGE: &str = "Peça uma página menor.";
pub const TOO_MANY: &str = "Muitas solicitações do assistente. Tente novamente em instantes.";

impl ApiResponse {
    pub fn error(&self) -> (Option<String>, Option<String>) {
        let body: Value = serde_json::from_slice(&self.body).unwrap_or_default();
        let detail = body.get("error").unwrap_or(&body);
        let text = |key: &str| detail.get(key)?.as_str().map(str::to_owned);
        (text("code"), text("message"))
    }

    pub fn error_field(&self, key: &str) -> Option<String> {
        let body: Value = serde_json::from_slice(&self.body).unwrap_or_default();
        body["error"][key].as_str().map(str::to_owned)
    }

    pub fn json(self) -> Result<Value, ToolFailure> {
        let status = self.status;
        if status.is_success() {
            return serde_json::from_slice(&self.body)
                .map_err(|_| ToolFailure::new("O sistema respondeu algo inesperado."));
        }
        let message = match status {
            StatusCode::TOO_MANY_REQUESTS => TOO_MANY.to_owned(),
            StatusCode::UNAUTHORIZED => {
                "A conexão do assistente não vale mais. Conecte o assistente de novo.".to_owned()
            }
            _ => self
                .error()
                .1
                .unwrap_or_else(|| "O sistema não conseguiu atender o pedido.".to_owned()),
        };
        Err(ToolFailure {
            status: Some(status),
            message,
        })
    }
}
