//! XMLDSig verification of the note the reader located (ADR 0018 Decision 2, Amendment 1 H1, H2,
//! M7 and L1).
//!
//! The verifier never searches the document for what it verifies: it starts from the `Located`
//! nodes the reader used, resolves the `Reference` to that same `infNFe` node by identity, and
//! takes every certificate other than the leaf from the `TrustAnchors` bundle.
//!
//! Steps, in order; the first failure is the verdict:
//! 1. no signature → `Absent`; a misplaced or repeated one (the locator) → `Malformed`;
//! 2. the key's AAMM differs from the month of `dhEmi`, or the signature is not the fixed NF-e
//!    shape, or a base64 value is bad or too long → `Malformed`;
//! 3. any algorithm or transform other than the listed NF-e ones → `UnsupportedAlgorithm`
//!    (nothing has been canonicalized or hashed at this point);
//! 4. the `Reference` URI is not `#` + the located node's `Id`, or that `Id` is not unique in the
//!    document → `ReferenceMismatch`;
//! 5. the canonical `infNFe` hashes to another value → `DigestMismatch`;
//! 6. the leaf key is not RSA ≥ 2048 bits, the `SignatureValue` length is not the modulus length,
//!    or PKCS#1 v1.5 over the canonical `SignedInfo` fails → `BadSignature`;
//! 7. the ICP-Brasil `otherName` is not exactly one e-CNPJ or e-CPF matching the `emit`
//!    document, or the access key does not name that same `emit` document → `SignerNotIssuer`;
//! 8. `dhEmi` is outside the leaf's validity → `CertificateNotValidAtIssue`;
//! 9. the leaf is a CA, may not sign, is an SSL/equipment certificate (EKU `serverAuth`, an EKU
//!    without `clientAuth`/`emailProtection`, or a `dNSName`/`iPAddress` SAN), carries an unknown
//!    critical extension, or no path reaches a
//!    bundled root through bundled intermediates → `UntrustedChain`. With empty anchors (tests
//!    only) the path is not built and the verdict is `Valid { chain: ChainTrust::Unchecked }`.
//!
//!    Only when that fails, and the anchors pin a legacy root (ADR 0018 Erratum 3) and `dhEmi` is
//!    before its cutoff, a second path may also use sha1WithRSA, ending only at that root; the
//!    verdict is then `valid_legacy_chain`. Keys stay RSA from 2048 to 4096 bits and every M7
//!    check still holds.
//!
//! There is no revocation check (no CRL, no OCSP): see ADR 0018 Risk 2.

use std::ops::RangeInclusive;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::{DateTime, Datelike, FixedOffset};
use roxmltree::Node;
use rsa::PublicKey;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use sha1::Digest as _;
use x509_cert::Certificate;
use x509_cert::der::asn1::ObjectIdentifier;
use x509_cert::der::{Decode, Encode, Tag, Tagged};
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{BasicConstraints, ExtendedKeyUsage, KeyUsage, SubjectAltName};

use super::anchors::{Anchor, TrustAnchors};
use super::c14n::canonicalize;
use super::locate::{DSIG_NS, Located, SignatureSlot};
use super::{ChainTrust, ContentDigest, NfeData, SignatureProblem, SignatureVerdict};
use crate::value_objects::{Document, DocumentKind};

pub(crate) const C14N: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315";
pub(crate) const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
pub(crate) const RSA_SHA1: &str = "http://www.w3.org/2000/09/xmldsig#rsa-sha1";
pub(crate) const SHA1: &str = "http://www.w3.org/2000/09/xmldsig#sha1";
pub(crate) const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
pub(crate) const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";

/// Largest base64 text accepted for `DigestValue`, `SignatureValue` and `X509Certificate`.
pub(crate) const MAX_BASE64: usize = 16 * 1024;
const MODULUS_BITS: RangeInclusive<u32> = 2048..=4096;
/// CA certificates allowed between the leaf and the root, the root included.
const MAX_PATH: usize = 6;
/// Bound on certificate signature checks while building one path.
const MAX_PATH_ATTEMPTS: usize = 64;

const E_CNPJ: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.76.1.3.3");
const E_CPF: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.76.1.3.1");
const RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const SHA256_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
const SHA512_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.13");
const SHA1_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.5");

