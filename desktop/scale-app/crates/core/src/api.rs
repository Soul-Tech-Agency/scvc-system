use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::{StatusCode, Url, header};
use scale_secrets::Secret;
use serde_json::Value;
use uuid::Uuid;

use crate::answer::ApiAnswer;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("timeout")]
    Timeout,
    #[error("connection failed: {0}")]
    Connect(String),
    #[error("request failed: {0}")]
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiConfigError {
    #[error("Endereço do sistema inválido.")]
    InvalidUrl,
    #[error("O endereço do sistema precisa começar com https://.")]
    InsecureUrl,
    #[error("O endereço do sistema não pode ter usuário ou senha.")]
    Credentials,
    #[error("Não foi possível preparar a conexão.")]
    Client,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleInfo {
    pub answer: ApiAnswer,
    pub name: Option<String>,
}

#[async_trait]
pub trait TicketApi: Send + Sync {
    async fn post_ticket(&self, body: &Value) -> Result<ApiAnswer, TransportError>;
    async fn get_scale(&self, scale_id: Uuid) -> Result<ScaleInfo, TransportError>;

    /// `PUT /scales/{scale_id}/tickets/{external_id}/presence` (ADR 0008). The default
    /// answers as a server without the route (404 without the API's error body).
    async fn put_presence(
        &self,
        _scale_id: Uuid,
        _external_id: &str,
        _body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        Ok(ApiAnswer::status(404))
    }

    /// `PUT /scales/{scale_id}/open-tickets`: the whole list of tickets the scale has not
    /// finished. The default answers as a server without the route.
    async fn put_open_tickets(
        &self,
        _scale_id: Uuid,
        _body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        Ok(ApiAnswer::status(404))
    }
}

/// Percent-encodes one path segment: every byte but `A-Z a-z 0-9 - _ ~`, so `/`, `%`,
/// `.` and spaces never reach the path raw (ADR 0008, L-4).
pub fn encode_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 3);
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn presence_path(scale_id: Uuid, external_id: &str) -> String {
    format!(
        "scales/{}/tickets/{}/presence",
        encode_segment(&scale_id.to_string()),
        encode_segment(external_id)
    )
}

/// The presence URL, or `None` when the URL parser would change the path: an id that is
/// empty, `.` or `..` (a URL treats `%2E` as a dot segment and removes it).
pub fn presence_url(base: &Url, scale_id: Uuid, external_id: &str) -> Option<Url> {
    if external_id.is_empty() {
        return None;
    }
    let path = presence_path(scale_id, external_id);
    let url = base.join(&path).ok()?;
    let expected: Vec<&str> = path.split('/').collect();
    let segments: Vec<&str> = url.path_segments()?.collect();
    (segments.len() >= expected.len() && segments[segments.len() - expected.len()..] == expected)
        .then_some(url)
}

/// The local answer for an id the path can't carry: a defect shown on the ticket.
pub fn unsendable_id() -> ApiAnswer {
    ApiAnswer {
        code: Some("invalid".into()),
        field: Some("external_id".into()),
        message: Some("O identificador do ticket não pode ser enviado no endereço.".into()),
        ..ApiAnswer::status(422)
    }
}

pub struct HttpTicketApi {
    client: reqwest::Client,
    base: Url,
    key: Secret,
}

pub fn parse_base_url(raw: &str) -> Result<Url, ApiConfigError> {
    let mut url = Url::parse(raw.trim()).map_err(|_| ApiConfigError::InvalidUrl)?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    match url.scheme() {
        "https" => {}
        "http" if local => {}
        "http" => return Err(ApiConfigError::InsecureUrl),
        _ => return Err(ApiConfigError::InvalidUrl),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ApiConfigError::Credentials);
    }
    if url.host_str().is_none() {
        return Err(ApiConfigError::InvalidUrl);
    }
    url.set_query(None);
    url.set_fragment(None);
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

