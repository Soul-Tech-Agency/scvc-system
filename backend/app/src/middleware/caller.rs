use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::CONTENT_LENGTH;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use shared_kernel::http::{ActorUse, CompanyRejection, error_response};
use shared_kernel::value_objects::{CompanyKind, IMPLIED_PERMISSIONS, effective_codes};
use shared_kernel::{Actor, AssistantReach, Caller, CallerKind, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::assistant_gate::{self, Scope};
use crate::assistant_operations::{Operation, Operations, Parameters};
use crate::middleware::assistant_rate_limit::{self, MinuteBudget};
use crate::middleware::audit::{RecordSlot, RecordedCompany};
use crate::middleware::authentication::{AssistantCompany, Identity};
use crate::middleware::client_ip;
use crate::middleware::company_kind::ActiveCompanyKind;
use crate::middleware::request_id::RequestId;

const COMPANY_HEADER: &str = "x-company-id";
pub const COMPANY_LIST: &str = "app_assistant_company_list";
const COMPANY_REQUIRED_MESSAGE: &str = "Informe a empresa desta solicitação.";
const GENERIC_FORBIDDEN_MESSAGE: &str = "Você não tem permissão para esta ação.";
const ASSISTANT_FORBIDDEN_MESSAGE: &str =
    "Você não tem permissão para esta operação. Peça acesso ao administrador da empresa.";
const DENIAL_BODY_LIMIT: usize = 64 * 1024;

#[derive(Clone)]
pub struct Identify {
    pool: PgPool,
    operations: Arc<Operations>,
    refusals: MinuteBudget,
    company_lists: MinuteBudget,
}

impl Identify {
    pub fn new(pool: PgPool, operations: Arc<Operations>) -> Self {
        Self {
            pool,
            operations,
            refusals: MinuteBudget::new(),
            company_lists: MinuteBudget::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AssistantCall {
    pub scope: Scope,
    pub operation: Arc<Operation>,
    pub parameters: Parameters,
}

#[derive(Debug, Clone)]
pub struct ConnectionCompanies {
    pub user_id: Uuid,
    pub companies: Vec<(Uuid, String)>,
}

fn operation_of(
    operations: &Operations,
    request: &Request,
) -> Option<(Arc<Operation>, Parameters)> {
    request
        .extensions()
        .get::<MatchedPath>()
        .and_then(|template| {
            operations.of_route(
                request.method().as_str(),
                template.as_str(),
                request.uri().path(),
            )
        })
}

fn assistant_call(
    scope: Scope,
    found: Option<(Arc<Operation>, Parameters)>,
) -> Result<AssistantCall, assistant_gate::Refusal> {
    assistant_gate::admits(scope, found.as_ref().map(|(operation, _)| &**operation))?;
    let (operation, parameters) = found.ok_or(assistant_gate::Refusal::Closed)?;
    Ok(AssistantCall {
        scope,
        operation,
        parameters,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompanyRefusal {
    Malformed,
    Required,
    Outside,
}

impl IntoResponse for CompanyRefusal {
    fn into_response(self) -> Response {
        match self {
            Self::Malformed => error_response(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Requisição inválida.",
            ),
            Self::Required => error_response(
                StatusCode::BAD_REQUEST,
                "assistant_company_required",
                COMPANY_REQUIRED_MESSAGE,
            ),
            Self::Outside => UseCaseError::NotFound("company").into_response(),
        }
    }
}

fn assistant_company_header(headers: &HeaderMap) -> Result<Option<Uuid>, CompanyRefusal> {
    let mut values = headers.get_all(COMPANY_HEADER).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(CompanyRefusal::Malformed);
    }
    value
        .to_str()
        .ok()
        .and_then(|value| Uuid::try_parse(value.trim()).ok())
        .map(Some)
        .ok_or(CompanyRefusal::Malformed)
}

fn pick<'a>(
    headers: &HeaderMap,
    write: bool,
    ever_multi_company: bool,
    companies: &'a [AssistantCompany],
) -> Result<&'a AssistantCompany, CompanyRefusal> {
    match assistant_company_header(headers)? {
        Some(company_id) => companies
            .iter()
            .find(|company| company.company_id == company_id)
            .ok_or(CompanyRefusal::Outside),
        None if write && ever_multi_company => Err(CompanyRefusal::Required),
        None => match companies {
            [only] => Ok(only),
            _ => Err(CompanyRefusal::Required),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    Membership,
    Enablement,
}

enum ActiveCompany {
    None,
    Resolved(Actor, CompanyKind),
    Rejected(CompanyRejection),
}

enum Rejection {
    KeyWithoutCompany,
    Repository(RepositoryError),
}

impl From<RepositoryError> for Rejection {
    fn from(error: RepositoryError) -> Self {
        Rejection::Repository(error)
    }
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Rejection::KeyWithoutCompany => UseCaseError::Unauthenticated.into_response(),
            Rejection::Repository(error) => UseCaseError::Repository(error).into_response(),
        }
    }
}

fn with_caller(mut response: Response, caller: &Caller) -> Response {
    response.extensions_mut().insert(caller.clone());
    response
}

pub async fn identify(State(state): State<Identify>, mut request: Request, next: Next) -> Response {
    let request_id = request.extensions().get::<RequestId>().map(|id| id.0);
    let identity = request
        .extensions()
        .get::<Identity>()
        .cloned()
        .unwrap_or(Identity::Anonymous);
    let caller = match &identity {
        Identity::Assistant { connection_id, .. } => {
            Caller::new(request_id, caller_kind(&identity))
                .with_assistant_connection(*connection_id)
        }
        _ => Caller::new(request_id, caller_kind(&identity)),
    };
    let slot = request.extensions().get::<RecordSlot>().cloned();
    let record = |company: RecordedCompany| {
        if let Some(slot) = &slot {
            slot.fill(&caller, company);
        }
    };
    if let Identity::Integration { company_id, .. } = &identity {
        record(RecordedCompany::Always(*company_id));
    }

    if let Some(ip) = client_ip::of(&request) {
        request.extensions_mut().insert(auth::ClientIp(ip));
    }

    if let Identity::Assistant {
        user_id,
        connection_id,
        ever_multi_company,
        companies,
    } = identity
    {
        let assistant = Assistant {
            request_id,
            user_id,
            connection_id,
            ever_multi_company,
            companies,
        };
        let response = assistant
            .identify(&state, request, next, caller.clone(), record)
            .await;
        return assistant_denial(response).await;
    }

    if let Identity::User { session_id, .. } = identity {
        request
            .extensions_mut()
            .insert(auth::CurrentSession(session_id));
    }

    let actor = match active_company(&state.pool, request_id, &identity, request.headers()).await {
        Ok(actor) => actor,
        Err(rejection) => {
            record(RecordedCompany::None);
            return with_caller(rejection.into_response(), &caller);
        }
    };

    request.extensions_mut().insert(caller.clone());
    let actor = match actor {
        ActiveCompany::None => {
            record(RecordedCompany::None);
            None
        }
        ActiveCompany::Rejected(rejection) => {
            record(RecordedCompany::None);
            request.extensions_mut().insert(rejection);
            None
        }
        ActiveCompany::Resolved(actor, kind) => {
            let actor_use = ActorUse::default();
            record(RecordedCompany::WhenUsed(
                actor.company_id(),
                actor_use.clone(),
            ));
            request.extensions_mut().insert(actor.clone());
            request.extensions_mut().insert(actor_use.clone());
            request.extensions_mut().insert(ActiveCompanyKind(kind));
            request.extensions_mut().insert(kind);
            Some((actor, actor_use))
        }
    };

    run(next, request, caller, actor).await
}

/// AC-3 (user, 2026-12-12): the assistant gets the same 403 `forbidden`, but the generic denial
/// tells the member whom to ask. Specific refusals (employees' data, purges, …) keep their text.
async fn assistant_denial(response: Response) -> Response {
    if response.status() != StatusCode::FORBIDDEN {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, DENIAL_BODY_LIMIT).await else {
        let mut denial = error_response(
            StatusCode::FORBIDDEN,
            "forbidden",
            ASSISTANT_FORBIDDEN_MESSAGE,
        );
        *denial.extensions_mut() = parts.extensions;
        return denial;
    };
    let mut answer: Value = match serde_json::from_slice(&bytes) {
        Ok(answer) => answer,
        Err(_) => return Response::from_parts(parts, Body::from(bytes)),
    };
    let Some(error) = answer.get_mut("error").and_then(Value::as_object_mut) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if error.get("code").and_then(Value::as_str) != Some("forbidden")
        || error.get("message").and_then(Value::as_str) != Some(GENERIC_FORBIDDEN_MESSAGE)
    {
        return Response::from_parts(parts, Body::from(bytes));
    }
    error.insert(
        "message".to_string(),
        Value::from(ASSISTANT_FORBIDDEN_MESSAGE),
    );
    parts.headers.remove(CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(answer.to_string()))
}

async fn run(
    next: Next,
    request: Request,
    caller: Caller,
    actor: Option<(Actor, ActorUse)>,
) -> Response {
    let mut response = next.run(request).await;
    response.extensions_mut().insert(caller);
    if let Some((actor, actor_use)) = actor
        && actor_use.is_used()
    {
        response.extensions_mut().insert(actor);
    }
    response
}

struct Assistant {
    request_id: Option<Uuid>,
    user_id: Uuid,
    connection_id: Uuid,
    ever_multi_company: bool,
    companies: Vec<AssistantCompany>,
}

impl Assistant {
    async fn identify(
        self,
        state: &Identify,
        mut request: Request,
        next: Next,
        caller: Caller,
        record: impl Fn(RecordedCompany),
    ) -> Response {
        let found = operation_of(&state.operations, &request);
        if found
            .as_ref()
            .is_some_and(|(operation, _)| operation.id == COMPANY_LIST)
        {
            record(RecordedCompany::None);
            if !state.company_lists.allow(self.connection_id) {
                return with_caller(
                    assistant_rate_limit::too_many(assistant_rate_limit::WINDOW),
                    &caller,
                );
            }
            request.extensions_mut().insert(caller.clone());
            request.extensions_mut().insert(ConnectionCompanies {
                user_id: self.user_id,
                companies: self
                    .companies
                    .iter()
                    .map(|company| (company.company_id, company.scope.clone()))
                    .collect(),
            });
            return run(next, request, caller, None).await;
        }

        let write = !matches!(*request.method(), Method::GET | Method::HEAD);
        let company = match pick(
            request.headers(),
            write,
            self.ever_multi_company,
            &self.companies,
        ) {
            Ok(company) => company,
            Err(refusal) => {
                record(RecordedCompany::None);
                if !state.refusals.allow(self.user_id) {
                    return with_caller(
                        assistant_rate_limit::too_many(assistant_rate_limit::WINDOW),
                        &caller,
                    );
                }
                return with_caller(refusal.into_response(), &caller);
            }
        };
        let scope = Scope::of(&company.scope);
        let call = match assistant_call(scope, found) {
            Ok(call) => call,
            Err(refusal) => {
                record(RecordedCompany::Always(company.company_id));
                return with_caller(refusal.into_response(), &caller);
            }
        };

        let (actor, kind) = match self.actor(&state.pool, company, scope).await {
            Ok(Ok(resolved)) => resolved,
            Ok(Err(lost)) => {
                record(RecordedCompany::None);
                let response = self.remove(&state.pool, company, lost).await;
                return with_caller(response, &caller);
            }
            Err(error) => {
                record(RecordedCompany::Always(company.company_id));
                return with_caller(UseCaseError::Repository(error).into_response(), &caller);
            }
        };
        record(RecordedCompany::Always(company.company_id));
        if let Err(error) = auth::record_assistant_company_use(&state.pool, company.row_id).await {
            tracing::error!(connection_id = %self.connection_id, %error, "assistant company use not recorded");
        }

        request.extensions_mut().insert(call);
        request.extensions_mut().insert(caller.clone());
        let actor_use = ActorUse::default();
        request.extensions_mut().insert(actor.clone());
        request.extensions_mut().insert(actor_use.clone());
        request.extensions_mut().insert(ActiveCompanyKind(kind));
        request.extensions_mut().insert(kind);
        run(next, request, caller, Some((actor, actor_use))).await
    }

    async fn actor(
        &self,
        pool: &PgPool,
        company: &AssistantCompany,
        scope: Scope,
    ) -> Result<Result<(Actor, CompanyKind), Lost>, RepositoryError> {
        let Some(membership) =
            party::find_membership(pool, company.company_id, self.user_id).await?
        else {
            return Ok(Err(Lost::Membership));
        };
        let enabled = party::find_assistant_companies(pool, self.user_id)
            .await?
            .iter()
            .any(|found| found.company_id == company.company_id && found.assistant_enabled);
        if !enabled {
            return Ok(Err(Lost::Enablement));
        }
        let follows_the_member = scope.follows_the_member();
        let permissions = assistant_permissions(
            &membership.permissions,
            membership.owner,
            follows_the_member,
            &company.permissions,
            IMPLIED_PERMISSIONS,
        );
        Ok(Ok((
            Actor::assistant(
                self.request_id,
                self.user_id,
                company.company_id,
                follows_the_member && membership.owner,
                permissions,
                assistant_reach(follows_the_member, &company.permissions),
                self.connection_id,
            ),
            membership.company_kind,
        )))
    }

    async fn remove(&self, pool: &PgPool, company: &AssistantCompany, lost: Lost) -> Response {
        let reason = match lost {
            Lost::Membership => auth::AssistantCompanyRemovalReason::MembershipLost,
            Lost::Enablement => auth::AssistantCompanyRemovalReason::CompanyDisabled,
        };
        match auth::remove_assistant_connection_company(
            pool.clone(),
            self.request_id,
            self.connection_id,
            company.row_id,
            reason,
        )
        .await
        {
            Ok(auth::AssistantCompanyRemoval::ConnectionRevoked) => {
                UseCaseError::Unauthenticated.into_response()
            }
            Ok(
                auth::AssistantCompanyRemoval::Removed | auth::AssistantCompanyRemoval::NotActive,
            ) => CompanyRefusal::Outside.into_response(),
            Err(error) => error.into_response(),
        }
    }
}

fn assistant_reach(
    follows_the_member: bool,
    scope_permissions: &BTreeSet<String>,
) -> AssistantReach {
    if follows_the_member {
        AssistantReach::Member
    } else {
        AssistantReach::Only(scope_permissions.clone())
    }
}

fn assistant_permissions(
    granted: &BTreeSet<String>,
    owner: bool,
    follows_the_member: bool,
    scope_permissions: &BTreeSet<String>,
    implications: &[(&str, &[&str])],
) -> BTreeSet<String> {
    if !follows_the_member && owner {
        return scope_permissions.clone();
    }
    let granted: Vec<&String> = granted.iter().collect();
    let effective = effective_codes(&granted, implications);
    if follows_the_member {
        effective
    } else {
        effective.intersection(scope_permissions).cloned().collect()
    }
}

fn caller_kind(identity: &Identity) -> CallerKind {
    match identity {
        Identity::Anonymous => CallerKind::Anonymous,
        Identity::User { user_id, .. } | Identity::Assistant { user_id, .. } => {
            CallerKind::User(*user_id)
        }
        Identity::Integration { key_id, .. } => CallerKind::Integration(*key_id),
    }
}

async fn active_company(
    pool: &PgPool,
    request_id: Option<Uuid>,
    identity: &Identity,
    headers: &HeaderMap,
) -> Result<ActiveCompany, Rejection> {
    match identity {
        Identity::Anonymous | Identity::Assistant { .. } => Ok(ActiveCompany::None),
        Identity::User { user_id, .. } => {
            let company_id = match company_header(headers) {
                Ok(Some(company_id)) => company_id,
                Ok(None) => return Ok(ActiveCompany::None),
                Err(rejection) => return Ok(ActiveCompany::Rejected(rejection)),
            };
            Ok(
                match party::find_membership(pool, company_id, *user_id).await? {
                    Some(membership) => ActiveCompany::Resolved(
                        Actor::user(
                            request_id,
                            *user_id,
                            company_id,
                            membership.owner,
                            membership.permissions,
                        ),
                        membership.company_kind,
                    ),
                    None => ActiveCompany::Rejected(CompanyRejection::NotAMember),
                },
            )
        }
        Identity::Integration {
            key_id,
            company_id,
            permissions,
        } => {
            let company = party::find_companies(pool, &[*company_id])
                .await?
                .into_iter()
                .next()
                .ok_or(Rejection::KeyWithoutCompany)?;
            Ok(ActiveCompany::Resolved(
                Actor::integration(request_id, *key_id, *company_id, permissions.clone()),
                company.kind,
            ))
        }
    }
}

fn company_header(headers: &HeaderMap) -> Result<Option<Uuid>, CompanyRejection> {
    headers
        .get(COMPANY_HEADER)
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(|value| Uuid::try_parse(value.trim()).ok())
                .ok_or(CompanyRejection::MalformedHeader)
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(value: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(value) = value {
            headers.insert(COMPANY_HEADER, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    fn codes(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn read_scope() -> BTreeSet<String> {
        auth::assistant_scope_permissions()
            .into_iter()
            .find(|(scope, _)| *scope == "read")
            .map(|(_, permissions)| codes(permissions))
            .unwrap()
    }

    fn assistant_actor(permissions: BTreeSet<String>) -> Actor {
        Actor::assistant(
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            false,
            permissions,
            assistant_reach(false, &read_scope()),
            Uuid::now_v7(),
        )
    }

    #[test]
    fn a_read_connection_reaches_what_its_scope_lists_even_when_the_member_holds_nothing() {
        let actor = assistant_actor(assistant_permissions(
            &BTreeSet::new(),
            false,
            false,
            &read_scope(),
            IMPLIED_PERMISSIONS,
        ));

        assert!(!actor.has("quote:read"));
        assert!(actor.scope_allows("quote:read"));
        assert!(!actor.scope_allows("quote:create"));
    }

    #[test]
    fn a_connection_that_follows_the_member_reaches_all_and_ignores_its_empty_list() {
        assert_eq!(
            assistant_reach(true, &BTreeSet::new()),
            AssistantReach::Member
        );
    }

    #[test]
    fn a_read_connection_of_a_member_who_watches_cameras_reads_them_but_does_not_watch() {
        let actor = assistant_actor(assistant_permissions(
            &codes(&["camera:watch"]),
            false,
            false,
            &read_scope(),
            IMPLIED_PERMISSIONS,
        ));

        assert!(actor.has("camera:read"));
        assert!(!actor.has("camera:watch"));
    }

    #[test]
    fn only_a_full_connection_of_a_member_who_holds_it_negotiates_prices() {
        let negotiates = |granted: &[&str], owner: bool, follows_the_member: bool| {
            assistant_permissions(
                &codes(granted),
                owner,
                follows_the_member,
                &read_scope(),
                IMPLIED_PERMISSIONS,
            )
            .contains("price:negotiate")
        };

        assert!(negotiates(&["price:negotiate"], false, true));
        assert!(!negotiates(&["purchase:create"], false, true));
        assert!(!negotiates(&["price:negotiate"], false, false));
        assert!(!negotiates(&[], true, false));
    }

    #[test]
    fn a_connection_never_gets_the_pay_its_member_lost_and_hides_none_itself() {
        for follows_the_member in [true, false] {
            let permissions = assistant_permissions(
                &codes(&["title_without_salary:read"]),
                false,
                follows_the_member,
                &read_scope(),
                IMPLIED_PERMISSIONS,
            );

            assert!(!permissions.contains("title:read"));
            assert!(!permissions.contains("salary:read"));
            assert!(!assistant_actor(permissions).hides_pay());
        }
    }

    #[test]
    fn an_implication_never_brings_back_a_code_the_assistant_is_never_granted() {
        let never_granted = auth::ASSISTANT_NEVER_GRANTED
            .iter()
            .map(|prefix| format!("{prefix}read"))
            .find(|code| code == "member:read")
            .unwrap();
        let implications: &[(&str, &[&str])] = &[("camera:watch", &["member:read"])];

        let permissions = assistant_permissions(
            &codes(&["camera:watch"]),
            false,
            false,
            &read_scope(),
            implications,
        );
        let actor = assistant_actor(permissions.clone());

        assert!(!permissions.contains(&never_granted));
        assert!(!actor.has(&never_granted));
    }

    #[test]
    fn reads_the_company_header_as_a_uuid() {
        let id = Uuid::now_v7();

        assert!(matches!(
            company_header(&headers(Some(&id.to_string()))),
            Ok(Some(found)) if found == id
        ));
        assert!(matches!(company_header(&headers(None)), Ok(None)));
    }

    #[test]
    fn a_company_header_that_is_not_a_uuid_is_rejected() {
        for value in ["", "42", "not-a-uuid"] {
            assert!(
                matches!(
                    company_header(&headers(Some(value))),
                    Err(CompanyRejection::MalformedHeader)
                ),
                "{value}"
            );
        }
    }

    fn company(scope: &str) -> AssistantCompany {
        AssistantCompany {
            row_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            scope: scope.to_string(),
            permissions: Default::default(),
        }
    }

    #[test]
    fn the_assistant_names_its_company_once_and_as_a_uuid() {
        let id = Uuid::now_v7();
        let mut twice = headers(Some(&id.to_string()));
        twice.append(
            COMPANY_HEADER,
            HeaderValue::from_str(&id.to_string()).unwrap(),
        );

        assert_eq!(assistant_company_header(&headers(None)), Ok(None));
        assert_eq!(
            assistant_company_header(&headers(Some(&id.to_string()))),
            Ok(Some(id))
        );
        assert_eq!(
            assistant_company_header(&headers(Some(&id.to_string().to_uppercase()))),
            Ok(Some(id))
        );
        assert_eq!(
            assistant_company_header(&twice),
            Err(CompanyRefusal::Malformed)
        );
        for value in [
            "",
            "42",
            "not-a-uuid",
            &format!("{id},{id}"),
            &format!("{id}, {}", Uuid::now_v7()),
        ] {
            assert_eq!(
                assistant_company_header(&headers(Some(value))),
                Err(CompanyRefusal::Malformed),
                "{value}"
            );
        }
    }

    #[test]
    fn a_named_company_is_picked_only_among_the_active_ones() {
        let (a, b) = (company("full"), company("read"));
        let companies = [a.clone(), b.clone()];
        let named = |id: Uuid| headers(Some(&id.to_string()));

        for write in [false, true] {
            assert_eq!(pick(&named(a.company_id), write, true, &companies), Ok(&a));
            assert_eq!(pick(&named(b.company_id), write, true, &companies), Ok(&b));
            assert_eq!(
                pick(&named(Uuid::now_v7()), write, true, &companies),
                Err(CompanyRefusal::Outside)
            );
        }
        assert_eq!(
            pick(&headers(Some("x")), false, false, std::slice::from_ref(&a)),
            Err(CompanyRefusal::Malformed)
        );
    }

    #[test]
    fn without_the_header_only_a_connection_that_never_had_several_companies_gets_its_one() {
        let only = company("full");
        let one = [only.clone()];
        let several = [company("full"), company("read")];
        let none = headers(None);

        assert_eq!(pick(&none, false, false, &one), Ok(&only));
        assert_eq!(pick(&none, true, false, &one), Ok(&only));
        assert_eq!(pick(&none, false, true, &one), Ok(&only));
        assert_eq!(pick(&none, true, true, &one), Err(CompanyRefusal::Required));
        for write in [false, true] {
            assert_eq!(
                pick(&none, write, true, &several),
                Err(CompanyRefusal::Required)
            );
        }
    }

    #[tokio::test]
    async fn refusals_without_a_company_answer_their_own_bodies() {
        let body = |refusal: CompanyRefusal| async move {
            let response = refusal.into_response();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, String::from_utf8(bytes.to_vec()).unwrap())
        };

        assert_eq!(
            body(CompanyRefusal::Malformed).await,
            (
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"bad_request","message":"Requisição inválida."}}"#.to_string()
            )
        );
        assert_eq!(
            body(CompanyRefusal::Required).await,
            (
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"assistant_company_required","message":"Informe a empresa desta solicitação."}}"#.to_string()
            )
        );
        assert_eq!(
            body(CompanyRefusal::Outside).await,
            body_of_unknown_record().await
        );
    }

    async fn denial_of(response: Response) -> (StatusCode, Value, Option<Caller>) {
        let response = assistant_denial(response).await;
        let status = response.status();
        let caller = response.extensions().get::<Caller>().cloned();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap(), caller)
    }

    #[tokio::test]
    async fn the_generic_denial_the_assistant_gets_tells_it_whom_to_ask() {
        let caller = Caller::new(None, CallerKind::Anonymous);
        let mut response = UseCaseError::Forbidden("transaction:read").into_response();
        response.extensions_mut().insert(caller.clone());

        let (status, answer, kept) = denial_of(response).await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(answer["error"]["code"], "forbidden");
        assert_eq!(
            answer["error"]["message"],
            "Você não tem permissão para esta operação. Peça acesso ao administrador da empresa."
        );
        assert_eq!(kept, Some(caller));
    }

    #[tokio::test]
    async fn the_generic_denial_copy_is_the_shared_kernel_s_text() {
        let response = UseCaseError::Forbidden("x").into_response();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let answer: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(answer["error"]["message"], GENERIC_FORBIDDEN_MESSAGE);
    }

    #[tokio::test]
    async fn the_assistant_s_specific_refusals_keep_their_text() {
        for refusal in [
            assistant_gate::Refusal::EmployeeData,
            assistant_gate::Refusal::Purge,
        ] {
            let expected = denial_of(refusal.into_response()).await.1;
            let response = refusal.into_response();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let original: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(expected, original, "{refusal:?}");
        }
        let (status, answer, _) =
            denial_of(UseCaseError::NotFound("partner").into_response()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(answer["error"]["code"], "not_found");
    }

    async fn body_of_unknown_record() -> (StatusCode, String) {
        let response = UseCaseError::NotFound("partner").into_response();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[test]
    fn the_caller_kind_follows_the_identity() {
        let (user_id, key_id) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(caller_kind(&Identity::Anonymous), CallerKind::Anonymous);
        assert_eq!(
            caller_kind(&Identity::User {
                user_id,
                session_id: Uuid::now_v7()
            }),
            CallerKind::User(user_id)
        );
        assert_eq!(
            caller_kind(&Identity::Integration {
                key_id,
                company_id: Uuid::now_v7(),
                permissions: Default::default(),
            }),
            CallerKind::Integration(key_id)
        );
    }
}