const BASIC_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.19");
const KEY_USAGE: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.15");
const SUBJECT_ALT_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.17");
const EXTENDED_KEY_USAGE: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.37");
const SERVER_AUTH: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.1");
const CLIENT_AUTH: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.2");
const EMAIL_PROTECTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.4");
/// Extensions this verifier understands; any other one marked critical refuses the certificate.
const KNOWN_EXTENSIONS: &[ObjectIdentifier] = &[
    BASIC_CONSTRAINTS,
    KEY_USAGE,
    SUBJECT_ALT_NAME,
    ObjectIdentifier::new_unwrap("2.5.29.14"), // subjectKeyIdentifier
    ObjectIdentifier::new_unwrap("2.5.29.35"), // authorityKeyIdentifier
    ObjectIdentifier::new_unwrap("2.5.29.31"), // cRLDistributionPoints
    ObjectIdentifier::new_unwrap("2.5.29.32"), // certificatePolicies
    EXTENDED_KEY_USAGE,
    ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.1.1"), // authorityInfoAccess
];

// DER DigestInfo prefixes for PKCS#1 v1.5 (RFC 8017, section 9.2, note 1).
const SHA1_PREFIX: &[u8] = &[
    0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14,
];
const SHA256_PREFIX: &[u8] = &[
    0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05,
    0x00, 0x04, 0x20,
];
const SHA512_PREFIX: &[u8] = &[
    0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03, 0x05,
    0x00, 0x04, 0x40,
];

type Step<T> = Result<T, SignatureProblem>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hash {
    Sha1,
    Sha256,
    Sha512,
}

impl Hash {
    pub(crate) fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Self::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Self::Sha256 => sha2_v0_10::Sha256::digest(data).to_vec(),
            Self::Sha512 => sha2_v0_10::Sha512::digest(data).to_vec(),
        }
    }

    pub(crate) fn scheme(self) -> Pkcs1v15Sign {
        let (hash_len, prefix) = match self {
            Self::Sha1 => (20, SHA1_PREFIX),
            Self::Sha256 => (32, SHA256_PREFIX),
            Self::Sha512 => (64, SHA512_PREFIX),
        };
        Pkcs1v15Sign {
            hash_len: Some(hash_len),
            prefix: prefix.into(),
        }
    }
}

/// The parts of the signature the later steps use, once the shape is known to be the NF-e one.
struct Parts<'a, 'input> {
    signed_info: Node<'a, 'input>,
    canonicalization: Node<'a, 'input>,
    signature_method: Node<'a, 'input>,
    reference: Node<'a, 'input>,
    transforms: Vec<Node<'a, 'input>>,
    digest_method: Node<'a, 'input>,
    digest_value: Vec<u8>,
    signature_value: Vec<u8>,
    certificate: Vec<u8>,
}

fn dsig_children<'a, 'input>(node: Node<'a, 'input>) -> Step<Vec<Node<'a, 'input>>> {
    let mut elements = Vec::new();
    for child in node.children() {
        if child.is_element() {
            if child.tag_name().namespace() != Some(DSIG_NS) {
                return Err(SignatureProblem::Malformed);
            }
            elements.push(child);
        } else if child.is_pi()
            || (child.is_text() && !child.text().unwrap_or_default().trim().is_empty())
        {
            return Err(SignatureProblem::Malformed);
        }
    }
    Ok(elements)
}

/// The element children of `node`, which must be exactly `names` in that order.
fn exactly<'a, 'input>(node: Node<'a, 'input>, names: &[&str]) -> Step<Vec<Node<'a, 'input>>> {
    let children = dsig_children(node)?;
    let matches = children.len() == names.len()
        && children
            .iter()
            .zip(names)
            .all(|(child, name)| child.tag_name().name() == *name);
    if matches {
        Ok(children)
    } else {
        Err(SignatureProblem::Malformed)
    }
}

fn base64_value(node: Node<'_, '_>) -> Step<Vec<u8>> {
    let mut text = String::new();
    for child in node.children() {
        match child.node_type() {
            roxmltree::NodeType::Text => text.push_str(child.text().unwrap_or_default()),
            roxmltree::NodeType::Comment => {}
            _ => return Err(SignatureProblem::Malformed),
        }
    }
    if text.len() > MAX_BASE64 {
        return Err(SignatureProblem::Malformed);
    }
    let compact: String = text
        .chars()
        .filter(|character| !matches!(character, ' ' | '\t' | '\r' | '\n'))
        .collect();
    if compact.is_empty() {
        return Err(SignatureProblem::Malformed);
    }
    BASE64
        .decode(compact.as_bytes())
        .map_err(|_| SignatureProblem::Malformed)
}

