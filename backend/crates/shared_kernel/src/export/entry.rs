use std::fmt;

use crate::error::DomainError;

#[derive(Clone, PartialEq, Eq)]
pub struct ExportEntry {
    path: String,
    bytes: Vec<u8>,
}

impl ExportEntry {
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, DomainError> {
        let path = path.into();

        if !is_valid(&path) {
            return Err(DomainError::Invalid {
                field: "path",
                message: "O caminho do arquivo da exportação é inválido.".to_string(),
            });
        }

        Ok(Self { path, bytes })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_parts(self) -> (String, Vec<u8>) {
        (self.path, self.bytes)
    }
}

impl fmt::Debug for ExportEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExportEntry")
            .field("path", &self.path)
            .field("size", &self.bytes.len())
            .finish()
    }
}

fn is_valid(path: &str) -> bool {
    !path.is_empty()
        && !path
            .chars()
            .any(|character| character.is_control() || matches!(character, '\\' | ':'))
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_invalid(path: &str) {
        assert!(
            matches!(
                ExportEntry::new(path, Vec::new()),
                Err(DomainError::Invalid { field: "path", .. })
            ),
            "{path:?} should be invalid"
        );
    }

    #[test]
    fn keeps_the_path_and_the_bytes() {
        let entry = ExportEntry::new("balanca/tickets.csv", b"id\r\n".to_vec()).unwrap();

        assert_eq!(entry.path(), "balanca/tickets.csv");
        assert_eq!(entry.bytes(), b"id\r\n");
        assert_eq!(
            entry.into_parts(),
            ("balanca/tickets.csv".to_string(), b"id\r\n".to_vec())
        );
    }

    #[test]
    fn accepts_a_file_at_the_root_and_nested_folders() {
        assert!(ExportEntry::new("LEIA-ME.txt", Vec::new()).is_ok());
        assert!(
            ExportEntry::new(
                "fiscal/notas/emitidas/35261011222333000181550010000000011000000019.xml",
                Vec::new()
            )
            .is_ok()
        );
    }

    #[test]
    fn rejects_an_empty_path() {
        assert_invalid("");
    }

    #[test]
    fn rejects_an_absolute_path() {
        assert_invalid("/companhia/membros.csv");
    }

    #[test]
    fn rejects_a_path_that_leaves_or_repeats_its_folder() {
        assert_invalid("../membros.csv");
        assert_invalid("companhia/../../membros.csv");
        assert_invalid("companhia/./membros.csv");
        assert_invalid("companhia//membros.csv");
        assert_invalid("companhia/");
    }

    #[test]
    fn rejects_backslashes_drive_letters_and_control_characters() {
        assert_invalid("companhia\\membros.csv");
        assert_invalid("C:membros.csv");
        assert_invalid("companhia/membros\n.csv");
        assert_invalid("companhia/membros\0.csv");
    }

    #[test]
    fn the_message_is_in_portuguese() {
        match ExportEntry::new("", Vec::new()) {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "O caminho do arquivo da exportação é inválido.");
            }
            other => panic!("expected an invalid path, got {other:?}"),
        }
    }

    #[test]
    fn debug_shows_the_size_and_never_the_bytes() {
        let entry =
            ExportEntry::new("companhia/membros.csv", b"maria@example.com".to_vec()).unwrap();

        let debug = format!("{entry:?}");

        assert!(debug.contains("companhia/membros.csv"));
        assert!(debug.contains("size: 17"));
        assert!(!debug.contains("maria"));
    }
}
