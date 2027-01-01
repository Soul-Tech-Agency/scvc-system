use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Document as PersonDocument, capped_money};
use uuid::Uuid;

use crate::enterprise::value_objects::boleto_line::BoletoLine;
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};
use crate::enterprise::value_objects::document_media::DocumentMedia;
use crate::enterprise::value_objects::text::{MAX_LENGTH, TextRules};
use crate::enterprise::value_objects::transaction_id::TransactionId;
use shared_kernel::nfe::{AccessKey, ContentDigest};
use shared_kernel::storage::OriginalName;

const MODULE_FOLDER: &str = "finance";
const PREVIEW_SUFFIX: &str = ".preview";
const ID_PREFIX: usize = 8;
pub const LIMIT_PER_TARGET: i64 = 10;
pub const MAX_LINKS_PER_REQUEST: usize = 50;

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn limit_reached() -> DomainError {
    rule(
        "attachment_limit",
        "Este destino já tem 10 documentos. Desvincule um antes de anexar outro.",
    )
}

pub fn settlement_reversed() -> DomainError {
    rule(
        "settlement_reversed",
        "Esta baixa foi estornada: não recebe novos documentos.",
    )
}

pub fn target_reversed(target: LinkTarget) -> DomainError {
    match target {
        LinkTarget::CardBillPayment(_) => rule(
            "card_bill_payment_reversed",
            "Este pagamento de fatura foi estornado: não recebe novos documentos.",
        ),
        LinkTarget::Title(_) | LinkTarget::Settlement(_) => settlement_reversed(),
    }
}

pub fn offset_has_no_payment() -> DomainError {
    rule(
        "offset_has_no_payment",
        "Compensação na troca não tem pagamento; o comprovante é o próprio contrato ou a nota.",
    )
}

pub fn field_read_from_file() -> DomainError {
    rule(
        "field_read_from_file",
        "Este campo foi lido do arquivo e não pode ser editado.",
    )
}

/// One target of a link (Decision 2, `document_links`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LinkTarget {
    Title(Uuid),
    Settlement(Uuid),
    CardBillPayment(Uuid),
}

impl LinkTarget {
    pub fn new(kind: TargetKind, id: Uuid) -> Self {
        match kind {
            TargetKind::Title => Self::Title(id),
            TargetKind::Settlement => Self::Settlement(id),
            TargetKind::CardBillPayment => Self::CardBillPayment(id),
        }
    }

    pub fn kind(self) -> TargetKind {
        match self {
            Self::Title(_) => TargetKind::Title,
            Self::Settlement(_) => TargetKind::Settlement,
            Self::CardBillPayment(_) => TargetKind::CardBillPayment,
        }
    }

    pub fn id(self) -> Uuid {
        match self {
            Self::Title(id) | Self::Settlement(id) | Self::CardBillPayment(id) => id,
        }
    }

    pub fn title_id(self) -> Option<Uuid> {
        match self {
            Self::Title(id) => Some(id),
            Self::Settlement(_) | Self::CardBillPayment(_) => None,
        }
    }

    pub fn settlement_id(self) -> Option<Uuid> {
        match self {
            Self::Settlement(id) => Some(id),
            Self::Title(_) | Self::CardBillPayment(_) => None,
        }
    }

    pub fn card_bill_payment_id(self) -> Option<Uuid> {
        match self {
            Self::CardBillPayment(id) => Some(id),
            Self::Title(_) | Self::Settlement(_) => None,
        }
    }
}

