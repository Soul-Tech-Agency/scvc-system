use shared_kernel::nfe::{
    self, CompanyRole, ContentDigest, Duplicatas, Environment, NfeData, NfeKind, Party,
    SignatureVerdict,
};
use shared_kernel::text::business_name::{NameKind, suggest};
use shared_kernel::value_objects::{Document, DocumentKind, Phone};

use crate::application::ports::document_directory::AttachedDocument;
use crate::application::repositories::traits::import_repository::KeyedNote;
use crate::enterprise::entities::invoice_import::{
    AddressDraft, CounterpartFacts, DuplicatasFacts, Existing, ImportRow, NoteFacts, PartyFacts,
    ProtocolFacts,
};
use crate::enterprise::value_objects::import::{ResultCode, is_verified};
use crate::enterprise::value_objects::invoice::InvoiceDirection;

pub struct ReadNote {
    pub data: NfeData,
    pub verdict: SignatureVerdict,
    pub role: CompanyRole,
}

pub fn role_text(role: CompanyRole) -> &'static str {
    match role {
        CompanyRole::Recipient => "recipient",
        CompanyRole::Issuer => "issuer",
    }
}

pub fn duplicatas_state(duplicatas: &Duplicatas) -> &'static str {
    match duplicatas {
        Duplicatas::None => "none",
        Duplicatas::Read(_) => "read",
        Duplicatas::Unreadable => "unreadable",
    }
}

pub fn check_file(
    read: Result<(NfeData, SignatureVerdict), shared_kernel::DomainError>,
    company_documents: &[Document],
) -> Result<ReadNote, ResultCode> {
    let (data, verdict) = read.map_err(|_| ResultCode::InvalidFile)?;
    if data.environment == Environment::Homologation {
        return Err(ResultCode::Homologation);
    }
    if data.kind == NfeKind::Cte || data.model != 55 {
        return Err(ResultCode::NotModel55);
    }
    let role = nfe::company_role(&data, company_documents).ok_or(ResultCode::NotThisCompany)?;
    Ok(ReadNote {
        data,
        verdict,
        role,
    })
}

fn kind_of(document: &Document) -> NameKind {
    match document.kind() {
        DocumentKind::Cpf => NameKind::Person,
        DocumentKind::Cnpj => NameKind::Company,
    }
}

pub fn types_for(document: &Document, role: CompanyRole) -> Vec<String> {
    let kind = match (role, document.kind()) {
        (CompanyRole::Issuer, _) => "customer",
        (CompanyRole::Recipient, DocumentKind::Cpf) => "producer",
        (CompanyRole::Recipient, DocumentKind::Cnpj) => "supplier",
    };
    vec![kind.to_string()]
}

fn piece(value: &Option<String>, valid: impl Fn(&str) -> bool) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.chars().count() <= 120 && valid(text))
        .map(str::to_string)
}

fn digits(text: &str, count: usize) -> bool {
    text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn address(party: &Party) -> Option<AddressDraft> {
    let raw = party.address.as_ref()?;
    let draft = AddressDraft {
        street: piece(&raw.street, |_| true),
        number: piece(&raw.number, |_| true),
        complement: piece(&raw.complement, |_| true),
        district: piece(&raw.district, |_| true),
        city: piece(&raw.city, |_| true),
        city_code: piece(&raw.city_code, |text| digits(text, 7)),
        state: piece(&raw.state, |text| {
            text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_uppercase())
        }),
        zip: piece(&raw.zip, |text| digits(text, 8)),
    };
    (draft != AddressDraft::default()).then_some(draft)
}

pub fn counterpart(data: &NfeData, role: CompanyRole) -> Option<CounterpartFacts> {
    let party = match role {
        CompanyRole::Recipient => Some(&data.issuer),
        CompanyRole::Issuer => data.recipient.as_ref(),
    }?;
    Some(CounterpartFacts {
        document: party.document.as_str().to_string(),
        name: Some(suggest(&party.name, kind_of(&party.document))).filter(|name| !name.is_empty()),
        types: types_for(&party.document, role),
        state_registration: piece(&party.state_registration, |_| true),
        address: address(party),
        phone: party
            .phone
            .as_deref()
            .and_then(|phone| Phone::new(phone).ok())
            .map(|phone| phone.as_str().to_string()),
    })
}

