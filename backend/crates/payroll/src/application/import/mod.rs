pub mod csv;
pub mod numbers;
pub mod template;
pub mod xlsx;

use bytes::Bytes;
use shared_kernel::storage::{MediaType, office_turn, office_type};
use shared_kernel::{RepositoryError, UseCaseError};

use crate::enterprise::entities::import::Problem;
use crate::enterprise::value_objects::kinds::ImportFormat;

const XLS_MAGIC: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

pub trait RunSourceParser: Send + Sync {
    fn parse(&self, bytes: &[u8]) -> Result<csv::Table, Problem>;
}

pub struct CsvTemplateParser;

impl RunSourceParser for CsvTemplateParser {
    fn parse(&self, bytes: &[u8]) -> Result<csv::Table, Problem> {
        csv::parse(bytes)
    }
}

pub struct XlsxTemplateParser;

impl RunSourceParser for XlsxTemplateParser {
    fn parse(&self, bytes: &[u8]) -> Result<csv::Table, Problem> {
        xlsx::parse(bytes)
    }
}

pub fn detect_format(file_name: Option<&str>, bytes: &[u8]) -> Result<ImportFormat, Problem> {
    let extension = file_name
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    if bytes.starts_with(XLS_MAGIC) || extension.as_deref() == Some("xls") {
        return Err(Problem::error(
            None,
            None,
            "xls_refused",
            "Arquivos .xls ou com senha não são aceitos. Salve como .xlsx sem senha ou .csv."
                .to_string(),
        ));
    }
    if bytes.starts_with(ZIP_MAGIC) || extension.as_deref() == Some("xlsx") {
        return Ok(ImportFormat::Xlsx);
    }
    Ok(ImportFormat::Csv)
}

pub fn parser_for(format: ImportFormat) -> Result<Box<dyn RunSourceParser>, Problem> {
    match format {
        ImportFormat::Csv => Ok(Box::new(CsvTemplateParser)),
        ImportFormat::Xlsx => Ok(Box::new(XlsxTemplateParser)),
        ImportFormat::AccountantLayout | ImportFormat::Pdf => Err(Problem::error(
            None,
            None,
            "format_unavailable",
            "Este formato de importação ainda não está disponível.".to_string(),
        )),
    }
}

/// An `.xlsx` is checked as an archive first and read off the async threads, two at a time.
pub async fn read_table(
    format: ImportFormat,
    bytes: &[u8],
) -> Result<Result<csv::Table, Problem>, UseCaseError> {
    let parser = match parser_for(format) {
        Ok(parser) => parser,
        Err(problem) => return Ok(Err(problem)),
    };
    if format != ImportFormat::Xlsx {
        return Ok(parser.parse(bytes));
    }
    let turn = office_turn().await?;
    let bytes = Bytes::copy_from_slice(bytes);
    if office_type(&turn, bytes.clone()).await? != Some(MediaType::Xlsx) {
        return Ok(Err(xlsx::unreadable()));
    }
    Ok(tokio::task::spawn_blocking(move || {
        let _turn = turn;
        parser.parse(&bytes)
    })
    .await
    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xls_is_refused_xlsx_detected_and_anything_else_is_csv() {
        assert_eq!(
            detect_format(Some("folha.XLS"), b"x").unwrap_err().code,
            "xls_refused"
        );
        assert_eq!(
            detect_format(None, XLS_MAGIC).unwrap_err().code,
            "xls_refused"
        );
        assert_eq!(
            detect_format(None, b"PK\x03\x04rest"),
            Ok(ImportFormat::Xlsx)
        );
        assert_eq!(
            detect_format(Some("folha.csv"), b"cpf;valor"),
            Ok(ImportFormat::Csv)
        );
        assert!(parser_for(ImportFormat::Xlsx).is_ok());
        assert_eq!(
            parser_for(ImportFormat::Pdf)
                .err()
                .map(|problem| problem.code),
            Some("format_unavailable".to_string())
        );
    }
}
