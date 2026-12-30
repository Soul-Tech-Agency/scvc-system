use std::collections::BTreeSet;

use chrono::{Datelike, Months, NaiveDate};
use shared_kernel::DomainError;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::{first_of_month, format_month};

const KEY_LENGTH: usize = 44;
const NFE_MODEL: u8 = 55;
const MONTHS_BACK: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompetenceSource {
    FiscalInvoice,
    Document,
    AccessKey,
    PurchasedOn,
}

text_enum!(CompetenceSource, "competence_source", "Origem da competência inválida.", {
    FiscalInvoice => "fiscal_invoice",
    Document => "document",
    AccessKey => "access_key",
    PurchasedOn => "purchased_on",
});

impl CompetenceSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::FiscalInvoice => "Nota fiscal no sistema",
            Self::Document => "Data de emissão da nota anexada",
            Self::AccessKey => "Chave de acesso da nota anexada",
            Self::PurchasedOn => "Data da compra",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PendingReason {
    HeldLeavingSettled,
    HeldEnteringSettled,
    EmptyingSettledMonth,
    HeldInstallments,
    HeldPeriodClosed,
    AwaitingRecompute,
}

text_enum!(PendingReason, "competence_pending_reason", "Motivo da competência pendente inválido.", {
    HeldLeavingSettled => "held_leaving_settled",
    HeldEnteringSettled => "held_entering_settled",
    EmptyingSettledMonth => "emptying_settled_month",
    HeldInstallments => "held_installments",
    HeldPeriodClosed => "held_period_closed",
    AwaitingRecompute => "awaiting_recompute",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningCode {
    NotesInDifferentMonths,
}

text_enum!(WarningCode, "competence_warnings", "Aviso da competência inválido.", {
    NotesInDifferentMonths => "notes_in_different_months",
});

fn months_text(months: &[NaiveDate]) -> String {
    let texts: Vec<String> = months.iter().map(|month| format_month(*month)).collect();
    match texts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} e {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompetenceWarning {
    code: WarningCode,
    months: Vec<NaiveDate>,
}

impl CompetenceWarning {
    pub fn new(code: WarningCode, months: &[NaiveDate]) -> Self {
        let months: BTreeSet<NaiveDate> = months.iter().copied().map(first_of_month).collect();
        Self {
            code,
            months: months.into_iter().collect(),
        }
    }

    pub fn code(&self) -> WarningCode {
        self.code
    }

    pub fn months(&self) -> &[NaiveDate] {
        &self.months
    }

    pub fn message(&self) -> String {
        match self.code {
            WarningCode::NotesInDifferentMonths => format!(
                "Esta compra tem notas fiscais de meses diferentes ({}). A competência usa a mais antiga.",
                months_text(&self.months)
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingCompetence {
    month: NaiveDate,
    reason: PendingReason,
}

impl PendingCompetence {
    pub fn new(month: NaiveDate, reason: PendingReason) -> Result<Self, DomainError> {
        Ok(Self {
            month: month_start("competence_pending", month)?,
            reason,
        })
    }

    pub fn month(&self) -> NaiveDate {
        self.month
    }

    pub fn reason(&self) -> PendingReason {
        self.reason
    }
}

fn month_start(field: &'static str, month: NaiveDate) -> Result<NaiveDate, DomainError> {
    if month.day() != 1 {
        return Err(DomainError::Invalid {
            field,
            message: "A competência é o primeiro dia de um mês.".to_string(),
        });
    }
    Ok(month)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Competence {
    month: NaiveDate,
    source: CompetenceSource,
    pending: Option<PendingCompetence>,
    warnings: Vec<CompetenceWarning>,
}

impl Competence {
    pub fn of_purchase(purchased_on: NaiveDate) -> Self {
        Self {
            month: first_of_month(purchased_on),
            source: CompetenceSource::PurchasedOn,
            pending: None,
            warnings: Vec::new(),
        }
    }

    pub fn restore(
        month: NaiveDate,
        source: CompetenceSource,
        pending: Option<PendingCompetence>,
        warnings: Vec<CompetenceWarning>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            month: month_start("competence", month)?,
            source,
            pending,
            warnings,
        })
    }

    pub fn resolved(resolution: &Resolution) -> Self {
        Self {
            month: resolution.month,
            source: resolution.source,
            pending: None,
            warnings: resolution.warnings.clone(),
        }
    }

    pub fn held(&self, resolution: &Resolution, reason: PendingReason) -> Self {
        Self {
            month: self.month,
            source: self.source,
            pending: Some(PendingCompetence {
                month: resolution.month,
                reason,
            }),
            warnings: self.warnings.clone(),
        }
    }

    pub fn without_pending(&self) -> Self {
        Self {
            pending: None,
            ..self.clone()
        }
    }

    pub fn month(&self) -> NaiveDate {
        self.month
    }

    pub fn source(&self) -> CompetenceSource {
        self.source
    }

    pub fn pending(&self) -> Option<PendingCompetence> {
        self.pending
    }

    pub fn warnings(&self) -> &[CompetenceWarning] {
        &self.warnings
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IgnoredReason {
    CheckDigit,
    Model,
    Month,
    ConflictsWithTypedKey,
    OutOfRange,
}

text_enum!(IgnoredReason, "reason", "Motivo inválido.", {
    CheckDigit => "check_digit",
    Model => "model",
    Month => "month",
    ConflictsWithTypedKey => "conflicts_with_typed_key",
    OutOfRange => "out_of_range",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoteRef {
    Invoice(Uuid),
    Document(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IgnoredNote {
    pub note: NoteRef,
    pub reason: IgnoredReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiscalDate {
    pub invoice_id: Uuid,
    pub issued_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentKeys {
    pub document_id: Uuid,
    pub typed_key: Option<String>,
    pub original_name: Option<String>,
    pub issued_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub month: NaiveDate,
    pub source: CompetenceSource,
    pub warnings: Vec<CompetenceWarning>,
    pub ignored: Vec<IgnoredNote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    Known(Resolution),
    Unknown { ignored: Vec<IgnoredNote> },
}

impl Resolved {
    pub fn resolution(&self) -> Option<&Resolution> {
        match self {
            Self::Known(resolution) => Some(resolution),
            Self::Unknown { .. } => None,
        }
    }

    pub fn ignored(&self) -> &[IgnoredNote] {
        match self {
            Self::Known(resolution) => &resolution.ignored,
            Self::Unknown { ignored } => ignored,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    earliest: NaiveDate,
    latest: NaiveDate,
}

impl Bounds {
    pub fn of(purchased_on: NaiveDate, today: NaiveDate) -> Self {
        let month = first_of_month(purchased_on);
        Self {
            earliest: month
                .checked_sub_months(Months::new(MONTHS_BACK))
                .unwrap_or(month),
            latest: first_of_month(today),
        }
    }

    pub fn contains(&self, month: NaiveDate) -> bool {
        (self.earliest..=self.latest).contains(&first_of_month(month))
    }
}

pub fn keys_in_name(name: &str) -> Vec<&str> {
    let bytes = name.as_bytes();
    let mut keys: Vec<&str> = Vec::new();
    let mut start = None;
    for index in 0..=bytes.len() {
        let digit = bytes.get(index).is_some_and(u8::is_ascii_digit);
        match (digit, start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                if index - from == KEY_LENGTH {
                    let key = &name[from..index];
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
                start = None;
            }
            _ => {}
        }
    }
    keys
}

pub fn key_month(text: &str) -> Option<NaiveDate> {
    let year: i32 = text.get(2..4)?.parse().ok()?;
    let month: u32 = text.get(4..6)?.parse().ok()?;
    NaiveDate::from_ymd_opt(2000 + year, month, 1)
}

fn key_month_of(text: &str) -> Result<NaiveDate, IgnoredReason> {
    let key = AccessKey::parse_strict(text).map_err(|_| IgnoredReason::CheckDigit)?;
    if key.model() != NFE_MODEL {
        return Err(IgnoredReason::Model);
    }
    let parts = key.parts();
    NaiveDate::from_ymd_opt(i32::from(parts.year), u32::from(parts.month), 1)
        .ok_or(IgnoredReason::Month)
}

fn winner(months: &BTreeSet<NaiveDate>) -> Option<(NaiveDate, Vec<CompetenceWarning>)> {
    let month = *months.first()?;
    let warnings = if months.len() > 1 {
        let all: Vec<NaiveDate> = months.iter().copied().collect();
        vec![CompetenceWarning::new(
            WarningCode::NotesInDifferentMonths,
            &all,
        )]
    } else {
        Vec::new()
    };
    Some((month, warnings))
}

pub fn resolve(
    purchased_on: NaiveDate,
    today: NaiveDate,
    fiscal: &[FiscalDate],
    documents: &[DocumentKeys],
) -> Resolved {
    let bounds = Bounds::of(purchased_on, today);
    let mut ignored: BTreeSet<IgnoredNote> = BTreeSet::new();
    if fiscal.iter().any(|note| note.issued_on.is_none()) {
        return Resolved::Unknown {
            ignored: Vec::new(),
        };
    }
    let mut fiscal_months = BTreeSet::new();
    for note in fiscal {
        let Some(issued_on) = note.issued_on else {
            continue;
        };
        if bounds.contains(issued_on) {
            fiscal_months.insert(first_of_month(issued_on));
        } else {
            ignored.insert(IgnoredNote {
                note: NoteRef::Invoice(note.invoice_id),
                reason: IgnoredReason::OutOfRange,
            });
        }
    }
    if let Some((month, warnings)) = winner(&fiscal_months) {
        return Resolved::Known(Resolution {
            month,
            source: CompetenceSource::FiscalInvoice,
            warnings,
            ignored: ignored.into_iter().collect(),
        });
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut key_months = BTreeSet::new();
    let mut ordered: Vec<&DocumentKeys> = documents.iter().collect();
    ordered.sort_by_key(|document| document.document_id);
    for document in ordered {
        let note = NoteRef::Document(document.document_id);
        let mut ignore = |reason| {
            ignored.insert(IgnoredNote { note, reason });
        };
        let names: Vec<&str> = document
            .original_name
            .as_deref()
            .map(keys_in_name)
            .unwrap_or_default();
        let candidates: Vec<&str> = match document.typed_key.as_deref() {
            Some(typed) => {
                if names.iter().any(|name| *name != typed) {
                    ignore(IgnoredReason::ConflictsWithTypedKey);
                }
                vec![typed]
            }
            None => names,
        };
        for key in candidates {
            match key_month_of(key) {
                Ok(month) if !bounds.contains(month) => ignore(IgnoredReason::OutOfRange),
                Ok(month) => {
                    if seen.insert(key) {
                        key_months.insert(month);
                    }
                }
                Err(reason) => ignore(reason),
            }
        }
    }
    if let Some((month, warnings)) = winner(&key_months) {
        return Resolved::Known(Resolution {
            month,
            source: CompetenceSource::AccessKey,
            warnings,
            ignored: ignored.into_iter().collect(),
        });
    }
    let mut typed_months = BTreeSet::new();
    for document in documents {
        let keyless = document.typed_key.is_none()
            && document
                .original_name
                .as_deref()
                .is_none_or(|name| keys_in_name(name).is_empty());
        let Some(issued_on) = document.issued_on.filter(|_| keyless) else {
            continue;
        };
        if bounds.contains(issued_on) {
            typed_months.insert(first_of_month(issued_on));
        } else {
            ignored.insert(IgnoredNote {
                note: NoteRef::Document(document.document_id),
                reason: IgnoredReason::OutOfRange,
            });
        }
    }
    if let Some((month, warnings)) = winner(&typed_months) {
        return Resolved::Known(Resolution {
            month,
            source: CompetenceSource::Document,
            warnings,
            ignored: ignored.into_iter().collect(),
        });
    }
    Resolved::Known(Resolution {
        month: first_of_month(purchased_on),
        source: CompetenceSource::PurchasedOn,
        warnings: Vec::new(),
        ignored: ignored.into_iter().collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_pending_reason_a_newer_version_saved_is_read() {
        assert_eq!(
            "held_period_closed".parse::<PendingReason>().ok(),
            Some(PendingReason::HeldPeriodClosed)
        );
    }

    pub fn nfe_key(yymm: &str, model: &str) -> String {
        let body = format!("52{yymm}33009911002506{model}012000000780026730161");
        let digit = shared_kernel::nfe::check_digit(body.as_bytes());
        format!("{body}{digit}")
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn today() -> NaiveDate {
        date("2026-11-25")
    }

    fn invoice(issued_on: Option<&str>) -> FiscalDate {
        FiscalDate {
            invoice_id: Uuid::now_v7(),
            issued_on: issued_on.map(date),
        }
    }

    fn typed(key: &str) -> DocumentKeys {
        DocumentKeys {
            document_id: Uuid::now_v7(),
            typed_key: Some(key.to_string()),
            original_name: None,
            issued_on: None,
        }
    }

    fn named(name: &str) -> DocumentKeys {
        DocumentKeys {
            document_id: Uuid::now_v7(),
            typed_key: None,
            original_name: Some(name.to_string()),
            issued_on: None,
        }
    }

    fn known(resolved: Resolved) -> Resolution {
        match resolved {
            Resolved::Known(resolution) => resolution,
            Resolved::Unknown { .. } => panic!("expected a known month"),
        }
    }

    mod competence_source {
        use super::super::CompetenceSource;
        text_enum_tests!(CompetenceSource);
    }

    mod pending_reason {
        use super::super::PendingReason;
        text_enum_tests!(PendingReason);
    }

    mod warning_code {
        use super::super::WarningCode;
        text_enum_tests!(WarningCode);
    }

    mod ignored_reason {
        use super::super::IgnoredReason;
        text_enum_tests!(IgnoredReason);
    }

    #[test]
    fn a_fiscal_invoice_issued_in_october_wins() {
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[invoice(Some("2026-10-02"))],
            &[typed(&nfe_key("2609", "55"))],
        ));

        assert_eq!(resolution.month, date("2026-10-01"));
        assert_eq!(resolution.source, CompetenceSource::FiscalInvoice);
        assert!(resolution.warnings.is_empty());
    }

    #[test]
    fn a_typed_key_gives_its_year_and_month() {
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[],
            &[typed(&nfe_key("2610", "55"))],
        ));

        assert_eq!(resolution.month, date("2026-10-01"));
        assert_eq!(resolution.source, CompetenceSource::AccessKey);
    }

    #[test]
    fn a_key_in_the_file_name_counts_when_none_is_typed() {
        let name = format!("NF {}.pdf", nfe_key("2610", "55"));
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[named(&name)]));

        assert_eq!(resolution.month, date("2026-10-01"));
        assert_eq!(resolution.source, CompetenceSource::AccessKey);
    }

    #[test]
    fn only_a_maximal_run_of_exactly_44_ascii_digits_is_a_key() {
        let key = nfe_key("2610", "55");
        assert_eq!(keys_in_name(&key), vec![key.as_str()]);
        assert_eq!(keys_in_name(&format!("{key}.pdf")), vec![key.as_str()]);
        assert_eq!(keys_in_name(&format!("x{key}")), vec![key.as_str()]);
        assert!(keys_in_name(&key[..43]).is_empty());
        assert!(keys_in_name(&format!("{key}1")).is_empty());
        assert!(keys_in_name(&format!("{key}1234")).is_empty());
        let fullwidth: String = key
            .chars()
            .map(|digit| char::from_u32(0xFF10 + digit.to_digit(10).unwrap()).unwrap())
            .collect();
        assert!(keys_in_name(&fullwidth).is_empty());
        let other = nfe_key("2609", "55");
        assert_eq!(
            keys_in_name(&format!("{key} e {other}")),
            vec![key.as_str(), other.as_str()]
        );
    }

    #[test]
    fn two_keys_in_one_name_are_two_notes_and_the_earliest_wins_with_a_warning() {
        let name = format!("{}_{}", nfe_key("2610", "55"), nfe_key("2609", "55"));
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[named(&name)]));

        assert_eq!(resolution.month, date("2026-09-01"));
        assert_eq!(
            resolution.warnings,
            vec![CompetenceWarning::new(
                WarningCode::NotesInDifferentMonths,
                &[date("2026-09-01"), date("2026-10-01")]
            )]
        );
    }

    #[test]
    fn invoices_in_different_months_take_the_earliest_with_the_warning_text() {
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[invoice(Some("2026-10-03")), invoice(Some("2026-09-28"))],
            &[],
        ));

        assert_eq!(resolution.month, date("2026-09-01"));
        assert_eq!(
            resolution.warnings[0].message(),
            "Esta compra tem notas fiscais de meses diferentes (09/2026 e 10/2026). A competência usa a mais antiga."
        );
    }

    #[test]
    fn an_unusable_key_is_ignored_with_its_reason_and_the_next_source_is_used() {
        let good = nfe_key("2610", "55");
        let mut wrong_digit = good.clone();
        wrong_digit.replace_range(43..44, if good.ends_with('0') { "1" } else { "0" });
        let cases = [
            (typed(&wrong_digit), IgnoredReason::CheckDigit),
            (typed(&nfe_key("2610", "65")), IgnoredReason::Model),
            (typed(&nfe_key("2613", "55")), IgnoredReason::Month),
            (typed(&nfe_key("2508", "55")), IgnoredReason::OutOfRange),
            (typed(&nfe_key("2612", "55")), IgnoredReason::OutOfRange),
        ];
        for (document, reason) in cases {
            let id = document.document_id;
            let resolution = known(resolve(date("2026-09-28"), today(), &[], &[document]));

            assert_eq!(
                resolution.source,
                CompetenceSource::PurchasedOn,
                "{reason:?}"
            );
            assert_eq!(resolution.month, date("2026-09-01"));
            assert_eq!(
                resolution.ignored,
                vec![IgnoredNote {
                    note: NoteRef::Document(id),
                    reason
                }]
            );
        }
    }

    #[test]
    fn a_file_name_key_different_from_the_typed_one_is_ignored_and_the_typed_one_used() {
        let document = DocumentKeys {
            document_id: Uuid::now_v7(),
            typed_key: Some(nfe_key("2610", "55")),
            original_name: Some(format!("{}.pdf", nfe_key("2609", "55"))),
            issued_on: None,
        };
        let id = document.document_id;
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[document]));

        assert_eq!(resolution.month, date("2026-10-01"));
        assert_eq!(
            resolution.ignored,
            vec![IgnoredNote {
                note: NoteRef::Document(id),
                reason: IgnoredReason::ConflictsWithTypedKey
            }]
        );
    }

    #[test]
    fn the_bounds_are_twelve_months_back_and_the_current_month() {
        let bounds = Bounds::of(date("2026-09-28"), today());

        assert!(!bounds.contains(date("2025-08-31")));
        assert!(bounds.contains(date("2025-09-01")));
        assert!(bounds.contains(date("2026-11-30")));
        assert!(!bounds.contains(date("2026-12-01")));
    }

    #[test]
    fn an_out_of_range_invoice_is_ignored_and_the_key_is_used() {
        let note = invoice(Some("2026-12-02"));
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[note],
            &[typed(&nfe_key("2610", "55"))],
        ));

        assert_eq!(resolution.source, CompetenceSource::AccessKey);
        assert_eq!(
            resolution.ignored,
            vec![IgnoredNote {
                note: NoteRef::Invoice(note.invoice_id),
                reason: IgnoredReason::OutOfRange
            }]
        );
    }

    #[test]
    fn an_invoice_without_its_issue_date_makes_the_month_unknown() {
        assert!(matches!(
            resolve(
                date("2026-09-28"),
                today(),
                &[invoice(None), invoice(Some("2026-10-02"))],
                &[],
            ),
            Resolved::Unknown { .. }
        ));
    }

    fn dated(issued_on: &str, typed_key: Option<String>) -> DocumentKeys {
        DocumentKeys {
            document_id: Uuid::now_v7(),
            typed_key,
            original_name: Some("nota.pdf".to_string()),
            issued_on: Some(date(issued_on)),
        }
    }

    #[test]
    fn a_typed_issue_date_serves_a_document_without_a_key_after_the_keys() {
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[],
            &[dated("2026-10-05", None)],
        ));
        let with_key = known(resolve(
            date("2026-09-28"),
            today(),
            &[],
            &[dated("2026-11-05", None), typed(&nfe_key("2610", "55"))],
        ));
        let keyed_document = known(resolve(
            date("2026-09-28"),
            today(),
            &[],
            &[dated("2026-10-05", Some(nfe_key("2609", "55")))],
        ));

        assert_eq!(
            (resolution.month, resolution.source),
            (date("2026-10-01"), CompetenceSource::Document)
        );
        assert_eq!(
            (with_key.month, with_key.source),
            (date("2026-10-01"), CompetenceSource::AccessKey)
        );
        assert_eq!(
            (keyed_document.month, keyed_document.source),
            (date("2026-09-01"), CompetenceSource::AccessKey)
        );
    }

    #[test]
    fn a_document_whose_key_is_ignored_never_uses_its_typed_issue_date() {
        let good = nfe_key("2610", "55");
        let mut wrong_digit = good.clone();
        wrong_digit.replace_range(43..44, if good.ends_with('0') { "1" } else { "0" });
        let document = dated("2026-10-05", Some(wrong_digit));
        let id = document.document_id;
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[document]));

        assert_eq!(
            (resolution.month, resolution.source),
            (date("2026-09-01"), CompetenceSource::PurchasedOn)
        );
        assert_eq!(
            resolution.ignored,
            vec![IgnoredNote {
                note: NoteRef::Document(id),
                reason: IgnoredReason::CheckDigit
            }]
        );
    }

    #[test]
    fn a_typed_issue_date_out_of_range_is_ignored() {
        let document = dated("2026-12-01", None);
        let id = document.document_id;
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[document]));

        assert_eq!(resolution.source, CompetenceSource::PurchasedOn);
        assert_eq!(
            resolution.ignored,
            vec![IgnoredNote {
                note: NoteRef::Document(id),
                reason: IgnoredReason::OutOfRange
            }]
        );
    }

    #[test]
    fn without_any_note_the_purchase_month_counts() {
        let resolution = known(resolve(date("2026-09-28"), today(), &[], &[]));

        assert_eq!(resolution.month, date("2026-09-01"));
        assert_eq!(resolution.source, CompetenceSource::PurchasedOn);
    }

    #[test]
    fn the_same_key_through_two_documents_counts_once() {
        let key = nfe_key("2610", "55");
        let resolution = known(resolve(
            date("2026-09-28"),
            today(),
            &[],
            &[typed(&key), named(&key)],
        ));

        assert_eq!(resolution.month, date("2026-10-01"));
        assert!(resolution.warnings.is_empty());
    }

    #[test]
    fn a_competence_is_the_first_day_of_a_month() {
        assert!(
            Competence::restore(
                date("2026-09-02"),
                CompetenceSource::PurchasedOn,
                None,
                vec![]
            )
            .is_err()
        );
        assert!(
            PendingCompetence::new(date("2026-10-05"), PendingReason::HeldLeavingSettled).is_err()
        );
        assert_eq!(
            Competence::of_purchase(date("2026-09-28")).month(),
            date("2026-09-01")
        );
    }

    #[test]
    fn a_key_month_reads_positions_three_to_six() {
        assert_eq!(key_month(&nfe_key("2610", "55")), Some(date("2026-10-01")));
        assert_eq!(key_month("52261"), None);
    }
}