pub fn counterpart_from(
    document: &Document,
    name: Option<&str>,
    role: CompanyRole,
) -> CounterpartFacts {
    CounterpartFacts {
        document: document.as_str().to_string(),
        name: name
            .map(|name| suggest(name, kind_of(document)))
            .filter(|name| !name.is_empty()),
        types: types_for(document, role),
        state_registration: None,
        address: None,
        phone: None,
    }
}

fn party_facts(party: &Party) -> PartyFacts {
    PartyFacts {
        name: Some(party.name.clone()),
        document: party.document.as_str().to_string(),
    }
}

pub fn fill(row: &mut ImportRow, read: &ReadNote) {
    let data = &read.data;
    row.access_key = Some(data.access_key.clone());
    row.analysis.note = Some(NoteFacts {
        access_key: data.access_key.as_str().to_string(),
        number: data.number.clone(),
        series: data.series.clone(),
        issued_on: data.issued_on,
        total: data.total,
        issuer: party_facts(&data.issuer),
        recipient: data.recipient.as_ref().map(party_facts),
        company_role: role_text(read.role).to_string(),
    });
    row.analysis.signature = Some(read.verdict.code().to_string());
    row.analysis.signature_problem = read
        .verdict
        .problem()
        .map(|problem| problem.code().to_string());
    row.analysis.content_digest = data
        .content_digest
        .as_ref()
        .map(|digest| digest.as_str().to_string());
    row.analysis.protocol = data
        .protocol
        .as_ref()
        .filter(|protocol| protocol.is_shown())
        .map(|protocol| ProtocolFacts {
            status: protocol.status,
            number: protocol.number.clone(),
        });
    row.analysis.duplicatas = Some(match &data.duplicatas {
        Duplicatas::Read(list) => DuplicatasFacts {
            state: "read".to_string(),
            count: list.len(),
            total: list.iter().map(|duplicata| duplicata.amount).sum(),
        },
        other => DuplicatasFacts {
            state: duplicatas_state(other).to_string(),
            count: 0,
            total: 0,
        },
    });
    row.analysis.counterpart = counterpart(data, read.role);
}

pub fn target(notes: &[KeyedNote]) -> Option<&KeyedNote> {
    notes.iter().find(|note| !note.is_removed()).or_else(|| {
        notes
            .iter()
            .filter(|note| note.is_removed())
            .max_by_key(|note| (note.deleted_at, note.invoice_id))
    })
}

pub fn existing_of(note: &KeyedNote) -> Existing {
    Existing {
        invoice_id: note.invoice_id,
        removed: note.is_removed(),
        issued_by_system: note.direction == InvoiceDirection::Issued,
    }
}

pub enum Comparison {
    NoXml,
    Same,
    SameContent,
    Different,
}

pub fn compare(
    new_sha: Option<&str>,
    new_digest: Option<&str>,
    old_sha: Option<&str>,
    old_digest: Option<&str>,
) -> Comparison {
    let Some(old_sha) = old_sha else {
        return Comparison::NoXml;
    };
    if new_sha == Some(old_sha) {
        return Comparison::Same;
    }
    let parse = |text: Option<&str>| text.and_then(ContentDigest::parse);
    if nfe::same_content(parse(new_digest).as_ref(), parse(old_digest).as_ref()) {
        Comparison::SameContent
    } else {
        Comparison::Different
    }
}

