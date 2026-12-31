use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::media::{MediaKind, MediaPolicy, MediaType, OFFICE_LIMIT, PHOTO_OR_VIDEO_REFUSED};
use crate::error::DomainError;

const EVERY_KIND: &[MediaKind] = &[
    MediaKind::Photo,
    MediaKind::Video,
    MediaKind::Document,
    MediaKind::Archive,
];
const DOCUMENT_TYPES: &[MediaType] = &[
    MediaType::Jpeg,
    MediaType::Png,
    MediaType::Pdf,
    MediaType::Xml,
];
const SIGNED_COPY_TYPES: &[MediaType] = &[
    MediaType::Jpeg,
    MediaType::Png,
    MediaType::Webp,
    MediaType::Pdf,
];
/// The text of the documents' routes, the only ones that take an XML.
const XML_TOO_LARGE: &str = "O XML passa de 1 MB.";
const ACCOUNTANT_REPORT_TYPES: &[MediaType] = &[MediaType::Pdf];
/// A ZIP here is a Word or an Excel file, which the target route checks whole.
const RECORD_FILE_TYPES: &[MediaType] = &[
    MediaType::Jpeg,
    MediaType::Png,
    MediaType::Webp,
    MediaType::Pdf,
    MediaType::Zip,
];
const PHOTO_OR_VIDEO_TYPES: &[MediaType] = &[
    MediaType::Jpeg,
    MediaType::Png,
    MediaType::Webp,
    MediaType::Mp4,
    MediaType::QuickTime,
    MediaType::Webm,
];

/// What a staged file may become (ADR 0029 D3): each value is one target route, with the media
/// types and the largest size that route takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum UploadPurpose {
    FinanceDocument,
    FinanceDocumentReplace,
    FinanceContractAttachment,
    FinancePartnerContractAttachment,
    FinanceServiceContractAttachment,
    PayrollRunDocument,
    TasksTaskFile,
    ProcurementQuoteFile,
    TasksObservationAttachment,
}

impl UploadPurpose {
    pub const ALL: &'static [Self] = &[
        Self::FinanceDocument,
        Self::FinanceDocumentReplace,
        Self::FinanceContractAttachment,
        Self::FinancePartnerContractAttachment,
        Self::FinanceServiceContractAttachment,
        Self::PayrollRunDocument,
        Self::TasksTaskFile,
        Self::ProcurementQuoteFile,
        Self::TasksObservationAttachment,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FinanceDocument => "finance_document",
            Self::FinanceDocumentReplace => "finance_document_replace",
            Self::FinanceContractAttachment => "finance_contract_attachment",
            Self::FinancePartnerContractAttachment => "finance_partner_contract_attachment",
            Self::FinanceServiceContractAttachment => "finance_service_contract_attachment",
            Self::PayrollRunDocument => "payroll_run_document",
            Self::TasksTaskFile => "tasks_task_file",
            Self::ProcurementQuoteFile => "procurement_quote_file",
            Self::TasksObservationAttachment => "tasks_observation_attachment",
        }
    }

    pub fn media_types(self) -> &'static [MediaType] {
        match self {
            Self::FinanceDocument | Self::FinanceDocumentReplace => DOCUMENT_TYPES,
            Self::FinanceContractAttachment
            | Self::FinancePartnerContractAttachment
            | Self::FinanceServiceContractAttachment => SIGNED_COPY_TYPES,
            Self::PayrollRunDocument => ACCOUNTANT_REPORT_TYPES,
            Self::TasksTaskFile | Self::ProcurementQuoteFile => RECORD_FILE_TYPES,
            Self::TasksObservationAttachment => PHOTO_OR_VIDEO_TYPES,
        }
    }

    /// The target route's own text for a type it does not take.
    pub fn refused_message(self) -> &'static str {
        match self {
            Self::FinanceDocument | Self::FinanceDocumentReplace => {
                "Envie o documento em PDF, foto (JPG ou PNG) ou XML de NF-e."
            }
            Self::FinanceContractAttachment
            | Self::FinancePartnerContractAttachment
            | Self::FinanceServiceContractAttachment => {
                "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."
            }
            Self::PayrollRunDocument => "Envie o relatório do contador em PDF.",
            Self::TasksTaskFile | Self::ProcurementQuoteFile => {
                "Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX)."
            }
            Self::TasksObservationAttachment => PHOTO_OR_VIDEO_REFUSED,
        }
    }

    fn policy(self) -> MediaPolicy {
        MediaPolicy {
            kinds: EVERY_KIND,
            refused_message: self.refused_message(),
            max_bytes: matches!(self, Self::TasksTaskFile | Self::ProcurementQuoteFile)
                .then_some(OFFICE_LIMIT),
        }
    }

    pub fn max_bytes(self) -> u64 {
        let policy = self.policy();
        self.media_types()
            .iter()
            .map(|media| policy.limit_bytes(*media))
            .max()
            .unwrap_or_default()
    }

    /// The size declared when the upload is opened, before the type is known: 1 byte to the
    /// purpose's largest limit, refused with that limit's text on `size_bytes`.
    pub fn check_declared_size(self, size_bytes: u64) -> Result<(), DomainError> {
        if size_bytes == 0 {
            return Err(on_size_bytes(empty()));
        }
        let policy = self.policy();
        let largest = self
            .media_types()
            .iter()
            .max_by_key(|media| policy.limit_bytes(**media));
        match largest {
            Some(media) => policy.check_size(*media, size_bytes).map_err(on_size_bytes),
            None => Ok(()),
        }
    }

    /// The type read from the first part, and the declared size against that type's limit.
    pub fn check_first_bytes(
        self,
        first_bytes: &[u8],
        size_bytes: u64,
    ) -> Result<MediaType, DomainError> {
        let policy = self.policy();
        let media = MediaType::sniff_for(first_bytes, &policy)?;
        if !self.media_types().contains(&media) {
            return Err(DomainError::Invalid {
                field: "file",
                message: self.refused_message().to_string(),
            });
        }
        if media == MediaType::Xml && size_bytes > media.limit_bytes() {
            return Err(DomainError::Invalid {
                field: "file",
                message: XML_TOO_LARGE.to_string(),
            });
        }
        policy.check_size(media, size_bytes)?;
        Ok(media)
    }
}