/// Checks the targets of one request: 1 to 50, distinct, and each accepting the type.
pub fn check_targets(doc_type: DocType, targets: &[LinkTarget]) -> Result<(), DomainError> {
    if targets.is_empty() || targets.len() > MAX_LINKS_PER_REQUEST {
        return Err(invalid(
            "links",
            "Informe de 1 a 50 destinos (contas ou baixas).",
        ));
    }
    let mut seen = targets.to_vec();
    seen.sort();
    seen.dedup();
    if seen.len() != targets.len() {
        return Err(invalid("links", "Um destino aparece mais de uma vez."));
    }
    if targets
        .iter()
        .any(|target| !doc_type.goes_on(target.kind()))
    {
        return Err(invalid(
            "links",
            match doc_type {
                DocType::Comprovante | DocType::Recibo => {
                    "Comprovante e recibo vão na baixa, não na conta."
                }
                _ => "Este tipo de documento vai na conta, não na baixa.",
            },
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSource {
    Manual,
    Xml,
    DigitableLine,
    Extracted,
}

impl FieldSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Xml => "xml",
            Self::DigitableLine => "digitable_line",
            Self::Extracted => "extracted",
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        match text {
            "manual" => Some(Self::Manual),
            "xml" => Some(Self::Xml),
            "digitable_line" => Some(Self::DigitableLine),
            "extracted" => Some(Self::Extracted),
            _ => None,
        }
    }
}

/// `document_invoices.signature` (Amendment 4): ADR 0018's values unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureStatus {
    Valid,
    /// ADR 0018 Erratum 3: an old Raiz v1 chain the user accepted; verified like `Valid`.
    ValidLegacyChain,
    ValidUnchained,
    Invalid,
    Absent,
}

impl SignatureStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::ValidLegacyChain => "valid_legacy_chain",
            Self::ValidUnchained => "valid_unchained",
            Self::Invalid => "invalid",
            Self::Absent => "absent",
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        match text {
            "valid" => Some(Self::Valid),
            "valid_legacy_chain" => Some(Self::ValidLegacyChain),
            "valid_unchained" => Some(Self::ValidUnchained),
            "invalid" => Some(Self::Invalid),
            "absent" => Some(Self::Absent),
            _ => None,
        }
    }

    /// Amendment 5, H1: only a checked chain is verified (`valid`, or `valid_legacy_chain`).
    pub fn is_verified(self) -> bool {
        matches!(self, Self::Valid | Self::ValidLegacyChain)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceFields {
    pub access_key: Option<AccessKey>,
    pub number: Option<String>,
    pub series: Option<String>,
    pub issuer_document: Option<PersonDocument>,
    pub issuer_name: Option<String>,
    pub recipient_document: Option<PersonDocument>,
    pub issued_on: Option<NaiveDate>,
    pub total: Option<i64>,
    pub fiscal_invoice_id: Option<Uuid>,
    pub signature: Option<SignatureStatus>,
    /// The stored form of the kernel's `ContentDigest`. Never compare it as text: read it with
    /// `digest()` and use `nfe::same_content` (SEC-L6).
    pub content_digest: Option<String>,
}

impl InvoiceFields {
    /// The note's content digest; `None` when not known, which never matches anything.
    pub fn digest(&self) -> Option<ContentDigest> {
        self.content_digest
            .as_deref()
            .and_then(ContentDigest::parse)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoletoFields {
    pub digitable_line: Option<BoletoLine>,
    pub due_on: Option<NaiveDate>,
    pub amount: Option<i64>,
    pub beneficiary_name: Option<String>,
    pub beneficiary_document: Option<PersonDocument>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaymentProofFields {
    pub paid_on: Option<NaiveDate>,
    pub amount: Option<i64>,
    pub bank: Option<String>,
    pub transaction_id: Option<TransactionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceiptFields {
    pub issued_on: Option<NaiveDate>,
    pub amount: Option<i64>,
    pub establishment_name: Option<String>,
    pub establishment_document: Option<PersonDocument>,
    pub nfce_access_key: Option<AccessKey>,
}

/// The typed fields of a document, one satellite table per shape (Decision 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fields {
    Invoice(InvoiceFields),
    Boleto(BoletoFields),
    PaymentProof(PaymentProofFields),
    Receipt(ReceiptFields),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Satellite {
    pub fields: Fields,
    pub source: FieldSource,
}

/// What a request sends for the typed fields, by the satellite names: `Some(text)` sets,
/// `None` clears (a PATCH) or is absent (a create).
pub type FieldInput = BTreeMap<String, Option<String>>;

const INVOICE_KEYS: &[&str] = &[
    "access_key",
    "number",
    "series",
    "issuer_document",
    "issuer_name",
    "recipient_document",
    "issued_on",
    "total",
];
const BOLETO_KEYS: &[&str] = &[
    "digitable_line",
    "due_on",
    "amount",
    "beneficiary_name",
    "beneficiary_document",
];
const PROOF_KEYS: &[&str] = &["paid_on", "amount", "bank", "transaction_id"];
const RECEIPT_KEYS: &[&str] = &[
    "issued_on",
    "amount",
    "establishment_name",
    "establishment_document",
    "nfce_access_key",
];

pub fn field_keys(doc_type: DocType) -> &'static [&'static str] {
    match doc_type {
        DocType::NotaFiscal => INVOICE_KEYS,
        DocType::Boleto => BOLETO_KEYS,
        DocType::Comprovante | DocType::Recibo => PROOF_KEYS,
        DocType::Cupom => RECEIPT_KEYS,
        DocType::Contrato | DocType::Pedido | DocType::Outro => &[],
    }
}

/// Every field name any type takes (the multipart parts and PATCH keys finance accepts).
pub fn all_field_keys() -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = [INVOICE_KEYS, BOLETO_KEYS, PROOF_KEYS, RECEIPT_KEYS]
        .concat()
        .to_vec();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn text_rules(field: &'static str) -> TextRules {
    TextRules {
        field,
        missing: "Informe o valor.",
        invalid: "O texto tem caracteres inválidos.",
        too_long: "O texto deve ter no máximo 200 caracteres.",
        max: MAX_LENGTH,
    }
}

fn text(field: &'static str, value: Option<&str>) -> Result<Option<String>, DomainError> {
    text_rules(field).optional(value)
}

fn date(field: &'static str, value: Option<&str>) -> Result<Option<NaiveDate>, DomainError> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .parse::<NaiveDate>()
                .map_err(|_| invalid(field, "Data inválida: use AAAA-MM-DD."))
        })
        .transpose()
}

fn money(
    field: &'static str,
    value: Option<&str>,
    positive: bool,
) -> Result<Option<i64>, DomainError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let cents: i64 = value
        .parse()
        .map_err(|_| invalid(field, "Valor inválido: informe em centavos."))?;
    if cents < 0 || (positive && cents == 0) {
        return Err(invalid(field, "O valor deve ser maior que zero."));
    }
    capped_money(field, cents).map(Some)
}

fn person(field: &'static str, value: Option<&str>) -> Result<Option<PersonDocument>, DomainError> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            PersonDocument::new(value).map_err(|_| invalid(field, "CPF ou CNPJ inválido."))
        })
        .transpose()
}