pub fn classify_xml(
    row: &mut ImportRow,
    note: Option<&KeyedNote>,
    old_digest: Option<&str>,
    attached: &[AttachedDocument],
) {
    let verified = row.analysis.signature.as_deref().is_some_and(is_verified);
    let new_digest = row.analysis.content_digest.clone();
    let new_sha = row.sha256.clone();
    let Some(note) = note else {
        let parse = |text: Option<&str>| text.and_then(ContentDigest::parse);
        let conflict = attached.iter().any(|document| {
            document.xml_sha256.as_deref() != new_sha.as_deref()
                && document.signed_digest.is_some()
                && new_digest.is_some()
                && !nfe::same_content(
                    parse(document.signed_digest.as_deref()).as_ref(),
                    parse(new_digest.as_deref()).as_ref(),
                )
        });
        row.analysed(if conflict {
            ResultCode::ConflictingContent
        } else if verified {
            ResultCode::New
        } else {
            ResultCode::SignatureNotVerified
        });
        return;
    };
    let existing = existing_of(note);
    row.analysis.existing = Some(existing);
    if existing.issued_by_system {
        row.analysed(ResultCode::AlreadyImported);
        return;
    }
    let comparison = compare(
        new_sha.as_deref(),
        new_digest.as_deref(),
        note.xml_sha256.as_deref(),
        old_digest,
    );
    if matches!(comparison, Comparison::Different) {
        row.analysed(ResultCode::ConflictingContent);
        return;
    }
    if existing.removed {
        row.analysed(ResultCode::Removed);
        return;
    }
    let weaker = !note.signature.as_deref().is_some_and(is_verified);
    let code = match comparison {
        Comparison::NoXml => ResultCode::UpgradeAvailable,
        Comparison::Same if weaker && verified => ResultCode::UpgradeAvailable,
        Comparison::Same => ResultCode::AlreadyImported,
        Comparison::SameContent if note.has_superseded => {
            row.analysis.second_upgrade = true;
            ResultCode::AlreadyImported
        }
        Comparison::SameContent => ResultCode::UpgradeAvailable,
        Comparison::Different => ResultCode::ConflictingContent,
    };
    row.analysed(code);
}

pub async fn analyse_xml(
    deps: &super::ImportDeps,
    company_id: uuid::Uuid,
    company_documents: &[Document],
    row: &mut ImportRow,
    bytes: Vec<u8>,
) -> Result<Option<ReadNote>, shared_kernel::UseCaseError> {
    let read = super::read_note(deps.reader.clone(), bytes).await?;
    let note = match check_file(read, company_documents) {
        Err(code) => {
            row.analysed(code);
            return Ok(None);
        }
        Ok(note) => note,
    };
    fill(row, &note);
    let key = note.data.access_key.clone();
    let notes = deps
        .imports
        .notes_by_keys(company_id, std::slice::from_ref(&key))
        .await?;
    let found = target(&notes);
    let old_digest = match found {
        Some(found) => super::stored_digest(deps, company_id, found).await?,
        None => None,
    };
    let attached = match found {
        Some(_) => Vec::new(),
        None => {
            deps.documents
                .by_access_key(company_id, std::slice::from_ref(&key))
                .await?
        }
    };
    classify_xml(row, found, old_digest.as_deref(), &attached);
    Ok(Some(note))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(byte: u8) -> String {
        match byte {
            1 => "sha1:AQEBAQEBAQEBAQEBAQEBAQEBAQE=".to_string(),
            _ => "sha1:AgICAgICAgICAgICAgICAgICAgI=".to_string(),
        }
    }

    #[test]
    fn the_signed_content_decides_between_upgrade_and_conflict() {
        let same = digest(1);
        let other = digest(2);
        assert!(matches!(
            compare(Some("a"), Some(&same), None, None),
            Comparison::NoXml
        ));
        assert!(matches!(
            compare(Some("a"), None, Some("a"), None),
            Comparison::Same
        ));
        assert!(matches!(
            compare(Some("a"), Some(&same), Some("b"), Some(&same)),
            Comparison::SameContent
        ));
        assert!(matches!(
            compare(Some("a"), Some(&same), Some("b"), Some(&other)),
            Comparison::Different
        ));
        assert!(matches!(
            compare(Some("a"), None, Some("b"), None),
            Comparison::Different
        ));
    }

    #[test]
    fn the_draft_types_follow_the_counterpart_and_the_company_role() {
        let cnpj = Document::new("11222333000181").unwrap();
        let cpf = Document::new("52998224725").unwrap();

        assert_eq!(types_for(&cnpj, CompanyRole::Recipient), ["supplier"]);
        assert_eq!(types_for(&cpf, CompanyRole::Recipient), ["producer"]);
        assert_eq!(types_for(&cpf, CompanyRole::Issuer), ["customer"]);
        assert_eq!(
            counterpart_from(&cpf, Some("JOAO DE SA"), CompanyRole::Recipient)
                .name
                .as_deref(),
            Some("João de Sa")
        );
    }
}
