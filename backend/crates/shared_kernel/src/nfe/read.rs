use chrono::{DateTime, FixedOffset, NaiveDate};
use roxmltree::{Document as Xml, Node};

use super::locate::{DSIG_NS, Located, SignatureSlot, is, locate};
use super::{
    AccessKey, Duplicata, Duplicatas, Environment, FutureDelivery, MAX_DUPLICATAS, MAX_ITEMS,
    MAX_XML_BYTES, NfeData, NfeKind, NoteDirection, NoteItem, NoteItems, Party, Protocol,
    RawAddress, depth,
};
use crate::error::DomainError;
use crate::value_objects::Document;

const UNREADABLE: &str =
    "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e.";
const TOO_LARGE: &str = "O XML passa de 1 MB. Escolha um arquivo menor.";
const MAX_DUPLICATA_NUMBER: usize = 60;
const MAX_NATURE: usize = 60;
const MAX_DESCRIPTION: usize = 120;
const MAX_UNIT: usize = 6;
/// The layout's 999 `NFref` and 99 keys of `gPagAntecipado`.
const MAX_NAMED_NOTES: usize = 999 + 99;
const UTF8_BOM: &str = "\u{feff}";

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "xml",
        message: message.to_string(),
    }
}

fn unreadable() -> DomainError {
    invalid(UNREADABLE)
}

fn children_named<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> + 'a {
    let namespace = node.tag_name().namespace();
    node.children().filter(move |child| {
        child.is_element()
            && child.tag_name().name() == name
            && child.tag_name().namespace() == namespace
    })
}

fn child<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> Result<Option<Node<'a, 'input>>, DomainError> {
    let mut found = children_named(node, name);
    let first = found.next();
    if found.next().is_some() {
        return Err(unreadable());
    }
    Ok(first)
}

fn required<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> Result<Node<'a, 'input>, DomainError> {
    child(node, name)?.ok_or_else(unreadable)
}

fn leaf<'a>(node: Node<'a, '_>) -> Result<Option<&'a str>, DomainError> {
    let mut children = node.children();
    let only = children.next();
    if children.next().is_some() || only.is_some_and(|only| !only.is_text()) {
        return Err(unreadable());
    }
    Ok(only
        .and_then(|only| only.text())
        .map(str::trim)
        .filter(|text| !text.is_empty()))
}

fn text<'a>(node: Node<'a, '_>, name: &'a str) -> Result<Option<&'a str>, DomainError> {
    Ok(match child(node, name)? {
        Some(found) => leaf(found)?,
        None => None,
    })
}

fn owned(node: Node<'_, '_>, name: &str) -> Result<Option<String>, DomainError> {
    Ok(text(node, name)?.map(str::to_string))
}

fn document_of(node: Node<'_, '_>) -> Result<Option<Document>, DomainError> {
    let cnpj = text(node, "CNPJ")?;
    let cpf = text(node, "CPF")?;
    cnpj.or(cpf).map(Document::new).transpose()
}

/// A decimal of at most `places` places, in units of its last one.
fn scaled(value: &str, places: usize) -> Option<i64> {
    let (units, fraction) = value.split_once('.').unwrap_or((value, ""));
    if units.is_empty()
        || fraction.len() > places
        || !units.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    format!("{units}{fraction:0<places$}").parse().ok()
}

pub fn cents(value: &str) -> Option<i64> {
    scaled(value, 2)
}

fn date(value: &str) -> Option<NaiveDate> {
    value.get(..10)?.parse().ok()
}

fn moment(value: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(value).ok()
}

fn address(node: Option<Node<'_, '_>>) -> Result<Option<RawAddress>, DomainError> {
    let Some(node) = node else {
        return Ok(None);
    };
    Ok(Some(RawAddress {
        street: owned(node, "xLgr")?,
        number: owned(node, "nro")?,
        complement: owned(node, "xCpl")?,
        district: owned(node, "xBairro")?,
        city: owned(node, "xMun")?,
        city_code: owned(node, "cMun")?,
        state: owned(node, "UF")?,
        zip: owned(node, "CEP")?,
    }))
}

