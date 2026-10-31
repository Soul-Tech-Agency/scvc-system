use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, CallerKind, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{definitive_removal, invalid_grant, invalid_request, per_company, remove_row, revoke};
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, RETRY_CONFLICT, RowRemoval,
};
use crate::application::usecases::random_secret;
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, CompanyRemoval, ConnectionCompany, RevokeReason, TokenKind,
};
use crate::enterprise::value_objects::secret::SecretHash;

#[derive(Default)]
pub struct TokenRequest {
    pub grant_type: Option<String>,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub client_id: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
    pub resource: Option<String>,
}

pub struct IssuedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub scope: String,
}

impl fmt::Debug for IssuedTokens {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IssuedTokens")
            .field("expires_in", &self.expires_in)
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
}

pub struct TokenResponse {
    pub data: IssuedTokens,
}

pub struct TokenUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

fn pair(
    connection: &AssistantConnection,
    now: DateTime<Utc>,
) -> Result<(IssuedTokens, Vec<AssistantToken>), UseCaseError> {
    let (access_token, access) =
        AssistantToken::issue(connection.id, TokenKind::Access, &random_secret()?, now);
    let (refresh_token, refresh) =
        AssistantToken::issue(connection.id, TokenKind::Refresh, &random_secret()?, now);
    let scopes: BTreeSet<_> = connection
        .active_companies()
        .map(|company| company.scope)
        .collect();
    Ok((
        IssuedTokens {
            access_token,
            refresh_token,
            expires_in: TokenKind::Access.lifetime().num_seconds(),
            scope: scopes
                .iter()
                .map(|scope| scope.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        },
        vec![access, refresh],
    ))
}

fn member(caller: &Caller, user_id: Uuid) -> Caller {
    Caller::new(caller.request_id(), CallerKind::User(user_id))
}

impl TokenUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: TokenRequest,
    ) -> Result<TokenResponse, UseCaseError> {
        let data = match request.grant_type.as_deref() {
            Some("authorization_code") => self.redeem(caller, request).await?,
            Some("refresh_token") => self.refresh(caller, request).await?,
            _ => return Err(invalid_request("grant_type")),
        };
        Ok(TokenResponse { data })
    }

    async fn redeem(
        &self,
        caller: &Caller,
        request: TokenRequest,
    ) -> Result<IssuedTokens, UseCaseError> {
        let (Some(code), Some(client_id), Some(redirect_uri), Some(verifier)) = (
            request.code,
            request.client_id,
            request.redirect_uri,
            request.code_verifier,
        ) else {
            return Err(invalid_request("code"));
        };
        let now = Utc::now();
        let mut authorization = self
            .assistant_repository
            .find_authorization_by_code(&SecretHash::of(&code))
            .await?
            .ok_or_else(invalid_grant)?;
        let grant = authorization.grant().cloned().ok_or_else(invalid_grant)?;
        let user_id = authorization
            .decision()
            .map(|decision| decision.user_id)
            .ok_or_else(invalid_grant)?;

        if grant.connection_id.is_some() {
            return self.revoke_redeemed(caller, &code, now).await;
        }
        let params = authorization.params();
        if params.client_id != client_id
            || params.redirect_uri != redirect_uri
            || request
                .resource
                .as_deref()
                .is_some_and(|resource| resource != params.resource)
            || !authorization.verifies(&verifier)
        {
            return Err(invalid_grant());
        }
        let eligible = self.companies.companies_of(user_id).await?;
        let companies: Vec<ConnectionCompany> = grant
            .companies
            .iter()
            .filter(|granted| definitive_removal(&eligible, granted.company_id).is_none())
            .map(|granted| ConnectionCompany::new(granted.company_id, granted.scope, now))
            .collect();
        if companies.is_empty() {
            return Err(invalid_grant());
        }

        let connection = AssistantConnection {
            id: Uuid::now_v7(),
            user_id,
            client_id: params.client_id.clone(),
            client_name: params.client_name.clone(),
            redirect_uri: Some(params.redirect_uri.clone()),
            resource: params.resource.clone(),
            created_at: now,
            last_used_at: None,
            last_refreshed_at: None,
            revoked_at: None,
            revoked_reason: None,
            companies,
        };
        let replaced = self
            .assistant_repository
            .find_replaceable(
                user_id,
                &params.client_id,
                &params.redirect_uri,
                &params.resource,
            )
            .await?;
        authorization
            .redeem(connection.id, now)
            .map_err(|_| invalid_grant())?;
        let (issued, tokens) = pair(&connection, now)?;
        let origin = member(caller, user_id);
        let mut actions: Vec<ActionPerformed> = connection
            .active_companies()
            .map(|company| ActionPerformed {
                company_id: Some(company.company_id),
                ..ActionPerformed::new(
                    &origin,
                    "auth.assistant_connection.register",
                    "assistant_connection",
                    connection.id,
                )
                .after(json!({
                    "client_id": connection.client_id,
                    "client_name": connection.client_name,
                    "scope": company.scope.as_str(),
                }))
                .subject_ids([user_id])
            })
            .collect();
        let replaced: Vec<&AssistantConnection> = replaced
            .iter()
            .filter(|previous| connection.replaces(previous))
            .collect();
        for previous in &replaced {
            actions.extend(per_company(
                &origin,
                "auth.assistant_connection.revoke",
                previous,
                Some(json!({ "reason": RevokeReason::Replaced.as_str() })),
            ));
        }
        let replaced: Vec<Uuid> = replaced.iter().map(|previous| previous.id).collect();
        match self
            .assistant_repository
            .redeem_code(&authorization, &connection, &tokens, &replaced, &actions)
            .await
        {
            Err(RepositoryError::Conflict(reason)) if reason == RETRY_CONFLICT => {
                Err(RepositoryError::Conflict(reason).into())
            }
            Err(RepositoryError::Conflict(_)) => self.revoke_redeemed(caller, &code, now).await,
            other => other.map(|()| issued).map_err(Into::into),
        }
    }

    async fn revoke_redeemed(
        &self,
        caller: &Caller,
        code: &str,
        now: DateTime<Utc>,
    ) -> Result<IssuedTokens, UseCaseError> {
        let connection_id = self
            .assistant_repository
            .find_authorization_by_code(&SecretHash::of(code))
            .await?
            .and_then(|authorization| authorization.grant()?.connection_id);
        if let Some(connection_id) = connection_id
            && let Some(connection) = self
                .assistant_repository
                .find_connection(connection_id)
                .await?
        {
            revoke(
                self.assistant_repository.as_ref(),
                caller,
                "auth.assistant_connection.revoke",
                &connection,
                RevokeReason::TokenReuse,
                now,
            )
            .await?;
        }
        Err(invalid_grant())
    }

    async fn refresh(
        &self,
        caller: &Caller,
        request: TokenRequest,
    ) -> Result<IssuedTokens, UseCaseError> {
        let (Some(token), Some(client_id)) = (request.refresh_token, request.client_id) else {
            return Err(invalid_request("refresh_token"));
        };
        let now = Utc::now();
        let (mut stored, mut connection) = self
            .assistant_repository
            .find_token(&SecretHash::of(&token))
            .await?
            .filter(|(stored, connection)| {
                stored.kind == TokenKind::Refresh
                    && !connection.is_revoked()
                    && connection.client_id == client_id
            })
            .ok_or_else(invalid_grant)?;
        if stored.spent_at.is_some() {
            revoke(
                self.assistant_repository.as_ref(),
                caller,
                "auth.assistant_connection.revoke",
                &connection,
                RevokeReason::TokenReuse,
                now,
            )
            .await?;
            return Err(invalid_grant());
        }
        if !stored.is_live(now) {
            return Err(invalid_grant());
        }
        let eligible = self.companies.companies_of(connection.user_id).await?;
        let lost: Vec<RowRemoval> = connection
            .active_companies()
            .filter_map(|company| {
                Some(RowRemoval {
                    connection_id: connection.id,
                    row_id: company.id,
                    only_company: None,
                    reason: definitive_removal(&eligible, company.company_id)?,
                    removed_by: None,
                    removed_at: now,
                })
            })
            .collect();
        for removal in lost {
            let result = remove_row(
                self.assistant_repository.as_ref(),
                caller,
                &connection,
                removal,
            )
            .await?;
            connection.remove_company(
                removal.row_id,
                None,
                removal.reason,
                None,
                removal.removed_at,
            );
            if result == CompanyRemoval::ConnectionRevoked || connection.is_revoked() {
                return Err(invalid_grant());
            }
        }

        let (issued, tokens) = pair(&connection, now)?;
        stored.spent_at = Some(now);
        let actions = per_company(
            &member(caller, connection.user_id),
            "auth.assistant_connection.refresh",
            &connection,
            None,
        );
        match self
            .assistant_repository
            .rotate(&stored, &tokens, &actions)
            .await
        {
            Err(RepositoryError::Conflict(reason)) if reason == RETRY_CONFLICT => {
                Err(RepositoryError::Conflict(reason).into())
            }
            Err(RepositoryError::Conflict(_)) => {
                revoke(
                    self.assistant_repository.as_ref(),
                    caller,
                    "auth.assistant_connection.revoke",
                    &connection,
                    RevokeReason::TokenReuse,
                    now,
                )
                .await?;
                Err(invalid_grant())
            }
            other => other.map(|()| issued).map_err(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{
        CLIENT_ID, REDIRECT_URI, RESOURCE, VERIFIER, allowed_authorization, anonymous,
        assistant_company, authorization_params, connection, connection_in, token,
    };
    use crate::enterprise::entities::assistant_authorization::{
        AssistantAuthorization, GrantCompany,
    };
    use crate::enterprise::entities::assistant_connection::CompanyRemovalReason;
    use crate::enterprise::value_objects::assistant_scope::AssistantScope;

    const CODE: &str = "the-code";

    fn is_invalid_grant(result: &Result<TokenResponse, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invalid_grant",
                ..
            }))
        )
    }

    fn code_request() -> TokenRequest {
        TokenRequest {
            grant_type: Some("authorization_code".to_string()),
            code: Some(CODE.to_string()),
            redirect_uri: Some(REDIRECT_URI.to_string()),
            client_id: Some(CLIENT_ID.to_string()),
            code_verifier: Some(VERIFIER.to_string()),
            resource: Some(RESOURCE.to_string()),
            ..TokenRequest::default()
        }
    }

    fn refresh_request(refresh_token: &str) -> TokenRequest {
        TokenRequest {
            grant_type: Some("refresh_token".to_string()),
            refresh_token: Some(refresh_token.to_string()),
            client_id: Some(CLIENT_ID.to_string()),
            ..TokenRequest::default()
        }
    }

    struct Setup {
        repository: Arc<FakeAssistantRepository>,
        usecase: TokenUseCase,
        authorization: AssistantAuthorization,
        company_id: Uuid,
    }

    fn setup(enabled: bool) -> Setup {
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let authorization = allowed_authorization(user_id, company_id, CODE);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![authorization.clone()],
            vec![],
            vec![],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(company_id, false, enabled)],
            )),
        );
        Setup {
            repository,
            usecase,
            authorization,
            company_id,
        }
    }

    #[tokio::test]
    async fn a_code_with_its_verifier_opens_a_connection_with_both_tokens() {
        let setup = setup(true);

        let issued = setup
            .usecase
            .handle(&anonymous(), code_request())
            .await
            .unwrap()
            .data;

        assert!(issued.access_token.starts_with("sca_"));
        assert!(issued.refresh_token.starts_with("scr_"));
        assert_eq!(issued.expires_in, 3600);
        let connections = setup.repository.connections();
        assert_eq!(connections.len(), 1);
        assert_eq!(connections[0].companies.len(), 1);
        assert_eq!(connections[0].companies[0].company_id, setup.company_id);
        assert_eq!(connections[0].companies[0].scope, AssistantScope::Read);
        assert_eq!(issued.scope, "read");
        let tokens = setup.repository.tokens();
        assert!(tokens.iter().all(|stored| {
            !stored.token_hash.as_str().contains(&issued.access_token)
                && stored.connection_id == connections[0].id
        }));
        assert_eq!(
            setup.repository.actions()[0].action,
            "auth.assistant_connection.register"
        );
        assert!(!format!("{issued:?}").contains(&issued.access_token));
    }

    #[tokio::test]
    async fn a_wrong_verifier_client_redirect_or_resource_is_an_invalid_grant() {
        for request in [
            TokenRequest {
                code_verifier: Some(VERIFIER.replace('d', "e")),
                ..code_request()
            },
            TokenRequest {
                client_id: Some("https://claude.ai/other".to_string()),
                ..code_request()
            },
            TokenRequest {
                redirect_uri: Some("http://localhost:1/callback".to_string()),
                ..code_request()
            },
            TokenRequest {
                resource: Some("https://other.example.com".to_string()),
                ..code_request()
            },
            TokenRequest {
                code: Some("other-code".to_string()),
                ..code_request()
            },
        ] {
            let setup = setup(true);

            let result = setup.usecase.handle(&anonymous(), request).await;

            assert!(is_invalid_grant(&result));
            assert!(setup.repository.connections().is_empty());
        }
    }

    #[tokio::test]
    async fn a_missing_parameter_or_grant_type_is_an_invalid_request() {
        let setup = setup(true);

        for request in [
            TokenRequest {
                code_verifier: None,
                ..code_request()
            },
            TokenRequest {
                grant_type: Some("client_credentials".to_string()),
                ..code_request()
            },
        ] {
            assert!(matches!(
                setup.usecase.handle(&anonymous(), request).await,
                Err(UseCaseError::Domain(DomainError::Invalid { .. }))
            ));
        }
    }

    #[tokio::test]
    async fn the_assistant_turned_off_before_the_exchange_refuses_the_code() {
        let setup = setup(false);

        let result = setup.usecase.handle(&anonymous(), code_request()).await;

        assert!(is_invalid_grant(&result));
        assert!(setup.repository.connections().is_empty());
    }

    #[tokio::test]
    async fn a_code_used_twice_revokes_the_connection_it_opened() {
        let setup = setup(true);
        setup
            .usecase
            .handle(&anonymous(), code_request())
            .await
            .unwrap();

        let again = setup.usecase.handle(&anonymous(), code_request()).await;

        assert!(is_invalid_grant(&again));
        assert!(setup.repository.connections()[0].revoked_at.is_some());
    }

    fn is_retry(result: &Result<TokenResponse, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(reason)))
                if reason == RETRY_CONFLICT
        )
    }

    #[tokio::test]
    async fn an_exchange_the_database_aborted_revokes_nothing_and_can_be_retried() {
        let setup = setup(true);
        setup.repository.abort_next_transaction();

        let aborted = setup.usecase.handle(&anonymous(), code_request()).await;

        assert!(is_retry(&aborted));
        assert!(setup.repository.connections().is_empty());
        assert!(
            setup
                .usecase
                .handle(&anonymous(), code_request())
                .await
                .is_ok()
        );
        assert!(!setup.repository.connections()[0].is_revoked());
    }

    #[tokio::test]
    async fn a_refresh_the_database_aborted_keeps_the_connection_and_can_be_retried() {
        let (repository, usecase, refresh_token, connection) = connected();
        repository.abort_next_transaction();

        let aborted = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await;

        assert!(is_retry(&aborted));
        assert!(!repository.connection(connection.id).unwrap().is_revoked());
        assert!(
            repository
                .tokens()
                .iter()
                .all(|token| token.spent_at.is_none())
        );
        assert!(
            usecase
                .handle(&anonymous(), refresh_request(&refresh_token))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_expired_code_is_an_invalid_grant() {
        let setup = setup(true);
        let mut expired = setup.authorization.clone();
        let late = Utc::now() + TimeDelta::minutes(2);

        assert!(expired.redeem(Uuid::now_v7(), late).is_err());
    }

    #[tokio::test]
    async fn a_code_older_than_sixty_seconds_opens_nothing() {
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let mut authorization =
            AssistantAuthorization::new(authorization_params(), now - TimeDelta::minutes(3))
                .unwrap();
        authorization
            .allow(
                user_id,
                vec![GrantCompany {
                    company_id,
                    scope: AssistantScope::Read,
                }],
                SecretHash::of(CODE),
                now - TimeDelta::seconds(61),
            )
            .unwrap();
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![authorization],
            vec![],
            vec![],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(company_id, false, true)],
            )),
        );

        let result = usecase.handle(&anonymous(), code_request()).await;

        assert!(is_invalid_grant(&result));
        assert!(repository.connections().is_empty());
        assert!(repository.tokens().is_empty());
    }

    #[tokio::test]
    async fn a_member_who_left_the_company_before_the_exchange_gets_no_connection() {
        let setup = setup(true);
        let usecase = TokenUseCase::new(
            setup.repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                setup.authorization.decision().unwrap().user_id,
                vec![assistant_company(Uuid::now_v7(), false, true)],
            )),
        );

        let result = usecase.handle(&anonymous(), code_request()).await;

        assert!(is_invalid_grant(&result));
        assert!(setup.repository.connections().is_empty());
    }

    fn connected() -> (
        Arc<FakeAssistantRepository>,
        TokenUseCase,
        String,
        AssistantConnection,
    ) {
        let connection = connection(Uuid::now_v7(), Uuid::now_v7());
        let (refresh_token, refresh) = token(&connection, TokenKind::Refresh);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![connection.clone()],
            vec![refresh],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                connection.user_id,
                vec![assistant_company(
                    connection.companies[0].company_id,
                    false,
                    true,
                )],
            )),
        );
        (repository, usecase, refresh_token, connection)
    }

    #[tokio::test]
    async fn a_refresh_after_leaving_the_company_or_the_assistant_turned_off_revokes_it() {
        for companies in [vec![], vec![false]] {
            let (repository, _, refresh_token, connection) = connected();
            let usecase = TokenUseCase::new(
                repository.clone(),
                Arc::new(FakeAssistantCompanyDirectory::with(
                    connection.user_id,
                    companies
                        .into_iter()
                        .map(|enabled| {
                            assistant_company(connection.companies[0].company_id, false, enabled)
                        })
                        .collect(),
                )),
            );

            let result = usecase
                .handle(&anonymous(), refresh_request(&refresh_token))
                .await;

            assert!(is_invalid_grant(&result));
            assert!(
                repository
                    .connection(connection.id)
                    .unwrap()
                    .revoked_at
                    .is_some()
            );
            let actions = repository.actions();
            assert_eq!(
                actions[actions.len() - 2].action,
                "auth.assistant_connection.remove_company"
            );
            assert_eq!(
                actions.last().unwrap().after,
                Some(json!({ "reason": "no_company" }))
            );
        }
    }

    #[tokio::test]
    async fn a_refresh_rotates_the_refresh_token() {
        let (repository, usecase, refresh_token, connection) = connected();

        let issued = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await
            .unwrap()
            .data;

        assert_ne!(issued.refresh_token, refresh_token);
        let tokens = repository.tokens();
        assert_eq!(tokens.len(), 3);
        assert!(tokens[0].spent_at.is_some());
        assert!(
            repository
                .connection(connection.id)
                .unwrap()
                .last_refreshed_at
                .is_some()
        );
        assert!(
            usecase
                .handle(&anonymous(), refresh_request(&issued.refresh_token))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn reusing_a_spent_refresh_token_revokes_the_whole_connection() {
        let (repository, usecase, refresh_token, connection) = connected();
        let issued = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await
            .unwrap()
            .data;

        let reused = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await;

        assert!(is_invalid_grant(&reused));
        assert!(
            repository
                .connection(connection.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert!(is_invalid_grant(
            &usecase
                .handle(&anonymous(), refresh_request(&issued.refresh_token))
                .await
        ));
        let action = repository.actions().pop().unwrap();
        assert_eq!(action.action, "auth.assistant_connection.revoke");
        assert_eq!(action.after, Some(json!({ "reason": "token_reuse" })));
    }

    #[tokio::test]
    async fn an_access_token_another_client_or_a_revoked_connection_cannot_refresh() {
        let (repository, usecase, refresh_token, connection) = connected();
        let (access_token, access) = token(&connection, TokenKind::Access);
        let repository_with_access =
            FakeAssistantRepository::with(vec![], vec![connection.clone()], vec![access]);
        let with_access = TokenUseCase::new(
            Arc::new(repository_with_access),
            Arc::new(FakeAssistantCompanyDirectory::default()),
        );

        assert!(is_invalid_grant(
            &with_access
                .handle(&anonymous(), refresh_request(&access_token))
                .await
        ));
        assert!(is_invalid_grant(
            &usecase
                .handle(
                    &anonymous(),
                    TokenRequest {
                        client_id: Some("https://claude.ai/other".to_string()),
                        ..refresh_request(&refresh_token)
                    }
                )
                .await
        ));
        assert!(
            repository
                .connection(connection.id)
                .unwrap()
                .revoked_at
                .is_none()
        );
    }

    fn consented(
        user_id: Uuid,
        companies: &[(Uuid, AssistantScope)],
        code: &str,
    ) -> AssistantAuthorization {
        let mut authorization = AssistantAuthorization::new(
            crate::enterprise::entities::assistant_authorization::AuthorizationParams {
                scopes: vec![AssistantScope::Read, AssistantScope::Full],
                ..authorization_params()
            },
            Utc::now(),
        )
        .unwrap();
        authorization
            .allow(
                user_id,
                companies
                    .iter()
                    .map(|(company_id, scope)| GrantCompany {
                        company_id: *company_id,
                        scope: *scope,
                    })
                    .collect(),
                SecretHash::of(code),
                Utc::now(),
            )
            .unwrap();
        authorization
    }

    #[tokio::test]
    async fn the_exchange_opens_one_row_per_company_still_enabled_each_with_its_scope() {
        let (user_id, farm, merchant, left) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let authorization = consented(
            user_id,
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
                (left, AssistantScope::Read),
            ],
            CODE,
        );
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![authorization],
            vec![],
            vec![],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![
                    assistant_company(farm, true, true),
                    assistant_company(merchant, false, true),
                    assistant_company(left, false, false),
                ],
            )),
        );

        let issued = usecase
            .handle(&anonymous(), code_request())
            .await
            .unwrap()
            .data;

        let connection = &repository.connections()[0];
        let rows: Vec<(Uuid, AssistantScope)> = connection
            .active_companies()
            .map(|company| (company.company_id, company.scope))
            .collect();
        assert_eq!(
            rows,
            [
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read)
            ]
        );
        assert_eq!(issued.scope, "read full");
        let registered: Vec<Option<Uuid>> = repository
            .actions()
            .iter()
            .filter(|action| action.action == "auth.assistant_connection.register")
            .map(|action| action.company_id)
            .collect();
        assert_eq!(registered, [Some(farm), Some(merchant)]);
    }

    #[tokio::test]
    async fn a_code_without_companies_or_with_every_company_gone_opens_nothing() {
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        for (authorization, enabled) in [
            (
                consented(user_id, &[(company_id, AssistantScope::Read)], CODE),
                false,
            ),
            (allowed_authorization(user_id, company_id, CODE), false),
        ] {
            let repository = Arc::new(FakeAssistantRepository::with(
                vec![authorization],
                vec![],
                vec![],
            ));
            let usecase = TokenUseCase::new(
                repository.clone(),
                Arc::new(FakeAssistantCompanyDirectory::with(
                    user_id,
                    vec![assistant_company(company_id, false, enabled)],
                )),
            );

            assert!(is_invalid_grant(
                &usecase.handle(&anonymous(), code_request()).await
            ));
            assert!(repository.connections().is_empty());
        }

        let mut empty = consented(user_id, &[(company_id, AssistantScope::Read)], CODE);
        let mut decision = empty.decision().unwrap().clone();
        decision.grant.as_mut().unwrap().companies.clear();
        empty = AssistantAuthorization::restore(
            crate::enterprise::entities::assistant_authorization::AssistantAuthorizationRecord {
                id: empty.id(),
                params: empty.params().clone(),
                created_at: empty.created_at(),
                expires_at: empty.expires_at(),
                decision: Some(decision),
            },
        )
        .unwrap();
        let repository = Arc::new(FakeAssistantRepository::with(vec![empty], vec![], vec![]));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(company_id, false, true)],
            )),
        );

        assert!(is_invalid_grant(
            &usecase.handle(&anonymous(), code_request()).await
        ));
        assert!(repository.connections().is_empty());
    }

    #[tokio::test]
    async fn the_exchange_replaces_only_the_members_connection_of_the_same_client_redirect_and_resource()
     {
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let previous = connection(user_id, company_id);
        let (old_refresh, old_refresh_token) = token(&previous, TokenKind::Refresh);
        let loopback = AssistantConnection {
            id: Uuid::now_v7(),
            redirect_uri: Some("http://localhost:3118/callback".to_string()),
            ..connection(user_id, company_id)
        };
        let unknown_redirect = AssistantConnection {
            id: Uuid::now_v7(),
            redirect_uri: None,
            ..connection(user_id, company_id)
        };
        let someone_else = connection(Uuid::now_v7(), company_id);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![allowed_authorization(user_id, company_id, CODE)],
            vec![
                previous.clone(),
                loopback.clone(),
                unknown_redirect.clone(),
                someone_else.clone(),
            ],
            vec![old_refresh_token],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(company_id, false, true)],
            )),
        );

        let issued = usecase
            .handle(&anonymous(), code_request())
            .await
            .unwrap()
            .data;

        let replaced = repository.connection(previous.id).unwrap();
        assert_eq!(replaced.revoked_reason, Some(RevokeReason::Replaced));
        for kept in [&loopback, &unknown_redirect, &someone_else] {
            assert!(!repository.connection(kept.id).unwrap().is_revoked());
        }
        assert!(is_invalid_grant(
            &usecase
                .handle(&anonymous(), refresh_request(&old_refresh))
                .await
        ));
        let current = repository.connections().pop().unwrap();
        assert!(!repository.connection(current.id).unwrap().is_revoked());
        assert!(
            usecase
                .handle(&anonymous(), refresh_request(&issued.refresh_token))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_refresh_removes_only_the_lost_companies_and_keeps_the_connection() {
        let (user_id, kept, lost, disabled) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let stored = connection_in(
            user_id,
            &[
                (kept, AssistantScope::Full),
                (lost, AssistantScope::Read),
                (disabled, AssistantScope::Read),
            ],
        );
        let (refresh_token, refresh) = token(&stored, TokenKind::Refresh);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![refresh],
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![
                    assistant_company(kept, true, true),
                    assistant_company(disabled, false, false),
                ],
            )),
        );

        let issued = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await
            .unwrap()
            .data;

        let after = repository.connection(stored.id).unwrap();
        assert!(!after.is_revoked());
        let reasons: Vec<(Uuid, Option<CompanyRemovalReason>)> = after
            .companies
            .iter()
            .map(|company| (company.company_id, company.removed_reason))
            .collect();
        assert_eq!(
            reasons,
            [
                (kept, None),
                (lost, Some(CompanyRemovalReason::MembershipLost)),
                (disabled, Some(CompanyRemovalReason::CompanyDisabled)),
            ]
        );
        assert_eq!(issued.scope, "full");
        let removals: Vec<Option<Uuid>> = repository
            .actions()
            .iter()
            .filter(|action| action.action == "auth.assistant_connection.remove_company")
            .map(|action| action.company_id)
            .collect();
        assert_eq!(removals, [Some(lost), Some(disabled)]);
    }

    #[tokio::test]
    async fn a_reused_code_revokes_only_the_connection_it_opened() {
        let setup = setup(true);
        let user_id = setup.authorization.decision().unwrap().user_id;
        let other = AssistantConnection {
            redirect_uri: Some("http://localhost:3118/callback".to_string()),
            ..connection(user_id, setup.company_id)
        };
        setup
            .usecase
            .handle(&anonymous(), code_request())
            .await
            .unwrap();
        let repository = setup.repository.clone();
        let mut connections = repository.connections();
        connections.push(other.clone());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![repository.authorization(setup.authorization.id()).unwrap()],
            connections,
            repository.tokens(),
        ));
        let usecase = TokenUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(setup.company_id, false, true)],
            )),
        );

        assert!(is_invalid_grant(
            &usecase.handle(&anonymous(), code_request()).await
        ));

        let opened = repository
            .connections()
            .into_iter()
            .find(|connection| connection.id != other.id)
            .unwrap();
        assert_eq!(opened.revoked_reason, Some(RevokeReason::TokenReuse));
        assert!(!repository.connection(other.id).unwrap().is_revoked());
    }

    struct BrokenDirectory;

    #[async_trait::async_trait]
    impl AssistantCompanyDirectory for BrokenDirectory {
        async fn companies_of(
            &self,
            _: Uuid,
        ) -> Result<
            Vec<crate::application::ports::assistant_companies::AssistantCompany>,
            UseCaseError,
        > {
            Err(UseCaseError::Repository(RepositoryError::Conflict(
                "party.members".to_string(),
            )))
        }

        async fn company_names(
            &self,
            _: &[Uuid],
        ) -> Result<
            Vec<crate::application::ports::assistant_companies::AssistantCompanyName>,
            UseCaseError,
        > {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn a_directory_error_on_refresh_removes_nothing_and_spends_nothing() {
        let (repository, _, refresh_token, connection) = connected();
        let usecase = TokenUseCase::new(repository.clone(), Arc::new(BrokenDirectory));

        let result = usecase
            .handle(&anonymous(), refresh_request(&refresh_token))
            .await;

        assert!(matches!(result, Err(UseCaseError::Repository(_))));
        let after = repository.connection(connection.id).unwrap();
        assert!(!after.is_revoked());
        assert!(after.companies.iter().all(|company| company.is_active()));
        assert!(
            repository
                .tokens()
                .iter()
                .all(|token| token.spent_at.is_none())
        );
        assert!(repository.actions().is_empty());
    }
}
