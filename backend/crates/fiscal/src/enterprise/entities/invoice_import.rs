use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

use crate::enterprise::value_objects::import::{
    Creator, CreatorKind, ImportMedia, ImportStatus, ResultCode, RowStatus, open_for,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBatch {
    pub id: Uuid,
    pub company_id: Uuid,
    pub created_by: Creator,
    pub assistant_connection_id: Option<Uuid>,
    pub status: ImportStatus,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub confirm_started_at: Option<DateTime<Utc>>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub confirmed_by: Option<Creator>,
    pub discarded_at: Option<DateTime<Utc>>,
}

impl ImportBatch {
    pub fn new(
        company_id: Uuid,
        created_by: Creator,
        assistant_connection_id: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            created_by,
            assistant_connection_id,
            status: ImportStatus::Open,
            created_at: now,
            expires_at: now + open_for(),
            confirm_started_at: None,
            confirmed_at: None,
            confirmed_by: None,
            discarded_at: None,
        }
    }

    pub fn source(&self) -> &'static str {
        match (self.created_by.kind, self.assistant_connection_id) {
            (CreatorKind::Integration, _) => "integration",
            (CreatorKind::User, Some(_)) => "assistant",
            (CreatorKind::User, None) => "screen",
        }
    }

    pub fn accepts_changes(&self, now: DateTime<Utc>) -> bool {
        self.status == ImportStatus::Open && self.expires_at > now
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyFacts {
    pub name: Option<String>,
    pub document: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFacts {
    pub access_key: String,
    pub number: String,
    pub series: Option<String>,
    pub issued_on: NaiveDate,
    pub total: i64,
    pub issuer: PartyFacts,
    pub recipient: Option<PartyFacts>,
    pub company_role: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolFacts {
    pub status: u16,
    pub number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicatasFacts {
    pub state: String,
    pub count: usize,
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressDraft {
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub city_code: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterpartFacts {
    pub document: String,
    pub name: Option<String>,
    pub types: Vec<String>,
    pub state_registration: Option<String>,
    pub address: Option<AddressDraft>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Existing {
    pub invoice_id: Uuid,
    pub removed: bool,
    pub issued_by_system: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfFields {
    pub access_key: Option<String>,
    pub number: String,
    pub series: Option<String>,
    pub issuer_document: String,
    pub issuer_name: String,
    pub recipient_document: Option<String>,
    pub issued_on: NaiveDate,
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analysis {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<NoteFacts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_problem: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<ProtocolFacts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicatas: Option<DuplicatasFacts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterpart: Option<CounterpartFacts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing: Option<Existing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<PdfFields>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second_upgrade: bool,
    /// The zip was refused for a failure of the system's, not of the file's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed_here: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub import: bool,
    pub keep_unverified_signature: bool,
    pub restore: bool,
    pub upgrade: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub import_id: Uuid,
    pub parent_file_id: Option<Uuid>,
    pub media: ImportMedia,
    pub size_bytes: Option<i64>,
    pub sha256: Option<String>,
    pub original_name: Option<String>,
    pub status: RowStatus,
    pub result_code: Option<ResultCode>,
    pub access_key: Option<AccessKey>,
    pub analysis: Analysis,
    pub decision: Option<Decision>,
    pub duplicate_of: Option<Uuid>,
    pub paired_with: Option<Uuid>,
    pub invoice_id: Option<Uuid>,
    pub object_deleted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct StagedObject {
    pub size_bytes: i64,
    pub sha256: String,
}

pub fn object_key(company_id: Uuid, file_id: Uuid) -> String {
    format!("fiscal/{company_id}/{file_id}")
}

impl ImportRow {
    pub fn staged(
        batch: &ImportBatch,
        id: Uuid,
        parent_file_id: Option<Uuid>,
        media: ImportMedia,
        object: Option<StagedObject>,
        original_name: Option<String>,
        now: DateTime<Utc>,
    ) -> Self {
        let (size_bytes, sha256) = match object {
            Some(object) => (Some(object.size_bytes), Some(object.sha256)),
            None => (None, None),
        };
        Self {
            id,
            company_id: batch.company_id,
            import_id: batch.id,
            parent_file_id,
            media,
            object_deleted_at: if sha256.is_none() { Some(now) } else { None },
            size_bytes,
            sha256,
            original_name,
            status: RowStatus::Analysed,
            result_code: None,
            access_key: None,
            analysis: Analysis::default(),
            decision: None,
            duplicate_of: None,
            paired_with: None,
            invoice_id: None,
            created_at: now,
        }
    }

    pub fn storage_key(&self) -> Option<String> {
        self.sha256
            .as_ref()
            .filter(|_| self.object_deleted_at.is_none())
            .map(|_| object_key(self.company_id, self.id))
    }

    pub fn is_listed(&self) -> bool {
        self.status != RowStatus::Discarded
    }

    pub fn is_refused(&self) -> bool {
        self.status == RowStatus::Refused || self.result_code.is_some_and(ResultCode::is_refusal)
    }

    pub fn analysed(&mut self, code: ResultCode) {
        self.status = if code.is_refusal() {
            RowStatus::Refused
        } else {
            RowStatus::Analysed
        };
        self.result_code = Some(code);
    }

    pub fn source(&self) -> Option<&'static str> {
        match self.media {
            ImportMedia::Xml => Some("xml"),
            ImportMedia::Pdf => Some("pdf_typed"),
            ImportMedia::Zip | ImportMedia::Other => None,
        }
    }

    pub fn counts_as_file(&self) -> bool {
        self.is_listed() && !(self.media == ImportMedia::Zip && self.status == RowStatus::Expanded)
    }

    pub fn first_of_key(&self) -> bool {
        self.media == ImportMedia::Xml
            && self.is_listed()
            && !self.is_refused()
            && self.duplicate_of.is_none()
            && self.access_key.is_some()
    }
}

fn ordered(rows: &[ImportRow]) -> Vec<&ImportRow> {
    let mut ordered: Vec<&ImportRow> = rows.iter().collect();
    ordered.sort_by_key(|row| (row.created_at, row.id));
    ordered
}

pub fn first_xml_of(rows: &[ImportRow], key: &AccessKey, except: Uuid) -> Option<Uuid> {
    ordered(rows)
        .into_iter()
        .find(|row| row.id != except && row.first_of_key() && row.access_key.as_ref() == Some(key))
        .map(|row| row.id)
}

pub fn place_xml(rows: &mut [ImportRow], row: &mut ImportRow) {
    let Some(key) = row.access_key.clone() else {
        return;
    };
    if row.is_refused() {
        return;
    }
    if let Some(first) = first_xml_of(rows, &key, row.id) {
        row.duplicate_of = Some(first);
        row.analysed(ResultCode::DuplicateInBatch);
        return;
    }
    row.duplicate_of = None;
    for pdf in rows.iter_mut() {
        let waiting = matches!(
            pdf.result_code,
            Some(ResultCode::PdfPending | ResultCode::PdfReady)
        );
        if pdf.media == ImportMedia::Pdf
            && pdf.is_listed()
            && waiting
            && pdf.access_key.as_ref() == Some(&key)
        {
            pdf.paired_with = Some(row.id);
            pdf.duplicate_of = None;
            pdf.analysed(ResultCode::PdfWithXml);
        }
    }
}

pub fn pdf_holder_of(rows: &[ImportRow], key: &AccessKey, except: Uuid) -> Option<Uuid> {
    ordered(rows)
        .into_iter()
        .find(|row| {
            row.id != except
                && row.media == ImportMedia::Pdf
                && row.is_listed()
                && row.access_key.as_ref() == Some(key)
                && (row.paired_with.is_some() || row.analysis.fields.is_some())
                && row.duplicate_of.is_none()
        })
        .map(|row| row.id)
}

pub fn place_pdf(rows: &[ImportRow], row: &mut ImportRow, existing: Option<Existing>) {
    row.paired_with = None;
    row.duplicate_of = None;
    row.analysis.existing = None;
    let Some(key) = row.access_key.clone() else {
        let code = if row.analysis.fields.is_some() {
            ResultCode::PdfReady
        } else {
            ResultCode::PdfPending
        };
        row.analysed(code);
        return;
    };
    if let Some(xml) = first_xml_of(rows, &key, row.id) {
        row.paired_with = Some(xml);
        row.analysis.fields = None;
        row.analysed(ResultCode::PdfWithXml);
        return;
    }
    if let Some(holder) = pdf_holder_of(rows, &key, row.id) {
        row.duplicate_of = Some(holder);
        row.analysis.fields = None;
        row.analysed(ResultCode::DuplicateInBatch);
        return;
    }
    match existing {
        Some(found) => {
            row.analysis.existing = Some(found);
            row.analysis.fields = None;
            row.analysed(if found.removed {
                ResultCode::Removed
            } else {
                ResultCode::AlreadyImported
            });
        }
        None => row.analysed(if row.analysis.fields.is_some() {
            ResultCode::PdfReady
        } else {
            ResultCode::PdfPending
        }),
    }
}

pub fn discard(rows: &mut [ImportRow], target: Uuid) -> Vec<Uuid> {
    let mut discarded = vec![target];
    for row in rows.iter() {
        if row.parent_file_id == Some(target) && row.is_listed() {
            discarded.push(row.id);
        }
    }
    for row in rows.iter_mut() {
        if discarded.contains(&row.id) {
            row.status = RowStatus::Discarded;
        }
    }
    discarded
}

pub fn repeats_of(rows: &[ImportRow], first: Uuid) -> Vec<Uuid> {
    ordered(rows)
        .into_iter()
        .filter(|row| row.is_listed() && row.duplicate_of == Some(first))
        .map(|row| row.id)
        .collect()
}

pub fn release_pairs(rows: &mut [ImportRow], xml: Uuid, to: Option<Uuid>) {
    for row in rows.iter_mut() {
        if row.paired_with == Some(xml) && row.is_listed() {
            match to {
                Some(promoted) => row.paired_with = Some(promoted),
                None => {
                    row.paired_with = None;
                    row.analysed(ResultCode::PdfPending);
                }
            }
        }
    }
}

#[derive(Serialize)]
struct HashedExisting {
    invoice_id: Uuid,
    removed: bool,
}

#[derive(Serialize)]
struct HashedRow<'a> {
    id: Uuid,
    parent_file_id: Option<Uuid>,
    media: &'static str,
    sha256: Option<&'a str>,
    status: &'static str,
    result_code: Option<&'static str>,
    access_key: Option<&'a str>,
    signature: Option<&'a str>,
    signature_problem: Option<&'a str>,
    source: Option<&'static str>,
    existing: Option<HashedExisting>,
    paired_with: Option<Uuid>,
    fields: Option<&'a PdfFields>,
}

pub fn analysis_sha256(rows: &[ImportRow]) -> String {
    let mut listed: Vec<&ImportRow> = rows.iter().filter(|row| row.is_listed()).collect();
    listed.sort_by_key(|row| row.id);
    let hashed: Vec<HashedRow> = listed
        .into_iter()
        .map(|row| HashedRow {
            id: row.id,
            parent_file_id: row.parent_file_id,
            media: row.media.as_str(),
            sha256: row.sha256.as_deref(),
            status: row.status.as_str(),
            result_code: row.result_code.map(|code| code.as_str()),
            access_key: row.access_key.as_ref().map(AccessKey::as_str),
            signature: row.analysis.signature.as_deref(),
            signature_problem: row.analysis.signature_problem.as_deref(),
            source: row.source(),
            existing: row.analysis.existing.map(|existing| HashedExisting {
                invoice_id: existing.invoice_id,
                removed: existing.removed,
            }),
            paired_with: row.paired_with,
            fields: row.analysis.fields.as_ref(),
        })
        .collect();
    let canonical = serde_json::to_vec(&hashed).unwrap_or_default();
    Sha256::digest(&canonical)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::usecases::fixtures::access_key;

    fn batch() -> ImportBatch {
        ImportBatch::new(
            Uuid::now_v7(),
            Creator::user(Uuid::now_v7()),
            None,
            Utc::now(),
        )
    }

    fn row(
        batch: &ImportBatch,
        media: ImportMedia,
        key: Option<AccessKey>,
        second: i64,
    ) -> ImportRow {
        let mut row = ImportRow::staged(
            batch,
            Uuid::now_v7(),
            None,
            media,
            Some(StagedObject {
                size_bytes: 10,
                sha256: format!("{:064x}", second),
            }),
            None,
            batch.created_at + TimeDelta::seconds(second),
        );
        row.access_key = key;
        row.analysed(match media {
            ImportMedia::Pdf => ResultCode::PdfPending,
            _ => ResultCode::New,
        });
        row
    }

    #[test]
    fn a_batch_is_open_for_a_day_and_says_where_it_came_from() {
        let now = Utc::now();
        let screen = ImportBatch::new(Uuid::now_v7(), Creator::user(Uuid::now_v7()), None, now);
        let assistant = ImportBatch::new(
            Uuid::now_v7(),
            Creator::user(Uuid::now_v7()),
            Some(Uuid::now_v7()),
            now,
        );
        let integration = ImportBatch::new(
            Uuid::now_v7(),
            Creator::integration(Uuid::now_v7()),
            None,
            now,
        );

        assert_eq!(screen.expires_at - screen.created_at, TimeDelta::hours(24));
        assert_eq!(screen.source(), "screen");
        assert_eq!(integration.source(), "integration");
        assert_eq!(assistant.source(), "assistant");
        assert!(screen.accepts_changes(now));
        assert!(!screen.accepts_changes(now + TimeDelta::hours(25)));
    }

    #[test]
    fn a_second_xml_of_a_key_repeats_the_first_and_a_waiting_pdf_pairs_with_the_first() {
        let batch = batch();
        let key = access_key(1);
        let mut pdf = row(&batch, ImportMedia::Pdf, Some(key.clone()), 0);
        pdf.analysed(ResultCode::PdfPending);
        let mut rows = vec![pdf];
        let mut first = row(&batch, ImportMedia::Xml, Some(key.clone()), 1);
        place_xml(&mut rows, &mut first);
        rows.push(first.clone());
        let mut second = row(&batch, ImportMedia::Xml, Some(key), 2);
        place_xml(&mut rows, &mut second);

        assert_eq!(first.result_code, Some(ResultCode::New));
        assert_eq!(rows[0].result_code, Some(ResultCode::PdfWithXml));
        assert_eq!(rows[0].paired_with, Some(first.id));
        assert_eq!(second.result_code, Some(ResultCode::DuplicateInBatch));
        assert_eq!(second.duplicate_of, Some(first.id));
    }

    #[test]
    fn a_pdf_key_follows_the_order_of_amendment_3_a5() {
        let batch = batch();
        let key = access_key(2);
        let xml = row(&batch, ImportMedia::Xml, Some(key.clone()), 0);
        let rows = vec![xml.clone()];
        let mut pdf = row(&batch, ImportMedia::Pdf, Some(key.clone()), 1);
        place_pdf(&rows, &mut pdf, None);
        assert_eq!(pdf.result_code, Some(ResultCode::PdfWithXml));
        assert_eq!(pdf.paired_with, Some(xml.id));

        let lone_key = access_key(9);
        let mut paired = row(&batch, ImportMedia::Pdf, Some(lone_key.clone()), 1);
        paired.paired_with = Some(Uuid::now_v7());
        let mut other = row(&batch, ImportMedia::Pdf, Some(lone_key), 2);
        place_pdf(&[paired.clone()], &mut other, None);
        assert_eq!(other.result_code, Some(ResultCode::DuplicateInBatch));
        assert_eq!(other.duplicate_of, Some(paired.id));

        let found = Existing {
            invoice_id: Uuid::now_v7(),
            removed: false,
            issued_by_system: false,
        };
        let mut live = row(&batch, ImportMedia::Pdf, Some(access_key(3)), 3);
        place_pdf(&rows, &mut live, Some(found));
        assert_eq!(live.result_code, Some(ResultCode::AlreadyImported));
        let mut removed = row(&batch, ImportMedia::Pdf, Some(access_key(4)), 4);
        place_pdf(
            &rows,
            &mut removed,
            Some(Existing {
                removed: true,
                ..found
            }),
        );
        assert_eq!(removed.result_code, Some(ResultCode::Removed));
        let mut alone = row(&batch, ImportMedia::Pdf, Some(access_key(5)), 5);
        place_pdf(&rows, &mut alone, None);
        assert_eq!(alone.result_code, Some(ResultCode::PdfPending));
    }

    #[test]
    fn discarding_a_zip_discards_its_entries_and_a_released_pdf_asks_for_its_data_again() {
        let batch = batch();
        let zip = row(&batch, ImportMedia::Zip, None, 0);
        let mut entry = row(&batch, ImportMedia::Xml, Some(access_key(6)), 1);
        entry.parent_file_id = Some(zip.id);
        let mut pdf = row(&batch, ImportMedia::Pdf, Some(access_key(6)), 2);
        pdf.paired_with = Some(entry.id);
        pdf.analysed(ResultCode::PdfWithXml);
        let mut rows = vec![zip.clone(), entry.clone(), pdf];

        let discarded = discard(&mut rows, zip.id);
        release_pairs(&mut rows, entry.id, None);

        assert_eq!(discarded, [zip.id, entry.id]);
        assert_eq!(rows[2].result_code, Some(ResultCode::PdfPending));
        assert_eq!(rows[2].paired_with, None);
        assert_eq!(rows[2].access_key, Some(access_key(6)));
    }

    #[test]
    fn the_hash_covers_what_confirm_binds_and_leaves_discarded_rows_out() {
        let batch = batch();
        let mut rows = vec![
            row(&batch, ImportMedia::Xml, Some(access_key(7)), 0),
            row(&batch, ImportMedia::Pdf, None, 1),
        ];
        let before = analysis_sha256(&rows);

        rows[0].analysis.counterpart = Some(CounterpartFacts {
            document: "11222333000181".to_string(),
            ..CounterpartFacts::default()
        });
        assert_eq!(analysis_sha256(&rows), before);

        rows[1].analysis.fields = Some(PdfFields {
            access_key: None,
            number: "1".to_string(),
            series: None,
            issuer_document: "11222333000181".to_string(),
            issuer_name: "X".to_string(),
            recipient_document: None,
            issued_on: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            total: 1,
        });
        let with_fields = analysis_sha256(&rows);
        assert_ne!(with_fields, before);

        let mut discarded = row(&batch, ImportMedia::Xml, Some(access_key(8)), 2);
        discarded.status = RowStatus::Discarded;
        rows.push(discarded);
        assert_eq!(analysis_sha256(&rows), with_fields);
        assert_eq!(with_fields.len(), 64);
    }

    #[test]
    fn a_staged_row_names_its_object_by_its_own_id_and_a_refused_entry_has_none() {
        let batch = batch();
        let stored = row(&batch, ImportMedia::Xml, None, 0);
        let refused = ImportRow::staged(
            &batch,
            Uuid::now_v7(),
            Some(stored.id),
            ImportMedia::Other,
            None,
            None,
            Utc::now(),
        );

        assert_eq!(
            stored.storage_key(),
            Some(format!("fiscal/{}/{}", batch.company_id, stored.id))
        );
        assert_eq!(refused.storage_key(), None);
        assert!(refused.object_deleted_at.is_some());
    }
}