fn access_key(
    field: &'static str,
    value: Option<&str>,
    model: u8,
) -> Result<Option<AccessKey>, DomainError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let key = AccessKey::new(value).map_err(|_| invalid(field, "Chave de acesso inválida."))?;
    if key.model() != model {
        return Err(invalid(field, "Chave de acesso inválida."));
    }
    Ok(Some(key))
}

/// The values a request leaves in the satellite after applying `input` over `base`: a key
/// present sets or clears it, an absent key keeps the base value.
struct Merged<'a> {
    input: &'a FieldInput,
    base: BTreeMap<&'static str, Option<String>>,
}

impl Merged<'_> {
    fn get(&self, key: &'static str) -> Option<String> {
        match self.input.get(key) {
            Some(value) => value.clone(),
            None => self.base.get(key).cloned().flatten(),
        }
    }

    fn given(&self, key: &str) -> bool {
        self.input.contains_key(key)
    }
}

fn opt_text<T: ToString>(value: &Option<T>) -> Option<String> {
    value.as_ref().map(ToString::to_string)
}

impl Satellite {
    /// The satellite's current values as text, keyed by field name.
    pub fn values(&self) -> BTreeMap<&'static str, Option<String>> {
        let mut values = BTreeMap::new();
        match &self.fields {
            Fields::Invoice(fields) => {
                values.insert(
                    "access_key",
                    fields
                        .access_key
                        .as_ref()
                        .map(|key| key.as_str().to_string()),
                );
                values.insert("number", fields.number.clone());
                values.insert("series", fields.series.clone());
                values.insert(
                    "issuer_document",
                    fields
                        .issuer_document
                        .as_ref()
                        .map(|doc| doc.as_str().to_string()),
                );
                values.insert("issuer_name", fields.issuer_name.clone());
                values.insert(
                    "recipient_document",
                    fields
                        .recipient_document
                        .as_ref()
                        .map(|doc| doc.as_str().to_string()),
                );
                values.insert("issued_on", opt_text(&fields.issued_on));
                values.insert("total", opt_text(&fields.total));
            }
            Fields::Boleto(fields) => {
                values.insert(
                    "digitable_line",
                    fields
                        .digitable_line
                        .as_ref()
                        .map(|line| line.as_str().to_string()),
                );
                values.insert("due_on", opt_text(&fields.due_on));
                values.insert("amount", opt_text(&fields.amount));
                values.insert("beneficiary_name", fields.beneficiary_name.clone());
                values.insert(
                    "beneficiary_document",
                    fields
                        .beneficiary_document
                        .as_ref()
                        .map(|doc| doc.as_str().to_string()),
                );
            }
            Fields::PaymentProof(fields) => {
                values.insert("paid_on", opt_text(&fields.paid_on));
                values.insert("amount", opt_text(&fields.amount));
                values.insert("bank", fields.bank.clone());
                values.insert(
                    "transaction_id",
                    fields
                        .transaction_id
                        .as_ref()
                        .map(|id| id.as_str().to_string()),
                );
            }
            Fields::Receipt(fields) => {
                values.insert("issued_on", opt_text(&fields.issued_on));
                values.insert("amount", opt_text(&fields.amount));
                values.insert("establishment_name", fields.establishment_name.clone());
                values.insert(
                    "establishment_document",
                    fields
                        .establishment_document
                        .as_ref()
                        .map(|doc| doc.as_str().to_string()),
                );
                values.insert(
                    "nfce_access_key",
                    fields
                        .nfce_access_key
                        .as_ref()
                        .map(|key| key.as_str().to_string()),
                );
            }
        }
        values
    }

    /// The fields that cannot be typed: every NF field read from an XML, and a boleto's due
    /// date and amount while it has a line.
    pub fn locked_fields(&self) -> Vec<&'static str> {
        match (&self.fields, self.source) {
            (Fields::Invoice(_), FieldSource::Xml) => INVOICE_KEYS.to_vec(),
            (Fields::Boleto(fields), _) if fields.digitable_line.is_some() => {
                vec!["due_on", "amount"]
            }
            _ => Vec::new(),
        }
    }

    pub fn access_key(&self) -> Option<&AccessKey> {
        match &self.fields {
            Fields::Invoice(fields) => fields.access_key.as_ref(),
            _ => None,
        }
    }

    pub fn transaction_id(&self) -> Option<&TransactionId> {
        match &self.fields {
            Fields::PaymentProof(fields) => fields.transaction_id.as_ref(),
            _ => None,
        }
    }

    pub fn proof_amount(&self) -> Option<i64> {
        match &self.fields {
            Fields::PaymentProof(fields) => fields.amount,
            _ => None,
        }
    }

    pub fn invoice(&self) -> Option<&InvoiceFields> {
        match &self.fields {
            Fields::Invoice(fields) => Some(fields),
            _ => None,
        }
    }

    pub fn invoice_mut(&mut self) -> Option<&mut InvoiceFields> {
        match &mut self.fields {
            Fields::Invoice(fields) => Some(fields),
            _ => None,
        }
    }

    /// The document's own date (Decision 4, "Document date"), before the upload-day fallback.
    pub fn document_date(&self) -> Option<NaiveDate> {
        match &self.fields {
            Fields::Invoice(fields) => fields.issued_on,
            Fields::Boleto(fields) => fields.due_on,
            Fields::PaymentProof(fields) => fields.paid_on,
            Fields::Receipt(fields) => fields.issued_on,
        }
    }

    /// The satellite of a document typed by hand, or `None` for a type without fields. `base`
    /// is the current satellite on an edit; a key in `input` the type does not take is
    /// refused; a locked field answers `field_read_from_file`. `today` decodes a boleto line's
    /// factor.
    pub fn typed(
        doc_type: DocType,
        input: &FieldInput,
        base: Option<&Satellite>,
        today: NaiveDate,
    ) -> Result<Option<Self>, DomainError> {
        let keys = field_keys(doc_type);
        if let Some(unknown) = input.keys().find(|key| !keys.contains(&key.as_str())) {
            return Err(invalid(
                "fields",
                &format!("O campo {unknown} não existe neste tipo de documento."),
            ));
        }
        if keys.is_empty() {
            return Ok(None);
        }
        if let Some(base) = base {
            let locked = base.locked_fields();
            if input.keys().any(|key| locked.contains(&key.as_str()))
                && !(matches!(base.fields, Fields::Boleto(_))
                    && input.contains_key("digitable_line"))
            {
                return Err(field_read_from_file());
            }
        }
        let merged = Merged {
            input,
            base: base.map(Satellite::values).unwrap_or_default(),
        };
        let satellite = match doc_type {
            DocType::NotaFiscal => Self {
                fields: Fields::Invoice(InvoiceFields {
                    access_key: access_key("access_key", merged.get("access_key").as_deref(), 55)?,
                    number: text("number", merged.get("number").as_deref())?,
                    series: text("series", merged.get("series").as_deref())?,
                    issuer_document: person(
                        "issuer_document",
                        merged.get("issuer_document").as_deref(),
                    )?,
                    issuer_name: text("issuer_name", merged.get("issuer_name").as_deref())?,
                    recipient_document: person(
                        "recipient_document",
                        merged.get("recipient_document").as_deref(),
                    )?,
                    issued_on: date("issued_on", merged.get("issued_on").as_deref())?,
                    total: money("total", merged.get("total").as_deref(), false)?,
                    fiscal_invoice_id: base
                        .and_then(Satellite::invoice)
                        .and_then(|fields| fields.fiscal_invoice_id),
                    signature: None,
                    content_digest: None,
                }),
                source: FieldSource::Manual,
            },
            DocType::Boleto => {
                let line = merged
                    .get("digitable_line")
                    .as_deref()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(BoletoLine::new)
                    .transpose()?;
                if line.is_some() && (merged.given("due_on") || merged.given("amount")) {
                    return Err(field_read_from_file());
                }
                let (due_on, amount, source) = match &line {
                    Some(line) => (
                        line.due_on(today),
                        line.amount(),
                        FieldSource::DigitableLine,
                    ),
                    None => (
                        date("due_on", merged.get("due_on").as_deref())?,
                        money("amount", merged.get("amount").as_deref(), false)?,
                        FieldSource::Manual,
                    ),
                };
                Self {
                    fields: Fields::Boleto(BoletoFields {
                        digitable_line: line,
                        due_on,
                        amount,
                        beneficiary_name: text(
                            "beneficiary_name",
                            merged.get("beneficiary_name").as_deref(),
                        )?,
                        beneficiary_document: person(
                            "beneficiary_document",
                            merged.get("beneficiary_document").as_deref(),
                        )?,
                    }),
                    source,
                }
            }
            DocType::Comprovante | DocType::Recibo => Self {
                fields: Fields::PaymentProof(PaymentProofFields {
                    paid_on: date("paid_on", merged.get("paid_on").as_deref())?,
                    amount: money("amount", merged.get("amount").as_deref(), true)?,
                    bank: text("bank", merged.get("bank").as_deref())?,
                    transaction_id: merged
                        .get("transaction_id")
                        .as_deref()
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                        .map(TransactionId::new)
                        .transpose()?,
                }),
                source: FieldSource::Manual,
            },
            DocType::Cupom => Self {
                fields: Fields::Receipt(ReceiptFields {
                    issued_on: date("issued_on", merged.get("issued_on").as_deref())?,
                    amount: money("amount", merged.get("amount").as_deref(), false)?,
                    establishment_name: text(
                        "establishment_name",
                        merged.get("establishment_name").as_deref(),
                    )?,
                    establishment_document: person(
                        "establishment_document",
                        merged.get("establishment_document").as_deref(),
                    )?,
                    nfce_access_key: access_key(
                        "nfce_access_key",
                        merged.get("nfce_access_key").as_deref(),
                        65,
                    )?,
                }),
                source: FieldSource::Manual,
            },
            DocType::Contrato | DocType::Pedido | DocType::Outro => return Ok(None),
        };
        Ok(Some(satellite))
    }
}

