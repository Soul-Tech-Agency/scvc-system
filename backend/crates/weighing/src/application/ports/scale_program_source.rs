use async_trait::async_trait;
use shared_kernel::UseCaseError;

pub const SCALE_PROGRAM_SERVICE: &str = "scale_program_host";
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScaleProgramManifest {
    NotConfigured,
    NotPublished,
    Published { base_url: String, body: Vec<u8> },
}

#[async_trait]
pub trait ScaleProgramSource: Send + Sync {
    async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError>;
}
