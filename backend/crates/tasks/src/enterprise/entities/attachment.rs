use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::storage::MediaType;
use uuid::Uuid;

use crate::enterprise::value_objects::attachment_kind::AttachmentKind;

const MODULE_FOLDER: &str = "tasks";
const PREVIEW_SUFFIX: &str = ".preview";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    pub removed_by: Uuid,
    pub removed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    id: Uuid,
    company_id: Uuid,
    observation_id: Uuid,
    kind: AttachmentKind,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removal: Option<Removal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentUpload {
    id: Uuid,
    company_id: Uuid,
    observation_id: Uuid,
    media: MediaType,
    kind: AttachmentKind,
    uploaded_by: Uuid,
}

pub struct AttachmentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub observation_id: Uuid,
    pub kind: AttachmentKind,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    pub removal: Option<Removal>,
}

fn file_key(company_id: Uuid, id: Uuid) -> String {
    format!("{MODULE_FOLDER}/{company_id}/{id}")
}

fn preview_key(company_id: Uuid, id: Uuid) -> String {
    format!("{}{PREVIEW_SUFFIX}", file_key(company_id, id))
}

pub fn company_folder(company_id: Uuid) -> String {
    format!("{MODULE_FOLDER}/{company_id}/")
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn corrupt(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "attachment",
        message: message.to_string(),
    }
}

impl AttachmentUpload {
    pub fn new(
        company_id: Uuid,
        observation_id: Uuid,
        media: MediaType,
        uploaded_by: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            observation_id,
            media,
            kind: media.kind().try_into()?,
            uploaded_by,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn kind(&self) -> AttachmentKind {
        self.kind
    }

    pub fn key(&self) -> String {
        file_key(self.company_id, self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        (self.kind() == AttachmentKind::Photo).then(|| preview_key(self.company_id, self.id))
    }

    pub fn stored(self, size_bytes: u64, sha256: String) -> Result<Attachment, DomainError> {
        if size_bytes == 0 {
            return Err(DomainError::Invalid {
                field: "file",
                message: "O arquivo está vazio.".to_string(),
            });
        }
        self.media.check_size(size_bytes)?;
        if !is_sha256(&sha256) {
            return Err(corrupt("O SHA-256 do arquivo é inválido."));
        }
        Ok(Attachment {
            id: self.id,
            company_id: self.company_id,
            observation_id: self.observation_id,
            kind: self.kind(),
            content_type: self.media.mime().to_string(),
            size_bytes: i64::try_from(size_bytes).map_err(|_| corrupt("Tamanho inválido."))?,
            sha256,
            uploaded_by: self.uploaded_by,
            uploaded_at: Utc::now(),
            removal: None,
        })
    }
}

impl Attachment {
    pub fn restore(record: AttachmentRecord) -> Result<Self, DomainError> {
        if !is_sha256(&record.sha256) {
            return Err(corrupt("O SHA-256 do arquivo é inválido."));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            observation_id: record.observation_id,
            kind: record.kind,
            content_type: record.content_type,
            size_bytes: record.size_bytes,
            sha256: record.sha256,
            uploaded_by: record.uploaded_by,
            uploaded_at: record.uploaded_at,
            removal: record.removal,
        })
    }

    pub fn remove(&mut self, removed_by: Uuid) {
        self.removal = Some(Removal {
            removed_by,
            removed_at: Utc::now(),
        });
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn observation_id(&self) -> Uuid {
        self.observation_id
    }

    pub fn kind(&self) -> AttachmentKind {
        self.kind
    }

    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    pub fn size_bytes(&self) -> i64 {
        self.size_bytes
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn uploaded_by(&self) -> Uuid {
        self.uploaded_by
    }

    pub fn uploaded_at(&self) -> DateTime<Utc> {
        self.uploaded_at
    }

    pub fn removal(&self) -> Option<Removal> {
        self.removal
    }

    pub fn is_removed(&self) -> bool {
        self.removal.is_some()
    }

    pub fn key(&self) -> String {
        file_key(self.company_id, self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        (self.kind == AttachmentKind::Photo).then(|| preview_key(self.company_id, self.id))
    }

    pub fn extension(&self) -> &'static str {
        match self.content_type.as_str() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "video/mp4" => "mp4",
            "video/quicktime" => "mov",
            _ => "webm",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn upload(media: MediaType) -> AttachmentUpload {
        AttachmentUpload::new(Uuid::now_v7(), Uuid::now_v7(), media, Uuid::now_v7()).unwrap()
    }

    #[test]
    fn an_upload_is_never_a_document() {
        let refused = AttachmentUpload::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            MediaType::Pdf,
            Uuid::now_v7(),
        );

        assert!(matches!(
            refused,
            Err(DomainError::Invalid { field: "file", message })
                if message == "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        ));
    }

    #[test]
    fn a_photo_is_kept_under_the_company_folder_with_its_preview() {
        let upload = upload(MediaType::Jpeg);
        let company = upload.company_id;

        let attachment = upload.clone().stored(5, SHA.to_string()).unwrap();

        assert_eq!(
            attachment.key(),
            format!("tasks/{company}/{}", attachment.id())
        );
        assert_eq!(attachment.key(), upload.key());
        assert_eq!(
            attachment.preview_key(),
            Some(format!("tasks/{company}/{}.preview", attachment.id()))
        );
        assert_eq!(attachment.kind(), AttachmentKind::Photo);
        assert_eq!(attachment.content_type(), "image/jpeg");
        assert_eq!(attachment.extension(), "jpg");
        assert!(!attachment.is_removed());
        assert_eq!(company_folder(company), format!("tasks/{company}/"));
    }

    #[test]
    fn a_video_has_no_preview() {
        let attachment = upload(MediaType::QuickTime)
            .stored(5, SHA.to_string())
            .unwrap();

        assert_eq!(attachment.kind(), AttachmentKind::Video);
        assert_eq!(attachment.preview_key(), None);
        assert_eq!(attachment.extension(), "mov");
    }

    #[test]
    fn refuses_an_empty_file_one_above_its_limit_and_a_bad_digest() {
        let empty = upload(MediaType::Png).stored(0, SHA.to_string());
        let big = upload(MediaType::Png).stored(10 * 1024 * 1024 + 1, SHA.to_string());
        let digest = upload(MediaType::Png).stored(5, SHA.to_uppercase());

        assert!(
            matches!(empty, Err(DomainError::Invalid { field: "file", message }) if message == "O arquivo está vazio.")
        );
        assert!(
            matches!(big, Err(DomainError::Invalid { field: "file", message }) if message == "A foto passa de 10 MB.")
        );
        assert!(matches!(digest, Err(DomainError::Invalid { .. })));
    }

    #[test]
    fn removal_records_who_and_when() {
        let mut attachment = upload(MediaType::Webp).stored(5, SHA.to_string()).unwrap();
        let ana = Uuid::now_v7();

        attachment.remove(ana);

        assert!(attachment.is_removed());
        assert_eq!(attachment.removal().unwrap().removed_by, ana);
    }
}
