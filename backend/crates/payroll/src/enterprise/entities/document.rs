use chrono::{DateTime, Months, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::kinds::DocumentPurpose;

pub const RETENTION_YEARS: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    id: Uuid,
    company_id: Uuid,
    purpose: DocumentPurpose,
    media_type: String,
    size_bytes: i64,
    sha256: String,
    document_date: Option<NaiveDate>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    purged_at: Option<DateTime<Utc>>,
}

pub fn storage_key(company_id: Uuid, id: Uuid) -> String {
    format!("payroll/{company_id}/{id}")
}

pub fn company_folder(company_id: Uuid) -> String {
    format!("payroll/{company_id}/")
}

pub struct NewDocument<'a> {
    pub company_id: Uuid,
    pub purpose: DocumentPurpose,
    pub media_type: &'a str,
    pub size_bytes: u64,
    pub sha256: &'a str,
    pub document_date: Option<NaiveDate>,
    pub uploaded_by: Uuid,
    pub now: DateTime<Utc>,
}

impl Document {
    pub fn new(new: NewDocument<'_>) -> Result<Self, DomainError> {
        let size_bytes = i64::try_from(new.size_bytes)
            .ok()
            .filter(|size| *size > 0)
            .ok_or_else(|| DomainError::Invalid {
                field: "file",
                message: "O arquivo está vazio.".to_string(),
            })?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            purpose: new.purpose,
            media_type: new.media_type.to_string(),
            size_bytes,
            sha256: new.sha256.to_string(),
            document_date: new.document_date,
            uploaded_by: new.uploaded_by,
            uploaded_at: new.now,
            purged_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        purpose: DocumentPurpose,
        media_type: String,
        size_bytes: i64,
        sha256: String,
        document_date: Option<NaiveDate>,
        uploaded_by: Uuid,
        uploaded_at: DateTime<Utc>,
        purged_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            purpose,
            media_type,
            size_bytes,
            sha256,
            document_date,
            uploaded_by,
            uploaded_at,
            purged_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn purpose(&self) -> DocumentPurpose {
        self.purpose
    }

    pub fn storage_key(&self) -> String {
        storage_key(self.company_id, self.id)
    }

    pub fn media_type(&self) -> &str {
        &self.media_type
    }

    pub fn size_bytes(&self) -> i64 {
        self.size_bytes
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn document_date(&self) -> Option<NaiveDate> {
        self.document_date
    }

    pub fn uploaded_by(&self) -> Uuid {
        self.uploaded_by
    }

    pub fn uploaded_at(&self) -> DateTime<Utc> {
        self.uploaded_at
    }

    pub fn purged_at(&self) -> Option<DateTime<Utc>> {
        self.purged_at
    }

    pub fn retain_until(&self) -> NaiveDate {
        let start = self
            .document_date
            .unwrap_or_else(|| self.uploaded_at.with_timezone(&Sao_Paulo).date_naive());
        start
            .checked_add_months(Months::new(12 * RETENTION_YEARS))
            .unwrap_or(NaiveDate::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(document_date: Option<NaiveDate>, size_bytes: u64) -> Result<Document, DomainError> {
        Document::new(NewDocument {
            company_id: Uuid::nil(),
            purpose: DocumentPurpose::AccountantReport,
            media_type: "application/pdf",
            size_bytes,
            sha256: "ab",
            document_date,
            uploaded_by: Uuid::nil(),
            now: "2026-11-06T01:30:00Z".parse().unwrap(),
        })
    }

    #[test]
    fn retention_is_five_years_from_the_date_or_the_brasilia_upload_day() {
        assert_eq!(
            new(Some("2026-10-31".parse().unwrap()), 1)
                .unwrap()
                .retain_until(),
            "2031-10-31".parse::<NaiveDate>().unwrap()
        );
        assert_eq!(
            new(None, 1).unwrap().retain_until(),
            "2031-11-05".parse::<NaiveDate>().unwrap()
        );
    }

    #[test]
    fn the_key_is_the_company_folder_and_the_id() {
        let document = new(None, 1).unwrap();

        assert_eq!(
            document.storage_key(),
            format!("payroll/{}/{}", Uuid::nil(), document.id())
        );
        assert!(
            document
                .storage_key()
                .starts_with(&company_folder(Uuid::nil()))
        );
        assert!(new(None, 0).is_err());
    }
}
