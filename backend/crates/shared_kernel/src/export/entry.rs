use std::fmt;

use crate::error::DomainError;

#[derive(Clone, PartialEq, Eq)]
pub enum ExportContent {
    Bytes(Vec<u8>),
    Stored { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCheck {
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ExportEntry {
    path: String,
    content: ExportContent,
    check: Option<StoredCheck>,
}

impl ExportEntry {
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, DomainError> {
        Self::checked(path.into(), ExportContent::Bytes(bytes))
    }

    pub fn stored(path: impl Into<String>, key: impl Into<String>) -> Result<Self, DomainError> {
        let key = key.into();
        if !crate::file_key::is_company_file_key(&key) {
            return Err(DomainError::Invalid {
                field: "key",
                message: "A chave do arquivo da exportação é inválida.".to_string(),
            });
        }
        Self::checked(path.into(), ExportContent::Stored { key })
    }

    pub fn stored_checked(
        path: impl Into<String>,
        key: impl Into<String>,
        size_bytes: u64,
        sha256: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let sha256 = sha256.into();
        if sha256.len() != 64
            || !sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(DomainError::Invalid {
                field: "sha256",
                message: "O resumo do arquivo da exportação é inválido.".to_string(),
            });
        }
        let mut entry = Self::stored(path, key)?;
        entry.check = Some(StoredCheck { size_bytes, sha256 });
        Ok(entry)
    }

    fn checked(path: String, content: ExportContent) -> Result<Self, DomainError> {
        if !is_valid(&path) {
            return Err(DomainError::Invalid {
                field: "path",
                message: "O caminho do arquivo da exportação é inválido.".to_string(),
            });
        }

        Ok(Self {
            path,
            content,
            check: None,
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn content(&self) -> &ExportContent {
        &self.content
    }

    pub fn stored_check(&self) -> Option<&StoredCheck> {
        self.check.as_ref()
    }

    pub fn bytes(&self) -> &[u8] {
        match &self.content {
            ExportContent::Bytes(bytes) => bytes,
            ExportContent::Stored { .. } => &[],
        }
    }

    pub fn into_parts(self) -> (String, Vec<u8>) {
        match self.content {
            ExportContent::Bytes(bytes) => (self.path, bytes),
            ExportContent::Stored { .. } => (self.path, Vec::new()),
        }
    }

    pub fn into_content(self) -> (String, ExportContent) {
        (self.path, self.content)
    }
}

impl fmt::Debug for ExportContent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bytes(bytes) => write!(formatter, "Bytes({})", bytes.len()),
            Self::Stored { .. } => formatter.write_str("Stored"),
        }
    }
}

impl fmt::Debug for ExportEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = formatter.debug_struct("ExportEntry");
        debug.field("path", &self.path);
        match &self.content {
            ExportContent::Bytes(bytes) => debug.field("size", &bytes.len()),
            ExportContent::Stored { .. } => debug.field("stored", &true),
        };
        if self.check.is_some() {
            debug.field("checked", &true);
        }
        debug.finish()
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

    const KEY: &str =
        "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/0192f1c2-7a3b-7c4d-8e5f-60718293a4b6";

    #[test]
    fn a_checked_stored_entry_carries_the_size_and_digest_to_verify_and_plain_ones_none() {
        let digest = "a".repeat(64);
        let checked =
            ExportEntry::stored_checked("fiscal/notas/1.xml", KEY, 10, digest.as_str()).unwrap();
        let plain = ExportEntry::stored("tarefas/1.jpg", KEY).unwrap();

        assert_eq!(
            checked.stored_check(),
            Some(&StoredCheck {
                size_bytes: 10,
                sha256: digest
            })
        );
        assert_eq!(checked.content(), plain.content());
        assert_eq!(plain.stored_check(), None);
        for bad in ["A".repeat(64), "a".repeat(63), "g".repeat(64)] {
            assert!(ExportEntry::stored_checked("fiscal/1.xml", KEY, 1, bad).is_err());
        }
        assert!(!format!("{checked:?}").contains("aaaa"));
    }

    #[test]
    fn a_stored_entry_keeps_only_the_key_of_the_file() {
        let entry = ExportEntry::stored("tarefas/fotos-e-videos/1.jpg", KEY).unwrap();

        assert_eq!(entry.path(), "tarefas/fotos-e-videos/1.jpg");
        assert_eq!(
            entry.content(),
            &ExportContent::Stored {
                key: KEY.to_string()
            }
        );
        assert!(entry.bytes().is_empty());
        assert_eq!(
            entry.into_content(),
            (
                "tarefas/fotos-e-videos/1.jpg".to_string(),
                ExportContent::Stored {
                    key: KEY.to_string()
                }
            )
        );
    }

    #[test]
    fn a_stored_entry_refuses_a_key_outside_a_company_folder() {
        for key in [
            "",
            "company-exports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5.zip",
            "tasks/../0192f1c2-7a3b-7c4d-8e5f-60718293a4b6",
            "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/foto.jpg",
        ] {
            assert!(
                matches!(
                    ExportEntry::stored("tarefas/1.jpg", key),
                    Err(DomainError::Invalid { field: "key", .. })
                ),
                "{key}"
            );
        }
    }

    #[test]
    fn a_stored_entry_follows_the_path_rules() {
        assert!(matches!(
            ExportEntry::stored("../1.jpg", KEY),
            Err(DomainError::Invalid { field: "path", .. })
        ));
    }

    #[test]
    fn debug_of_a_stored_entry_never_shows_the_key() {
        let debug = format!("{:?}", ExportEntry::stored("tarefas/1.jpg", KEY).unwrap());

        assert!(debug.contains("tarefas/1.jpg"));
        assert!(!debug.contains("0192f1c2"));
    }
}
