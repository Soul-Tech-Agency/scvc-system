use chrono::TimeDelta;
use shared_kernel::{Actor, CallerKind};
use uuid::Uuid;

pub const MAX_FILES: usize = 100;
pub const MAX_OPEN_PER_MEMBER: i64 = 3;
pub const MAX_OPEN_PER_KEY: i64 = 1;
pub const MAX_OPEN_PER_COMPANY: i64 = 10;
pub const MAX_STAGED_BYTES: i64 = 200 * 1024 * 1024;
pub const MAX_PENDING_ZIPS: i64 = 5;
pub const MAX_XML_BYTES: u64 = 1024 * 1024;
pub const MAX_PDF_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_ZIP_BYTES: u64 = 50 * 1024 * 1024;
pub const UPLOAD_BODY_LIMIT: usize = 51 * 1024 * 1024;
pub const PAGE_SIZE: usize = 100;
/// After this many failed expansions the zip is refused.
pub const MAX_EXPAND_ATTEMPTS: i16 = 5;
/// Minutes after the upload when a zip that failed once, twice, … is tried again.
pub const EXPAND_AGAIN_AFTER: [i32; MAX_EXPAND_ATTEMPTS as usize - 1] = [1, 3, 8, 15];

pub fn open_for() -> TimeDelta {
    TimeDelta::hours(24)
}

pub fn kept_for() -> TimeDelta {
    TimeDelta::days(7)
}

