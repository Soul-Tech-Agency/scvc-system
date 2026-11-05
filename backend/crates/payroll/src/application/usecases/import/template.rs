use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::import::template::template_csv;
use crate::application::usecases::{PAYROLL_CREATE, require_write};

pub struct GetImportTemplateRequest {
    pub format: Option<String>,
}

pub struct GetImportTemplateResponse {
    pub data: String,
}

pub struct GetImportTemplateUseCase;

impl GetImportTemplateUseCase {
    pub fn handle(
        &self,
        actor: &Actor,
        request: GetImportTemplateRequest,
    ) -> Result<GetImportTemplateResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
        match request.format.as_deref().unwrap_or("csv") {
            "csv" => Ok(GetImportTemplateResponse {
                data: template_csv(),
            }),
            "xlsx" => Err(DomainError::Rule {
                code: "xlsx_unavailable",
                message: "O modelo .xlsx ainda não está disponível. Use o modelo CSV.".to_string(),
            }
            .into()),
            _ => Err(DomainError::Invalid {
                field: "format",
                message: "Escolha csv ou xlsx.".to_string(),
            }
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::import::csv::parse;
    use crate::application::import::template::TEMPLATE_HEADER;
    use crate::application::usecases::fixtures::{folha, forbidden, member, rule_code};

    #[test]
    fn the_csv_template_has_the_documented_header() {
        let response = GetImportTemplateUseCase
            .handle(
                &folha(Uuid::nil()),
                GetImportTemplateRequest { format: None },
            )
            .unwrap();
        let table = parse(response.data.as_bytes()).unwrap();

        assert_eq!(table.header, TEMPLATE_HEADER);
        assert_eq!(table.rows.len(), 1);
        assert_eq!(
            rule_code(
                GetImportTemplateUseCase
                    .handle(
                        &folha(Uuid::nil()),
                        GetImportTemplateRequest {
                            format: Some("xlsx".to_string())
                        }
                    )
                    .map(|response| response.data)
            ),
            "xlsx_unavailable"
        );
        assert_eq!(
            forbidden(
                GetImportTemplateUseCase
                    .handle(
                        &member(Uuid::nil(), &["payroll:read"]),
                        GetImportTemplateRequest { format: None }
                    )
                    .map(|response| response.data)
            ),
            "payroll:create"
        );
    }
}