fn shape<'a, 'input>(signature: Node<'a, 'input>) -> Step<Parts<'a, 'input>> {
    let [signed_info, signature_value, key_info] = <[_; 3]>::try_from(exactly(
        signature,
        &["SignedInfo", "SignatureValue", "KeyInfo"],
    )?)
    .map_err(|_| SignatureProblem::Malformed)?;
    let [canonicalization, signature_method, reference] = <[_; 3]>::try_from(exactly(
        signed_info,
        &["CanonicalizationMethod", "SignatureMethod", "Reference"],
    )?)
    .map_err(|_| SignatureProblem::Malformed)?;
    let reference_children = dsig_children(reference)?;
    let (transforms, digest_method, digest_value) = match reference_children.as_slice() {
        [transforms, method, value]
            if transforms.tag_name().name() == "Transforms"
                && method.tag_name().name() == "DigestMethod"
                && value.tag_name().name() == "DigestValue" =>
        {
            (Some(*transforms), *method, *value)
        }
        [method, value]
            if method.tag_name().name() == "DigestMethod"
                && value.tag_name().name() == "DigestValue" =>
        {
            (None, *method, *value)
        }
        _ => return Err(SignatureProblem::Malformed),
    };
    let transforms = match transforms {
        Some(transforms) => {
            let list = dsig_children(transforms)?;
            if list
                .iter()
                .any(|transform| transform.tag_name().name() != "Transform")
            {
                return Err(SignatureProblem::Malformed);
            }
            list
        }
        None => Vec::new(),
    };
    let [x509_data] = <[_; 1]>::try_from(exactly(key_info, &["X509Data"])?)
        .map_err(|_| SignatureProblem::Malformed)?;
    let [certificate] = <[_; 1]>::try_from(exactly(x509_data, &["X509Certificate"])?)
        .map_err(|_| SignatureProblem::Malformed)?;
    Ok(Parts {
        signed_info,
        canonicalization,
        signature_method,
        reference,
        transforms,
        digest_method,
        digest_value: base64_value(digest_value)?,
        signature_value: base64_value(signature_value)?,
        certificate: base64_value(certificate)?,
    })
}

/// The `Algorithm` of a method or transform element, which must carry no parameters.
fn algorithm<'a>(node: Node<'a, '_>) -> Step<&'a str> {
    if node.children().any(|child| child.is_element()) {
        return Err(SignatureProblem::UnsupportedAlgorithm);
    }
    node.attribute("Algorithm")
        .ok_or(SignatureProblem::UnsupportedAlgorithm)
}

/// Returns (signature hash, digest hash) for the only accepted pairs.
fn algorithms(parts: &Parts<'_, '_>) -> Step<(Hash, Hash)> {
    if algorithm(parts.canonicalization)? != C14N {
        return Err(SignatureProblem::UnsupportedAlgorithm);
    }
    let transforms: Vec<&str> = parts
        .transforms
        .iter()
        .map(|transform| algorithm(*transform))
        .collect::<Step<_>>()?;
    if transforms != [ENVELOPED, C14N] {
        return Err(SignatureProblem::UnsupportedAlgorithm);
    }
    match (
        algorithm(parts.signature_method)?,
        algorithm(parts.digest_method)?,
    ) {
        (RSA_SHA1, SHA1) => Ok((Hash::Sha1, Hash::Sha1)),
        (RSA_SHA256, SHA256) => Ok((Hash::Sha256, Hash::Sha256)),
        _ => Err(SignatureProblem::UnsupportedAlgorithm),
    }
}

