use chrono::{DateTime, FixedOffset, NaiveDate};
use roxmltree::{Document as Xml, Node};

use super::locate::{DSIG_NS, Located, SignatureSlot, is, locate};
use super::{
    AccessKey, Duplicata, Duplicatas, Environment, MAX_DUPLICATAS, MAX_XML_BYTES, NfeData, NfeKind,
    NoteDirection, Party, Protocol, RawAddress, depth,
};
use crate::error::DomainError;
use crate::value_objects::Document;

const UNREADABLE: &str =
    "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e.";
const TOO_LARGE: &str = "O XML passa de 1 MB. Escolha um arquivo menor.";
const MAX_DUPLICATA_NUMBER: usize = 60;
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

fn child<'a, 'input: 'a>(node: Node<'a, 'input>, name: &'a str) -> Option<Node<'a, 'input>> {
    let mut found = children_named(node, name);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn own_text<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.text().map(str::trim).filter(|text| !text.is_empty())
}

fn text<'a>(node: Node<'a, '_>, name: &'a str) -> Option<&'a str> {
    child(node, name).and_then(own_text)
}

fn owned(node: Node<'_, '_>, name: &str) -> Option<String> {
    text(node, name).map(str::to_string)
}

fn document_of(node: Node<'_, '_>) -> Option<Result<Document, DomainError>> {
    text(node, "CNPJ")
        .or_else(|| text(node, "CPF"))
        .map(Document::new)
}

pub fn cents(value: &str) -> Option<i64> {
    let (units, fraction) = match value.split_once('.') {
        Some((units, fraction)) => (units, fraction),
        None => (value, ""),
    };
    if units.is_empty()
        || fraction.len() > 2
        || !units.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let fraction = format!("{fraction:0<2}");
    units
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(fraction.parse::<i64>().ok()?)
}

fn date(value: &str) -> Option<NaiveDate> {
    value.get(..10)?.parse().ok()
}

fn moment(value: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(value).ok()
}

fn address(node: Option<Node<'_, '_>>) -> Option<RawAddress> {
    let node = node?;
    Some(RawAddress {
        street: owned(node, "xLgr"),
        number: owned(node, "nro"),
        complement: owned(node, "xCpl"),
        district: owned(node, "xBairro"),
        city: owned(node, "xMun"),
        city_code: owned(node, "cMun"),
        state: owned(node, "UF"),
        zip: owned(node, "CEP"),
    })
}

fn party(node: Node<'_, '_>, document: Document, address_tag: &str) -> Party {
    let place = child(node, address_tag);
    Party {
        document,
        name: owned(node, "xNome").unwrap_or_default(),
        trade_name: owned(node, "xFant"),
        state_registration: owned(node, "IE"),
        address: address(place),
        phone: place.and_then(|place| owned(place, "fone")),
    }
}

fn duplicatas(info: Node<'_, '_>) -> Duplicatas {
    let Some(cobr) = child(info, "cobr") else {
        return Duplicatas::None;
    };
    let entries: Vec<_> = children_named(cobr, "dup").collect();
    if entries.is_empty() {
        return Duplicatas::None;
    }
    if entries.len() > MAX_DUPLICATAS {
        return Duplicatas::Unreadable;
    }
    let read: Option<Vec<Duplicata>> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let number = owned(*entry, "nDup");
            if number
                .as_ref()
                .is_some_and(|number| number.chars().count() > MAX_DUPLICATA_NUMBER)
            {
                return None;
            }
            Some(Duplicata {
                position: u16::try_from(index + 1).ok()?,
                number,
                due_on: text(*entry, "dVenc").and_then(date)?,
                amount: text(*entry, "vDup")
                    .and_then(cents)
                    .filter(|amount| *amount > 0)?,
            })
        })
        .collect();
    read.map_or(Duplicatas::Unreadable, Duplicatas::Read)
}

fn signed_digest<'a>(signature: SignatureSlot<'a, '_>) -> Option<&'a str> {
    let SignatureSlot::One(signature) = signature else {
        return None;
    };
    let reference = child(child(signature, "SignedInfo")?, "Reference")?;
    is(reference, DSIG_NS, "Reference")
        .then(|| text(reference, "DigestValue"))
        .flatten()
}

fn protocol(located: &Located<'_, '_>, key: &AccessKey) -> Option<Protocol> {
    let info = child(located.protocol?, "infProt")?;
    let digest = signed_digest(located.signature);
    Some(Protocol {
        status: text(info, "cStat")?.parse().ok()?,
        number: owned(info, "nProt"),
        received_at: text(info, "dhRecbto").and_then(moment),
        digest_matches: digest.is_some() && text(info, "digVal") == digest,
        key_matches: text(info, "chNFe") == Some(key.as_str()),
    })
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
        .and_then(AccessKey::new)?;
    let ide = child(info, "ide").ok_or_else(unreadable)?;
    let emit = child(info, "emit").ok_or_else(unreadable)?;
    let model = text(ide, "mod")
        .and_then(|model| model.parse::<u8>().ok())
        .ok_or_else(unreadable)?;
    let environment = match text(ide, "tpAmb") {
        Some("1") => Environment::Production,
        Some("2") => Environment::Homologation,
        _ => return Err(unreadable()),
    };
    let direction = match (located.kind, text(ide, "tpNF")) {
        (NfeKind::Nfe, Some("0")) => NoteDirection::Inbound,
        (NfeKind::Nfe, Some("1")) | (NfeKind::Cte, _) => NoteDirection::Outbound,
        _ => return Err(unreadable()),
    };
    let number = text(ide, number_tag).ok_or_else(unreadable)?;
    let total = match located.kind {
        NfeKind::Nfe => child(info, "total")
            .and_then(|total| child(total, "ICMSTot"))
            .and_then(|totals| text(totals, "vNF")),
        NfeKind::Cte => child(info, "vPrest").and_then(|prest| text(prest, "vTPrest")),
    }
    .and_then(cents)
    .ok_or_else(unreadable)?;
    let issuer_document = document_of(emit).ok_or_else(unreadable)??;
    if text(emit, "xNome").is_none() {
        return Err(unreadable());
    }
    let recipient = match child(info, "dest") {
        Some(dest) => document_of(dest)
            .transpose()?
            .map(|document| party(dest, document, "enderDest")),
        None => None,
    };
    let emitted = text(ide, "dhEmi").or_else(|| text(ide, "dEmi"));

    Ok(NfeData {
        kind: located.kind,
        model,
        environment,
        direction,
        number: number.to_string(),
        series: owned(ide, "serie"),
        issued_on: emitted.and_then(date).ok_or_else(unreadable)?,
        issued_at: text(ide, "dhEmi").and_then(moment),
        issuer: party(emit, issuer_document, "enderEmit"),
        recipient,
        total,
        duplicatas: match located.kind {
            NfeKind::Nfe => duplicatas(info),
            NfeKind::Cte => Duplicatas::None,
        },
        protocol: match located.kind {
            NfeKind::Nfe => protocol(located, &access_key),
            NfeKind::Cte => None,
        },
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
