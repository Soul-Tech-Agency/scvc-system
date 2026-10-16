use std::fmt;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::BoxStream;
use shared_kernel::UseCaseError;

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
}
