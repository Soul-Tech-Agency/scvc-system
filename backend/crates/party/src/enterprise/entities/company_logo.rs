use chrono::{DateTime, Utc};
use shared_kernel::print_image::PrintFormat;
use uuid::Uuid;

/// The folder of the company's files, whole.
pub fn folder(company_id: Uuid) -> String {
    format!("party/{company_id}/")
}

/// The company's one logo. The size, the pixels and the hash describe the print file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLogo {
    pub company_id: Uuid,
    pub file_id: Uuid,
    pub format: PrintFormat,
    pub width_px: u32,
    pub height_px: u32,
    pub size_bytes: usize,
    pub sha256: Vec<u8>,
    pub updated_by: Uuid,
    pub updated_at: DateTime<Utc>,
}

impl CompanyLogo {
    pub fn key(&self) -> String {
        format!("{}{}", folder(self.company_id), self.file_id)
    }

    /// The print file's key and the preview's.
    pub fn keys(&self) -> [String; 2] {
        let key = self.key();
        let preview = format!("{key}.preview");
        [key, preview]
    }

    pub fn file_name(&self) -> &'static str {
        match self.format {
            PrintFormat::Png => "logotipo.png",
            PrintFormat::Jpeg => "logotipo.jpg",
        }
    }
}