/// The document: identity, type, lifecycle (Decision 2, `finance.documents`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    id: Uuid,
    company_id: Uuid,
    doc_type: DocType,
    /// The proof that the money of a reversed payment came back, never of the payment itself.
    refund: bool,
    description: Option<String>,
    version: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    purged_at: Option<DateTime<Utc>>,
}

pub struct DocumentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub doc_type: DocType,
    pub refund: bool,
    pub description: Option<String>,
    pub version: i64,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub purged_at: Option<DateTime<Utc>>,
}

pub fn description(doc_type: DocType, input: Option<&str>) -> Result<Option<String>, DomainError> {
    let value = TextRules {
        field: "description",
        missing: "Informe a descrição.",
        invalid: "A descrição tem caracteres inválidos.",
        too_long: "A descrição deve ter no máximo 200 caracteres.",
        max: MAX_LENGTH,
    }
    .optional(input)?;
    if value.is_some() && !doc_type.takes_description() {
        return Err(invalid(
            "description",
            "Só contrato, pedido e outro têm descrição.",
        ));
    }
    Ok(value)
}

impl Document {
    pub fn new(
        company_id: Uuid,
        doc_type: DocType,
        description: Option<String>,
        created_by: Uuid,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::now_v7(),
            company_id,
            doc_type,
            refund: false,
            description,
            version: 0,
            created_by,
            created_at: now,
            updated_at: now,
            purged_at: None,
        }
    }

    pub fn with_refund(mut self, refund: bool) -> Self {
        self.refund = refund;
        self
    }

    pub fn is_refund(&self) -> bool {
        self.refund
    }

    pub fn restore(record: DocumentRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            doc_type: record.doc_type,
            refund: record.refund,
            description: record.description,
            version: record.version,
            created_by: record.created_by,
            created_at: record.created_at,
            updated_at: record.updated_at,
            purged_at: record.purged_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn doc_type(&self) -> DocType {
        self.doc_type
    }

    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub fn set_description(&mut self, description: Option<String>) {
        self.description = description;
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn purged_at(&self) -> Option<DateTime<Utc>> {
        self.purged_at
    }

    pub fn is_purged(&self) -> bool {
        self.purged_at.is_some()
    }

    /// The next optimistic-lock state after an edit or a replace.
    pub fn touched(mut self) -> Self {
        self.version += 1;
        self.updated_at = Utc::now();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supersession {
    pub superseded_by: Uuid,
    pub superseded_at: DateTime<Utc>,
}

/// One stored file of a document; a replace keeps the prior ones (AC-28).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentVersion {
    pub id: Uuid,
    pub company_id: Uuid,
    pub document_id: Uuid,
    pub number: i16,
    pub media: DocumentMedia,
    pub size_bytes: i64,
    pub sha256: String,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    pub original_name: Option<OriginalName>,
    pub captured_at: Option<DateTime<Utc>>,
    pub superseded: Option<Supersession>,
    pub purged_at: Option<DateTime<Utc>>,
    pub objects_deleted_at: Option<DateTime<Utc>>,
}

fn file_key(company_id: Uuid, id: Uuid) -> String {
    format!("{MODULE_FOLDER}/{company_id}/{id}")
}

pub fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// `captured_at` is kept only for a photo, and ignored when before 2000-01-01 or in the future
/// (Decision 4).
pub fn capture_time(
    media: DocumentMedia,
    captured_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let floor = DateTime::parse_from_rfc3339("2000-01-01T00:00:00Z")
        .ok()?
        .with_timezone(&Utc);
    captured_at.filter(|at| media.is_photo() && *at >= floor && *at <= now)
}

/// A file just sent, before its bytes are counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionUpload {
    pub id: Uuid,
    pub company_id: Uuid,
    pub media: DocumentMedia,
}

impl VersionUpload {
    pub fn new(company_id: Uuid, media: DocumentMedia) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            media,
        }
    }

    pub fn key(&self) -> String {
        file_key(self.company_id, self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        self.media
            .is_photo()
            .then(|| format!("{}{PREVIEW_SUFFIX}", self.key()))
    }

    pub fn keys(&self) -> Vec<String> {
        std::iter::once(self.key())
            .chain(self.preview_key())
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stored(
        &self,
        document_id: Uuid,
        number: i16,
        size_bytes: u64,
        sha256: String,
        uploaded_by: Uuid,
        original_name: Option<OriginalName>,
        captured_at: Option<DateTime<Utc>>,
    ) -> Result<DocumentVersion, DomainError> {
        self.media.check_size(size_bytes)?;
        if !is_sha256(&sha256) {
            return Err(invalid("file", "O SHA-256 do arquivo é inválido."));
        }
        let now = Utc::now();
        Ok(DocumentVersion {
            id: self.id,
            company_id: self.company_id,
            document_id,
            number,
            media: self.media,
            size_bytes: i64::try_from(size_bytes)
                .map_err(|_| invalid("file", "Tamanho inválido."))?,
            sha256,
            uploaded_by,
            uploaded_at: now,
            original_name,
            captured_at: capture_time(self.media, captured_at, now),
            superseded: None,
            purged_at: None,
            objects_deleted_at: None,
        })
    }
}

impl DocumentVersion {
    pub fn key(&self) -> String {
        file_key(self.company_id, self.id)
    }

    pub fn preview_key(&self) -> Option<String> {
        self.media
            .is_photo()
            .then(|| format!("{}{PREVIEW_SUFFIX}", self.key()))
    }

    pub fn keys(&self) -> Vec<String> {
        std::iter::once(self.key())
            .chain(self.preview_key())
            .collect()
    }

    pub fn is_current(&self) -> bool {
        self.superseded.is_none()
    }
}

/// A many-to-many link row (append-only: an unlink sets `unlinked_*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLink {
    pub id: Uuid,
    pub company_id: Uuid,
    pub document_id: Uuid,
    pub doc_type: DocType,
    pub target: LinkTarget,
    pub linked_by: Uuid,
    pub linked_at: DateTime<Utc>,
    pub unlinked_by: Option<Uuid>,
    pub unlinked_at: Option<DateTime<Utc>>,
}

