use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::storage::FileStorage;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::invoice_repository::{
    FileContent, FileInfo, StoredFile,
};

pub struct FileBytes {
    pub info: FileInfo,
    pub bytes: Vec<u8>,
}

fn unreadable(invoice_id: Uuid, info: &FileInfo, code: &'static str) -> UseCaseError {
    tracing::error!(
        invoice_id = %invoice_id,
        kind = info.kind.as_str(),
        code,
        "a note's file in the bucket could not be served"
    );
    UseCaseError::Repository(RepositoryError::Unexpected(code.into()))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub async fn file_bytes(
    storage: &dyn FileStorage,
    invoice_id: Uuid,
    file: StoredFile,
) -> Result<FileBytes, UseCaseError> {
    let StoredFile { info, content } = file;
    let key = match content {
        FileContent::Inline(bytes) => return Ok(FileBytes { info, bytes }),
        FileContent::Stored { key } => key,
    };
    let expected = usize::try_from(info.size)
        .map_err(|_| unreadable(invoice_id, &info, "fiscal_file_size"))?;
    let stored = storage
        .get(&key)
        .await?
        .ok_or_else(|| unreadable(invoice_id, &info, "fiscal_file_missing"))?;
    let mut body = stored.body;
    let mut bytes = Vec::with_capacity(expected);
    let mut hasher = Sha256::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if bytes.len() + chunk.len() > expected {
            return Err(unreadable(invoice_id, &info, "fiscal_file_digest_mismatch"));
        }
        hasher.update(&chunk);
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() != expected || hex(&hasher.finalize()) != info.sha256 {
        return Err(unreadable(invoice_id, &info, "fiscal_file_digest_mismatch"));
    }
    Ok(FileBytes { info, bytes })
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::enterprise::value_objects::invoice::FileKind;

    fn info(bytes: &[u8]) -> FileInfo {
        FileInfo {
            kind: FileKind::ReceivedXml,
            content_type: "application/xml".to_string(),
            size: bytes.len() as i64,
            sha256: hex(&Sha256::digest(bytes)),
        }
    }

    fn stored(key: &str, bytes: &[u8]) -> StoredFile {
        StoredFile {
            info: info(bytes),
            content: FileContent::Stored {
                key: key.to_string(),
            },
        }
    }

    const KEY: &str =
        "fiscal/0190a1b2-0000-7000-8000-000000000001/0190a1b2-0000-7000-8000-000000000002";

    #[tokio::test]
    async fn an_inline_file_is_given_as_stored_without_touching_the_bucket() {
        let storage = InMemoryFileStorage::default();
        storage.fail_gets(true);

        let file = file_bytes(
            &storage,
            Uuid::now_v7(),
            StoredFile {
                info: info(b"<NFe/>"),
                content: FileContent::Inline(b"<NFe/>".to_vec()),
            },
        )
        .await
        .unwrap();

        assert_eq!(file.bytes, b"<NFe/>");
    }

    #[tokio::test]
    async fn a_file_in_the_bucket_is_read_and_checked_against_its_digest() {
        let storage = InMemoryFileStorage::with(KEY, b"<nfeProc/>");

        let file = file_bytes(&storage, Uuid::now_v7(), stored(KEY, b"<nfeProc/>"))
            .await
            .unwrap();

        assert_eq!(file.bytes, b"<nfeProc/>");
        assert_eq!(file.info.kind, FileKind::ReceivedXml);
    }

    #[tokio::test]
    async fn changed_longer_shorter_or_missing_bytes_are_never_served() {
        for (object, recorded) in [
            (Some(&b"<nfeProc/>"[..]), &b"<nfeProx/>"[..]),
            (Some(&b"<nfeProc/>!"[..]), &b"<nfeProc/>"[..]),
            (Some(&b"<nfeProc"[..]), &b"<nfeProc/>"[..]),
            (None, &b"<nfeProc/>"[..]),
        ] {
            let storage = InMemoryFileStorage::default();
            if let Some(object) = object {
                storage.insert(KEY, object);
            }

            let result = file_bytes(&storage, Uuid::now_v7(), stored(KEY, recorded)).await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
                ),
                "{object:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_bucket_failure_is_the_gateways_error() {
        let storage = InMemoryFileStorage::with(KEY, b"<nfeProc/>");
        storage.fail_gets(true);

        let result = file_bytes(&storage, Uuid::now_v7(), stored(KEY, b"<nfeProc/>")).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }
}
