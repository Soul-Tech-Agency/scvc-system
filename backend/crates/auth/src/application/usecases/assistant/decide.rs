use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, DomainError, UseCaseError};
use uuid::Uuid;

use super::{AssistantPolicy, redirect};
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::application::usecases::{conflict, random_secret};
use crate::enterprise::entities::assistant_authorization::GrantCompany;
use crate::enterprise::value_objects::assistant_scope::AssistantScope;

pub enum Decision {
    Allow { companies: Vec<(Uuid, String)> },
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

        let (pairs, actions) = match request.decision {
            Decision::Allow { companies } => {
                if companies.len() > 1 && !self.policy.multi_company {
                    return Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "companies",
                        message: "Escolha uma empresa para o assistente.".to_string(),
                    }));
                }
                let chosen: Vec<GrantCompany> = companies
                    .iter()
                    .map(|(company_id, scope)| {
                        Ok(GrantCompany {
                            company_id: *company_id,
                            scope: AssistantScope::parse_offered(scope)?,
                        })
                    })
                    .collect::<Result<_, DomainError>>()?;
                let eligible = self.companies.companies_of(user_id).await?;
                let mut owners = Vec::with_capacity(chosen.len());
                for granted in &chosen {
                    let company = eligible
                        .iter()
                        .find(|company| company.company_id == granted.company_id)
                        .ok_or(UseCaseError::Forbidden("member"))?;
                    if !company.assistant_enabled {
                        return Err(conflict(
                            "assistant_disabled",
                            "O assistente foi desativado nesta companhia. Escolha outra.",
                        ));
                    }
                    owners.push(company.owner);
                }
                let code = random_secret()?;
                authorization.allow(user_id, chosen.clone(), code.hash(), now)?;
                let actions = chosen
                    .iter()
                    .zip(owners)
                    .map(|(granted, owner)| {
                        let origin = Actor::user(
                            caller.request_id(),
                            user_id,
                            granted.company_id,
                            owner,
                            BTreeSet::new(),
                        );
                        ActionPerformed::new(
                            &origin,
                            "auth.assistant_authorization.allow",
                            "assistant_authorization",
                            authorization.id(),
                        )
                        .after(json!({
                            "client_id": authorization.params().client_id,
                            "scope": granted.scope.as_str(),
                        }))
                        .subject_ids([user_id])
                    })
                    .collect();
                (vec![("code", code.as_str().to_string())], actions)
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
                (vec![("error", "access_denied".to_string())], vec![action])
            }
        };
        self.assistant_repository
            .decide_authorization(&authorization, &actions)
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
    use crate::enterprise::entities::assistant_authorization::{
        AssistantAuthorization, AuthorizationParams, GrantCompany,
    };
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
            companies: vec![(company_id, "read".to_string())],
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
        assert_eq!(
            grant.companies,
            [GrantCompany {
                company_id,
                scope: AssistantScope::Read,
            }]
        );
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
                        companies: vec![(company_id, "staff".to_string())],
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

    fn full_setup(companies: Vec<AssistantCompany>, multi_company: bool) -> Setup {
        let user_id = Uuid::now_v7();
        let authorization = AssistantAuthorization::new(
            AuthorizationParams {
                scopes: vec![AssistantScope::Read, AssistantScope::Full],
                ..authorization_params()
            },
            Utc::now(),
        )
        .unwrap();
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![authorization.clone()],
            vec![],
            vec![],
        ));
        let usecase = DecideAuthorizationUseCase::new(
            repository.clone(),
            Arc::new(FakeAssistantCompanyDirectory::with(user_id, companies)),
            AssistantPolicy {
                multi_company,
                ..policy()
            },
        );
        Setup {
            user_id,
            authorization,
            repository,
            usecase,
        }
    }

    fn consent(setup: &Setup, companies: &[(Uuid, &str)]) -> DecideAuthorizationRequest {
        DecideAuthorizationRequest {
            id: setup.authorization.id(),
            decision: Decision::Allow {
                companies: companies
                    .iter()
                    .map(|(company_id, scope)| (*company_id, scope.to_string()))
                    .collect(),
            },
        }
    }

    #[tokio::test]
    async fn several_companies_each_with_its_scope_and_one_action_per_company() {
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = full_setup(
            vec![
                assistant_company(farm, true, true),
                assistant_company(merchant, false, true),
            ],
            true,
        );

        setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                consent(&setup, &[(farm, "full"), (merchant, "read")]),
            )
            .await
            .unwrap();

        let stored = setup
            .repository
            .authorization(setup.authorization.id())
            .unwrap();
        assert_eq!(
            stored.grant().unwrap().companies,
            [
                GrantCompany {
                    company_id: farm,
                    scope: AssistantScope::Full
                },
                GrantCompany {
                    company_id: merchant,
                    scope: AssistantScope::Read
                },
            ]
        );
        let actions: Vec<(Option<Uuid>, Option<serde_json::Value>)> = setup
            .repository
            .actions()
            .into_iter()
            .map(|action| {
                (
                    action.company_id,
                    action.after.map(|after| after["scope"].clone()),
                )
            })
            .collect();
        assert_eq!(
            actions,
            [
                (Some(farm), Some(json!("full"))),
                (Some(merchant), Some(json!("read"))),
            ]
        );
    }

    #[tokio::test]
    async fn one_disabled_or_foreign_company_refuses_the_whole_consent() {
        let (enabled, disabled, foreign) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        for (company, expected) in [(disabled, "disabled"), (foreign, "foreign")] {
            let setup = full_setup(
                vec![
                    assistant_company(enabled, false, true),
                    assistant_company(disabled, false, false),
                ],
                true,
            );

            let result = setup
                .usecase
                .handle(
                    &user_caller(setup.user_id),
                    consent(&setup, &[(enabled, "read"), (company, "read")]),
                )
                .await;

            match expected {
                "disabled" => assert!(matches!(result, Err(UseCaseError::Conflict { .. }))),
                _ => assert!(matches!(result, Err(UseCaseError::Forbidden("member")))),
            }
            assert!(
                setup
                    .repository
                    .authorization(setup.authorization.id())
                    .unwrap()
                    .is_pending(Utc::now())
            );
        }
    }

    #[tokio::test]
    async fn several_companies_are_refused_while_the_flag_is_off_and_one_still_works() {
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = full_setup(
            vec![
                assistant_company(first, false, true),
                assistant_company(second, false, true),
            ],
            false,
        );

        let several = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                consent(&setup, &[(first, "read"), (second, "read")]),
            )
            .await;
        let one = setup
            .usecase
            .handle(
                &user_caller(setup.user_id),
                consent(&setup, &[(first, "full")]),
            )
            .await;

        assert!(matches!(
            several,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "companies",
                ..
            }))
        ));
        assert!(one.is_ok());
    }

    #[tokio::test]
    async fn no_company_or_a_repeated_one_is_invalid() {
        let company = Uuid::now_v7();
        for companies in [vec![], vec![(company, "read"), (company, "full")]] {
            let setup = full_setup(vec![assistant_company(company, false, true)], true);

            let result = setup
                .usecase
                .handle(&user_caller(setup.user_id), consent(&setup, &companies))
                .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "companies",
                    ..
                }))
            ));
        }
    }
}
