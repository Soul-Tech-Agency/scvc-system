use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::RunDetail;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run::{RunVersion, Totals, current};
use crate::enterprise::entities::run_document::RunDocument;

pub struct GetRunRequest {
    pub id: Uuid,
    pub version: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionSummary {
    pub number: i32,
    pub void: bool,
    pub source: String,
    pub reason: Option<String>,
    pub reported: Option<Totals>,
    pub created_by: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub struct GetRunResponse {
    pub data: RunDetail,
    pub versions: Vec<VersionSummary>,
    pub documents: Vec<(RunDocument, Document)>,
}

pub struct GetRunUseCase {
    run_repository: Arc<dyn RunRepository>,
    document_repository: Arc<dyn DocumentRepository>,
}

impl GetRunUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        document_repository: Arc<dyn DocumentRepository>,
    ) -> Self {
        Self {
            run_repository,
            document_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRunRequest,
    ) -> Result<GetRunResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let run = self
            .run_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run"))?;
        let versions = self
            .run_repository
            .versions(actor.company_id(), run.id())
            .await?;
        let latest = current(&versions).ok_or(UseCaseError::NotFound("payroll_run"))?;
        let current_number = latest.number();
        let chosen = match request.version {
            None => latest,
            Some(number) => versions
                .iter()
                .find(|version| version.number() == number)
                .ok_or(UseCaseError::NotFound("payroll_run_version"))?,
        };
        let summaries = versions
            .iter()
            .map(|version: &RunVersion| VersionSummary {
                number: version.number(),
                void: version.is_void(),
                source: version.source().as_str().to_string(),
                reason: version.reason().map(str::to_string),
                reported: version.reported(),
                created_by: version.created_by(),
                created_at: version.created_at(),
            })
            .collect();
        let documents = self
            .document_repository
            .run_documents(actor.company_id(), run.id())
            .await?;
        Ok(GetRunResponse {
            data: RunDetail::of(run, chosen.clone(), current_number),
            versions: summaries,
            documents,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, folha, forbidden, member};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::application::usecases::run::reverse::{ReverseRunRequest, ReverseRunUseCase};
    use crate::farm_2026_10::REPORTED_NET;

    #[tokio::test]
    async fn reads_the_current_or_an_earlier_version_with_folha_only() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let actor = folha(world.company_id);
        let run_id = RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(&actor, record_request(&october, REPORTED_NET))
        .await
        .unwrap()
        .data
        .run
        .id();
        ReverseRunUseCase::new(world.store.clone())
            .handle(
                &actor,
                ReverseRunRequest {
                    run_id,
                    base_number: 1,
                    reason: "Duplicada".to_string(),
                },
            )
            .await
            .unwrap();
        let usecase = GetRunUseCase::new(world.store.clone(), world.store.clone());

        let current = usecase
            .handle(
                &actor,
                GetRunRequest {
                    id: run_id,
                    version: None,
                },
            )
            .await
            .unwrap();
        let first = usecase
            .handle(
                &actor,
                GetRunRequest {
                    id: run_id,
                    version: Some(1),
                },
            )
            .await
            .unwrap();

        assert!(current.data.version.is_void());
        assert_eq!(current.data.current_number, 2);
        assert_eq!(first.data.version.number(), 1);
        assert_eq!(first.data.totals.net, REPORTED_NET);
        assert_eq!(current.versions.len(), 2);
        assert_eq!(current.versions[0].source, "manual");
        assert_eq!(current.versions[0].reason, None);
        assert_eq!(
            current.versions[0].reported.map(|totals| totals.net),
            Some(REPORTED_NET)
        );
        assert!(current.versions[1].reason.is_some());
        assert_eq!(current.versions[1].reported, None);
        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    GetRunRequest {
                        id: run_id,
                        version: Some(3)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("payroll_run_version"))
        ));
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll_summary:read"]),
                        GetRunRequest {
                            id: run_id,
                            version: None
                        }
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
        assert!(matches!(
            usecase
                .handle(
                    &folha(uuid::Uuid::now_v7()),
                    GetRunRequest {
                        id: run_id,
                        version: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("payroll_run"))
        ));
    }
}
