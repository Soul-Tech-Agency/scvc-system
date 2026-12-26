use chrono::{DateTime, Utc};
use shared_kernel::storage::{MediaType, OriginalName};
use shared_kernel::{DomainError, now};
use uuid::Uuid;

use crate::enterprise::value_objects::quote_file_kind::QuoteFileKind;

pub const MAX_FILES: usize = 5;

pub fn limit_reached() -> DomainError {
    DomainError::Rule {
        code: "quote_file_limit",
        message: "Esta cotação já tem 5 arquivos.".to_string(),
    }
}

pub fn company_folder(company_id: Uuid) -> String {
    format!("procurement/{company_id}/")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteFile {
    pub id: Uuid,
    pub company_id: Uuid,
    pub quote_id: Uuid,
    pub kind: QuoteFileKind,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub original_name: Option<OriginalName>,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
}

pub struct NewQuoteFile {
    pub company_id: Uuid,
    pub quote_id: Uuid,
    pub media: MediaType,
    pub size_bytes: usize,
    pub sha256: String,
    pub original_name: Option<OriginalName>,
    pub uploaded_by: Uuid,
}

impl QuoteFile {
    pub fn new(new: NewQuoteFile) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            quote_id: new.quote_id,
            kind: new.media.try_into()?,
            content_type: new.media.mime().to_string(),
            size_bytes: i64::try_from(new.size_bytes).unwrap_or(i64::MAX),
            sha256: new.sha256,
            original_name: new.original_name,
            uploaded_by: new.uploaded_by,
            uploaded_at: now(),
        })
    }

    pub fn key(&self) -> String {
        format!("{}{}", company_folder(self.company_id), self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        (self.kind == QuoteFileKind::Photo).then(|| format!("{}.preview", self.key()))
    }

    pub fn extension(&self) -> &'static str {
        match (self.kind, self.content_type.as_str()) {
            (QuoteFileKind::Excel, _) => "xlsx",
            (QuoteFileKind::Pdf, _) => "pdf",
            (QuoteFileKind::Word, _) => "docx",
            (QuoteFileKind::Photo, "image/png") => "png",
            (QuoteFileKind::Photo, "image/webp") => "webp",
            (QuoteFileKind::Photo, _) => "jpg",
        }
    }
}