fn reference(parts: &Parts<'_, '_>, located: &Located<'_, '_>) -> Step<()> {
    let info = located.info;
    let id = info
        .attribute("Id")
        .ok_or(SignatureProblem::ReferenceMismatch)?;
    let uri = parts
        .reference
        .attribute("URI")
        .ok_or(SignatureProblem::ReferenceMismatch)?;
    if uri.strip_prefix('#') != Some(id) {
        return Err(SignatureProblem::ReferenceMismatch);
    }
    let mut owners = info.document().descendants().flat_map(|node| {
        node.attributes()
            .filter(|attribute| {
                matches!(attribute.name(), "Id" | "ID" | "id") && attribute.value() == id
            })
            .map(move |_| node)
    });
    match (owners.next(), owners.next()) {
        (Some(owner), None) if owner == info => Ok(()),
        _ => Err(SignatureProblem::ReferenceMismatch),
    }
}

fn canonical(apex: Node<'_, '_>, excluded: Option<Node<'_, '_>>) -> Step<Vec<u8>> {
    #[cfg(test)]
    tests::CANONICALIZATIONS.with(|runs| runs.set(runs.get() + 1));
    canonicalize(apex, excluded)
        .map(String::into_bytes)
        .map_err(|_| SignatureProblem::Malformed)
}

fn rsa_key(certificate: &Certificate) -> Option<PublicKey> {
    let spki = &certificate.tbs_certificate.subject_public_key_info;
    if spki.algorithm.oid != RSA_ENCRYPTION {
        return None;
    }
    let key = PublicKey::from_public_key_der(&spki.to_der().ok()?).ok()?;
    MODULUS_BITS.contains(&key.n().bit_width()).then_some(key)
}

/// Parses a certificate and refuses any encoding that does not round-trip as DER, so that the
/// signed `TBSCertificate` bytes are exactly the ones re-encoded here.
pub(crate) fn parse_certificate(der: &[u8]) -> Option<Certificate> {
    let certificate = Certificate::from_der(der).ok()?;
    (certificate.to_der().ok()? == der).then_some(certificate)
}

fn moment(time: x509_cert::time::Time) -> i64 {
    i64::try_from(time.to_unix_duration().as_secs()).unwrap_or(i64::MAX)
}

fn valid_at(certificate: &Certificate, at: &DateTime<FixedOffset>) -> bool {
    let validity = &certificate.tbs_certificate.validity;
    let at = at.timestamp();
    moment(validity.not_before) <= at && at <= moment(validity.not_after)
}

struct Extensions {
    basic_constraints: Option<BasicConstraints>,
    key_usage: Option<KeyUsage>,
    subject_alt_name: Option<SubjectAltName>,
    extended_key_usage: Option<ExtendedKeyUsage>,
}

/// The extensions this verifier reads. `None` when one is repeated, does not parse, or an
/// unknown one is critical.
fn extensions(certificate: &Certificate) -> Option<Extensions> {
    let mut found = Extensions {
        basic_constraints: None,
        key_usage: None,
        subject_alt_name: None,
        extended_key_usage: None,
    };
    let list = certificate
        .tbs_certificate
        .extensions
        .as_deref()
        .unwrap_or_default();
    for (index, extension) in list.iter().enumerate() {
        if list[..index]
            .iter()
            .any(|earlier| earlier.extn_id == extension.extn_id)
        {
            return None;
        }
        let value = extension.extn_value.as_bytes();
        match extension.extn_id {
            BASIC_CONSTRAINTS => {
                found.basic_constraints = Some(BasicConstraints::from_der(value).ok()?)
            }
            KEY_USAGE => found.key_usage = Some(KeyUsage::from_der(value).ok()?),
            SUBJECT_ALT_NAME => {
                found.subject_alt_name = Some(SubjectAltName::from_der(value).ok()?)
            }
            EXTENDED_KEY_USAGE => {
                found.extended_key_usage = Some(ExtendedKeyUsage::from_der(value).ok()?)
            }
            id if extension.critical && !KNOWN_EXTENSIONS.contains(&id) => return None,
            _ => {}
        }
    }
    Some(found)
}

fn signature_step(parts: &Parts<'_, '_>, hash: Hash, leaf: &Certificate) -> Step<()> {
    let key = rsa_key(leaf).ok_or(SignatureProblem::BadSignature)?;
    if parts.signature_value.len() != key.size() {
        return Err(SignatureProblem::BadSignature);
    }
    let signed_info = canonical(parts.signed_info, None)?;
    key.verify(
        hash.scheme(),
        &hash.digest(&signed_info),
        &parts.signature_value,
    )
    .map_err(|_| SignatureProblem::BadSignature)
}

