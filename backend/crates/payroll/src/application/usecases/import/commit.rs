use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{Sources, draft};
use crate::application::import::parser_for;
use crate::application::ports::clock::Clock;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::{
    IMPORT_RECORDED, RUN_CHANGED, RUN_EXISTS, RunRepository,
};
use crate::application::usecases::run::{
    ReportedTotalsInput, RunDetail, SnapshotSources, personal_fields, run_changed, snapshots,
    subjects, version_json,
};
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, conflict, read_all, require_write, sha256_hex,
};
use crate::enterprise::entities::import::{Import, MAX_IMPORT_BYTES, Problem};
use crate::enterprise::entities::run::{RecordedInput, Run, RunVersion, current};
use crate::enterprise::value_objects::kinds::{ImportStatus, RunSource};

pub const DEFAULT_REASON: &str = "Importado de arquivo";

pub struct CommitImportRequest {
    pub import_id: Uuid,
    pub reported: ReportedTotalsInput,
    pub label: Option<String>,
    pub reason: Option<String>,
    pub base_number: Option<i32>,
}

pub enum CommitOutcome {
    Recorded(Box<RunDetail>),
    Problems(Vec<Problem>),
}

pub struct CommitImportResponse {
    pub data: CommitOutcome,
}

pub struct CommitImportUseCase {
    import_repository: Arc<dyn ImportRepository>,
    document_repository: Arc<dyn DocumentRepository>,
    run_repository: Arc<dyn RunRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    storage: Arc<dyn FileStorage>,
    clock: Arc<dyn Clock>,
    snapshot_sources: Option<SnapshotSources>,
}

pub struct CommitImportDependencies {
    pub import_repository: Arc<dyn ImportRepository>,
    pub document_repository: Arc<dyn DocumentRepository>,
    pub run_repository: Arc<dyn RunRepository>,
    pub rubric_repository: Arc<dyn RubricRepository>,
    pub partner_directory: Arc<dyn PartnerDirectory>,
    pub employee_directory: Arc<dyn EmployeeDirectory>,
    pub storage: Arc<dyn FileStorage>,
    pub clock: Arc<dyn Clock>,
}

fn expired() -> UseCaseError {
    conflict(
        "import_expired",
        "A validação desta importação venceu (24 horas). Envie o arquivo de novo.",
    )
}

impl CommitImportUseCase {
    pub fn new(dependencies: CommitImportDependencies) -> Self {
        Self {
            import_repository: dependencies.import_repository,
            document_repository: dependencies.document_repository,
            run_repository: dependencies.run_repository,
            rubric_repository: dependencies.rubric_repository,
            partner_directory: dependencies.partner_directory,
            employee_directory: dependencies.employee_directory,
            storage: dependencies.storage,
            clock: dependencies.clock,
            snapshot_sources: None,
        }
    }

    pub fn with_allocations(mut self, sources: SnapshotSources) -> Self {
        self.snapshot_sources = Some(sources);
        self
    }

