mod media;
mod memory;
mod memory_staged;
#[cfg(feature = "office")]
mod office;
mod original_name;
mod purpose;
mod staged;
#[cfg(feature = "office")]
pub mod zip_directory;

use std::fmt;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::BoxStream;

use crate::error::{RepositoryError, UseCaseError};

pub use media::{
    ARCHIVE_LIMIT, DOCUMENT_LIMIT, MediaKind, MediaPolicy, MediaType, OFFICE_LIMIT,
    PHOTO_OR_VIDEO_REFUSED, XML_LIMIT,
};
pub use memory::InMemoryFileStorage;
pub use memory_staged::{InMemoryStagedUploads, StagedContent, StagedUploadState};
#[cfg(feature = "office")]
pub use office::{OfficeTurn, office_turn, office_type, read_record_file};
pub use original_name::{ORIGINAL_NAME_MAX_CHARS, OriginalName};
pub use purpose::UploadPurpose;
pub use staged::{
    StagedClaim, StagedFile, StagedRefusal, StagedUploads, UploadPrecheck, UploadTargetKey,
    upload_member,
};

pub type ByteStream = BoxStream<'static, Result<Bytes, UseCaseError>>;

pub struct StoredFile {
    pub size_bytes: Option<u64>,
    pub body: ByteStream,
}

impl fmt::Debug for StoredFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredFile")
            .field("size_bytes", &self.size_bytes)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError>;

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError>;

    async fn delete(&self, key: &str) -> Result<(), UseCaseError>;

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError>;
}

pub fn check_key(key: &str) -> Result<(), UseCaseError> {
    let valid = key.split('/').all(|segment| {
        !matches!(segment, "" | "." | "..")
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    });
    if valid {
        return Ok(());
    }
    Err(UseCaseError::Repository(RepositoryError::Unexpected(
        "a storage key is slash-separated segments of letters, digits, '-', '_', and '.', never '.' or '..'".into(),
    )))
}

pub fn check_company_folder(prefix: &str) -> Result<(), UseCaseError> {
    if crate::file_key::is_company_folder(prefix) {
        return Ok(());
    }
    Err(UseCaseError::Repository(RepositoryError::Unexpected(
        "delete_prefix takes only a company's whole folder of one module".into(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_safe_segments_and_never_leaves_its_folder() {
        assert!(check_key("tasks/0192f1c2-7a3b/file_1.zip").is_ok());
        for key in [
            "",
            "/a",
            "a/",
            "a//b",
            "../other/x",
            "a/./b",
            "a/../b",
            "a\\b",
            "a b",
            "a?b",
            "a%2e%2e/b",
            "á",
        ] {
            assert!(
                matches!(
                    check_key(key),
                    Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
                ),
                "{key}"
            );
        }
    }

    #[test]
    fn only_a_company_folder_may_be_deleted_by_prefix() {
        assert!(check_company_folder("tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/").is_ok());
        for prefix in ["", "tasks/", "tasks/0192f1c2"] {
            assert!(matches!(
                check_company_folder(prefix),
                Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
            ));
        }
    }
}
