use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use uuid::Uuid;

const EXTENSION: &str = ".zip";
const KEY_FOLDER: &str = "company-exports/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFile {
    key: String,
    name: String,
    size_bytes: i64,
    sha256: String,
}

impl ExportFile {
    pub fn new(
        key: impl Into<String>,
        name: impl Into<String>,
        size_bytes: i64,
        sha256: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let (key, name, sha256) = (key.into(), name.into(), sha256.into());

        if !is_key(&key) {
            return Err(invalid(
                "key",
                "A chave do arquivo da exportação é inválida.",
            ));
        }
        if name.len() <= EXTENSION.len()
            || !name.ends_with(EXTENSION)
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        {
            return Err(invalid(
                "name",
                "O nome do arquivo da exportação é inválido.",
            ));
        }
        if size_bytes < 0 {
            return Err(invalid(
                "size_bytes",
                "O tamanho do arquivo da exportação é inválido.",
            ));
        }
        if sha256.len() != 64
            || !sha256
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        {
            return Err(invalid(
                "sha256",
                "O SHA-256 do arquivo da exportação é inválido.",
            ));
        }

        Ok(Self {
            key,
            name,
            size_bytes,
            sha256,
        })
    }

    pub fn key_of(export_id: Uuid) -> String {
        format!("{KEY_FOLDER}{export_id}{EXTENSION}")
    }