impl DocumentLink {
    pub fn new(document: &Document, target: LinkTarget, linked_by: Uuid) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: document.company_id(),
            document_id: document.id(),
            doc_type: document.doc_type(),
            target,
            linked_by,
            linked_at: Utc::now(),
            unlinked_by: None,
            unlinked_at: None,
        }
    }
}

/// Replaces every character outside `[A-Za-z0-9]` by `-`, collapses and trims them.
fn segment(text: &str) -> String {
    let mut segment = String::new();
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            segment.push(character);
        } else if !segment.is_empty() && !segment.ends_with('-') {
            segment.push('-');
        }
    }
    segment.trim_end_matches('-').to_string()
}

/// The standardized name (Decision 5, D-4): `<tipo>-<ref>-<n>.<ext>`, `<ref>` the note number,
/// else the document's date, else the first 8 characters of the id; `<n>` the version number.
pub fn file_name(
    document: &Document,
    satellite: Option<&Satellite>,
    version: &DocumentVersion,
) -> String {
    let number = satellite
        .and_then(Satellite::invoice)
        .and_then(|fields| fields.number.as_deref())
        .map(segment)
        .filter(|number| !number.is_empty());
    let reference = number
        .or_else(|| {
            satellite
                .and_then(Satellite::document_date)
                .map(|date| date.to_string())
        })
        .unwrap_or_else(|| document.id().to_string()[..ID_PREFIX].to_string());
    format!(
        "{}-{reference}-{}.{}",
        document.doc_type().file_prefix(),
        version.number,
        version.media.extension()
    )
}

