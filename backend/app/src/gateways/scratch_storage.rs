use std::path::PathBuf;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::storage::{ByteStream, FileStorage, StoredFile};
use uuid::Uuid;

use super::LocalFileStorage;

/// A `LocalFileStorage` in its own temp directory (`<prefix>-<uuid>`) that is removed when the
/// last clone of the storage is dropped, so a test run leaves nothing in the temp directory. The
/// router or the jobs keep an `Arc` of it, so it lives as long as they do.
pub struct ScratchStorage {
    root: PathBuf,
    inner: LocalFileStorage,
}

impl ScratchStorage {
    pub fn new(prefix: &str) -> Self {
        let root = std::env::temp_dir().join(format!("{prefix}-{}", Uuid::now_v7()));
        Self {
            inner: LocalFileStorage::new(root.clone()),
            root,
        }
    }
}

impl Drop for ScratchStorage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[async_trait]
impl FileStorage for ScratchStorage {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
        self.inner.put(key, body).await
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        self.inner.get(key).await
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        self.inner.delete(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        self.inner.delete_prefix(prefix).await
    }
}
