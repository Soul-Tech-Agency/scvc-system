use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, TimeDelta, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::{SecretHash, same};

pub const REQUEST_LIFETIME: TimeDelta = TimeDelta::minutes(10);
pub const CODE_LIFETIME: TimeDelta = TimeDelta::seconds(60);
const MAX_TEXT_LENGTH: usize = 500;
const MAX_NAME_LENGTH: usize = 200;
pub const MAX_COMPANIES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantCompany {
    pub company_id: Uuid,
    pub scope: AssistantScope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub companies: Vec<GrantCompany>,
    pub code_hash: SecretHash,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    pub connection_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub user_id: Uuid,
    pub decided_at: DateTime<Utc>,
    pub grant: Option<Grant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationParams {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uri: String,
    pub state: Option<String>,
    pub code_challenge: String,
    pub scopes: Vec<AssistantScope>,
    pub resource: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantAuthorization {
    id: Uuid,
    params: AuthorizationParams,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    decision: Option<Decision>,
}

pub struct AssistantAuthorizationRecord {
    pub id: Uuid,
    pub params: AuthorizationParams,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub decision: Option<Decision>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn is_base64url(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn is_clean(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

fn pending_or_gone(
    authorization: &AssistantAuthorization,
    now: DateTime<Utc>,
) -> Result<(), DomainError> {
    if authorization.is_pending(now) {
        Ok(())
    } else {
        Err(DomainError::Rule {
            code: "assistant_authorization_gone",
            message: "Este pedido não vale mais. Volte ao Claude e toque em Conectar de novo."
                .to_string(),
        })
    }
}

impl AssistantAuthorization {
    pub fn new(params: AuthorizationParams, now: DateTime<Utc>) -> Result<Self, DomainError> {
        if params.code_challenge.len() != 43 || !is_base64url(&params.code_challenge) {
            return Err(invalid("code_challenge", "Desafio PKCE inválido."));
        }
        if params
            .state
            .as_deref()
            .is_some_and(|state| !is_clean(state, MAX_TEXT_LENGTH))
        {
            return Err(invalid("state", "Estado inválido."));
        }
        if !is_clean(&params.client_name, MAX_NAME_LENGTH) {
            return Err(invalid("client_name", "Nome do assistente inválido."));
        }
        if params.scopes.is_empty() {
            return Err(invalid("scope", "Escolha o que o assistente pode fazer."));
        }

        Ok(Self {
            id: Uuid::now_v7(),
            params,
            created_at: now,
            expires_at: now + REQUEST_LIFETIME,
            decision: None,
        })
    }

    pub fn restore(record: AssistantAuthorizationRecord) -> Result<Self, DomainError> {
        if record.expires_at < record.created_at {
            return Err(invalid("expires_at", "O pedido expira antes de começar."));
        }
        Ok(Self {
            id: record.id,
            params: record.params,
            created_at: record.created_at,
            expires_at: record.expires_at,
            decision: record.decision,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn params(&self) -> &AuthorizationParams {
        &self.params
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn decision(&self) -> Option<&Decision> {
        self.decision.as_ref()
    }

    pub fn grant(&self) -> Option<&Grant> {
        self.decision
            .as_ref()
            .and_then(|decision| decision.grant.as_ref())
    }

    pub fn is_pending(&self, now: DateTime<Utc>) -> bool {
        self.decision.is_none() && now < self.expires_at
    }

    pub fn allow(
        &mut self,
        user_id: Uuid,
        companies: Vec<GrantCompany>,
        code_hash: SecretHash,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        pending_or_gone(self, now)?;
        if companies.is_empty() || companies.len() > MAX_COMPANIES {
            return Err(invalid(
                "companies",
                "Escolha de 1 a 50 empresas para o assistente.",
            ));
        }
        if companies.iter().enumerate().any(|(index, company)| {
            companies[..index]
                .iter()
                .any(|other| other.company_id == company.company_id)
        }) {
            return Err(invalid("companies", "Cada empresa aparece uma vez só."));
        }
        if companies
            .iter()
            .any(|company| !self.params.scopes.contains(&company.scope))
        {
            return Err(invalid("scope", "Escolha o que o assistente pode fazer."));
        }
        self.decision = Some(Decision {
            user_id,
            decided_at: now,
            grant: Some(Grant {
                companies,
                code_hash,
                expires_at: now + CODE_LIFETIME,
                used_at: None,
                connection_id: None,
            }),
        });
        Ok(())
    }

    pub fn deny(&mut self, user_id: Uuid, now: DateTime<Utc>) -> Result<(), DomainError> {
        pending_or_gone(self, now)?;
        self.decision = Some(Decision {
            user_id,
            decided_at: now,
            grant: None,
        });
        Ok(())
    }

    pub fn verifies(&self, code_verifier: &str) -> bool {
        (43..=128).contains(&code_verifier.len())
            && code_verifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
            && same(
                &URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes())),
                &self.params.code_challenge,
            )
    }

    pub fn redeem(&mut self, connection_id: Uuid, now: DateTime<Utc>) -> Result<(), DomainError> {
        let Some(grant) = self
            .decision
            .as_mut()
            .and_then(|decision| decision.grant.as_mut())
            .filter(|grant| grant.used_at.is_none() && now < grant.expires_at)
        else {
            return Err(DomainError::Rule {
                code: "invalid_grant",
                message: "Código inválido.".to_string(),
            });
        };
        grant.used_at = Some(now);
        grant.connection_id = Some(connection_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        CHALLENGE, VERIFIER, authorization_params as params,
    };

    fn authorization(now: DateTime<Utc>) -> AssistantAuthorization {
        AssistantAuthorization::new(params(), now).unwrap()
    }

    fn read(company_id: Uuid) -> Vec<GrantCompany> {
        vec![GrantCompany {
            company_id,
            scope: AssistantScope::Read,
        }]
    }

    #[test]
    fn allowing_takes_one_to_fifty_distinct_companies_each_with_an_asked_scope() {
        let now = Utc::now();
        let full = AuthorizationParams {
            scopes: vec![AssistantScope::Read, AssistantScope::Full],
            ..params()
        };
        let company = |scope| GrantCompany {
            company_id: Uuid::now_v7(),
            scope,
        };
        let repeated = company(AssistantScope::Read);
        let refused = [
            vec![],
            (0..=MAX_COMPANIES)
                .map(|_| company(AssistantScope::Read))
                .collect(),
            vec![repeated, repeated],
            vec![
                company(AssistantScope::Read),
                company(AssistantScope::PartnersTitles),
            ],
        ];
        for companies in refused {
            let mut authorization = AssistantAuthorization::new(full.clone(), now).unwrap();
            assert!(
                authorization
                    .allow(Uuid::now_v7(), companies, SecretHash::of("c"), now)
                    .is_err()
            );
            assert!(authorization.is_pending(now));
        }

        let mut authorization = AssistantAuthorization::new(full, now).unwrap();
        let chosen = vec![company(AssistantScope::Full), company(AssistantScope::Read)];
        authorization
            .allow(Uuid::now_v7(), chosen.clone(), SecretHash::of("c"), now)
            .unwrap();
        assert_eq!(authorization.grant().unwrap().companies, chosen);
    }

    #[test]
    fn a_scope_the_request_did_not_ask_is_refused_for_any_company() {
        let now = Utc::now();
        let mut authorization = authorization(now);

        let result = authorization.allow(
            Uuid::now_v7(),
            vec![GrantCompany {
                company_id: Uuid::now_v7(),
                scope: AssistantScope::Full,
            }],
            SecretHash::of("c"),
            now,
        );

        assert!(result.is_err());
    }

    #[test]
    fn a_new_request_is_pending_for_ten_minutes() {
        let now = Utc::now();
        let authorization = authorization(now);

        assert!(authorization.is_pending(now + TimeDelta::minutes(9)));
        assert!(!authorization.is_pending(now + TimeDelta::minutes(10)));
    }

    #[test]
    fn refuses_a_challenge_that_is_not_a_sha256_in_base64url() {
        for challenge in [
            "",
            "short",
            &format!("{}=", &CHALLENGE[..42]),
            "plain-verifier",
        ] {
            let params = AuthorizationParams {
                code_challenge: challenge.to_string(),
                ..params()
            };
            assert!(AssistantAuthorization::new(params, Utc::now()).is_err());
        }
    }

    #[test]
    fn refuses_a_state_with_control_characters_or_a_blank_client_name() {
        let state = AuthorizationParams {
            state: Some("a\nb".to_string()),
            ..params()
        };
        let name = AuthorizationParams {
            client_name: " ".to_string(),
            ..params()
        };

        assert!(AssistantAuthorization::new(state, Utc::now()).is_err());
        assert!(AssistantAuthorization::new(name, Utc::now()).is_err());
    }

    #[test]
    fn verifies_the_rfc_7636_example_verifier_only() {
        let authorization = authorization(Utc::now());

        assert!(authorization.verifies(VERIFIER));
        assert!(!authorization.verifies(&VERIFIER.replace('d', "e")));
        assert!(!authorization.verifies(CHALLENGE));
        assert!(!authorization.verifies(""));
    }

    #[test]
    fn allowing_grants_a_code_for_sixty_seconds_once() {
        let now = Utc::now();
        let mut authorization = authorization(now);
        let (user, company) = (Uuid::now_v7(), Uuid::now_v7());

        authorization
            .allow(user, read(company), SecretHash::of("c"), now)
            .unwrap();

        let grant = authorization.grant().unwrap();
        assert_eq!(grant.companies, read(company));
        assert_eq!(grant.expires_at, now + CODE_LIFETIME);
        assert!(!authorization.is_pending(now));
        assert!(authorization.deny(user, now).is_err());
        assert!(
            authorization
                .allow(user, read(company), SecretHash::of("c"), now)
                .is_err()
        );
    }

    #[test]
    fn an_expired_request_cannot_be_decided() {
        let now = Utc::now();
        let mut authorization = authorization(now);
        let later = now + REQUEST_LIFETIME;

        assert!(authorization.deny(Uuid::now_v7(), later).is_err());
        assert!(
            authorization
                .allow(
                    Uuid::now_v7(),
                    read(Uuid::now_v7()),
                    SecretHash::of("c"),
                    later
                )
                .is_err()
        );
    }

    #[test]
    fn denying_grants_no_code() {
        let now = Utc::now();
        let mut authorization = authorization(now);

        authorization.deny(Uuid::now_v7(), now).unwrap();

        assert!(authorization.decision().is_some());
        assert!(authorization.grant().is_none());
        assert!(authorization.redeem(Uuid::now_v7(), now).is_err());
    }

    #[test]
    fn a_code_is_redeemed_once_and_before_it_expires() {
        let now = Utc::now();
        let mut authorization = authorization(now);
        authorization
            .allow(
                Uuid::now_v7(),
                read(Uuid::now_v7()),
                SecretHash::of("c"),
                now,
            )
            .unwrap();
        let mut late = authorization.clone();
        let connection = Uuid::now_v7();

        authorization.redeem(connection, now).unwrap();

        assert_eq!(
            authorization.grant().unwrap().connection_id,
            Some(connection)
        );
        assert!(authorization.redeem(Uuid::now_v7(), now).is_err());
        assert!(late.redeem(Uuid::now_v7(), now + CODE_LIFETIME).is_err());
    }
}
