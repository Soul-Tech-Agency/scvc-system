use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{Draft, Sources, draft, import_json};
use crate::application::import::csv::Encoding;
use crate::application::import::{detect_format, parser_for};
use crate::application::ports::clock::Clock;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::document::unsaved::{Record, Unsaved};
use crate::application::usecases::{
    PAYROLL_CREATE, actor_id, require_write, sha256_hex, single_chunk,
};
use crate::enterprise::entities::document::{Document, NewDocument};
use crate::enterprise::entities::import::{Import, MAX_IMPORT_BYTES, Mapping, NewImport};
use crate::enterprise::entities::run::Totals;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{DocumentPurpose, ImportFormat, RunType};

pub struct ValidateImportRequest {
    pub competence: NaiveDate,
    pub run_type: String,
    pub mapping_id: Option<Uuid>,
    pub columns: Option<BTreeMap<String, String>>,
    pub file_name: Option<String>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub encoding: Option<Encoding>,
    pub separator: Option<char>,
    pub header: Vec<String>,
}

pub struct ValidateImportResponse {
    pub data: Import,
    pub detected: Detected,
    pub employees: usize,
    pub totals: Totals,
}

pub struct ValidateImportUseCase {
    import_repository: Arc<dyn ImportRepository>,
    rubric_repository: Arc<dyn RubricRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    employee_directory: Arc<dyn EmployeeDirectory>,
    storage: Arc<dyn FileStorage>,
    clock: Arc<dyn Clock>,
}

fn too_large() -> UseCaseError {
    DomainError::Invalid {
        field: "file",
        message: "O arquivo passa de 5 MB. Divida a folha em arquivos menores.".to_string(),
    }
    .into()
}

impl ValidateImportUseCase {
    pub fn new(
        import_repository: Arc<dyn ImportRepository>,
        rubric_repository: Arc<dyn RubricRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        employee_directory: Arc<dyn EmployeeDirectory>,
        storage: Arc<dyn FileStorage>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            import_repository,
            rubric_repository,
            partner_directory,
            employee_directory,
            storage,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ValidateImportRequest,
    ) -> Result<ValidateImportResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let competence = Competence::new("competence", request.competence)?;
        let run_type: RunType = request.run_type.parse()?;
        if request.bytes.is_empty() {
            return Err(DomainError::Invalid {
                field: "file",
                message: "O arquivo está vazio.".to_string(),
            }
            .into());
        }
        if request.bytes.len() as u64 > MAX_IMPORT_BYTES {
            return Err(too_large());
        }
        let format =
            detect_format(request.file_name.as_deref(), &request.bytes).map_err(|problem| {
                DomainError::Invalid {
                    field: "file",
                    message: problem.message,
                }
            })?;
        let mapping = match (request.mapping_id, request.columns) {
            (_, Some(columns)) => Mapping::new(columns)?,
            (Some(id), None) => self
                .import_repository
                .find_mapping(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("import_mapping"))?,
            (None, None) => Mapping::default(),
        };

        let mut detected = Detected {
            encoding: None,
            separator: None,
            header: Vec::new(),
        };
        let parsed = parser_for(format).and_then(|parser| parser.parse(&request.bytes));
        let outcome = match parsed {
            Ok(table) => {
                detected = Detected {
                    encoding: Some(table.encoding),
                    separator: Some(table.separator),
                    header: table.header.clone(),
                };
                draft(
                    company_id,
                    &table,
                    &mapping,
                    competence,
                    run_type,
                    &Sources {
                        rubrics: self.rubric_repository.as_ref(),
                        partners: self.partner_directory.as_ref(),
                        employees: self.employee_directory.as_ref(),
                    },
                )
                .await?
            }
            Err(problem) => Draft {
                employees: Vec::new(),
                problems: vec![problem],
            },
        };

        let at = self.clock.now();
        let document = Document::new(NewDocument {
            company_id,
            purpose: DocumentPurpose::ImportFile,
            media_type: match format {
                ImportFormat::Xlsx => {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                }
                _ => "text/csv",
            },
            size_bytes: request.bytes.len() as u64,
            sha256: &sha256_hex(&request.bytes),
            document_date: None,
            uploaded_by: actor_id(actor),
            now: at,
        })?;
        let import = Import::new(NewImport {
            company_id,
            format,
            file_id: document.id(),
            mapping_id: request.mapping_id,
            mapping,
            run_type,
            competence,
            problems: outcome.problems.clone(),
            created_by: actor_id(actor),
            now: at,
        });
        let action =
            ActionPerformed::new(actor, "payroll.import.run", "payroll_import", import.id())
                .after(import_json(&import));

        let unsaved = Unsaved::new(
            Record::Import(self.import_repository.clone()),
            self.storage.clone(),
            &document,
            None,
        );
        let body = single_chunk(request.bytes);
        if let Err(error) = self.storage.put(&document.storage_key(), body).await {
            unsaved.discard().await;
            return Err(error);
        }
        if let Err(error) = self
            .import_repository
            .add(&document, &import, &action)
            .await
        {
            if !unsaved.confirm().await {
                return Err(error.into());
            }
            tracing::warn!(
                document_id = %document.id(),
                %error,
                "payroll import saved by a commit that answered an error"
            );
        } else {
            unsaved.saved();
        }
        Ok(ValidateImportResponse {
            employees: outcome.employees.len(),
            totals: outcome.totals(),
            data: import,
            detected,
        })
    }
}
