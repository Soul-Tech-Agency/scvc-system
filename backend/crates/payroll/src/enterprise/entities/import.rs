use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{
    ImportFormat, ImportStatus, ProblemSeverity, RunType,
};

pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_IMPORT_ROWS: usize = 5_000;
pub const COMMIT_WINDOW_HOURS: i64 = 24;
pub const MAX_PROBLEMS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TemplateField {
    Competencia,
    TipoFolha,
    Cpf,
    Nome,
    Cargo,
    SalarioBase,
    HorasMes,
    CodigoRubrica,
    Referencia,
    Valor,
    BaseInss,
    BaseFgts,
    ValorFgts,
    BaseIrrf,
}

impl TemplateField {
    pub const ALL: [TemplateField; 14] = [
        Self::Competencia,
        Self::TipoFolha,
        Self::Cpf,
        Self::Nome,
        Self::Cargo,
        Self::SalarioBase,
        Self::HorasMes,
        Self::CodigoRubrica,
        Self::Referencia,
        Self::Valor,
        Self::BaseInss,
        Self::BaseFgts,
        Self::ValorFgts,
        Self::BaseIrrf,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Competencia => "competencia",
            Self::TipoFolha => "tipo_folha",
            Self::Cpf => "cpf",
            Self::Nome => "nome",
            Self::Cargo => "cargo",
            Self::SalarioBase => "salario_base",
            Self::HorasMes => "horas_mes",
            Self::CodigoRubrica => "codigo_rubrica",
            Self::Referencia => "referencia",
            Self::Valor => "valor",
            Self::BaseInss => "base_inss",
            Self::BaseFgts => "base_fgts",
            Self::ValorFgts => "valor_fgts",
            Self::BaseIrrf => "base_irrf",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.as_str() == value)
    }

    pub fn required(&self) -> bool {
        !matches!(self, Self::Nome | Self::Referencia)
    }
}

