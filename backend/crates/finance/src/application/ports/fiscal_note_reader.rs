use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::nfe::{AccessKey, CompanyRole, Duplicata, NoteReading};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

/// The finance operation a note is linked to in `fiscal.invoice_operations`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOperationKind {
    Sale,
    Purchase,
    Freight,
    InputPurchase,
    /// A manual account (`operation = 'title'`).
    Title,
}

/// A purchase, of grain (`Purchase`) or of supplies (`InputPurchase`).
pub type NotePurchase = (NoteOperationKind, Uuid);

/// The note's mark shown next to the installments (ADR 0018 Amendment 1, L6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteMark {
    /// An XML whose signature and chain were verified.
    Verified,
    /// An XML kept without a verified signature ("Assinatura não verificada").
    SignatureNotVerified,
    /// Kept from a PDF or typed fields only ("Sem XML").
    WithoutXml,
}

impl NoteMark {
    pub fn as_str(self) -> &'static str {
        match self {
            NoteMark::Verified => "verified",
            NoteMark::SignatureNotVerified => "signature_not_verified",
            NoteMark::WithoutXml => "without_xml",
        }
    }
}

/// A received or issued-elsewhere note as the duplicatas action reads it (ADR 0018 Decision 9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteForTitle {
    pub invoice_id: Uuid,
    /// The note's number (`nNF`), for the default description.
    pub number: String,
    pub issued_on: NaiveDate,
    /// The month a late note was recorded in, instead of its own, which was closed.
    pub recorded_month: Option<NaiveDate>,
    /// The note's total in cents.
    pub total: i64,
    /// `Recipient` makes a payable, `Issuer` a receivable.
    pub company_role: CompanyRole,
    /// A CT-e, a transport note.
    pub cte: bool,
    /// The company's partner, not removed, whose document is the note's counterpart (the issuer
    /// when the company is the recipient, the recipient otherwise). `app` resolves it from the
    /// counterpart document through `party` (ADR 0018 S4); `None` answers `partner_missing`.
    pub partner_id: Option<Uuid>,
    /// The duplicatas read from the XML (`invoice_duplicatas`), in the XML's order; empty when
    /// the note has none, was not read, or is not an XML.
    pub duplicatas: Vec<Duplicata>,
    pub operation: Option<(NoteOperationKind, Uuid)>,
    pub mark: NoteMark,
    /// The digest of the kept XML, which tells that it is still the file `reading` read.
    pub xml_sha256: Option<String>,
    /// `false` for a removed note: finance treats it as not found.
    pub active: bool,
}

impl NoteForTitle {
    pub fn month(&self) -> NaiveDate {
        self.recorded_month.unwrap_or(self.issued_on)
    }

    /// The purchase the note is linked to, whatever its status.
    pub fn linked_purchase(&self) -> Option<NotePurchase> {
        self.operation.filter(|(kind, _)| {
            matches!(
                kind,
                NoteOperationKind::Purchase | NoteOperationKind::InputPurchase
            )
        })
    }

    /// With `purchase`, the one that uses the note, in place of the link: the link may be to a
    /// canceled purchase, or not have arrived yet.
    pub fn used_by(mut self, purchase: Option<NotePurchase>) -> Self {
        if self.operation.is_none() || self.linked_purchase().is_some() {
            self.operation = purchase;
        }
        self
    }
}

/// What a note says of the sale for future delivery its purchase may be part of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteSale {
    /// The notes whose locks the register takes: itself, for the note of the whole value, or the
    /// ones a delivery names.
    pub keys: Vec<AccessKey>,
    /// The sale's note of a trip.
    pub sale: Option<AccessKey>,
    /// The notes that name this one, of the whole value.
    pub trips: Vec<Uuid>,
}

/// The read port finance calls for "Criar conta a pagar/receber a partir das duplicatas" and for
/// the purchase opened from a note; `app` implements it over a fiscal public query plus `party`
/// (ADR 0018 slice S5).
#[async_trait]
pub trait FiscalNoteReader: Send + Sync {
    /// The note of `invoice_id` in `company_id`, or `None` (unknown, or of another company).
    async fn note_for_title(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteForTitle>, UseCaseError>;

    /// Whether the note is an entry (`tpNF` 0) or an exit, and one of a sale for future delivery or
    /// not, from its kept XML; `None` when the file can't be read any more. It reads the file
    /// storage, so never call it under a lock.
    async fn reading(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteReading>, UseCaseError>;

    /// What `fiscal` refuses of a note that opens a purchase of supplies, with its own code and text:
    /// one tied to a scale ticket (`invoice_has_ticket`), and one trip of a sale whose note is
    /// already in a purchase (`invoice_sale_has_purchase`); and what the note says of its sale. It
    /// reads the file storage, so never call it under a lock.
    async fn refuse_supplies(
        &self,
        _actor: &Actor,
        _invoice_id: Uuid,
    ) -> Result<NoteSale, UseCaseError> {
        Ok(NoteSale::default())
    }

    /// The sale alone of `refuse_supplies`, by its note's key, as it is now: asked again under that
    /// note's lock, which whoever registers from the sale's note waits for.
    async fn refuse_bought(
        &self,
        _company_id: Uuid,
        _sale: &AccessKey,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    /// The ticket alone of `refuse_supplies`, as it is now: asked again under the note's lock, which
    /// whoever ties a ticket waits for.
    async fn refuse_tied(&self, _actor: &Actor, _invoice_id: Uuid) -> Result<(), UseCaseError> {
        Ok(())
    }
}
