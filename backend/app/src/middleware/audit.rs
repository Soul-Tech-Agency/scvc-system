use std::sync::{Arc, OnceLock};
use std::time::Instant;

use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{MatchedPath, RawPathParams, Request, State};
use axum::http::Method;
use axum::http::header::USER_AGENT;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use shared_kernel::events::{EventEnvelope, RequestHandled};
use shared_kernel::http::ActorUse;
use shared_kernel::{Caller, CallerKind, RepositoryError, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::middleware::client_ip;
use crate::middleware::request_id::RequestId;

const ANONYMIZED: &str = "[anonymized]";
const ANONYMIZED_PARAMS: [&str; 3] = ["search", "document", "q"];
const MAX_TEXT: usize = 512;
const MAX_PARAMS: usize = 50;
pub const VIEW_START_ROUTE: &str = "/cameras/{id}/viewer-tokens";

#[derive(Clone)]
pub struct Audit {
    pool: PgPool,
}

impl Audit {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub enum RecordedCompany {
    None,
    Always(Uuid),
    WhenUsed(Uuid, ActorUse),
}

struct Recorded {
    actor: CallerKind,
    assistant_connection_id: Option<Uuid>,
    company: RecordedCompany,
}

#[derive(Clone, Default)]
pub struct RecordSlot(Arc<OnceLock<Recorded>>);

impl RecordSlot {
    pub fn fill(&self, caller: &Caller, company: RecordedCompany) {
        let _ = self.0.set(Recorded {
            actor: *caller.kind(),
            assistant_connection_id: caller.assistant_connection_id(),
            company,
        });
    }

    fn actor(&self) -> CallerKind {
        self.0
            .get()
            .map_or(CallerKind::Anonymous, |recorded| recorded.actor)
    }

    fn assistant_connection_id(&self) -> Option<Uuid> {
        self.0
            .get()
            .and_then(|recorded| recorded.assistant_connection_id)
    }

    fn company(&self) -> Option<Uuid> {
        match self.0.get().map(|recorded| &recorded.company) {
            Some(RecordedCompany::Always(company_id)) => Some(*company_id),
            Some(RecordedCompany::WhenUsed(company_id, actor_use)) if actor_use.is_used() => {
                Some(*company_id)
            }
            _ => None,
        }
    }
}

pub async fn record(
    State(audit): State<Audit>,
    path_params: Result<RawPathParams, RawPathParamsRejection>,
    mut request: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map_or_else(Uuid::now_v7, |id| id.0);
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().map_or_else(
        || short(request.uri().path()),
        |path| path.as_str().to_string(),
    );
    let path_params: Vec<(String, String)> = path_params
        .map(|params| {
            params
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let params = params(&path_params, request.uri().query());
    let ip = client_ip::of(&request).map(|ip| ip.to_string());
    let user_agent = request
        .headers()
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(short);

    let slot = RecordSlot::default();
    request.extensions_mut().insert(slot.clone());

    let response = next.run(request).await;

    let recorded_before_answer = is_recorded_before_answer(&method, &route);
    let actor = slot.actor();
    let event = RequestHandled {
        request_id,
        actor,
        company_id: slot.company(),
        method: short(method.as_str()),
        route,
        params,
        status: response.status().as_u16(),
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        ip,
        user_agent,
        assistant_connection_id: slot.assistant_connection_id(),
    };
    let envelope = EventEnvelope::new(&Caller::new(Some(request_id), actor), &event);

    match write(&audit.pool, envelope).await {
        Ok(()) => response,
        Err(error) => {
            tracing::error!(error = %error, "could not record the request");
            if recorded_before_answer {
                UseCaseError::Repository(error).into_response()
            } else {
                response
            }
        }
    }
}

fn is_recorded_before_answer(method: &Method, route: &str) -> bool {
    method == Method::GET || (method == Method::POST && route == VIEW_START_ROUTE)
}

async fn write(pool: &PgPool, envelope: EventEnvelope) -> Result<(), RepositoryError> {
    let mut connection = pool.acquire().await?;
    outbox::enqueue_events(&mut connection, &[envelope]).await
}

/// A text of the request as the record keeps it: at most `MAX_TEXT` characters, the last one
/// `…` when it was cut, with `U+FFFD` in the place of each `\0`.
pub(super) fn short(text: &str) -> String {
    let mut characters = text.chars().map(|character| match character {
        '\0' => char::REPLACEMENT_CHARACTER,
        character => character,
    });
    let mut kept: String = characters.by_ref().take(MAX_TEXT).collect();
    if characters.next().is_some() {
        kept.pop();
        kept.push('…');
    }
    kept
}

fn recorded(name: &str, value: &str) -> Value {
    if ANONYMIZED_PARAMS.contains(&name) {
        Value::String(ANONYMIZED.to_string())
    } else {
        Value::String(short(value))
    }
}

fn params(path: &[(String, String)], query: Option<&str>) -> Value {
    let path: Map<String, Value> = path
        .iter()
        .map(|(name, value)| (name.clone(), recorded(name, value)))
        .collect();

    let sent = query.map_or(0, |query| {
        query.split('&').filter(|pair| !pair.is_empty()).count()
    });
    let mut pairs: Vec<(String, String)> = query
        .and_then(|query| serde_urlencoded::from_str(&short(query)).ok())
        .unwrap_or_default();
    pairs.truncate(MAX_PARAMS);
    let left_out = sent.saturating_sub(pairs.len());
    let mut query = Map::new();
    for (name, value) in pairs {
        let value = recorded(&name, &value);
        let name = short(&name);
        match query.get_mut(&name) {
            Some(Value::Array(values)) => values.push(value),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, value]);
            }
            None => {
                query.insert(name, value);
            }
        }
    }

    let mut params = json!({ "path": path, "query": query });
    if left_out > 0 {
        params["left_out"] = json!(left_out);
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(values: &[(&str, &str)]) -> Vec<(String, String)> {
        values
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn the_slot_records_the_assistant_connection_of_the_caller() {
        let user_id = Uuid::now_v7();
        let connection_id = Uuid::now_v7();
        let assistant = RecordSlot::default();
        let screen = RecordSlot::default();

        assistant.fill(
            &Caller::new(None, CallerKind::User(user_id)).with_assistant_connection(connection_id),
            RecordedCompany::None,
        );
        screen.fill(
            &Caller::new(None, CallerKind::User(user_id)),
            RecordedCompany::None,
        );

        assert_eq!(assistant.actor(), CallerKind::User(user_id));
        assert_eq!(assistant.assistant_connection_id(), Some(connection_id));
        assert_eq!(screen.assistant_connection_id(), None);
        assert_eq!(RecordSlot::default().assistant_connection_id(), None);
    }

    #[test]
    fn reads_and_the_view_start_are_recorded_before_the_answer() {
        assert!(is_recorded_before_answer(&Method::GET, "/cameras"));
        assert!(is_recorded_before_answer(&Method::POST, VIEW_START_ROUTE));
        assert!(!is_recorded_before_answer(&Method::POST, "/cameras"));
        assert!(!is_recorded_before_answer(
            &Method::POST,
            "/cameras/{id}/rotate-key"
        ));
        assert!(!is_recorded_before_answer(
            &Method::DELETE,
            VIEW_START_ROUTE
        ));
    }

    #[test]
    fn keeps_the_route_parameters_and_the_query_string() {
        assert_eq!(
            params(
                &pairs(&[("id", "0196f0a0-0000-7000-8000-000000000000")]),
                Some("page=2&per_page=20&type=carrier")
            ),
            json!({
                "path": { "id": "0196f0a0-0000-7000-8000-000000000000" },
                "query": { "page": "2", "per_page": "20", "type": "carrier" }
            })
        );
    }

    #[test]
    fn anonymizes_search_document_and_q_keeping_the_keys() {
        assert_eq!(
            params(
                &[],
                Some("search=Jo%C3%A3o+da+Silva&document=52998224725&q=Jo%C3%A3o&page=1")
            ),
            json!({
                "path": {},
                "query": {
                    "search": ANONYMIZED,
                    "document": ANONYMIZED,
                    "q": ANONYMIZED,
                    "page": "1"
                }
            })
        );
    }

    #[test]
    fn a_repeated_query_parameter_keeps_every_value() {
        assert_eq!(
            params(&[], Some("type=carrier&type=driver&search=a&search=b")),
            json!({
                "path": {},
                "query": {
                    "type": ["carrier", "driver"],
                    "search": [ANONYMIZED, ANONYMIZED]
                }
            })
        );
    }

    #[test]
    fn keeps_at_most_512_characters_of_a_text_and_never_part_of_one() {
        let whole = "ã".repeat(MAX_TEXT);

        assert_eq!(short(&whole), whole);
        assert_eq!(
            short(&format!("{whole}o")),
            format!("{}…", "ã".repeat(MAX_TEXT - 1))
        );
    }

    #[test]
    fn a_nul_character_becomes_the_replacement_character_in_names_and_values() {
        assert_eq!(
            params(&pairs(&[("id", "a\0b")]), Some("na%00me=va%00lue&page=1")),
            json!({
                "path": { "id": "a\u{FFFD}b" },
                "query": { "na\u{FFFD}me": "va\u{FFFD}lue", "page": "1" }
            })
        );
    }

    #[test]
    fn keeps_at_most_50_query_parameters() {
        let query: Vec<String> = (0..60).map(|number| format!("p{number}=1")).collect();

        let kept = params(&[], Some(&query.join("&")));

        assert_eq!(kept["query"].as_object().unwrap().len(), MAX_PARAMS);
        assert_eq!(kept["query"]["p49"], "1");
        assert_eq!(kept["left_out"], 10);
    }

    #[test]
    fn says_how_many_parameters_the_512_characters_left_out() {
        let query = format!("page=1&name={}&type=carrier&&city=1", "a".repeat(600));

        let kept = params(&[], Some(&query));

        assert_eq!(kept["query"].as_object().unwrap().len(), 2);
        assert_eq!(kept["left_out"], 2);
    }

    #[test]
    fn without_parameters_both_groups_are_empty() {
        assert_eq!(params(&[], None), json!({ "path": {}, "query": {} }));
    }
}