fn other_name_text(value: &x509_cert::der::Any) -> Option<&str> {
    match value.tag() {
        Tag::OctetString
        | Tag::PrintableString
        | Tag::Utf8String
        | Tag::Ia5String
        | Tag::VisibleString => {}
        _ => return None,
    }
    let text = std::str::from_utf8(value.value()).ok()?;
    text.is_ascii().then_some(text)
}

/// The signer named by the leaf's ICP-Brasil `otherName`: exactly one e-CNPJ or e-CPF.
fn signer(extensions: &Extensions) -> Step<Document> {
    let names = extensions
        .subject_alt_name
        .as_ref()
        .ok_or(SignatureProblem::SignerNotIssuer)?;
    let mut identities = names.0.iter().filter_map(|name| match name {
        GeneralName::OtherName(other) if other.type_id == E_CNPJ || other.type_id == E_CPF => {
            Some(other)
        }
        _ => None,
    });
    let (Some(identity), None) = (identities.next(), identities.next()) else {
        return Err(SignatureProblem::SignerNotIssuer);
    };
    let text = other_name_text(&identity.value).ok_or(SignatureProblem::SignerNotIssuer)?;
    let document = if identity.type_id == E_CNPJ {
        Document::new(text)
            .ok()
            .filter(|document| text.len() == 14 && document.kind() == DocumentKind::Cnpj)
    } else {
        text.get(8..19)
            .filter(|cpf| cpf.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|cpf| Document::new(cpf).ok())
            .filter(|document| document.kind() == DocumentKind::Cpf)
    };
    document.ok_or(SignatureProblem::SignerNotIssuer)
}

fn signer_is_issuer(signer: &Document, issuer: &Document) -> bool {
    match (signer.kind(), issuer.kind()) {
        (DocumentKind::Cnpj, DocumentKind::Cnpj) => signer.root() == issuer.root(),
        (DocumentKind::Cpf, DocumentKind::Cpf) => signer == issuer,
        _ => false,
    }
}

/// The leaf is an e-CNPJ / e-CPF signing certificate (A1/A3), not a CA, an SSL server or an
/// equipment certificate (review SEC-M1): ICP-Brasil SSL leaves also carry the e-CNPJ `otherName`
/// and `digitalSignature`, so the profile is told apart by its EKU and SAN name types.
fn leaf_may_sign(extensions: &Extensions) -> bool {
    let is_ca = extensions
        .basic_constraints
        .as_ref()
        .is_some_and(|constraints| constraints.ca);
    let may_sign = extensions
        .key_usage
        .as_ref()
        .is_some_and(|usage| usage.digital_signature() || usage.non_repudiation());
    let person_usage = extensions.extended_key_usage.as_ref().is_none_or(|usage| {
        !usage.0.contains(&SERVER_AUTH)
            && (usage.0.contains(&CLIENT_AUTH) || usage.0.contains(&EMAIL_PROTECTION))
    });
    let names_a_host = extensions.subject_alt_name.as_ref().is_some_and(|names| {
        names
            .0
            .iter()
            .any(|name| matches!(name, GeneralName::DnsName(_) | GeneralName::IpAddress(_)))
    });
    !is_ca && may_sign && person_usage && !names_a_host
}

/// A CA certificate may issue the certificate `below` levels under it (0 = the leaf's issuer).
fn ca_may_issue(ca: &Certificate, below: usize, at: &DateTime<FixedOffset>) -> bool {
    let Some(extensions) = extensions(ca) else {
        return false;
    };
    let constraints_hold = extensions
        .basic_constraints
        .as_ref()
        .is_some_and(|constraints| {
            constraints.ca
                && constraints
                    .path_len_constraint
                    .is_none_or(|limit| usize::from(limit) >= below)
        });
    let may_sign_certificates = extensions
        .key_usage
        .as_ref()
        .is_some_and(KeyUsage::key_cert_sign);
    constraints_hold && may_sign_certificates && valid_at(ca, at)
}

/// Which certificate signatures a path may use. `Legacy` adds sha1WithRSA and ends only at the
/// pinned legacy root (ADR 0018 Erratum 3); `Strict` is every other path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Strict,
    Legacy,
}

