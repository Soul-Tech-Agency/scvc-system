use async_trait::async_trait;
use bytes::Bytes;
use shared_kernel::UseCaseError;
use shared_kernel::print_image::PrintFormat;
use uuid::Uuid;

/// Which of an image's two files: the previews draw the small one (ADR 0035 A3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFile {
    Preview,
    Print,
}

/// The pixels and the hash are the print file's, whichever file was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLogo {
    pub format: PrintFormat,
    pub width_px: u32,
    pub height_px: u32,
    pub sha256: Vec<u8>,
    pub file: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundLogo {
    None,
    WithoutFile,
    Found(CompanyLogo),
}

#[async_trait]
pub trait CompanyLogoSource: Send + Sync {
    /// The company's logo now. One replaced while it was read is read again.
    async fn current(&self, company_id: Uuid, file: ImageFile) -> Result<FoundLogo, UseCaseError>;
}
