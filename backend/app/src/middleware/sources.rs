use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::value_objects::CompanyKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{Authenticator, CompanyAccess, KeyIdentity, MemberAccess, SessionIdentity};

pub struct AuthAuthenticator {
    pool: PgPool,
}

impl AuthAuthenticator {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl Authenticator for AuthAuthenticator {
    async fn session(&self, token: &str) -> Result<Option<SessionIdentity>, RepositoryError> {
        Ok(auth::authenticate_session(&self.pool, token)
            .await?
            .map(|session| SessionIdentity {
                session_id: session.session_id,
                user_id: session.user_id,
            }))
    }

    async fn key(&self, key: &str) -> Result<Option<KeyIdentity>, RepositoryError> {
        Ok(auth::authenticate_key(&self.pool, key)
            .await?
            .map(|key| KeyIdentity {
                key_id: key.key_id,
                company_id: key.company_id,
                permissions: key.permissions,
            }))
    }
}

pub struct PartyCompanyAccess {
    pool: PgPool,
}

impl PartyCompanyAccess {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyAccess for PartyCompanyAccess {
    async fn membership(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<MemberAccess>, RepositoryError> {
        Ok(party::find_membership(&self.pool, company_id, user_id)
            .await?
            .map(|membership| MemberAccess {
                owner: membership.owner,
                permissions: membership.permissions,
                kind: membership.kind,
            }))
    }

    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, RepositoryError> {
        Ok(party::find_companies(&self.pool, &[company_id])
            .await?
            .into_iter()
            .find(|company| company.id == company_id)
            .map(|company| company.kind))
    }
}