    pub fn name_for(company_name: &str, document: &str, ready_at: DateTime<Utc>) -> String {
        let date = ready_at
            .with_timezone(&Sao_Paulo)
            .format("%Y-%m-%d")
            .to_string();
        let parts: Vec<String> = [slug(company_name), slug(document), date]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        format!("{}{EXTENSION}", parts.join("-"))
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn size_bytes(&self) -> i64 {
        self.size_bytes
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

fn is_key(key: &str) -> bool {
    key.strip_prefix(KEY_FOLDER)
        .and_then(|rest| rest.strip_suffix(EXTENSION))
        .and_then(|id| Uuid::parse_str(id).ok())
        .is_some_and(|id| ExportFile::key_of(id) == key)
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn slug(text: &str) -> String {
    let mut slug = String::with_capacity(text.len());
    let mut separated = false;
    for c in text.chars().map(without_accent) {
        if c.is_ascii_alphanumeric() {
            if separated && !slug.is_empty() {
                slug.push('-');
            }
            separated = false;
            slug.push(c);
        } else {
            separated = true;
        }
    }
    slug
}

fn without_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' => 'c',
        'Ç' => 'C',
        'ñ' => 'n',
        'Ñ' => 'N',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    const SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const KEY: &str = "company-exports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5.zip";

    fn file() -> Result<ExportFile, DomainError> {
        ExportFile::new(
            "company-exports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5.zip",
            "Fazenda-Santa-Rita-11222333000181-2026-10-15.zip",
            1024,
            SHA256,
        )
    }

    fn field_of(result: Result<ExportFile, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn keeps_its_key_name_size_and_sha256() {
        let file = file().unwrap();

        assert_eq!(
            file.key(),
            "company-exports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5.zip"
        );
        assert_eq!(
            file.name(),
            "Fazenda-Santa-Rita-11222333000181-2026-10-15.zip"
        );
        assert_eq!(file.size_bytes(), 1024);
        assert_eq!(file.sha256(), SHA256);
    }

    #[test]
    fn the_key_is_the_export_id_in_the_company_exports_folder() {
        let id = Uuid::now_v7();

        assert_eq!(ExportFile::key_of(id), format!("company-exports/{id}.zip"));
    }

    #[test]
    fn accepts_only_a_key_of_an_export_id_in_the_company_exports_folder() {
        let id = Uuid::now_v7();

        assert!(ExportFile::new(ExportFile::key_of(id), "a.zip", 1, SHA256).is_ok());
    }

    #[test]
    fn rejects_any_other_key() {
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";
        for key in [
            String::new(),
            "company-exports/a.zip".to_string(),
            format!("/company-exports/{id}.zip"),
            format!("company-exports//{id}.zip"),
            format!("company-exports/../{id}.zip"),
            format!("company-exports/{id}/../{id}.zip"),
            format!("other/{id}.zip"),
            format!("company-exports/{id}.ZIP"),
            format!("company-exports/{id}.zip.zip"),
            format!("company-exports/{}.zip", id.to_uppercase()),
            format!("company-exports/{}.zip", id.replace('-', "")),
            format!("company-exports/{{{id}}}.zip"),
            format!("company-exports/{id}"),
            id.to_string(),
        ] {
            assert_eq!(
                field_of(ExportFile::new(key.clone(), "a.zip", 1, SHA256)),
                "key",
                "{key}"
            );
        }
    }

    #[test]
    fn rejects_a_name_that_is_not_a_plain_zip_name() {
        for name in [
            ".zip",
            "dados",
            "dados.txt",
            "dados da companhia.zip",
            "a/b.zip",
        ] {
            assert_eq!(
                field_of(ExportFile::new(KEY, name, 1, SHA256)),
                "name",
                "{name}"
            );
        }
    }

    #[test]
    fn rejects_a_negative_size() {
        assert_eq!(
            field_of(ExportFile::new(KEY, "a.zip", -1, SHA256)),
            "size_bytes"
        );
    }

    #[test]
    fn rejects_a_sha256_that_is_not_64_lowercase_hex_digits() {
        for sha256 in ["", "abc", &SHA256.to_uppercase(), &format!("{SHA256}0")] {
            assert_eq!(
                field_of(ExportFile::new(KEY, "a.zip", 1, sha256)),
                "sha256",
                "{sha256}"
            );
        }
    }

    #[test]
    fn the_name_has_the_company_name_the_document_and_the_brasilia_date_of_ready_at() {
        let ready_at = Utc.with_ymd_and_hms(2026, 10, 15, 13, 5, 0).unwrap();

        assert_eq!(
            ExportFile::name_for("Fazenda Santa Rita", "11222333000181", ready_at),
            "Fazenda-Santa-Rita-11222333000181-2026-10-15.zip"
        );
    }

    #[test]
    fn the_date_of_the_name_is_brasilia_time_not_utc() {
        let ready_at = Utc.with_ymd_and_hms(2026, 10, 16, 1, 0, 0).unwrap();

        assert_eq!(
            ExportFile::name_for("Fazenda", "52998224725", ready_at),
            "Fazenda-52998224725-2026-10-15.zip"
        );
    }

    #[test]
    fn the_name_keeps_only_letters_digits_and_hyphens() {
        let ready_at = Utc.with_ymd_and_hms(2026, 10, 15, 13, 0, 0).unwrap();

        assert_eq!(
            ExportFile::name_for(
                "  Cerealista São João & Cia. Ltda. — Matriz ",
                "12ABC34501DE35",
                ready_at
            ),
            "Cerealista-Sao-Joao-Cia-Ltda-Matriz-12ABC34501DE35-2026-10-15.zip"
        );
    }

    #[test]
    fn a_name_without_letters_or_digits_leaves_only_the_document_and_the_date() {
        let ready_at = Utc.with_ymd_and_hms(2026, 10, 15, 13, 0, 0).unwrap();

        assert_eq!(
            ExportFile::name_for("—", "11222333000181", ready_at),
            "11222333000181-2026-10-15.zip"
        );
    }

    #[test]
    fn every_name_it_builds_is_a_valid_file_name() {
        let ready_at = Utc.with_ymd_and_hms(2026, 10, 15, 13, 0, 0).unwrap();
        let name = ExportFile::name_for("Ação & Café \"Ltda\"/Filial", "11222333000181", ready_at);

        assert!(ExportFile::new(KEY, name, 0, SHA256).is_ok());
    }
}