fn party(node: Node<'_, '_>, document: Document, address_tag: &str) -> Result<Party, DomainError> {
    let place = child(node, address_tag)?;
    Ok(Party {
        document,
        name: owned(node, "xNome")?.unwrap_or_default(),
        trade_name: owned(node, "xFant")?,
        state_registration: owned(node, "IE")?,
        address: address(place)?,
        phone: match place {
            Some(place) => owned(place, "fone")?,
            None => None,
        },
    })
}

fn duplicata(index: usize, entry: Node<'_, '_>) -> Result<Option<Duplicata>, DomainError> {
    let number = owned(entry, "nDup")?;
    let due_on = text(entry, "dVenc")?.and_then(date);
    let amount = text(entry, "vDup")?
        .and_then(cents)
        .filter(|amount| *amount > 0);
    let position = u16::try_from(index + 1).ok();
    if number
        .as_ref()
        .is_some_and(|number| number.chars().count() > MAX_DUPLICATA_NUMBER)
    {
        return Ok(None);
    }
    Ok(match (position, due_on, amount) {
        (Some(position), Some(due_on), Some(amount)) => Some(Duplicata {
            position,
            number,
            due_on,
            amount,
        }),
        _ => None,
    })
}

fn duplicatas(info: Node<'_, '_>) -> Result<Duplicatas, DomainError> {
    let Some(cobr) = child(info, "cobr")? else {
        return Ok(Duplicatas::None);
    };
    let entries: Vec<_> = children_named(cobr, "dup").collect();
    if entries.is_empty() {
        return Ok(Duplicatas::None);
    }
    if entries.len() > MAX_DUPLICATAS {
        return Ok(Duplicatas::Unreadable);
    }
    let mut read = Vec::with_capacity(entries.len());
    let mut readable = true;
    for (index, entry) in entries.iter().enumerate() {
        match duplicata(index, *entry)? {
            Some(found) => read.push(found),
            None => readable = false,
        }
    }
    Ok(if readable {
        Duplicatas::Read(read)
    } else {
        Duplicatas::Unreadable
    })
}

fn item(entry: Node<'_, '_>) -> Option<NoteItem> {
    let product = child(entry, "prod").ok()??;
    let leaf = |name| text(product, name).ok().flatten();
    let short = |name, longest: usize| {
        leaf(name)
            .filter(|text| text.chars().count() <= longest)
            .map(str::to_string)
    };
    let ten_thousandths = |name| leaf(name).and_then(|value| scaled(value, 4));
    Some(NoteItem {
        description: short("xProd", MAX_DESCRIPTION)?,
        ncm: leaf("NCM")
            .filter(|ncm| ncm.len() == 8 && ncm.bytes().all(|byte| byte.is_ascii_digit()))
            .map(str::to_string),
        unit: short("uCom", MAX_UNIT)?,
        quantity: ten_thousandths("qCom")?,
        unit_price: leaf("vUnCom").and_then(|value| scaled(value, 10))?,
        kilograms: ten_thousandths("qTrib")
            .filter(|_| leaf("uTrib").is_some_and(|unit| unit.eq_ignore_ascii_case("KG"))),
    })
}

/// One item with something missing, repeated or odd makes them all unreadable, and never refuses
/// the note.
fn items(info: Node<'_, '_>) -> NoteItems {
    let entries: Vec<_> = children_named(info, "det").collect();
    if entries.is_empty() {
        return NoteItems::None;
    }
    if entries.len() > MAX_ITEMS {
        return NoteItems::Unreadable;
    }
    entries
        .into_iter()
        .map(item)
        .collect::<Option<Vec<_>>>()
        .map_or(NoteItems::Unreadable, NoteItems::Read)
}

