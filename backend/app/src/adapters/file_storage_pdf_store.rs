use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::{StreamExt, TryStreamExt};
use printable_forms::{PdfStore, StoredPdf};
use sha2::{Digest, Sha256};
use shared_kernel::storage::FileStorage;
use shared_kernel::{RepositoryError, UseCaseError};

pub struct FileStoragePdfStore {
    file_storage: Arc<dyn FileStorage>,
}

impl FileStoragePdfStore {
    pub fn new(file_storage: Arc<dyn FileStorage>) -> Self {
        Self { file_storage }
    }
}

fn unexpected(message: &'static str) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(message.into()))
}

#[async_trait]
impl PdfStore for FileStoragePdfStore {
    async fn put(&self, key: &str, pdf: Vec<u8>) -> Result<StoredPdf, UseCaseError> {
        let sha256 = Sha256::digest(&pdf).to_vec();
        let size = i64::try_from(pdf.len()).map_err(|_| unexpected("the PDF is too large"))?;
        let body = Bytes::from(pdf);
        self.file_storage
            .put(
                key,
                futures_util::stream::once(async move { Ok(body) }).boxed(),
            )
            .await?;
        Ok(StoredPdf { sha256, size })
    }

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        let Some(stored) = self.file_storage.get(key).await? else {
            return Ok(None);
        };
        let chunks: Vec<Bytes> = stored.body.try_collect().await?;
        Ok(Some(chunks.concat()))
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        self.file_storage.delete_prefix(prefix).await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;
    use uuid::Uuid;

    use super::*;

    fn store() -> (Arc<InMemoryFileStorage>, FileStoragePdfStore) {
        let storage = Arc::new(InMemoryFileStorage::default());
        (storage.clone(), FileStoragePdfStore::new(storage))
    }

    #[tokio::test]
    async fn put_answers_the_sha256_and_the_size_and_get_reads_the_same_bytes() {
        let (_, store) = store();
        let key = format!("printable_forms/{}/{}", Uuid::now_v7(), Uuid::now_v7());
        let pdf = b"%PDF-1.7 documento".to_vec();

        let stored = store.put(&key, pdf.clone()).await.unwrap();

        assert_eq!(stored.sha256, Sha256::digest(&pdf).to_vec());
        assert_eq!(stored.size, pdf.len() as i64);
        assert_eq!(store.get(&key).await.unwrap(), Some(pdf));
    }

    #[tokio::test]
    async fn get_of_a_missing_key_is_none() {
        let (_, store) = store();
        let key = format!("printable_forms/{}/{}", Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(store.get(&key).await.unwrap(), None);
    }

    #[tokio::test]
    async fn delete_prefix_removes_only_the_company_folder() {
        let (_, store) = store();
        let company = Uuid::now_v7();
        let other = Uuid::now_v7();
        let ours = format!("printable_forms/{company}/{}", Uuid::now_v7());
        let theirs = format!("printable_forms/{other}/{}", Uuid::now_v7());
        store.put(&ours, b"a".to_vec()).await.unwrap();
        store.put(&theirs, b"b".to_vec()).await.unwrap();

        let deleted = store
            .delete_prefix(&format!("printable_forms/{company}/"))
            .await
            .unwrap();

        assert_eq!(deleted, 1);
        assert_eq!(store.get(&ours).await.unwrap(), None);
        assert_eq!(store.get(&theirs).await.unwrap(), Some(b"b".to_vec()));
    }
}
