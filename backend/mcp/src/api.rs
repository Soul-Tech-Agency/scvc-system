use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use reqwest::header::RETRY_AFTER;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

use crate::privacy::Employees;

pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
pub const MAX_EMPLOYEES_BYTES: usize = 8 * 1024 * 1024;
pub const EMPLOYEES_AT_ONCE: usize = 2;
pub const EMPLOYEES_WAIT: Duration = Duration::from_secs(10);
/// Shorter than `EMPLOYEES_WAIT`, so a call that waits always sees a turn given back.
pub const EMPLOYEES_TIMEOUT: Duration = Duration::from_secs(8);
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

/// A turn to read `/assistant/employees`, given back when dropped.
pub struct EmployeesTurn {
    _company: OwnedSemaphorePermit,
    _process: OwnedSemaphorePermit,
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    base: String,
    introspection_secret: String,
    employee_lists: Arc<Semaphore>,
    company_lists: Arc<Mutex<HashMap<Uuid, Weak<Semaphore>>>>,
}

impl Api {
    pub fn new(base: &Url, introspection_secret: String) -> Result<Self, reqwest::Error> {
        Ok(Self {
            client: Client::builder().timeout(TIMEOUT).build()?,
            base: base.as_str().trim_end_matches('/').to_owned(),
            introspection_secret,
            employee_lists: Arc::new(Semaphore::new(EMPLOYEES_AT_ONCE)),
            company_lists: Arc::default(),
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

    /// A turn to read `/assistant/employees`, held until the list is built: one per company, and
    /// at most `EMPLOYEES_AT_ONCE` in the process. After `EMPLOYEES_WAIT` in the queue the call is
    /// refused.
    pub async fn employees_turn(&self, company_id: Uuid) -> Result<EmployeesTurn, ToolFailure> {
        self.turn_within(company_id, EMPLOYEES_WAIT).await
    }

    async fn turn_within(
        &self,
        company_id: Uuid,
        wait: Duration,
    ) -> Result<EmployeesTurn, ToolFailure> {
        let company = self.company_list(company_id);
        let process = Arc::clone(&self.employee_lists);
        let turn = async {
            let company = company.acquire_owned().await.ok()?;
            let process = process.acquire_owned().await.ok()?;
            Some(EmployeesTurn {
                _company: company,
                _process: process,
            })
        };
        match tokio::time::timeout(wait, turn).await {
            Ok(Some(turn)) => Ok(turn),
            _ => {
                tracing::warn!("no turn to read the employees' list");
                Err(ToolFailure::new(NO_ANSWER))
            }
        }
    }

    fn company_list(&self, company_id: Uuid) -> Arc<Semaphore> {
        let mut lists = self
            .company_lists
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        lists.retain(|_, list| list.strong_count() > 0);
        if let Some(list) = lists.get(&company_id).and_then(Weak::upgrade) {
            return list;
        }
        let list = Arc::new(Semaphore::new(1));
        lists.insert(company_id, Arc::downgrade(&list));
        list
    }

    /// The internal list behind the employee filter: it grows with every payment, no page makes
    /// it smaller, and no answer shows it, so it has its own limit.
    pub async fn employees(&self, identity: &Identity) -> Result<ApiResponse, ToolFailure> {
        let request = self
            .client
            .get(format!("{}/assistant/employees", self.base))
            .timeout(EMPLOYEES_TIMEOUT);
        self.send_up_to(identity, request, MAX_EMPLOYEES_BYTES)
            .await
            .map_err(|error| match error {
                ApiError::TooLarge => {
                    tracing::error!("the employees' list is over its limit");
                    ToolFailure::new(REFUSED)
                }
                error => error.into(),
            })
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
        self.send_up_to(identity, request, MAX_RESPONSE_BYTES).await
    }

    async fn send_up_to(
        &self,
        identity: &Identity,
        request: RequestBuilder,
        limit: usize,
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
            .is_some_and(|length| length > limit as u64)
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
            if body.len() + chunk.len() > limit {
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
                Self::new(NO_ANSWER)
            }
        }
    }
}

pub const NO_ANSWER: &str = "O sistema não respondeu. Tente novamente em instantes.";
pub const TOO_LARGE: &str = "Peça uma página menor.";
pub const REFUSED: &str = "O sistema não conseguiu atender o pedido.";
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
        self.parse()
    }

    pub fn parse<T: DeserializeOwned>(self) -> Result<T, ToolFailure> {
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
            _ => self.error().1.unwrap_or_else(|| REFUSED.to_owned()),
        };
        Err(ToolFailure {
            status: Some(status),
            message,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(20);

    fn api() -> Api {
        let base = Url::parse("http://127.0.0.1:1").unwrap();
        Api::new(&base, String::new()).unwrap()
    }

    #[tokio::test]
    async fn a_call_without_a_turn_is_refused_after_the_wait() {
        let api = api();
        let first = api.employees_turn(Uuid::now_v7()).await.unwrap();
        let _second = api.employees_turn(Uuid::now_v7()).await.unwrap();
        let refused = api.turn_within(Uuid::now_v7(), SHORT).await.err().unwrap();
        assert_eq!(refused.message, NO_ANSWER);
        drop(first);
        assert!(api.turn_within(Uuid::now_v7(), SHORT).await.is_ok());
    }

    #[tokio::test]
    async fn a_company_holds_one_turn_and_leaves_the_other_free() {
        let api = api();
        let company = Uuid::now_v7();
        let slow = api.employees_turn(company).await.unwrap();
        let waiting = tokio::spawn({
            let api = api.clone();
            async move { api.employees_turn(company).await.is_ok() }
        });
        tokio::task::yield_now().await;
        assert!(api.turn_within(company, SHORT).await.is_err());
        assert!(api.turn_within(Uuid::now_v7(), SHORT).await.is_ok());
        drop(slow);
        assert!(waiting.await.unwrap());
        assert!(api.turn_within(company, SHORT).await.is_ok());
        api.company_list(Uuid::now_v7());
        assert_eq!(api.company_lists.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_dropped_or_panicked_call_gives_its_turn_back() {
        let api = api();
        let company = Uuid::now_v7();
        for panics in [false, true] {
            let call = tokio::spawn({
                let api = api.clone();
                async move {
                    let _turn = api.employees_turn(company).await.unwrap();
                    assert!(!panics);
                    std::future::pending::<()>().await;
                }
            });
            tokio::task::yield_now().await;
            call.abort();
            assert!(call.await.is_err());
            assert_eq!(api.employee_lists.available_permits(), EMPLOYEES_AT_ONCE);
            assert!(api.turn_within(company, SHORT).await.is_ok());
        }
    }
}