impl HttpTicketApi {
    pub fn new(base_url: &str, key: Secret) -> Result<Self, ApiConfigError> {
        let base = parse_base_url(base_url)?;
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("scvc-balanca/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| ApiConfigError::Client)?;
        Ok(HttpTicketApi { client, base, key })
    }

    fn url(&self, path: &str) -> Url {
        self.base
            .join(path)
            .expect("relative path joins the base url")
    }
}

fn transport(error: reqwest::Error) -> TransportError {
    if error.is_timeout() {
        TransportError::Timeout
    } else if error.is_connect() {
        TransportError::Connect(error.without_url().to_string())
    } else {
        TransportError::Other(error.without_url().to_string())
    }
}

fn retry_after(headers: &header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = raw.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let at = DateTime::parse_from_rfc2822(raw).ok()?.with_timezone(&Utc);
    (at - Utc::now()).to_std().ok()
}

fn server_date(headers: &header::HeaderMap) -> Option<DateTime<Utc>> {
    let raw = headers.get(header::DATE)?.to_str().ok()?;
    DateTime::parse_from_rfc2822(raw)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

pub fn answer_from(
    status: u16,
    retry: Option<Duration>,
    date: Option<DateTime<Utc>>,
    body: &Value,
) -> ApiAnswer {
    let error = body.get("error");
    let text = |v: Option<&Value>, k: &str| {
        v.and_then(|e| e.get(k))
            .and_then(Value::as_str)
            .map(String::from)
    };
    let data = body.get("data");
    ApiAnswer {
        status,
        code: text(error, "code"),
        field: text(error, "field"),
        message: text(error, "message"),
        ticket_id: text(data, "id"),
        retry_after: retry,
        server_date: date,
    }
}

pub const MAX_ANSWER_BYTES: usize = 1024 * 1024;

async fn limited_body(mut response: reqwest::Response) -> Result<Option<Vec<u8>>, TransportError> {
    if response
        .content_length()
        .is_some_and(|len| len > MAX_ANSWER_BYTES as u64)
    {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if bytes.len() + chunk.len() > MAX_ANSWER_BYTES {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

async fn read(response: reqwest::Response) -> Result<(ApiAnswer, Value), TransportError> {
    let status = response.status();
    let retry = retry_after(response.headers());
    let date = server_date(response.headers());
    let body = match limited_body(response).await? {
        Some(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        None => {
            tracing::warn!(status = status.as_u16(), "answer body too large; ignored");
            Value::Null
        }
    };
    Ok((answer_from(status.as_u16(), retry, date, &body), body))
}

#[async_trait]
impl TicketApi for HttpTicketApi {
    async fn post_ticket(&self, body: &Value) -> Result<ApiAnswer, TransportError> {
        let response = self
            .client
            .post(self.url("tickets"))
            .bearer_auth(self.key.expose())
            .json(body)
            .send()
            .await
            .map_err(transport)?;
        Ok(read(response).await?.0)
    }

    async fn put_presence(
        &self,
        scale_id: Uuid,
        external_id: &str,
        body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        let Some(url) = presence_url(&self.base, scale_id, external_id) else {
            return Ok(unsendable_id());
        };
        let response = self
            .client
            .put(url)
            .bearer_auth(self.key.expose())
            .json(body)
            .send()
            .await
            .map_err(transport)?;
        Ok(read(response).await?.0)
    }

    async fn put_open_tickets(
        &self,
        scale_id: Uuid,
        body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        let response = self
            .client
            .put(self.url(&format!("scales/{scale_id}/open-tickets")))
            .bearer_auth(self.key.expose())
            .json(body)
            .send()
            .await
            .map_err(transport)?;
        Ok(read(response).await?.0)
    }

    async fn get_scale(&self, scale_id: Uuid) -> Result<ScaleInfo, TransportError> {
        let response = self
            .client
            .get(self.url(&format!("scales/{scale_id}")))
            .bearer_auth(self.key.expose())
            .send()
            .await
            .map_err(transport)?;
        let ok = response.status() == StatusCode::OK;
        let (answer, body) = read(response).await?;
        let name = ok
            .then(|| {
                body.get("data")
                    .and_then(|d| d.get("name"))
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .flatten();
        Ok(ScaleInfo { answer, name })
    }
}