    async fn recorded(
        &self,
        company_id: Uuid,
        import: &Import,
    ) -> Result<Option<RunDetail>, UseCaseError> {
        let Some((run_id, number)) = self
            .import_repository
            .recorded_version(company_id, import.id())
            .await?
        else {
            return Ok(None);
        };
        let run = self
            .run_repository
            .find(company_id, run_id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run"))?;
        let versions = self.run_repository.versions(company_id, run_id).await?;
        let current_number = current(&versions).map_or(number, RunVersion::number);
        let version = versions
            .into_iter()
            .find(|version| version.number() == number)
            .ok_or(UseCaseError::NotFound("payroll_run_version"))?;
        Ok(Some(RunDetail::of(run, version, current_number)))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CommitImportRequest,
    ) -> Result<CommitImportResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let import = self
            .import_repository
            .find(company_id, request.import_id)
            .await?
            .ok_or(UseCaseError::NotFound("import"))?;
        if let Some(detail) = self.recorded(company_id, &import).await? {
            return Ok(CommitImportResponse {
                data: CommitOutcome::Recorded(Box::new(detail)),
            });
        }
        if import.status() == ImportStatus::Failed {
            return Err(DomainError::Rule {
                code: "import_failed",
                message: "Esta importação tem erros. Corrija o arquivo e envie de novo."
                    .to_string(),
            }
            .into());
        }
        let at = self.clock.now();
        if import.is_expired(at) {
            return Err(expired());
        }
        let reported = request.reported.parse()?;

        let document = self
            .document_repository
            .find(company_id, import.file_id())
            .await?
            .ok_or(UseCaseError::NotFound("document"))?;
        let file = self
            .storage
            .get(&document.storage_key())
            .await?
            .ok_or(UseCaseError::NotFound("document"))?;
        let bytes = read_all(file, MAX_IMPORT_BYTES).await?;
        if sha256_hex(&bytes) != document.sha256() {
            return Err(conflict(
                "import_file_changed",
                "O arquivo guardado não confere com o validado. Envie o arquivo de novo.",
            ));
        }
        let table = match parser_for(import.format()).and_then(|parser| parser.parse(&bytes)) {
            Ok(table) => table,
            Err(problem) => {
                return Ok(CommitImportResponse {
                    data: CommitOutcome::Problems(vec![problem]),
                });
            }
        };
        let outcome = draft(
            company_id,
            &table,
            import.mapping(),
            import.competence(),
            import.run_type(),
            &Sources {
                rubrics: self.rubric_repository.as_ref(),
                partners: self.partner_directory.as_ref(),
                employees: self.employee_directory.as_ref(),
            },
        )
        .await?;
        if outcome.problems.iter().any(Problem::is_error) {
            return Ok(CommitImportResponse {
                data: CommitOutcome::Problems(outcome.problems),
            });
        }

        let existing = self
            .run_repository
            .find_by_key(
                company_id,
                import.competence(),
                import.run_type(),
                request
                    .label
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty()),
            )
            .await?;
        let (run, previous, versions) = match existing {
            Some(run) => {
                let versions = self.run_repository.versions(company_id, run.id()).await?;
                (run, true, versions)
            }
            None => (
                Run::new(
                    company_id,
                    import.competence(),
                    import.run_type(),
                    request.label.as_deref(),
                    actor_id(actor),
                    at,
                )?,
                false,
                Vec::new(),
            ),
        };
        let base = current(&versions);
        if base.is_some_and(|base| request.base_number != Some(base.number())) {
            return match self.recorded(company_id, &import).await? {
                Some(detail) => Ok(CommitImportResponse {
                    data: CommitOutcome::Recorded(Box::new(detail)),
                }),
                None => Err(run_changed()),
            };
        }
        let number = base.map_or(1, |base| base.number() + 1);
        let version = RunVersion::recorded(
            &run,
            RecordedInput {
                number,
                source: RunSource::FileImport,
                import_id: Some(import.id()),
                reported,
                reason: if number > 1 {
                    Some(
                        request
                            .reason
                            .clone()
                            .unwrap_or_else(|| DEFAULT_REASON.to_string()),
                    )
                } else {
                    request.reason.clone()
                },
                employees: outcome.employees,
            },
            actor_id(actor),
            at,
        )?;
        let mut action = ActionPerformed::new(
            actor,
            if previous {
                "payroll.run.correct"
            } else {
                "payroll.run.record"
            },
            "payroll_run",
            run.id(),
        )
        .after(version_json(&run, &version))
        .personal_fields(personal_fields(&version))
        .subject_ids(subjects(&[&version]))
        .read_permission(AUDIT_READ_PERMISSION);
        if let Some(base) = base {
            action = action.before(version_json(&run, base));
        }
        let snapshots = snapshots(
            company_id,
            run.competence(),
            version.employees(),
            self.snapshot_sources.as_ref(),
            self.employee_directory.as_ref(),
            at,
        )
        .await?;
        let saved = if previous {
            self.run_repository
                .add_version(&version, &snapshots, &action)
                .await
        } else {
            self.run_repository
                .record(&run, &version, &snapshots, &action)
                .await
        };
        match saved {
            Ok(()) => Ok(CommitImportResponse {
                data: CommitOutcome::Recorded(Box::new(RunDetail::of(run, version, number))),
            }),
            Err(RepositoryError::Conflict(constraint))
                if constraint == IMPORT_RECORDED
                    || constraint == RUN_CHANGED
                    || constraint == RUN_EXISTS =>
            {
                match self.recorded(company_id, &import).await? {
                    Some(detail) => Ok(CommitImportResponse {
                        data: CommitOutcome::Recorded(Box::new(detail)),
                    }),
                    None => Err(run_changed()),
                }
            }
            Err(other) => Err(other.into()),
        }
    }
}
