use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{port} is not integrated yet")]
pub struct NotIntegrated {
    pub port: &'static str,
}

pub fn not_integrated(port: &'static str) -> UseCaseError {
    UseCaseError::Gateway {
        service: "fiscal_integration",
        source: Box::new(NotIntegrated { port }),
    }
}

// TODO(S5): replace with the finance documents adapter (ADR 0016 documents by access key).
pub struct PendingDocumentDirectory;

#[async_trait]
impl fiscal::DocumentDirectory for PendingDocumentDirectory {
    async fn by_access_key(
        &self,
        _company_id: Uuid,
        _keys: &[AccessKey],
    ) -> Result<Vec<fiscal::AttachedDocument>, UseCaseError> {
        Err(not_integrated("DocumentDirectory::by_access_key"))
    }
}

// TODO(S5): replace with the party member names adapter.
pub struct PendingMemberDirectory;

#[async_trait]
impl fiscal::MemberDirectory for PendingMemberDirectory {
    async fn names(
        &self,
        _company_id: Uuid,
        _user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Err(not_integrated("MemberDirectory::names"))
    }
}

// TODO(S5): replace with the auth integration keys adapter (active key that still holds the import right).
pub struct PendingIntegrationKeyDirectory;

#[async_trait]
impl fiscal::IntegrationKeyDirectory for PendingIntegrationKeyDirectory {
    async fn is_active(&self, _company_id: Uuid, _key_id: Uuid) -> Result<bool, UseCaseError> {
        Err(not_integrated("IntegrationKeyDirectory::is_active"))
    }
}

#[cfg(test)]
pub fn refused_by(error: UseCaseError) -> Option<&'static str> {
    match error {
        UseCaseError::Gateway {
            service: "fiscal_integration",
            source,
        } => source
            .downcast_ref::<NotIntegrated>()
            .map(|refusal| refusal.port),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use fiscal::{DocumentDirectory, IntegrationKeyDirectory, MemberDirectory};

    use super::*;

    #[tokio::test]
    async fn documents_by_access_key_are_refused_until_integrated() {
        let answer = PendingDocumentDirectory
            .by_access_key(Uuid::now_v7(), &[])
            .await;

        assert_eq!(
            refused_by(answer.unwrap_err()),
            Some("DocumentDirectory::by_access_key")
        );
    }

    #[tokio::test]
    async fn integration_key_activity_is_refused_until_integrated() {
        let answer = PendingIntegrationKeyDirectory
            .is_active(Uuid::now_v7(), Uuid::now_v7())
            .await;

        assert_eq!(
            refused_by(answer.unwrap_err()),
            Some("IntegrationKeyDirectory::is_active")
        );
    }

    #[tokio::test]
    async fn member_names_are_refused_until_integrated() {
        let answer = PendingMemberDirectory
            .names(Uuid::now_v7(), &[Uuid::now_v7()])
            .await;

        assert_eq!(
            refused_by(answer.unwrap_err()),
            Some("MemberDirectory::names")
        );
    }
}
