use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use super::{AssistantPolicy, redirect};
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::application::usecases::{conflict, random_secret};
use crate::enterprise::value_objects::assistant_scope::AssistantScope;

pub enum Decision {
    Allow { company_id: Uuid, scope: String },
    Deny,
}

pub struct DecideAuthorizationRequest {
    pub id: Uuid,
    pub decision: Decision,
}

pub struct DecideAuthorizationResponse {
    pub data: String,
}

pub struct DecideAuthorizationUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
    policy: AssistantPolicy,
}

impl DecideAuthorizationUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
        policy: AssistantPolicy,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
            policy,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: DecideAuthorizationRequest,
    ) -> Result<DecideAuthorizationResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let now = Utc::now();
        let mut authorization = self
            .assistant_repository
            .find_authorization(request.id)
            .await?
            .filter(|authorization| authorization.is_pending(now))
            .ok_or(UseCaseError::NotFound("assistant_authorization"))?;
        let issuer = self.policy.issuer.as_str();
        let state = authorization.params().state.clone();

        let (pairs, action) = match request.decision {
            Decision::Allow { company_id, scope } => {
                let scope = AssistantScope::parse_offered(&scope)?;
                let company = self
                    .companies
                    .companies_of(user_id)
                    .await?
                    .into_iter()
                    .find(|company| company.company_id == company_id)
                    .ok_or(UseCaseError::Forbidden("member"))?;
                if !company.assistant_enabled {
                    return Err(conflict(
                        "assistant_disabled",
                        "O assistente foi desativado nesta companhia. Escolha outra.",
                    ));
                }
                let code = random_secret()?;
                authorization.allow(user_id, company_id, scope, code.hash(), now)?;
                let origin = Actor::user(
                    caller.request_id(),
                    user_id,
                    company_id,
                    company.owner,
                    BTreeSet::new(),
                );
                let action = ActionPerformed::new(
                    &origin,
                    "auth.assistant_authorization.allow",
                    "assistant_authorization",
                    authorization.id(),
                )
                .after(json!({
                    "client_id": authorization.params().client_id,
                    "scope": scope.as_str(),
                }))
                .subject_ids([user_id]);
                (vec![("code", code.as_str().to_string())], action)
            }
            Decision::Deny => {
                authorization.deny(user_id, now)?;
                let action = ActionPerformed::new(
                    caller,
                    "auth.assistant_authorization.deny",
                    "assistant_authorization",
                    authorization.id(),
                )
                .after(json!({ "client_id": authorization.params().client_id }))
                .subject_ids([user_id]);
                (vec![("error", "access_denied".to_string())], action)
            }
        };
        self.assistant_repository
            .decide_authorization(&authorization, &action)
            .await?;

        let mut pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        pairs.push(("iss", issuer));
        if let Some(state) = state.as_deref() {
            pairs.push(("state", state));
        }
        Ok(DecideAuthorizationResponse {
            data: redirect(&authorization.params().redirect_uri, &pairs),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::assistant_companies::AssistantCompany;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{
        REDIRECT_URI, assistant_company, authorization_params, pending_authorization, policy,
        user_caller,
    };
    use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
    use crate::enterprise::value_objects::secret::SecretHash;

    struct Setup {
        user_id: Uuid,
        authorization: AssistantAuthorization,
        repository: Arc<FakeAssistantRepository>,
        usecase: DecideAuthorizationUseCase,
    }

    fn setup(companies: Vec<AssistantCompany>) -> Setup {
        let user_id = Uuid::now_v7();
        let authorization = pending_authorization();
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![authorization.clone()],
            vec![],
            vec![],
        ));
        let usecase = DecideAuthorizationUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(user_id, companies)),
            policy(),
        );
        Setup {
            user_id,
            authorization,
            repository,
            usecase,
        }
    }

    fn allow(company_id: Uuid) -> Decision {
        Decision::Allow {
            company_id,
            scope: "read".to_string(),
        }
    }

    #[tokio::test]
    async fn allowing_sends_the_client_a_code_bound_to_the_company() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![assistant_company(company_id, false, true)]);

        let to = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision: allow(company_id),
                },
            )
            .await
            .unwrap()
            .data;

        let code = to
            .strip_prefix(&format!("{REDIRECT_URI}?code="))
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        assert!(to.ends_with("&iss=https%3A%2F%2Fapi.example.com&state=xyz"));
        let stored = setup
            .repository
            .authorization(setup.authorization.id())
            .unwrap();
        let grant = stored.grant().unwrap();
        assert_eq!(grant.company_id, company_id);
        assert_eq!(grant.code_hash, SecretHash::of(code));
        let action = &setup.repository.actions()[0];
        assert_eq!(action.action, "auth.assistant_authorization.allow");
        assert_eq!(action.company_id, Some(company_id));
        assert!(!format!("{action:?}").contains(code));
    }

    #[tokio::test]
    async fn denying_sends_the_client_access_denied() {
        let setup = setup(vec![]);

        let to = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision: Decision::Deny,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            to,
            format!(
                "{REDIRECT_URI}?error=access_denied&iss=https%3A%2F%2Fapi.example.com&state=xyz"
            )
        );
        assert!(
            setup
                .repository
                .authorization(setup.authorization.id())
                .unwrap()
                .grant()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_company_where_the_assistant_is_off_is_refused() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![assistant_company(company_id, true, false)]);

        let result = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision: allow(company_id),
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "assistant_disabled",
                ..
            })
        ));
        assert!(setup.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_company_the_member_is_not_in_is_forbidden() {
        let setup = setup(vec![assistant_company(Uuid::now_v7(), false, true)]);

        let result = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision: allow(Uuid::now_v7()),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("member"))));
    }

    #[tokio::test]
    async fn an_unknown_scope_is_invalid() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![assistant_company(company_id, false, true)]);

        let result = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision: Decision::Allow {
                        company_id,
                        scope: "staff".to_string(),
                    },
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
    }

    #[tokio::test]
    async fn a_request_is_decided_only_once() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![assistant_company(company_id, false, true)]);
        let caller = user_caller(setup.user_id);
        let decide = |decision| {
            setup.usecase.handle(
                &caller,
                DecideAuthorizationRequest {
                    id: setup.authorization.id(),
                    decision,
                },
            )
        };
        decide(Decision::Deny).await.unwrap();

        assert!(matches!(
            decide(allow(company_id)).await,
            Err(UseCaseError::NotFound("assistant_authorization"))
        ));
    }

    #[tokio::test]
    async fn a_request_older_than_ten_minutes_cannot_be_decided() {
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let expired = AssistantAuthorization::new(
            authorization_params(),
            Utc::now() - chrono::TimeDelta::minutes(10) - chrono::TimeDelta::seconds(1),
        )
        .unwrap();
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![expired.clone()],
            vec![],
            vec![],
        ));
        let usecase = DecideAuthorizationUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(
                user_id,
                vec![assistant_company(company_id, false, true)],
            )),
            policy(),
        );

        for decision in [allow(company_id), Decision::Deny] {
            assert!(matches!(
                usecase
                    .handle(
                        &user_caller(user_id),
                        DecideAuthorizationRequest {
                            id: expired.id(),
                            decision,
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("assistant_authorization"))
            ));
        }
        assert!(repository.actions().is_empty());
    }
}