pub fn stalled_after() -> TimeDelta {
    TimeDelta::hours(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImportStatus {
    Open,
    Confirming,
    Confirmed,
    Expired,
    Discarded,
}

text_enum!(ImportStatus, "status", "Situação inválida: use open, confirming, confirmed, expired ou discarded.", {
    Open => "open",
    Confirming => "confirming",
    Confirmed => "confirmed",
    Expired => "expired",
    Discarded => "discarded",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImportMedia {
    Xml,
    Pdf,
    Zip,
    Other,
}

text_enum!(ImportMedia, "media", "Tipo de arquivo inválido.", {
    Xml => "xml",
    Pdf => "pdf",
    Zip => "zip",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowStatus {
    Expanding,
    Expanded,
    Analysed,
    Refused,
    Discarded,
    Imported,
    Restored,
    Upgraded,
    AlreadyImported,
    Skipped,
}

text_enum!(RowStatus, "status", "Situação inválida.", {
    Expanding => "expanding",
    Expanded => "expanded",
    Analysed => "analysed",
    Refused => "refused",
    Discarded => "discarded",
    Imported => "imported",
    Restored => "restored",
    Upgraded => "upgraded",
    AlreadyImported => "already_imported",
    Skipped => "skipped",
});

impl RowStatus {
    pub fn is_final(self) -> bool {
        matches!(
            self,
            RowStatus::Imported
                | RowStatus::Restored
                | RowStatus::Upgraded
                | RowStatus::AlreadyImported
                | RowStatus::Skipped
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResultCode {
    InvalidFile,
    Homologation,
    NotModel55,
    NotThisCompany,
    ConflictingContent,
    UnsupportedMedia,
    ZipTooManyEntries,
    ZipTooLarge,
    ZipEncrypted,
    ZipMethod,
    ZipNested,
    ZipEntryTooLarge,
    ZipTimeout,
    ZipInvalid,
    DuplicateInBatch,
    AlreadyImported,
    Removed,
    UpgradeAvailable,
    PdfPending,
    SignatureNotVerified,
    New,
    PdfReady,
    PdfWithXml,
    PdfNotAttached,
    PdfFieldsMissing,
    RemovedNoteNeedsMember,
    KeyRevoked,
    MonthClosed,
}

text_enum!(ResultCode, "result_code", "Resultado inválido.", {
    InvalidFile => "invalid_file",
    Homologation => "homologation",
    NotModel55 => "not_model_55",
    NotThisCompany => "not_this_company",
    ConflictingContent => "conflicting_content",
    UnsupportedMedia => "unsupported_media",
    ZipTooManyEntries => "zip_too_many_entries",
    ZipTooLarge => "zip_too_large",
    ZipEncrypted => "zip_encrypted",
    ZipMethod => "zip_method",
    ZipNested => "zip_nested",
    ZipEntryTooLarge => "zip_entry_too_large",
    ZipTimeout => "zip_timeout",
    ZipInvalid => "zip_invalid",
    DuplicateInBatch => "duplicate_in_batch",
    AlreadyImported => "already_imported",
    Removed => "removed",
    UpgradeAvailable => "upgrade_available",
    PdfPending => "pdf_pending",
    SignatureNotVerified => "signature_not_verified",
    New => "new",
    PdfReady => "pdf_ready",
    PdfWithXml => "pdf_with_xml",
    PdfNotAttached => "pdf_not_attached",
    PdfFieldsMissing => "pdf_fields_missing",
    RemovedNoteNeedsMember => "removed_note_needs_member",
    KeyRevoked => "key_revoked",
    MonthClosed => "month_closed",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreatorKind {
    User,
    Integration,
}

text_enum!(CreatorKind, "created_by_kind", "Tipo de criador inválido.", {
    User => "user",
    Integration => "integration",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Creator {
    pub kind: CreatorKind,
    pub id: Uuid,
}

impl Creator {
    pub fn user(id: Uuid) -> Self {
        Self {
            kind: CreatorKind::User,
            id,
        }
    }

    pub fn integration(id: Uuid) -> Self {
        Self {
            kind: CreatorKind::Integration,
            id,
        }
    }

    pub fn of(actor: &Actor) -> Option<Self> {
        match actor.caller().kind() {
            CallerKind::User(id) => Some(Self::user(*id)),
            CallerKind::Integration(id) => Some(Self::integration(*id)),
            CallerKind::Anonymous | CallerKind::System => None,
        }
    }

    pub fn user_id(&self) -> Option<Uuid> {
        (self.kind == CreatorKind::User).then_some(self.id)
    }

    pub fn is_integration(&self) -> bool {
        self.kind == CreatorKind::Integration
    }
}

pub const ISSUED_BY_SYSTEM: &str = "Esta nota foi emitida pelo sistema.";
pub const SECOND_UPGRADE: &str = "Esta nota já foi atualizada por um XML e não aceita outra troca.";
pub const ZIP_NOT_OPENED: &str = "Não conseguimos abrir este .zip por um problema nosso, não do seu arquivo. Tire-o do lote e envie de novo.";
pub const CHECK_PDF: &str = "Confira os dados do PDF.";
pub const ATTACHED_HIDDEN: &str = "Já é anexo de uma conta.";
pub const IMPORTED_ATTACHED_HIDDEN: &str = "Importada; já era anexo de uma conta.";

impl ResultCode {
    pub fn is_refusal(self) -> bool {
        matches!(
            self,
            ResultCode::InvalidFile
                | ResultCode::Homologation
                | ResultCode::NotModel55
                | ResultCode::NotThisCompany
                | ResultCode::ConflictingContent
                | ResultCode::UnsupportedMedia
                | ResultCode::ZipTooManyEntries
                | ResultCode::ZipTooLarge
                | ResultCode::ZipEncrypted
                | ResultCode::ZipMethod
                | ResultCode::ZipNested
                | ResultCode::ZipEntryTooLarge
                | ResultCode::ZipTimeout
                | ResultCode::ZipInvalid
        )
    }

    pub fn needs_decision(self) -> bool {
        matches!(
            self,
            ResultCode::Removed
                | ResultCode::UpgradeAvailable
                | ResultCode::PdfPending
                | ResultCode::SignatureNotVerified
        )
    }

    pub fn message(self) -> &'static str {
        match self {
            ResultCode::InvalidFile => "Este arquivo não é um XML de NF-e.",
            ResultCode::Homologation => "Esta nota é de homologação e não tem valor fiscal.",
            ResultCode::NotModel55 => {
                "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota."
            }
            ResultCode::NotThisCompany => "Esta nota não é desta empresa.",
            ResultCode::ConflictingContent => "Conteúdo diferente da nota já cadastrada.",
            ResultCode::UnsupportedMedia => "Este arquivo não é XML nem PDF.",
            ResultCode::ZipTooManyEntries => "O .zip passa do limite de 100 arquivos por lote.",
            ResultCode::ZipTooLarge => "O .zip passa de 50 MB descompactado.",
            ResultCode::ZipEncrypted => "O .zip tem senha. Envie um .zip sem senha.",
            ResultCode::ZipMethod => "O .zip usa uma compactação que o sistema não abre.",
            ResultCode::ZipNested => "Há um .zip dentro do .zip. Envie os arquivos fora dele.",
            ResultCode::ZipEntryTooLarge => {
                "Este arquivo passa do limite: XML até 1 MB, PDF até 5 MB."
            }
            ResultCode::ZipTimeout => "O .zip demorou demais para abrir. Envie arquivos menores.",
            ResultCode::ZipInvalid => "O .zip está danificado e não abriu.",
            ResultCode::DuplicateInBatch => "Esta nota repete outro arquivo do lote.",
            ResultCode::AlreadyImported => "Já importada.",
            ResultCode::Removed => "Esta nota foi removida.",
            ResultCode::UpgradeAvailable => "Este XML confirma a nota já cadastrada.",
            ResultCode::PdfPending => CHECK_PDF,
            ResultCode::SignatureNotVerified => {
                "Não foi possível verificar a assinatura digital desta nota."
            }
            ResultCode::New => "Nova.",
            ResultCode::PdfReady => "Dados do PDF conferidos.",
            ResultCode::PdfWithXml => "Vai com o XML.",
            ResultCode::PdfNotAttached => {
                "Este PDF não foi adicionado: o XML dele não foi importado, ou a nota já tem um PDF."
            }
            ResultCode::PdfFieldsMissing => "Este PDF não foi importado porque faltaram os dados.",
            ResultCode::RemovedNoteNeedsMember => {
                "Esta nota foi removida. Restaure pela tela, com seu usuário."
            }
            ResultCode::KeyRevoked => "A chave de integração deste lote foi revogada.",
            ResultCode::MonthClosed => {
                "O mês desta nota está fechado no financeiro. Para alterá-la, o dono precisa reabrir o mês."
            }
        }
    }
}

pub fn signature_message(reason: &str) -> &'static str {
    match reason {
        "digest_mismatch" | "bad_signature" | "reference_mismatch" | "malformed" => {
            "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado."
        }
        "signer_not_issuer" => "Esta nota foi assinada por um certificado que não é do emitente.",
        "certificate_not_valid_at_issue" => {
            "O certificado que assinou esta nota não era válido na data de emissão."
        }
        "absent" => "Este XML não tem assinatura digital.",
        "untrusted_chain" | "valid_unchained" => {
            "Não reconhecemos o certificado que assinou esta nota."
        }
        "unsupported_algorithm" => {
            "Esta nota usa um tipo de assinatura que o sistema não consegue conferir."
        }
        _ => "Não foi possível verificar a assinatura digital desta nota.",
    }
}

pub fn is_verified(signature: &str) -> bool {
    matches!(signature, "valid" | "valid_legacy_chain")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_creator_kind_reads_back_its_text() {
        for kind in super::CreatorKind::ALL {
            assert_eq!(kind.as_str().parse::<super::CreatorKind>().unwrap(), *kind);
        }
    }

    use super::*;

    #[test]
    fn every_value_round_trips_its_stored_text() {
        for value in ImportStatus::ALL {
            assert_eq!(value.as_str().parse::<ImportStatus>().unwrap(), *value);
        }
        for value in ImportMedia::ALL {
            assert_eq!(value.as_str().parse::<ImportMedia>().unwrap(), *value);
        }
        for value in RowStatus::ALL {
            assert_eq!(value.as_str().parse::<RowStatus>().unwrap(), *value);
        }
        for value in ResultCode::ALL {
            assert_eq!(value.as_str().parse::<ResultCode>().unwrap(), *value);
            assert!(!value.message().is_empty());
        }
    }

    #[test]
    fn each_signature_verdict_has_the_text_of_ac_35() {
        assert_eq!(
            signature_message("digest_mismatch"),
            "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado."
        );
        assert_eq!(
            signature_message("valid_unchained"),
            signature_message("untrusted_chain")
        );
        assert_eq!(
            signature_message("absent"),
            "Este XML não tem assinatura digital."
        );
        assert_eq!(
            signature_message("anything_else"),
            "Não foi possível verificar a assinatura digital desta nota."
        );
        assert!(is_verified("valid") && is_verified("valid_legacy_chain"));
        assert!(!is_verified("valid_unchained"));
    }

    #[test]
    fn only_the_refused_group_refuses_and_four_codes_need_the_member() {
        let refused: Vec<_> = ResultCode::ALL
            .iter()
            .filter(|code| code.is_refusal())
            .collect();
        assert_eq!(refused.len(), 14);
        let decisions: Vec<_> = ResultCode::ALL
            .iter()
            .filter(|code| code.needs_decision())
            .map(|code| code.as_str())
            .collect();
        assert_eq!(
            decisions,
            [
                "removed",
                "upgrade_available",
                "pdf_pending",
                "signature_not_verified"
            ]
        );
    }
}