/// The NF satellite read from an XML (Decision 6): every field from the note, locked.
#[allow(clippy::too_many_arguments)]
pub fn satellite_from_xml(
    access_key: AccessKey,
    number: Option<String>,
    series: Option<String>,
    issuer_document: Option<PersonDocument>,
    issuer_name: Option<String>,
    recipient_document: Option<PersonDocument>,
    issued_on: Option<NaiveDate>,
    total: Option<i64>,
    signature: SignatureStatus,
    content_digest: Option<ContentDigest>,
) -> Satellite {
    let cut = |value: Option<String>| {
        value
            .map(|value| value.trim().chars().take(200).collect::<String>())
            .filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
    };
    Satellite {
        fields: Fields::Invoice(InvoiceFields {
            access_key: Some(access_key),
            number: cut(number),
            series: cut(series),
            issuer_document,
            issuer_name: cut(issuer_name),
            recipient_document,
            issued_on,
            total: total.filter(|total| *total >= 0 && capped_money("total", *total).is_ok()),
            fiscal_invoice_id: None,
            signature: Some(signature),
            content_digest: content_digest.map(|digest| digest.as_str().to_string()),
        }),
        source: FieldSource::Xml,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        "2026-11-05".parse().unwrap()
    }

    fn input(pairs: &[(&str, Option<&str>)]) -> FieldInput {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.map(str::to_string)))
            .collect()
    }

    fn invalid_field(error: DomainError) -> &'static str {
        match error {
            DomainError::Invalid { field, .. } => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn a_boleto_line_fills_the_due_date_and_amount_which_cannot_be_typed() {
        let line = "23791234546789012345767890123457817650000050000";
        let satellite = Satellite::typed(
            DocType::Boleto,
            &input(&[("digitable_line", Some(line))]),
            None,
            today(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(satellite.source, FieldSource::DigitableLine);
        let Fields::Boleto(fields) = &satellite.fields else {
            panic!("a boleto");
        };
        assert_eq!(fields.amount, Some(50_000));
        assert_eq!(fields.due_on, Some("2027-03-29".parse().unwrap()));
        assert_eq!(satellite.locked_fields(), ["due_on", "amount"]);

        let typed = Satellite::typed(
            DocType::Boleto,
            &input(&[("amount", Some("10"))]),
            Some(&satellite),
            today(),
        );
        assert!(matches!(
            typed,
            Err(DomainError::Rule {
                code: "field_read_from_file",
                ..
            })
        ));
        let cleared = Satellite::typed(
            DocType::Boleto,
            &input(&[("digitable_line", None)]),
            Some(&satellite),
            today(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(cleared.source, FieldSource::Manual);
    }

    #[test]
    fn an_invalid_key_or_line_is_refused_on_its_field() {
        let key = Satellite::typed(
            DocType::NotaFiscal,
            &input(&[(
                "access_key",
                Some("52060433009911002506550120000007800267301614"),
            )]),
            None,
            today(),
        );
        assert_eq!(invalid_field(key.unwrap_err()), "access_key");
        let nfce_as_nf = Satellite::typed(
            DocType::Cupom,
            &input(&[(
                "nfce_access_key",
                Some("52060433009911002506550120000007800267301615"),
            )]),
            None,
            today(),
        );
        assert_eq!(invalid_field(nfce_as_nf.unwrap_err()), "nfce_access_key");
        let line = Satellite::typed(
            DocType::Boleto,
            &input(&[("digitable_line", Some("123"))]),
            None,
            today(),
        );
        assert_eq!(invalid_field(line.unwrap_err()), "digitable_line");
    }

    #[test]
    fn xml_fields_are_locked_and_a_field_of_another_type_is_refused() {
        let satellite = satellite_from_xml(
            AccessKey::new("52060433009911002506550120000007800267301615").unwrap(),
            Some("780".into()),
            Some("12".into()),
            None,
            Some("Fornecedor".into()),
            None,
            None,
            Some(10_000),
            SignatureStatus::Valid,
            ContentDigest::parse("sha1:AAAAAAAAAAAAAAAAAAAAAAAAAAA="),
        );
        let edit = Satellite::typed(
            DocType::NotaFiscal,
            &input(&[("number", Some("1"))]),
            Some(&satellite),
            today(),
        );
        assert!(matches!(
            edit,
            Err(DomainError::Rule {
                code: "field_read_from_file",
                ..
            })
        ));
        let wrong = Satellite::typed(
            DocType::Comprovante,
            &input(&[("access_key", Some("x"))]),
            None,
            today(),
        );
        assert_eq!(invalid_field(wrong.unwrap_err()), "fields");
    }

    #[test]
    fn a_payment_proof_takes_a_positive_capped_amount_and_an_upper_cased_id() {
        let satellite = Satellite::typed(
            DocType::Comprovante,
            &input(&[
                ("amount", Some("12345")),
                ("transaction_id", Some("e1823612")),
                ("paid_on", Some("2026-11-01")),
            ]),
            None,
            today(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(satellite.proof_amount(), Some(12_345));
        assert_eq!(satellite.transaction_id().unwrap().as_str(), "E1823612");
        for amount in ["0", "-1", "10000000000001", "1,5"] {
            let refused = Satellite::typed(
                DocType::Recibo,
                &input(&[("amount", Some(amount))]),
                None,
                today(),
            );
            assert_eq!(invalid_field(refused.unwrap_err()), "amount", "{amount}");
        }
    }

    #[test]
    fn the_targets_of_one_request_are_distinct_and_fit_the_type() {
        let title = LinkTarget::Title(Uuid::now_v7());
        let settlement = LinkTarget::Settlement(Uuid::now_v7());
        assert!(check_targets(DocType::Outro, &[title, settlement]).is_ok());
        assert!(check_targets(DocType::Comprovante, &[title]).is_err());
        assert!(check_targets(DocType::Boleto, &[settlement]).is_err());
        assert!(check_targets(DocType::Outro, &[title, title]).is_err());
        assert!(check_targets(DocType::Outro, &[]).is_err());
        let many: Vec<_> = (0..51).map(|_| LinkTarget::Title(Uuid::now_v7())).collect();
        assert!(check_targets(DocType::Outro, &many).is_err());
    }

    #[test]
    fn the_file_name_takes_the_note_number_or_the_date_or_the_id() {
        let document = Document::new(Uuid::now_v7(), DocType::NotaFiscal, None, Uuid::now_v7());
        let version = VersionUpload::new(document.company_id(), DocumentMedia::Xml)
            .stored(
                document.id(),
                2,
                10,
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
                Uuid::now_v7(),
                None,
                None,
            )
            .unwrap();
        let mut satellite = Satellite::typed(
            DocType::NotaFiscal,
            &input(&[
                ("number", Some("000.780/A")),
                ("issued_on", Some("2026-10-02")),
            ]),
            None,
            today(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            file_name(&document, Some(&satellite), &version),
            "nota-fiscal-000-780-A-2.xml"
        );
        satellite.invoice_mut().unwrap().number = None;
        assert_eq!(
            file_name(&document, Some(&satellite), &version),
            "nota-fiscal-2026-10-02-2.xml"
        );
        let other = Document::new(Uuid::now_v7(), DocType::Outro, None, Uuid::now_v7());
        assert_eq!(
            file_name(&other, None, &version),
            format!("documento-{}-2.xml", &other.id().to_string()[..8])
        );
    }

    #[test]
    fn a_capture_time_is_kept_for_a_photo_inside_its_bounds_only() {
        let now = Utc::now();
        let past: DateTime<Utc> = "2024-05-01T10:00:00Z".parse().unwrap();
        let ancient: DateTime<Utc> = "1999-12-31T23:59:59Z".parse().unwrap();
        let future = now + chrono::Duration::days(1);
        assert_eq!(
            capture_time(DocumentMedia::Jpeg, Some(past), now),
            Some(past)
        );
        assert_eq!(capture_time(DocumentMedia::Pdf, Some(past), now), None);
        assert_eq!(capture_time(DocumentMedia::Png, Some(ancient), now), None);
        assert_eq!(capture_time(DocumentMedia::Png, Some(future), now), None);
    }

    #[test]
    fn a_legacy_chain_counts_as_verified_and_round_trips() {
        for status in [
            SignatureStatus::Valid,
            SignatureStatus::ValidLegacyChain,
            SignatureStatus::ValidUnchained,
            SignatureStatus::Invalid,
            SignatureStatus::Absent,
        ] {
            assert_eq!(SignatureStatus::from_text(status.as_str()), Some(status));
        }
        assert!(SignatureStatus::ValidLegacyChain.is_verified());
        assert!(!SignatureStatus::ValidUnchained.is_verified());
    }

    #[test]
    fn only_contrato_pedido_and_outro_take_a_description() {
        assert_eq!(
            description(DocType::Pedido, Some("  pedido 12 ")).unwrap(),
            Some("pedido 12".into())
        );
        assert!(description(DocType::Boleto, Some("x")).is_err());
        assert!(description(DocType::Outro, Some(&"a".repeat(201))).is_err());
    }
}
