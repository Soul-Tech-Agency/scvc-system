use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::storage::{MediaKind, MediaPolicy, MediaType, OriginalName};
use uuid::Uuid;

use crate::enterprise::value_objects::contract_attachment_kind::ContractAttachmentKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;

const MODULE_FOLDER: &str = "finance";
const PREVIEW_SUFFIX: &str = ".preview";
const ID_PREFIX: usize = 8;
pub const REFUSED_TYPE: &str = "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).";
pub const LIMIT: usize = 10;
pub const POLICY: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Photo, MediaKind::Document],
    refused_message: REFUSED_TYPE,
    max_bytes: None,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractFileType {
    Pdf,
    Jpeg,
    Png,
    Webp,
}

impl ContractFileType {
    pub fn from_mime(content_type: &str) -> Option<Self> {
        match content_type {
            "application/pdf" => Some(Self::Pdf),
            "image/jpeg" => Some(Self::Jpeg),
            "image/png" => Some(Self::Png),
            "image/webp" => Some(Self::Webp),
            _ => None,
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }

    pub fn kind(self) -> ContractAttachmentKind {
        match self {
            Self::Pdf => ContractAttachmentKind::Document,
            Self::Jpeg | Self::Png | Self::Webp => ContractAttachmentKind::Photo,
        }
    }
}

impl TryFrom<MediaType> for ContractFileType {
    type Error = DomainError;