fn issued_by(certificate: &Certificate, issuer: &Certificate, path: Path) -> bool {
    let algorithm = &certificate.signature_algorithm;
    let hash = match (algorithm.oid, path) {
        (SHA256_WITH_RSA, _) => Hash::Sha256,
        (SHA512_WITH_RSA, _) => Hash::Sha512,
        (SHA1_WITH_RSA, Path::Legacy) => Hash::Sha1,
        _ => return false,
    };
    let parameters_ok = algorithm
        .parameters
        .as_ref()
        .is_none_or(|parameters| parameters.tag() == Tag::Null && parameters.value().is_empty());
    if !parameters_ok || certificate.tbs_certificate.signature != *algorithm {
        return false;
    }
    let (Some(key), Ok(tbs), Some(signature)) = (
        rsa_key(issuer),
        certificate.tbs_certificate.to_der(),
        certificate.signature.as_bytes(),
    ) else {
        return false;
    };
    key.verify(hash.scheme(), &hash.digest(&tbs), signature)
        .is_ok()
}

/// A directory string value compared as RFC 5280 section 7.1 asks: across string types, with
/// case folded and white space collapsed. Any other value is compared by tag and bytes.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NameValue {
    Text(String),
    Raw(u8, Vec<u8>),
}

fn name_value(value: &x509_cert::der::Any) -> NameValue {
    let bytes = value.value();
    let text: Option<String> = match value.tag() {
        Tag::Utf8String | Tag::PrintableString | Tag::Ia5String | Tag::VisibleString => {
            std::str::from_utf8(bytes).ok().map(str::to_string)
        }
        Tag::TeletexString => Some(bytes.iter().map(|byte| char::from(*byte)).collect()),
        Tag::BmpString if bytes.len().is_multiple_of(2) => char::decode_utf16(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair)),
        )
        .collect::<Result<String, _>>()
        .ok(),
        _ => None,
    };
    match text {
        Some(text) => NameValue::Text(
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase(),
        ),
        None => NameValue::Raw(u8::from(value.tag()), bytes.to_vec()),
    }
}

/// Whether two distinguished names are the same name: the same RDNs in the same order, each
/// the same set of attribute types with matching values.
pub(crate) fn same_name(left: &x509_cert::name::Name, right: &x509_cert::name::Name) -> bool {
    left.0.len() == right.0.len()
        && left.0.iter().zip(right.0.iter()).all(|(left, right)| {
            let normalized = |rdn: &x509_cert::name::RelativeDistinguishedName| {
                let mut pairs: Vec<_> = rdn
                    .0
                    .iter()
                    .map(|attribute| (attribute.oid, name_value(&attribute.value)))
                    .collect();
                pairs.sort();
                pairs
            };
            normalized(left) == normalized(right)
        })
}

/// Whether a strict path (sha256/sha512WithRSA only) leads from `certificate` to any root.
pub(crate) fn reaches_root(
    certificate: &Certificate,
    below: usize,
    at: &DateTime<FixedOffset>,
    anchors: &TrustAnchors,
    attempts: &mut usize,
) -> bool {
    reaches(certificate, below, at, anchors, attempts, Path::Strict)
}

/// Whether a legacy path (sha1WithRSA also allowed) leads from `certificate` to the pinned legacy
/// root, for a note issued before its cutoff. Any other root never ends a legacy path.
pub(crate) fn reaches_legacy_root(
    certificate: &Certificate,
    below: usize,
    at: &DateTime<FixedOffset>,
    anchors: &TrustAnchors,
    attempts: &mut usize,
) -> bool {
    match anchors.legacy_root() {
        Some((_, cutoff)) if at.timestamp() < cutoff => {
            reaches(certificate, below, at, anchors, attempts, Path::Legacy)
        }
        _ => false,
    }
}