fn empty() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: "O arquivo está vazio.".to_string(),
    }
}

fn on_size_bytes(error: DomainError) -> DomainError {
    match error {
        DomainError::Invalid { message, .. } => DomainError::Invalid {
            field: "size_bytes",
            message,
        },
        other => other,
    }
}

impl fmt::Display for UploadPurpose {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for UploadPurpose {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|purpose| purpose.as_str() == value)
            .ok_or_else(|| DomainError::Invalid {
                field: "purpose",
                message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo."
                    .to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEGABYTE: u64 = 1024 * 1024;
    const PDF: &[u8] = b"%PDF-1.7\n";
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10];
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";
    const XML: &[u8] = b"<?xml version=\"1.0\"?><nfeProc/>";
    const ZIP: &[u8] = b"PK\x03\x04\x14\0";
    const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\0\0";

    fn refusal(error: DomainError) -> (&'static str, String) {
        match error {
            DomainError::Invalid { field, message } => (field, message),
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn each_purpose_keeps_its_name_in_text_and_in_json() {
        let names = [
            "finance_document",
            "finance_document_replace",
            "finance_contract_attachment",
            "finance_partner_contract_attachment",
            "finance_service_contract_attachment",
            "payroll_run_document",
            "tasks_task_file",
            "procurement_quote_file",
            "tasks_observation_attachment",
        ];

        assert_eq!(UploadPurpose::ALL.len(), names.len());
        for (purpose, name) in UploadPurpose::ALL.iter().copied().zip(names) {
            assert_eq!(purpose.to_string(), name);
            assert_eq!(name.parse::<UploadPurpose>().unwrap(), purpose);
            assert_eq!(serde_json::to_value(purpose).unwrap(), name);
            assert_eq!(
                serde_json::from_value::<UploadPurpose>(name.into()).unwrap(),
                purpose
            );
        }
        assert_eq!(
            refusal("finance".parse::<UploadPurpose>().unwrap_err()).0,
            "purpose"
        );
    }

    #[test]
    fn each_purpose_takes_only_its_routes_types() {
        for purpose in UploadPurpose::ALL.iter().copied() {
            let (taken, refused): (&[&[u8]], &[&[u8]]) = match purpose {
                UploadPurpose::FinanceDocument | UploadPurpose::FinanceDocumentReplace => {
                    (&[PDF, JPEG, XML], &[WEBP, ZIP, MP4])
                }
                UploadPurpose::FinanceContractAttachment
                | UploadPurpose::FinancePartnerContractAttachment
                | UploadPurpose::FinanceServiceContractAttachment => {
                    (&[PDF, JPEG, WEBP], &[XML, ZIP, MP4])
                }
                UploadPurpose::PayrollRunDocument => (&[PDF], &[JPEG, WEBP, XML, ZIP, MP4]),
                UploadPurpose::TasksTaskFile | UploadPurpose::ProcurementQuoteFile => {
                    (&[PDF, JPEG, WEBP, ZIP], &[XML, MP4])
                }
                UploadPurpose::TasksObservationAttachment => (&[JPEG, WEBP, MP4], &[PDF, XML, ZIP]),
            };
            for bytes in taken {
                assert!(purpose.check_first_bytes(bytes, 100).is_ok(), "{purpose}");
            }
            for bytes in refused.iter().copied().chain([&b"GIF89a"[..]]) {
                assert_eq!(
                    refusal(purpose.check_first_bytes(bytes, 100).unwrap_err()),
                    ("file", purpose.refused_message().to_string()),
                    "{purpose}"
                );
            }
        }
    }

    #[test]
    fn the_declared_size_goes_up_to_the_largest_limit() {
        for purpose in UploadPurpose::ALL.iter().copied() {
            let (limit, message) = if purpose == UploadPurpose::TasksObservationAttachment {
                (60, "O vídeo passa de 60 MB. Grave um vídeo mais curto.")
            } else {
                (20, "O arquivo passa de 20 MB.")
            };
            assert_eq!(purpose.max_bytes(), limit * MEGABYTE);
            assert!(purpose.check_declared_size(1).is_ok());
            assert!(purpose.check_declared_size(limit * MEGABYTE).is_ok());
            assert_eq!(
                refusal(
                    purpose
                        .check_declared_size(limit * MEGABYTE + 1)
                        .unwrap_err()
                ),
                ("size_bytes", message.to_string())
            );
            assert_eq!(
                refusal(purpose.check_declared_size(0).unwrap_err()),
                ("size_bytes", "O arquivo está vazio.".to_string())
            );
        }
    }

    #[test]
    fn the_first_part_holds_the_declared_size_to_its_types_limit() {
        let purpose = UploadPurpose::FinanceDocument;

        assert_eq!(
            purpose.check_first_bytes(JPEG, 10 * MEGABYTE).unwrap(),
            MediaType::Jpeg
        );
        assert_eq!(
            refusal(
                purpose
                    .check_first_bytes(JPEG, 10 * MEGABYTE + 1)
                    .unwrap_err()
            )
            .1,
            "A foto passa de 10 MB."
        );
        for purpose in [purpose, UploadPurpose::FinanceDocumentReplace] {
            assert!(purpose.check_first_bytes(XML, MEGABYTE).is_ok());
            assert_eq!(
                refusal(purpose.check_first_bytes(XML, MEGABYTE + 1).unwrap_err()),
                ("file", "O XML passa de 1 MB.".to_string())
            );
        }
        assert_eq!(
            refusal(purpose.check_first_bytes(&[], 1).unwrap_err()).1,
            "O arquivo está vazio."
        );
    }

    #[test]
    fn an_observations_photo_goes_up_to_10_mb_and_its_video_up_to_60() {
        let purpose = UploadPurpose::TasksObservationAttachment;

        assert!(purpose.check_first_bytes(JPEG, 10 * MEGABYTE).is_ok());
        assert_eq!(
            refusal(
                purpose
                    .check_first_bytes(JPEG, 10 * MEGABYTE + 1)
                    .unwrap_err()
            ),
            ("file", "A foto passa de 10 MB.".to_string())
        );
        assert_eq!(
            purpose.check_first_bytes(MP4, 60 * MEGABYTE).unwrap(),
            MediaType::Mp4
        );
    }
}