    fn try_from(media: MediaType) -> Result<Self, Self::Error> {
        match media {
            MediaType::Pdf => Ok(Self::Pdf),
            MediaType::Jpeg => Ok(Self::Jpeg),
            MediaType::Png => Ok(Self::Png),
            MediaType::Webp => Ok(Self::Webp),
            MediaType::Mp4
            | MediaType::QuickTime
            | MediaType::Webm
            | MediaType::Xml
            | MediaType::Zip
            | MediaType::Docx
            | MediaType::Xlsx => Err(DomainError::Invalid {
                field: "file",
                message: REFUSED_TYPE.to_string(),
            }),
        }
    }
}

pub fn limit_reached() -> DomainError {
    DomainError::Rule {
        code: "attachment_limit",
        message: "Este contrato já tem 10 arquivos. Remova um antes de enviar outro.".to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    pub removed_by: Uuid,
    pub removed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractAttachment {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    file_type: ContractFileType,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removal: Option<Removal>,
    original_name: Option<OriginalName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractAttachmentUpload {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    media: MediaType,
    file_type: ContractFileType,
    uploaded_by: Uuid,
}

pub struct ContractAttachmentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub kind: ContractAttachmentKind,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    pub removal: Option<Removal>,
    pub original_name: Option<String>,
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

fn number_segment(number: Option<&ContractNumber>, contract_id: Uuid) -> String {
    let mut segment = String::new();
    for character in number
        .map(ContractNumber::as_str)
        .unwrap_or_default()
        .chars()
    {
        if character.is_ascii_alphanumeric() {
            segment.push(character);
        } else if !segment.is_empty() && !segment.ends_with('-') {
            segment.push('-');
        }
    }
    let segment = segment.trim_end_matches('-');
    if segment.is_empty() {
        contract_id.to_string()[..ID_PREFIX].to_string()
    } else {
        segment.to_string()
    }
}

impl ContractAttachmentUpload {
    pub fn new(
        company_id: Uuid,
        contract_id: Uuid,
        media: MediaType,
        uploaded_by: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            contract_id,
            media,
            file_type: media.try_into()?,
            uploaded_by,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn kind(&self) -> ContractAttachmentKind {
        self.file_type.kind()
    }

    pub fn key(&self) -> String {
        file_key(self.company_id, self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        (self.kind() == ContractAttachmentKind::Photo)
            .then(|| preview_key(self.company_id, self.id))
    }

    pub fn stored(
        self,
        size_bytes: u64,
        sha256: String,
    ) -> Result<ContractAttachment, DomainError> {
        if size_bytes == 0 {
            return Err(DomainError::Invalid {
                field: "file",
                message: "O arquivo está vazio.".to_string(),
            });
        }
        POLICY.check_size(self.media, size_bytes)?;
        if !is_sha256(&sha256) {
            return Err(corrupt("O SHA-256 do arquivo é inválido."));
        }
        Ok(ContractAttachment {
            id: self.id,
            company_id: self.company_id,
            contract_id: self.contract_id,
            file_type: self.file_type,
            size_bytes: i64::try_from(size_bytes).map_err(|_| corrupt("Tamanho inválido."))?,
            sha256,
            uploaded_by: self.uploaded_by,
            uploaded_at: Utc::now(),
            removal: None,
            original_name: None,
        })
    }
}

impl ContractAttachment {
    pub fn restore(record: ContractAttachmentRecord) -> Result<Self, DomainError> {
        let file_type = ContractFileType::from_mime(&record.content_type)
            .filter(|file_type| file_type.kind() == record.kind)
            .ok_or_else(|| corrupt("O tipo do arquivo é inválido."))?;
        if !is_sha256(&record.sha256) {
            return Err(corrupt("O SHA-256 do arquivo é inválido."));
        }
        if record.size_bytes <= 0 {
            return Err(corrupt("Tamanho inválido."));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            contract_id: record.contract_id,
            file_type,
            size_bytes: record.size_bytes,
            sha256: record.sha256,
            uploaded_by: record.uploaded_by,
            uploaded_at: record.uploaded_at,
            removal: record.removal,
            original_name: record.original_name.as_deref().and_then(OriginalName::new),
        })
    }

    pub fn remove(&mut self, removed_by: Uuid) {
        self.removal = Some(Removal {
            removed_by,
            removed_at: Utc::now(),
        });
        self.original_name = None;
    }

    /// The name the user's file had (ADR 0016 Decision 14): new uploads only, cleared on
    /// removal (L11).
    pub fn original_name(&self) -> Option<&OriginalName> {
        self.original_name.as_ref()
    }

    pub fn named(mut self, original_name: Option<OriginalName>) -> Self {
        self.original_name = original_name;
        self
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn contract_id(&self) -> Uuid {
        self.contract_id
    }

    pub fn kind(&self) -> ContractAttachmentKind {
        self.file_type.kind()
    }

    pub fn file_type(&self) -> ContractFileType {
        self.file_type
    }

    pub fn content_type(&self) -> &'static str {
        self.file_type.mime()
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
        (self.kind() == ContractAttachmentKind::Photo)
            .then(|| preview_key(self.company_id, self.id))
    }

    pub fn keys(&self) -> Vec<String> {
        std::iter::once(self.key())
            .chain(self.preview_key())
            .collect()
    }

    pub fn file_name(&self, number: Option<&ContractNumber>, position: usize) -> String {
        self.file_name_with("contrato", number, position)
    }

    /// The system's name: `<prefix>-<número>-<n>.<ext>`. Partner contracts use `contrato-socio`.
    pub fn file_name_with(
        &self,
        prefix: &str,
        number: Option<&ContractNumber>,
        position: usize,
    ) -> String {
        format!(
            "{prefix}-{}-{position}.{}",
            number_segment(number, self.contract_id),
            self.file_type.extension()
        )
    }
}

pub fn position_of(attachments: &[ContractAttachment], id: Uuid) -> usize {
    position_among(
        attachments
            .iter()
            .map(|attachment| (attachment.uploaded_at, attachment.id)),
        id,
    )
}

/// The 1-based place of `id` among all the parent's attachments, removed ones included, by
/// `(uploaded_at, id)`; after the last one when it is not among them yet.
pub fn position_among(attachments: impl Iterator<Item = (DateTime<Utc>, Uuid)>, id: Uuid) -> usize {
    let mut ordered: Vec<(DateTime<Utc>, Uuid)> = attachments.collect();
    ordered.sort();
    ordered
        .iter()
        .position(|(_, attachment_id)| *attachment_id == id)
        .map_or(ordered.len() + 1, |index| index + 1)
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn upload(media: MediaType) -> ContractAttachmentUpload {
        ContractAttachmentUpload::new(Uuid::now_v7(), Uuid::now_v7(), media, Uuid::now_v7())
            .unwrap()
    }

    fn invalid_file(error: DomainError) -> String {
        match error {
            DomainError::Invalid {
                field: "file",
                message,
            } => message,
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    fn number(text: &str) -> ContractNumber {
        ContractNumber::new(text).unwrap()
    }

    #[test]
    fn a_pdf_is_a_document_without_a_preview_and_a_photo_has_one() {
        let pdf = upload(MediaType::Pdf);
        let photo = upload(MediaType::Png);

        assert_eq!(pdf.kind(), ContractAttachmentKind::Document);
        assert_eq!(pdf.preview_key(), None);
        assert_eq!(photo.kind(), ContractAttachmentKind::Photo);
        assert_eq!(
            photo.preview_key(),
            Some(format!("{}.preview", photo.key()))
        );
        assert!(pdf.key().starts_with("finance/"));
    }

    #[test]
    fn a_video_is_refused_with_the_contracts_message() {
        let refused = ContractAttachmentUpload::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            MediaType::Mp4,
            Uuid::now_v7(),
        );

        assert_eq!(invalid_file(refused.unwrap_err()), REFUSED_TYPE);
    }

    #[test]
    fn an_xml_or_a_zip_is_refused_with_the_contracts_message() {
        let xml = MediaType::sniff_for(b"<?xml version=\"1.0\"?><nfeProc/>", &POLICY).unwrap();
        for media in [xml, MediaType::Zip] {
            let refused = ContractAttachmentUpload::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                media,
                Uuid::now_v7(),
            );

            assert_eq!(invalid_file(refused.unwrap_err()), REFUSED_TYPE);
        }
        assert_eq!(
            invalid_file(MediaType::sniff_for(b"PK\x03\x04\x14\0", &POLICY).unwrap_err()),
            REFUSED_TYPE
        );
    }

    #[test]
    fn the_policy_takes_a_pdf_and_a_photo_and_refuses_a_video_by_its_bytes() {
        assert_eq!(
            MediaType::sniff_for(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3", &POLICY).unwrap(),
            MediaType::Pdf
        );
        assert_eq!(
            MediaType::sniff_for(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10], &POLICY).unwrap(),
            MediaType::Jpeg
        );
        let mp4 = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1";
        assert_eq!(
            invalid_file(MediaType::sniff_for(mp4, &POLICY).unwrap_err()),
            REFUSED_TYPE
        );
    }

    #[test]
    fn a_pdf_up_to_20_mb_and_a_photo_up_to_10_mb_are_stored() {
        assert!(
            upload(MediaType::Pdf)
                .stored(20 * 1024 * 1024, SHA.into())
                .is_ok()
        );
        assert_eq!(
            invalid_file(
                upload(MediaType::Pdf)
                    .stored(20 * 1024 * 1024 + 1, SHA.into())
                    .unwrap_err()
            ),
            "O arquivo passa de 20 MB."
        );
        assert_eq!(
            invalid_file(
                upload(MediaType::Webp)
                    .stored(10 * 1024 * 1024 + 1, SHA.into())
                    .unwrap_err()
            ),
            "A foto passa de 10 MB."
        );
        assert_eq!(
            invalid_file(upload(MediaType::Pdf).stored(0, SHA.into()).unwrap_err()),
            "O arquivo está vazio."
        );
    }

    #[test]
    fn every_file_type_has_its_own_extension() {
        for (media, mime, extension) in [
            (MediaType::Pdf, "application/pdf", "pdf"),
            (MediaType::Jpeg, "image/jpeg", "jpg"),
            (MediaType::Png, "image/png", "png"),
            (MediaType::Webp, "image/webp", "webp"),
        ] {
            let file_type = ContractFileType::try_from(media).unwrap();
            assert_eq!(file_type.mime(), mime);
            assert_eq!(file_type.extension(), extension);
            assert_eq!(ContractFileType::from_mime(mime), Some(file_type));
        }
        assert_eq!(ContractFileType::from_mime("video/mp4"), None);
        assert_eq!(
            ContractFileType::from_mime("application/octet-stream"),
            None
        );
    }

    #[test]
    fn the_file_name_follows_the_contract_number_and_its_position() {
        let pdf = upload(MediaType::Pdf).stored(10, SHA.into()).unwrap();
        let photo = upload(MediaType::Jpeg).stored(10, SHA.into()).unwrap();

        assert_eq!(
            pdf.file_name(Some(&number("004/2026")), 1),
            "contrato-004-2026-1.pdf"
        );
        assert_eq!(
            photo.file_name(Some(&number("CT 7781/B")), 3),
            "contrato-CT-7781-B-3.jpg"
        );
        assert_eq!(
            photo.file_name(Some(&number("--a//b--")), 2),
            "contrato-a-b-2.jpg"
        );
    }

    #[test]
    fn without_a_usable_number_the_name_takes_the_contracts_id() {
        let pdf = upload(MediaType::Pdf).stored(10, SHA.into()).unwrap();
        let prefix = &pdf.contract_id().to_string()[..8];

        assert_eq!(pdf.file_name(None, 1), format!("contrato-{prefix}-1.pdf"));
        assert_eq!(
            pdf.file_name(Some(&number("/ç/")), 1),
            format!("contrato-{prefix}-1.pdf")
        );
    }

    #[test]
    fn a_position_counts_removed_attachments_in_the_order_they_were_sent() {
        let first = upload(MediaType::Pdf).stored(10, SHA.into()).unwrap();
        let mut second = upload(MediaType::Png).stored(10, SHA.into()).unwrap();
        let mut third = upload(MediaType::Png).stored(10, SHA.into()).unwrap();
        second.uploaded_at = first.uploaded_at + Duration::seconds(1);
        third.uploaded_at = first.uploaded_at + Duration::seconds(2);
        second.remove(Uuid::now_v7());
        let all = [third.clone(), first.clone(), second];

        assert_eq!(position_of(&all, first.id()), 1);
        assert_eq!(position_of(&all, third.id()), 3);
    }

    #[test]
    fn a_stored_record_with_a_type_outside_its_kind_is_corrupt() {
        let record = |kind, content_type: &str| ContractAttachmentRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            contract_id: Uuid::now_v7(),
            kind,
            content_type: content_type.to_string(),
            size_bytes: 1,
            sha256: SHA.to_string(),
            uploaded_by: Uuid::now_v7(),
            uploaded_at: Utc::now(),
            removal: None,
            original_name: None,
        };

        assert!(
            ContractAttachment::restore(record(
                ContractAttachmentKind::Document,
                "application/pdf"
            ))
            .is_ok()
        );
        assert!(
            ContractAttachment::restore(record(ContractAttachmentKind::Photo, "application/pdf"))
                .is_err()
        );
        assert!(
            ContractAttachment::restore(record(ContractAttachmentKind::Document, "video/mp4"))
                .is_err()
        );
    }
}