/// `ide/finNFe`: 1 normal, 2 complementary, 3 adjustment, 4 return, 5 credit, 6 debit.
fn purpose<'a>(info: Node<'a, '_>) -> Option<&'a str> {
    text(child(info, "ide").ok()??, "finNFe").ok()?
}

/// One item is enough, because the duplicatas belong to the whole note. A code missing, repeated or
/// odd says nothing and never refuses the note. A complementary note charges something more than
/// the sale, so it is neither, whatever its codes.
fn future_delivery(info: Node<'_, '_>) -> Option<FutureDelivery> {
    if purpose(info) == Some("2") {
        return None;
    }
    let mut found = None;
    for item in children_named(info, "det") {
        let code = child(item, "prod")
            .ok()
            .flatten()
            .and_then(|product| text(product, "CFOP").ok().flatten());
        match code {
            Some("5922" | "6922") => return Some(FutureDelivery::Invoice),
            Some("5116" | "5117" | "6116" | "6117") => found = Some(FutureDelivery::Trip),
            _ => {}
        }
    }
    found
}

fn named(info: Node<'_, '_>) -> Vec<AccessKey> {
    let ide = child(info, "ide").ok().flatten();
    let Some(ide) = ide.filter(|_| purpose(info) == Some("1")) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for key in children_named(ide, "NFref")
        .chain(children_named(ide, "gPagAntecipado"))
        .flat_map(|group| children_named(group, "refNFe"))
        .take(MAX_NAMED_NOTES)
        .filter_map(|entry| AccessKey::parse_strict(leaf(entry).ok().flatten()?).ok())
    {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn claimed_digest<'a>(signature: SignatureSlot<'a, '_>) -> Option<&'a str> {
    let SignatureSlot::One(signature) = signature else {
        return None;
    };
    let reference = child(child(signature, "SignedInfo").ok()??, "Reference").ok()??;
    if !is(reference, DSIG_NS, "Reference") {
        return None;
    }
    text(reference, "DigestValue").ok()?
}

fn protocol(located: &Located<'_, '_>, key: &AccessKey) -> Result<Option<Protocol>, DomainError> {
    let Some(envelope) = located.protocol else {
        return Ok(None);
    };
    let Some(info) = child(envelope, "infProt")? else {
        return Ok(None);
    };
    let status = text(info, "cStat")?.and_then(|status| status.parse().ok());
    let digest = claimed_digest(located.signature);
    let digest_value = text(info, "digVal")?;
    let key_value = text(info, "chNFe")?;
    let number = owned(info, "nProt")?;
    let received_at = text(info, "dhRecbto")?.and_then(moment);
    Ok(status.map(|status| Protocol {
        status,
        number,
        received_at,
        digest_matches: digest.is_some() && digest_value == digest,
        key_matches: key_value
            .and_then(|value| AccessKey::parse_strict(value).ok())
            .as_ref()
            == Some(key),
    }))
}

fn extract(located: &Located<'_, '_>) -> Result<NfeData, DomainError> {
    let info = located.info;
    let (prefix, number_tag) = match located.kind {
        NfeKind::Nfe => ("NFe", "nNF"),
        NfeKind::Cte => ("CTe", "nCT"),
    };
    let access_key = info
        .attribute("Id")
        .and_then(|id| id.strip_prefix(prefix))
        .ok_or_else(unreadable)
        .and_then(AccessKey::parse_strict)?;
    let ide = required(info, "ide")?;
    let emit = required(info, "emit")?;
    let model = text(ide, "mod")?
        .and_then(|model| model.parse::<u8>().ok())
        .ok_or_else(unreadable)?;
    let environment = match text(ide, "tpAmb")? {
        Some("1") => Environment::Production,
        Some("2") => Environment::Homologation,
        _ => return Err(unreadable()),
    };
    let direction = match (located.kind, text(ide, "tpNF")?) {
        (NfeKind::Nfe, Some("0")) => NoteDirection::Inbound,
        (NfeKind::Nfe, Some("1")) | (NfeKind::Cte, _) => NoteDirection::Outbound,
        _ => return Err(unreadable()),
    };
    let number = text(ide, number_tag)?.ok_or_else(unreadable)?;
    let total = match located.kind {
        NfeKind::Nfe => text(required(required(info, "total")?, "ICMSTot")?, "vNF")?,
        NfeKind::Cte => text(required(info, "vPrest")?, "vTPrest")?,
    }
    .and_then(cents)
    .ok_or_else(unreadable)?;
    let issuer_document = document_of(emit)?.ok_or_else(unreadable)?;
    if text(emit, "xNome")?.is_none() {
        return Err(unreadable());
    }
    let recipient = match child(info, "dest")? {
        Some(dest) => match document_of(dest)? {
            Some(document) => Some(party(dest, document, "enderDest")?),
            None => None,
        },
        None => None,
    };
    let date_time = text(ide, "dhEmi")?;
    let emitted = match date_time {
        Some(value) => Some(value),
        None => text(ide, "dEmi")?,
    };

    Ok(NfeData {
        kind: located.kind,
        model,
        environment,
        direction,
        number: number.to_string(),
        series: owned(ide, "serie")?,
        issued_on: emitted.and_then(date).ok_or_else(unreadable)?,
        issued_at: date_time.and_then(moment),
        issuer: party(emit, issuer_document, "enderEmit")?,
        recipient,
        total,
        duplicatas: match located.kind {
            NfeKind::Nfe => duplicatas(info)?,
            NfeKind::Cte => Duplicatas::None,
        },
        nature: text(ide, "natOp")
            .ok()
            .flatten()
            .filter(|nature| nature.chars().count() <= MAX_NATURE)
            .map(str::to_string),
        items: items(info),
        future_delivery: match located.kind {
            NfeKind::Nfe => future_delivery(info),
            NfeKind::Cte => None,
        },
        protocol: match located.kind {
            NfeKind::Nfe => protocol(located, &access_key)?,
            NfeKind::Cte => None,
        },
        content_digest: None,
        access_key,
    })
}

fn declared_encoding(content: &str) -> Option<&str> {
    let declaration = content.strip_prefix(UTF8_BOM).unwrap_or(content);
    let declaration = &declaration[..declaration.find("?>")?];
    if !declaration.starts_with("<?xml") {
        return None;
    }
    let rest = declaration[declaration.find("encoding")? + "encoding".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest
        .chars()
        .next()
        .filter(|quote| matches!(quote, '"' | '\''))?;
    let value = &rest[1..];
    Some(&value[..value.find(quote)?])
}

pub(crate) fn with_located<R>(
    bytes: &[u8],
    then: impl for<'a, 'input> FnOnce(&Located<'a, 'input>, NfeData) -> R,
) -> Result<R, DomainError> {
    if bytes.len() > MAX_XML_BYTES {
        return Err(invalid(TOO_LARGE));
    }
    if bytes.contains(&0) || !depth::within_limits(bytes) {
        return Err(unreadable());
    }
    let content = std::str::from_utf8(bytes).map_err(|_| unreadable())?;
    if declared_encoding(content).is_some_and(|encoding| !encoding.eq_ignore_ascii_case("utf-8")) {
        return Err(unreadable());
    }
    let xml = Xml::parse(content).map_err(|_| unreadable())?;
    let located = locate(&xml).ok_or_else(unreadable)?;
    let data = extract(&located)?;
    Ok(then(&located, data))
}

pub fn read(bytes: &[u8]) -> Result<NfeData, DomainError> {
    with_located(bytes, |_, data| data)
}

/// The keys of the notes a normal NF-e (`finNFe` 1) names: `NFref`, then the payments made before
/// the delivery (`gPagAntecipado`, NT 2025.002), in the file's order and each once. An odd key is
/// left out. A note of another purpose, or a file that can't be read, names none.
pub fn named_notes(bytes: &[u8]) -> Vec<AccessKey> {
    with_located(bytes, |located, _| named(located.info)).unwrap_or_default()
}