fn reaches(
    certificate: &Certificate,
    below: usize,
    at: &DateTime<FixedOffset>,
    anchors: &TrustAnchors,
    attempts: &mut usize,
    path: Path,
) -> bool {
    if below >= MAX_PATH {
        return false;
    }
    let legacy_root = anchors.legacy_root().map(|(root, _)| root);
    let issuer = &certificate.tbs_certificate.issuer;
    for (candidate, is_root) in anchors.candidates() {
        if path == Path::Legacy
            && is_root
            && !legacy_root.is_some_and(|root| std::ptr::eq(root, candidate))
        {
            continue;
        }
        let Anchor {
            certificate: ca, ..
        } = candidate;
        if !same_name(&ca.tbs_certificate.subject, issuer) || !ca_may_issue(ca, below, at) {
            continue;
        }
        if *attempts >= MAX_PATH_ATTEMPTS {
            return false;
        }
        *attempts += 1;
        if !issued_by(certificate, ca, path) {
            continue;
        }
        if is_root {
            return true;
        }
        if same_name(&ca.tbs_certificate.subject, &ca.tbs_certificate.issuer) {
            continue;
        }
        if reaches(ca, below + 1, at, anchors, attempts, path) {
            return true;
        }
    }
    false
}

fn issued_in_key_month(data: &NfeData) -> Option<DateTime<FixedOffset>> {
    let issued_at = data.issued_at?;
    let parts = data.access_key.parts();
    (u32::from(parts.year) == issued_at.year().unsigned_abs()
        && u32::from(parts.month) == issued_at.month())
    .then_some(issued_at)
}

fn verify_one(
    signature: Node<'_, '_>,
    located: &Located<'_, '_>,
    data: &NfeData,
    anchors: &TrustAnchors,
    content_digest: &mut Option<ContentDigest>,
) -> Step<SignatureVerdict> {
    let issued_at = issued_in_key_month(data).ok_or(SignatureProblem::Malformed)?;
    let parts = shape(signature)?;
    let (signature_hash, digest_hash) = algorithms(&parts)?;
    reference(&parts, located)?;

    let signed = canonical(located.info, Some(signature))?;
    let computed = digest_hash.digest(&signed);
    if computed != parts.digest_value {
        return Err(SignatureProblem::DigestMismatch);
    }
    // Only here, after the computed digest matched, does the caller learn the content's digest;
    // later problems (BadSignature, chain, ...) keep it, earlier ones never set it (SEC-M2).
    *content_digest = ContentDigest::computed(digest_hash, &computed);

    let leaf = parse_certificate(&parts.certificate).ok_or(SignatureProblem::Malformed)?;
    signature_step(&parts, signature_hash, &leaf)?;

    let leaf_extensions = extensions(&leaf).ok_or(SignatureProblem::UntrustedChain)?;
    let signer = signer(&leaf_extensions)?;
    let key_names_issuer = data
        .access_key
        .parts()
        .issuer_document()
        .names(&data.issuer.document);
    if !key_names_issuer || !signer_is_issuer(&signer, &data.issuer.document) {
        return Err(SignatureProblem::SignerNotIssuer);
    }
    if !valid_at(&leaf, &issued_at) {
        return Err(SignatureProblem::CertificateNotValidAtIssue);
    }
    if !leaf_may_sign(&leaf_extensions) {
        return Err(SignatureProblem::UntrustedChain);
    }
    if anchors.is_empty() {
        return Ok(SignatureVerdict::Valid {
            signer,
            chain: ChainTrust::Unchecked,
        });
    }
    let chain = if reaches_root(&leaf, 0, &issued_at, anchors, &mut 0) {
        ChainTrust::Checked
    } else if reaches_legacy_root(&leaf, 0, &issued_at, anchors, &mut 0) {
        ChainTrust::Legacy
    } else {
        return Err(SignatureProblem::UntrustedChain);
    };
    Ok(SignatureVerdict::Valid { signer, chain })
}

/// The verdict for the note the reader located, and the digest of its canonical `infNFe` when
/// the digest step ran and matched. Never panics and never searches the document.
pub(crate) fn verify(
    located: &Located<'_, '_>,
    data: &NfeData,
    anchors: &TrustAnchors,
) -> (SignatureVerdict, Option<ContentDigest>) {
    let signature = match located.signature {
        SignatureSlot::Absent => return (SignatureVerdict::Absent, None),
        SignatureSlot::Malformed => {
            return (SignatureVerdict::Invalid(SignatureProblem::Malformed), None);
        }
        SignatureSlot::One(signature) => signature,
    };
    let mut content_digest = None;
    let verdict = verify_one(signature, located, data, anchors, &mut content_digest)
        .unwrap_or_else(SignatureVerdict::Invalid);
    (verdict, content_digest)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static CANONICALIZATIONS: Cell<usize> = const { Cell::new(0) };
    }
}