pub fn run_type_of_template(value: &str) -> Option<RunType> {
    match value.trim().to_lowercase().as_str() {
        "mensal" => Some(RunType::Monthly),
        "ferias" | "férias" => Some(RunType::Vacation),
        "13_1" => Some(RunType::ThirteenthFirst),
        "13_2" => Some(RunType::ThirteenthSecond),
        "rescisao" | "rescisão" => Some(RunType::Termination),
        "adiantamento" => Some(RunType::Advance),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mapping(BTreeMap<TemplateField, String>);

impl Mapping {
    pub fn new(columns: BTreeMap<String, String>) -> Result<Self, DomainError> {
        let mut mapping = BTreeMap::new();
        for (field, column) in columns {
            let field = TemplateField::parse(field.trim()).ok_or_else(|| DomainError::Invalid {
                field: "columns",
                message: format!("Campo do modelo desconhecido: {}.", field.trim()),
            })?;
            let column = column.trim();
            if column.is_empty() || column.chars().count() > 120 {
                return Err(DomainError::Invalid {
                    field: "columns",
                    message: "Informe a coluna do arquivo de cada campo, com até 120 caracteres."
                        .to_string(),
                });
            }
            mapping.insert(field, column.to_string());
        }
        Ok(Self(mapping))
    }

    pub fn column_for(&self, field: TemplateField) -> &str {
        self.0
            .get(&field)
            .map(String::as_str)
            .unwrap_or_else(|| field.as_str())
    }

    pub fn to_columns(&self) -> BTreeMap<String, String> {
        TemplateField::ALL
            .into_iter()
            .map(|field| {
                (
                    field.as_str().to_string(),
                    self.column_for(field).to_string(),
                )
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub row: Option<u32>,
    pub column: Option<String>,
    pub code: String,
    pub severity: ProblemSeverity,
    pub message: String,
}

impl Problem {
    pub fn error(row: Option<u32>, column: Option<&str>, code: &str, message: String) -> Self {
        Self {
            row,
            column: column.map(str::to_string),
            code: code.to_string(),
            severity: ProblemSeverity::Error,
            message,
        }
    }

    pub fn warning(row: Option<u32>, column: Option<&str>, code: &str, message: String) -> Self {
        Self {
            severity: ProblemSeverity::Warning,
            ..Self::error(row, column, code, message)
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == ProblemSeverity::Error
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    id: Uuid,
    company_id: Uuid,
    format: ImportFormat,
    file_id: Uuid,
    mapping_id: Option<Uuid>,
    mapping: Mapping,
    run_type: RunType,
    competence: Competence,
    status: ImportStatus,
    problems: Vec<Problem>,
    validated_at: DateTime<Utc>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

pub struct NewImport {
    pub company_id: Uuid,
    pub format: ImportFormat,
    pub file_id: Uuid,
    pub mapping_id: Option<Uuid>,
    pub mapping: Mapping,
    pub run_type: RunType,
    pub competence: Competence,
    pub problems: Vec<Problem>,
    pub created_by: Uuid,
    pub now: DateTime<Utc>,
}

impl Import {
    pub fn new(mut new: NewImport) -> Self {
        let status = if new.problems.iter().any(Problem::is_error) {
            ImportStatus::Failed
        } else {
            ImportStatus::Validated
        };
        new.problems.truncate(MAX_PROBLEMS);
        Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            format: new.format,
            file_id: new.file_id,
            mapping_id: new.mapping_id,
            mapping: new.mapping,
            run_type: new.run_type,
            competence: new.competence,
            status,
            problems: new.problems,
            validated_at: new.now,
            created_by: new.created_by,
            created_at: new.now,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        format: ImportFormat,
        file_id: Uuid,
        mapping_id: Option<Uuid>,
        mapping: Mapping,
        run_type: RunType,
        competence: Competence,
        status: ImportStatus,
        problems: Vec<Problem>,
        validated_at: DateTime<Utc>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            format,
            file_id,
            mapping_id,
            mapping,
            run_type,
            competence,
            status,
            problems,
            validated_at,
            created_by,
            created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn format(&self) -> ImportFormat {
        self.format
    }

    pub fn file_id(&self) -> Uuid {
        self.file_id
    }

    pub fn mapping_id(&self) -> Option<Uuid> {
        self.mapping_id
    }

    pub fn mapping(&self) -> &Mapping {
        &self.mapping
    }

    pub fn run_type(&self) -> RunType {
        self.run_type
    }

    pub fn competence(&self) -> Competence {
        self.competence
    }

    pub fn status(&self) -> ImportStatus {
        self.status
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn validated_at(&self) -> DateTime<Utc> {
        self.validated_at
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.validated_at + Duration::hours(COMMIT_WINDOW_HOURS)
    }

    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        now > self.expires_at()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(problems: Vec<Problem>) -> Import {
        Import::new(NewImport {
            company_id: Uuid::nil(),
            format: ImportFormat::Csv,
            file_id: Uuid::nil(),
            mapping_id: None,
            mapping: Mapping::default(),
            run_type: RunType::Monthly,
            competence: Competence::of(2026, 10).unwrap(),
            problems,
            created_by: Uuid::nil(),
            now: "2026-11-05T12:00:00Z".parse().unwrap(),
        })
    }

    #[test]
    fn any_error_fails_the_import_and_warnings_do_not() {
        let warning = Problem::warning(Some(2), None, "rubric_repeated", "x".to_string());
        let error = Problem::error(Some(3), Some("cpf"), "cpf_invalid", "y".to_string());

        assert_eq!(new(vec![warning.clone()]).status(), ImportStatus::Validated);
        assert_eq!(new(vec![warning, error]).status(), ImportStatus::Failed);
    }

    #[test]
    fn a_validated_import_expires_after_twenty_four_hours() {
        let import = new(vec![]);

        assert!(!import.is_expired("2026-11-06T12:00:00Z".parse().unwrap()));
        assert!(import.is_expired("2026-11-06T12:00:01Z".parse().unwrap()));
    }

    #[test]
    fn the_mapping_defaults_to_the_template_names_and_refuses_unknown_fields() {
        let mut columns = BTreeMap::new();
        columns.insert("cpf".to_string(), " CPF do funcionário ".to_string());
        let mapping = Mapping::new(columns).unwrap();

        assert_eq!(mapping.column_for(TemplateField::Cpf), "CPF do funcionário");
        assert_eq!(mapping.column_for(TemplateField::Valor), "valor");
        assert_eq!(mapping.to_columns().len(), 14);
        let mut unknown = BTreeMap::new();
        unknown.insert("salario".to_string(), "x".to_string());
        assert!(Mapping::new(unknown).is_err());
    }

    #[test]
    fn template_run_types_and_required_fields() {
        assert_eq!(run_type_of_template(" Mensal "), Some(RunType::Monthly));
        assert_eq!(
            run_type_of_template("13_2"),
            Some(RunType::ThirteenthSecond)
        );
        assert_eq!(run_type_of_template("x"), None);
        assert!(!TemplateField::Nome.required());
        assert!(!TemplateField::Referencia.required());
        assert!(TemplateField::Cpf.required());
    }
}
