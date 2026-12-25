use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{UploadPrecheck, UploadPurpose, UploadTargetKey};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::attachable_run;
use crate::application::repositories::traits::run_repository::RunRepository;

pub const RUN_DOCUMENT: UploadPurpose = UploadPurpose::PayrollRunDocument;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunDocumentTarget {
    run_id: Uuid,
}

/// The one place that builds the target's key: the precheck stores it and the route claims with it.
pub fn run_document_key(run_id: Uuid) -> UploadTargetKey {
    let canonical = json!({ "run_id": run_id }).to_string();
    UploadTargetKey(Sha256::digest(canonical).into())
}

/// The checks `POST /payroll/runs/{id}/documents` runs before its body, for an upload being opened.
pub struct RunDocumentPrecheck {
    run_repository: Arc<dyn RunRepository>,
}

impl RunDocumentPrecheck {
    pub(crate) fn new(run_repository: Arc<dyn RunRepository>) -> Self {
        Self { run_repository }
    }
}

#[async_trait]
impl UploadPrecheck for RunDocumentPrecheck {
    async fn check(
        &self,
        actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let target = RunDocumentTarget::deserialize(target).map_err(|_| DomainError::Invalid {
            field: "target",
            message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo.".to_string(),
        })?;
        let run = attachable_run(&*self.run_repository, actor, target.run_id).await?;
        RUN_DOCUMENT.check_declared_size(size_bytes)?;
        Ok(run_document_key(run.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::october_run;
    use crate::application::usecases::fixtures::{World, folha, forbidden, invalid_field, member};

    const LIMIT: u64 = 20 * 1024 * 1024;

    #[test]
    fn the_key_changes_with_the_run() {
        let run_id = Uuid::now_v7();

        assert_eq!(run_document_key(run_id), run_document_key(run_id));
        assert_ne!(run_document_key(run_id), run_document_key(Uuid::now_v7()));
    }

    #[tokio::test]
    async fn answers_the_key_the_route_claims_with_however_the_id_is_written() {
        let mut world = World::farm();
        let run_id = october_run(&mut world).await;
        let precheck = RunDocumentPrecheck::new(world.store.clone());
        let actor = folha(world.company_id);

        for id in [
            run_id.to_string(),
            run_id.to_string().to_uppercase(),
            run_id.simple().to_string(),
        ] {
            let key = precheck
                .check(&actor, &json!({ "run_id": id }), LIMIT)
                .await
                .unwrap();
            assert_eq!(key, run_document_key(run_id));
        }
        assert!(world.store.documents.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn refuses_what_the_route_refuses_before_its_body() {
        let mut world = World::farm();
        let run_id = october_run(&mut world).await;
        let precheck = RunDocumentPrecheck::new(world.store.clone());
        let actor = folha(world.company_id);
        let target = json!({ "run_id": run_id });

        for (granted, missing) in [
            ("payroll:read", "payroll:create"),
            ("payroll:create", "payroll:read"),
        ] {
            let refused = precheck
                .check(&member(world.company_id, &[granted]), &target, 1)
                .await;
            assert_eq!(forbidden(refused), missing);
        }
        for (actor, target) in [
            (folha(Uuid::now_v7()), target.clone()),
            (actor.clone(), json!({ "run_id": Uuid::now_v7() })),
        ] {
            assert!(matches!(
                precheck.check(&actor, &target, 1).await,
                Err(UseCaseError::NotFound("payroll_run"))
            ));
        }
        for size in [0, LIMIT + 1] {
            assert_eq!(
                invalid_field(precheck.check(&actor, &target, size).await),
                "size_bytes"
            );
        }
        for target in [
            json!({}),
            json!(null),
            json!({ "run_id": "folha" }),
            json!({ "run_id": run_id, "document_id": run_id }),
        ] {
            assert_eq!(
                invalid_field(precheck.check(&actor, &target, 1).await),
                "target"
            );
        }
    }
}
