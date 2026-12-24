//! The S0b security gate (ADR 0018 Amendment 1, "S0b definition of done"): a test PKI generated
//! at run time (no private key is ever stored in the repository), a signer built on the
//! kernel's C14N, a round trip through `fiscal-crypto`'s signer, and every tamper, wrapping,
//! algorithm, C14N, certificate and verdict-policy case. Real authorized notes are read from
//! `NFE_REAL_FIXTURES_DIR`, outside the repository, when it is set.

use std::str::FromStr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use roxmltree::Document as Xml;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::rand_core::{TryCryptoRng, TryRng};
use rsa::{PrivateKey, PublicKey};
use sha2_v0_10::Digest as _;
use x509_cert::Certificate;
use x509_cert::certificate::{TbsCertificate, Version};
use x509_cert::der::asn1::{Any, BitString, OctetString, UtcTime};
use x509_cert::der::oid::ObjectIdentifier;
use x509_cert::der::{Decode, Encode, EncodePem, Tag};
use x509_cert::ext::Extension;
use x509_cert::ext::pkix::name::{GeneralName, OtherName};
use x509_cert::ext::pkix::{BasicConstraints, KeyUsage, KeyUsages, SubjectAltName};
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
use x509_cert::time::{Time, Validity};

use super::c14n::canonicalize;
use super::fixtures::{FARMER_CPF, ISSUER_CNPJ, RECIPIENT_CNPJ, info, nfe_key, protocol};
use super::locate::{DSIG_NS, NFE_NS};
use super::signature::tests::CANONICALIZATIONS;
use super::signature::{
    C14N, ENVELOPED, Hash, MAX_BASE64, RSA_SHA1, RSA_SHA256, SHA1, SHA256, reaches_root, same_name,
};
use super::*;
use crate::value_objects::Document;

// ---------------------------------------------------------------------------------------------
// Test PKI
// ---------------------------------------------------------------------------------------------

/// Deterministic generator (SHA-256 in counter mode) so the test keys are the same on every run.
/// Test-only: never used outside this module.
struct TestRng {
    seed: [u8; 32],
    counter: u64,
    buffer: Vec<u8>,
}

impl TestRng {
    fn new(label: &str) -> Self {
        Self {
            seed: sha2_v0_10::Sha256::digest(label.as_bytes()).into(),
            counter: 0,
            buffer: Vec::new(),
        }
    }
}

impl TryRng for TestRng {
    type Error = std::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut bytes = [0; 4];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut bytes = [0; 8];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), Self::Error> {
        for byte in destination {
            if self.buffer.is_empty() {
                let mut hasher = sha2_v0_10::Sha256::new();
                hasher.update(self.seed);
                hasher.update(self.counter.to_le_bytes());
                self.counter += 1;
                self.buffer = hasher.finalize().to_vec();
            }
            *byte = self.buffer.pop().unwrap_or_default();
        }
        Ok(())
    }
}

impl TryCryptoRng for TestRng {}

struct Keys {
    root: PrivateKey,
    ca: PrivateKey,
    leaf: PrivateKey,
    other: PrivateKey,
    weak: PrivateKey,
}

fn key(label: &str, bits: usize) -> PrivateKey {
    PrivateKey::new(&mut TestRng::new(label), bits).unwrap()
}

fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let handles = [
            ("test root", 2048),
            ("test ca", 2048),
            ("test leaf", 2048),
            ("test other leaf", 2048),
            ("test weak leaf", 1024),
        ]
        .map(|(label, bits)| std::thread::spawn(move || key(label, bits)));
        let [root, ca, leaf, other, weak] = handles.map(|handle| handle.join().unwrap());
        Keys {
            root,
            ca,
            leaf,
            other,
            weak,
        }
    })
}

const SHA256_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
const SHA1_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.5");
const E_CNPJ: &str = "2.16.76.1.3.3";
const E_CPF: &str = "2.16.76.1.3.1";
const RESPONSIBLE: &str = "2.16.76.1.3.4";
const ROOT_NAME: &str = "CN=AC Raiz Teste v1,OU=Testes,O=ICP-Brasil,C=BR";
const CA_NAME: &str = "CN=AC Teste RFB v1,OU=Testes,O=ICP-Brasil,C=BR";
const LEAF_NAME: &str = "CN=CEREALISTA BOA SAFRA LTDA:11222333000181,OU=Testes,O=ICP-Brasil,C=BR";
const HEAD_OFFICE_BRANCH: &str = "11222333000262";
const OTHER_CNPJ: &str = "11444777000161";
const OTHER_CPF: &str = "11144477735";
const ALNUM_CNPJ: &str = "12ABC34501DE35";

fn seconds(moment: &str) -> Duration {
    let seconds = chrono::DateTime::parse_from_rfc3339(moment)
        .unwrap()
        .timestamp();
    Duration::from_secs(u64::try_from(seconds).unwrap())
}

fn time(moment: &str) -> Time {
    Time::UtcTime(UtcTime::from_unix_duration(seconds(moment)).unwrap())
}

fn extension(oid: ObjectIdentifier, critical: bool, value: Vec<u8>) -> Extension {
    Extension {
        extn_id: oid,
        critical,
        extn_value: OctetString::new(value).unwrap(),
    }
}

fn identity(oid: &str, tag: Tag, value: &str) -> GeneralName {
    GeneralName::OtherName(OtherName {
        type_id: ObjectIdentifier::new_unwrap(oid),
        value: Any::new(tag, value.as_bytes()).unwrap(),
    })
}

fn e_cnpj(cnpj: &str) -> GeneralName {
    identity(E_CNPJ, Tag::OctetString, cnpj)
}

fn e_cpf(cpf: &str) -> GeneralName {
    identity(
        E_CPF,
        Tag::OctetString,
        &format!("01011980{cpf}00000000000000000000000000SSPPR"),
    )
}

fn responsible(cpf: &str) -> GeneralName {
    identity(
        RESPONSIBLE,
        Tag::OctetString,
        &format!("01011980{cpf}00000000000000000000000000SSPPR"),
    )
}

#[derive(Clone)]
struct Spec {
    serial: u32,
    subject: String,
    issuer: String,
    public: PublicKey,
    signer: PrivateKey,
    from: &'static str,
    until: &'static str,
    ca: Option<Option<u8>>,
    usage: Option<KeyUsage>,
    names: Vec<GeneralName>,
    extra: Vec<Extension>,
    algorithm: ObjectIdentifier,
}

fn issue(spec: &Spec) -> Certificate {
    let algorithm = AlgorithmIdentifierOwned {
        oid: spec.algorithm,
        parameters: Some(Any::new(Tag::Null, [0u8; 0]).unwrap()),
    };
    let mut extensions = Vec::new();
    if let Some(path_len) = spec.ca {
        let constraints = BasicConstraints {
            ca: true,
            path_len_constraint: path_len,
        };
        extensions.push(extension(
            ObjectIdentifier::new_unwrap("2.5.29.19"),
            true,
            constraints.to_der().unwrap(),
        ));
    }
    if let Some(usage) = spec.usage {
        extensions.push(extension(
            ObjectIdentifier::new_unwrap("2.5.29.15"),
            true,
            usage.to_der().unwrap(),
        ));
    }
    if !spec.names.is_empty() {
        extensions.push(extension(
            ObjectIdentifier::new_unwrap("2.5.29.17"),
            false,
            SubjectAltName(spec.names.clone()).to_der().unwrap(),
        ));
    }
    extensions.extend(spec.extra.iter().cloned());
    let public = spec.public.to_public_key_der().unwrap();
    let tbs = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::from(spec.serial),
        signature: algorithm.clone(),
        issuer: Name::from_str(&spec.issuer).unwrap(),
        validity: Validity {
            not_before: time(spec.from),
            not_after: time(spec.until),
        },
        subject: Name::from_str(&spec.subject).unwrap(),
        subject_public_key_info: SubjectPublicKeyInfoOwned::from_der(public.as_bytes()).unwrap(),
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions: Some(extensions),
    };
    let hash = if spec.algorithm == SHA1_WITH_RSA {
        Hash::Sha1
    } else {
        Hash::Sha256
    };
    let signature = spec
        .signer
        .sign(hash.scheme(), &hash.digest(&tbs.to_der().unwrap()))
        .unwrap();
    Certificate {
        tbs_certificate: tbs,
        signature_algorithm: algorithm,
        signature: BitString::from_bytes(&signature).unwrap(),
    }
}

fn ca_usage() -> Option<KeyUsage> {
    Some(KeyUsage(KeyUsages::KeyCertSign | KeyUsages::CRLSign))
}

fn signing_usage() -> Option<KeyUsage> {
    Some(KeyUsage(
        KeyUsages::DigitalSignature | KeyUsages::NonRepudiation | KeyUsages::KeyEncipherment,
    ))
}

fn root_spec() -> Spec {
    let keys = keys();
    Spec {
        serial: 1,
        subject: ROOT_NAME.to_string(),
        issuer: ROOT_NAME.to_string(),
        public: keys.root.to_public_key(),
        signer: keys.root.clone(),
        from: "2020-01-01T00:00:00Z",
        until: "2040-01-01T00:00:00Z",
        ca: Some(None),
        usage: ca_usage(),
        names: Vec::new(),
        extra: Vec::new(),
        algorithm: SHA256_WITH_RSA,
    }
}

fn ca_spec() -> Spec {
    let keys = keys();
    Spec {
        serial: 2,
        subject: CA_NAME.to_string(),
        issuer: ROOT_NAME.to_string(),
        public: keys.ca.to_public_key(),
        signer: keys.root.clone(),
        from: "2021-01-01T00:00:00Z",
        until: "2035-01-01T00:00:00Z",
        ca: Some(Some(0)),
        usage: ca_usage(),
        names: Vec::new(),
        extra: Vec::new(),
        algorithm: SHA256_WITH_RSA,
    }
}

fn leaf_spec() -> Spec {
    let keys = keys();
    Spec {
        serial: 3,
        subject: LEAF_NAME.to_string(),
        issuer: CA_NAME.to_string(),
        public: keys.leaf.to_public_key(),
        signer: keys.ca.clone(),
        from: "2026-01-01T00:00:00Z",
        until: "2027-01-01T00:00:00Z",
        ca: None,
        usage: signing_usage(),
        names: vec![e_cnpj(ISSUER_CNPJ), responsible(OTHER_CPF)],
        extra: Vec::new(),
        algorithm: SHA256_WITH_RSA,
    }
}

struct Pki {
    root: Certificate,
    ca: Certificate,
    leaf: Certificate,
}

fn pki() -> &'static Pki {
    static PKI: OnceLock<Pki> = OnceLock::new();
    PKI.get_or_init(|| Pki {
        root: issue(&root_spec()),
        ca: issue(&ca_spec()),
        leaf: issue(&leaf_spec()),
    })
}

fn der(certificate: &Certificate) -> Vec<u8> {
    certificate.to_der().unwrap()
}

fn anchors() -> TrustAnchors {
    let pki = pki();
    TrustAnchors::from_der(&[&der(&pki.root)], &[&der(&pki.ca)]).unwrap()
}

fn anchors_with(intermediates: &[&Certificate]) -> TrustAnchors {
    let pki = pki();
    let intermediates: Vec<Vec<u8>> = intermediates.iter().map(|ca| der(ca)).collect();
    let intermediates: Vec<&[u8]> = intermediates.iter().map(Vec::as_slice).collect();
    TrustAnchors::from_der(&[&der(&pki.root)], &intermediates).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Notes and the test signer (built on the kernel's C14N)
// ---------------------------------------------------------------------------------------------

const SIGNATURE_SLOT: &str = "<!--SIGNATURE-->";
const PROTOCOL_SLOT: &str = "<!--PROTOCOL-->";
const PLACEHOLDER: &str = "SIGNATURE-VALUE-PLACEHOLDER";

fn the_key() -> String {
    nfe_key(ISSUER_CNPJ, 1234)
}

fn bare_unsigned(info: &str) -> String {
    format!(r#"<NFe xmlns="{NFE_NS}">{info}{SIGNATURE_SLOT}</NFe>"#)
}

fn processed_unsigned(info: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="{NFE_NS}" versao="4.00">
  <NFe xmlns="{NFE_NS}">{info}
    {SIGNATURE_SLOT}</NFe>
  {PROTOCOL_SLOT}
</nfeProc>"#
    )
}

#[derive(Clone)]
struct Template {
    prefix: &'static str,
    canonicalization: &'static str,
    signature_method: &'static str,
    digest_method: &'static str,
    hash: Hash,
    transforms: Vec<&'static str>,
}

impl Template {
    fn nfe() -> Self {
        Self {
            prefix: "",
            canonicalization: C14N,
            signature_method: RSA_SHA1,
            digest_method: SHA1,
            hash: Hash::Sha1,
            transforms: vec![ENVELOPED, C14N],
        }
    }

    fn sha256() -> Self {
        Self {
            signature_method: RSA_SHA256,
            digest_method: SHA256,
            hash: Hash::Sha256,
            ..Self::nfe()
        }
    }

    fn prefixed() -> Self {
        Self {
            prefix: "ds:",
            ..Self::nfe()
        }
    }

    fn element(&self, id: &str, digest: &str, value: &str, certificate: &str) -> String {
        let p = self.prefix;
        let declaration = if p.is_empty() {
            format!(r#"xmlns="{DSIG_NS}""#)
        } else {
            format!(r#"xmlns:ds="{DSIG_NS}""#)
        };
        let transforms: String = self
            .transforms
            .iter()
            .map(|algorithm| format!(r#"<{p}Transform Algorithm="{algorithm}"/>"#))
            .collect();
        format!(
            r##"<{p}Signature {declaration}><{p}SignedInfo><{p}CanonicalizationMethod Algorithm="{c}"/><{p}SignatureMethod Algorithm="{s}"/><{p}Reference URI="#{id}"><{p}Transforms>{transforms}</{p}Transforms><{p}DigestMethod Algorithm="{d}"/><{p}DigestValue>{digest}</{p}DigestValue></{p}Reference></{p}SignedInfo><{p}SignatureValue>{value}</{p}SignatureValue><{p}KeyInfo><{p}X509Data><{p}X509Certificate>{certificate}</{p}X509Certificate></{p}X509Data></{p}KeyInfo></{p}Signature>"##,
            c = self.canonicalization,
            s = self.signature_method,
            d = self.digest_method,
        )
    }
}

struct Signed {
    xml: String,
    digest: String,
}

fn find<'a, 'input>(xml: &'a Xml<'input>, name: &str) -> roxmltree::Node<'a, 'input> {
    xml.descendants()
        .find(|node| node.is_element() && node.tag_name().name() == name)
        .unwrap()
}

fn sign_with(
    unsigned: &str,
    key: &PrivateKey,
    certificate: &Certificate,
    template: &Template,
) -> Signed {
    let (id, digest) = {
        let xml = Xml::parse(unsigned).unwrap();
        let info = find(&xml, "infNFe");
        let canonical = canonicalize(info, None).unwrap();
        (
            info.attribute("Id").unwrap().to_string(),
            BASE64.encode(template.hash.digest(canonical.as_bytes())),
        )
    };
    let certificate = BASE64.encode(der(certificate));
    let staged = unsigned.replace(
        SIGNATURE_SLOT,
        &template.element(&id, &digest, PLACEHOLDER, &certificate),
    );
    let value = {
        let xml = Xml::parse(&staged).unwrap();
        let canonical = canonicalize(find(&xml, "SignedInfo"), None).unwrap();
        let signature = key
            .sign(
                template.hash.scheme(),
                &template.hash.digest(canonical.as_bytes()),
            )
            .unwrap();
        BASE64.encode(signature)
    };
    Signed {
        xml: staged.replace(PLACEHOLDER, &value),
        digest,
    }
}

fn sign(unsigned: &str) -> Signed {
    sign_with(unsigned, &keys().leaf, &pki().leaf, &Template::nfe())
}

fn with_protocol(signed: &Signed, key: &str) -> String {
    signed
        .xml
        .replace(PROTOCOL_SLOT, &protocol(key, &signed.digest))
}

fn signed_processed() -> String {
    let key = the_key();
    with_protocol(&sign(&processed_unsigned(&info(&key))), &key)
}

fn verdict(xml: &str, anchors: &TrustAnchors) -> SignatureVerdict {
    match read_verified(xml.as_bytes(), anchors) {
        Ok((_, verdict)) => verdict,
        Err(error) => panic!("the note was refused: {error:?}"),
    }
}

fn valid_for(signer: &str) -> SignatureVerdict {
    SignatureVerdict::Valid {
        signer: Document::new(signer).unwrap(),
        chain: ChainTrust::Checked,
    }
}

fn valid_legacy_for(signer: &str) -> SignatureVerdict {
    SignatureVerdict::Valid {
        signer: Document::new(signer).unwrap(),
        chain: ChainTrust::Legacy,
    }
}

fn invalid(problem: SignatureProblem) -> SignatureVerdict {
    SignatureVerdict::Invalid(problem)
}

fn note_with_certificate(spec: &Spec, signer: &PrivateKey) -> String {
    let key = the_key();
    with_protocol(
        &sign_with(
            &processed_unsigned(&info(&key)),
            signer,
            &issue(spec),
            &Template::nfe(),
        ),
        &key,
    )
}

// ---------------------------------------------------------------------------------------------
// Positive cases and the fiscal-crypto round trip
// ---------------------------------------------------------------------------------------------

#[test]
fn a_note_signed_by_fiscal_crypto_verifies_with_a_checked_chain() {
    let keys = keys();
    let pki = pki();
    let private = keys.leaf.to_pkcs8_pem(LineEnding::LF).unwrap();
    let certificate = pki.leaf.to_pem(LineEnding::LF).unwrap();
    let key = the_key();
    let unsigned = format!(r#"<NFe xmlns="{NFE_NS}">{}</NFe>"#, info(&key));

    for algorithm in [
        fiscal_crypto::SignatureAlgorithm::Sha1,
        fiscal_crypto::SignatureAlgorithm::Sha256,
    ] {
        let signed = fiscal_crypto::certificate::sign_xml_with_algorithm(
            &unsigned,
            &private,
            &certificate,
            algorithm,
        )
        .unwrap();
        let (data, verdict) = read_verified(signed.as_bytes(), &anchors()).unwrap();

        assert_eq!(verdict, valid_for(ISSUER_CNPJ), "{algorithm:?}");
        assert!(verdict.is_valid());
        assert_eq!(verdict.code(), "valid");
        assert_eq!(data.access_key.as_str(), key);

        // The same signed NFe, wrapped in an nfeProc with its protocol.
        let digest = Xml::parse(&signed)
            .unwrap()
            .descendants()
            .find(|node| node.tag_name().name() == "DigestValue")
            .and_then(|node| node.text())
            .unwrap()
            .to_string();
        let processed = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><nfeProc xmlns="{NFE_NS}" versao="4.00">{signed}{}</nfeProc>"#,
            protocol(&key, &digest)
        );
        let (data, verdict) = read_verified(processed.as_bytes(), &anchors()).unwrap();

        assert_eq!(verdict, valid_for(ISSUER_CNPJ), "{algorithm:?} in nfeProc");
        assert!(data.protocol.unwrap().is_shown());
    }
}

#[test]
fn a_processed_and_a_bare_note_signed_by_the_test_signer_are_valid() {
    let key = the_key();
    let bare = sign(&bare_unsigned(&info(&key)));

    assert_eq!(
        verdict(&signed_processed(), &anchors()),
        valid_for(ISSUER_CNPJ)
    );
    assert_eq!(verdict(&bare.xml, &anchors()), valid_for(ISSUER_CNPJ));
}

#[test]
fn rsa_sha256_with_sha256_is_valid() {
    let key = the_key();
    let signed = sign_with(
        &processed_unsigned(&info(&key)),
        &keys().leaf,
        &pki().leaf,
        &Template::sha256(),
    );

    assert_eq!(verdict(&signed.xml, &anchors()), valid_for(ISSUER_CNPJ));
}

#[test]
fn a_prefixed_xmldsig_namespace_is_valid() {
    let key = the_key();
    let signed = sign_with(
        &processed_unsigned(&info(&key)),
        &keys().leaf,
        &pki().leaf,
        &Template::prefixed(),
    );
    assert!(signed.xml.contains("<ds:Signature xmlns:ds="));

    assert_eq!(verdict(&signed.xml, &anchors()), valid_for(ISSUER_CNPJ));
}

#[test]
fn an_extra_namespace_on_an_ancestor_is_part_of_what_was_signed() {
    let key = the_key();
    let with_extra = processed_unsigned(&info(&key)).replace(
        "versao=\"4.00\">",
        "versao=\"4.00\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
    );
    let signed = sign(&with_extra);

    assert_eq!(verdict(&signed.xml, &anchors()), valid_for(ISSUER_CNPJ));

    // Inclusive C14N renders in-scope namespaces on the apex: the same signature in a context
    // without that declaration no longer matches.
    let moved = signed.xml.replace(
        " xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"",
        "",
    );
    assert_eq!(
        verdict(&moved, &anchors()),
        invalid(SignatureProblem::DigestMismatch)
    );
}

#[test]
fn a_branch_note_signed_with_the_head_office_e_cnpj_is_valid() {
    let key = nfe_key(HEAD_OFFICE_BRANCH, 77);
    let branch = info(&key).replace(
        &format!("<emit><CNPJ>{ISSUER_CNPJ}</CNPJ>"),
        &format!("<emit><CNPJ>{HEAD_OFFICE_BRANCH}</CNPJ>"),
    );
    let signed = sign(&processed_unsigned(&branch));
    let (data, verdict) = read_verified(signed.xml.as_bytes(), &anchors()).unwrap();

    assert_eq!(data.issuer.document.as_str(), HEAD_OFFICE_BRANCH);
    assert_eq!(
        verdict,
        valid_for(ISSUER_CNPJ),
        "the signer is the head office"
    );
}

fn farmer_info() -> String {
    let key = nfe_key(FARMER_CPF, 55);
    info(&key).replace(
        &format!("<emit><CNPJ>{ISSUER_CNPJ}</CNPJ>"),
        &format!("<emit><CPF>{FARMER_CPF}</CPF>"),
    )
}

fn e_cpf_leaf(cpf: &str) -> Spec {
    Spec {
        serial: 10,
        subject: format!("CN=PRODUTOR RURAL:{cpf},OU=Testes,O=ICP-Brasil,C=BR"),
        names: vec![e_cpf(cpf)],
        ..leaf_spec()
    }
}

#[test]
fn the_access_key_must_name_the_emit_document_the_signer_matches() {
    // The key names the head office while emit is the branch: same root, signed by the head
    // office's e-CNPJ, but the note contradicts itself.
    let key = the_key();
    let branch = info(&key).replace(
        &format!("<emit><CNPJ>{ISSUER_CNPJ}</CNPJ>"),
        &format!("<emit><CNPJ>{HEAD_OFFICE_BRANCH}</CNPJ>"),
    );

    assert_eq!(
        verdict(&signed_with_protocol(&branch, &key), &anchors()),
        invalid(SignatureProblem::SignerNotIssuer)
    );
}

#[test]
fn a_rural_producer_note_signed_with_an_e_cpf_is_valid() {
    let signed = sign_with(
        &processed_unsigned(&farmer_info()),
        &keys().leaf,
        &issue(&e_cpf_leaf(FARMER_CPF)),
        &Template::nfe(),
    );

    assert_eq!(verdict(&signed.xml, &anchors()), valid_for(FARMER_CPF));

    let someone_else = sign_with(
        &processed_unsigned(&farmer_info()),
        &keys().leaf,
        &issue(&e_cpf_leaf(OTHER_CPF)),
        &Template::nfe(),
    );
    assert_eq!(
        verdict(&someone_else.xml, &anchors()),
        invalid(SignatureProblem::SignerNotIssuer)
    );
}

#[test]
fn an_alphanumeric_cnpj_signer_is_compared_by_its_alphanumeric_root() {
    let key = nfe_key(ALNUM_CNPJ, 9);
    let note = info(&key).replace(
        &format!("<emit><CNPJ>{ISSUER_CNPJ}</CNPJ>"),
        &format!("<emit><CNPJ>{ALNUM_CNPJ}</CNPJ>"),
    );
    let spec = Spec {
        names: vec![e_cnpj(ALNUM_CNPJ)],
        ..leaf_spec()
    };
    let signed = sign_with(
        &processed_unsigned(&note),
        &keys().leaf,
        &issue(&spec),
        &Template::nfe(),
    );

    assert_eq!(verdict(&signed.xml, &anchors()), valid_for(ALNUM_CNPJ));
}

#[test]
fn the_san_identity_is_read_from_the_string_types_the_acs_use() {
    for tag in [
        Tag::OctetString,
        Tag::PrintableString,
        Tag::Utf8String,
        Tag::Ia5String,
    ] {
        let spec = Spec {
            names: vec![identity(E_CNPJ, tag, ISSUER_CNPJ)],
            ..leaf_spec()
        };

        assert_eq!(
            verdict(&note_with_certificate(&spec, &keys().leaf), &anchors()),
            valid_for(ISSUER_CNPJ),
            "{tag:?}"
        );
    }
    let integer = Spec {
        names: vec![GeneralName::OtherName(OtherName {
            type_id: ObjectIdentifier::new_unwrap(E_CNPJ),
            value: Any::new(Tag::Integer, [1u8]).unwrap(),
        })],
        ..leaf_spec()
    };
    assert_eq!(
        verdict(&note_with_certificate(&integer, &keys().leaf), &anchors()),
        invalid(SignatureProblem::SignerNotIssuer)
    );
}

#[test]
fn an_unsigned_note_is_absent() {
    let key = the_key();
    let unsigned = processed_unsigned(&info(&key))
        .replace(SIGNATURE_SLOT, "")
        .replace(PROTOCOL_SLOT, "");

    assert_eq!(verdict(&unsigned, &anchors()), SignatureVerdict::Absent);
}

#[test]
fn a_megabyte_signed_note_is_verified_within_a_time_bound() {
    let key = the_key();
    let padding = "x".repeat(MAX_XML_BYTES - 6_000);
    let big = info(&key).replace(
        "</cobr>",
        &format!("</cobr><infAdic><infCpl>{padding}</infCpl></infAdic>"),
    );
    let signed = signed_with_protocol(&big, &key);
    assert!(signed.len() <= MAX_XML_BYTES, "{}", signed.len());

    let started = Instant::now();
    assert_eq!(verdict(&signed, &anchors()), valid_for(ISSUER_CNPJ));
    assert!(started.elapsed() < Duration::from_secs(5));
}

fn signed_with_protocol(info: &str, key: &str) -> String {
    with_protocol(&sign(&processed_unsigned(info)), key)
}

// ---------------------------------------------------------------------------------------------
// Test PKI variants (each must not be Valid)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_certificate_expired_or_not_yet_valid_at_dh_emi_is_refused() {
    let expired = Spec {
        from: "2025-01-01T00:00:00Z",
        until: "2026-10-01T22:00:00-03:00",
        ..leaf_spec()
    };
    let not_yet = Spec {
        from: "2026-10-01T23:00:00-03:00",
        until: "2027-10-01T00:00:00Z",
        ..leaf_spec()
    };
    let expired_today_but_valid_then = Spec {
        from: "2025-10-01T00:00:00Z",
        until: "2026-10-03T00:00:00Z",
        ..leaf_spec()
    };

    for spec in [expired, not_yet] {
        assert_eq!(
            verdict(&note_with_certificate(&spec, &keys().leaf), &anchors()),
            invalid(SignatureProblem::CertificateNotValidAtIssue)
        );
    }
    assert_eq!(
        verdict(
            &note_with_certificate(&expired_today_but_valid_then, &keys().leaf),
            &anchors()
        ),
        valid_for(ISSUER_CNPJ),
        "a certificate that expired after the issue date still signs that old note"
    );
}

#[test]
fn a_self_signed_certificate_with_the_right_cnpj_is_untrusted() {
    let self_signed = Spec {
        issuer: LEAF_NAME.to_string(),
        signer: keys().leaf.clone(),
        ..leaf_spec()
    };
    let xml = note_with_certificate(&self_signed, &keys().leaf);

    assert_eq!(
        verdict(&xml, &anchors()),
        invalid(SignatureProblem::UntrustedChain)
    );
    // Without anchors (tests only) it is at best `valid_unchained`, never verified (H1).
    let unchained = verdict(&xml, &TrustAnchors::empty());
    assert_eq!(unchained.code(), "valid_unchained");
    assert!(!unchained.is_valid());
}

#[test]
fn a_leaf_that_is_a_ca_or_may_not_sign_is_untrusted() {
    let ca_leaf = Spec {
        ca: Some(None),
        ..leaf_spec()
    };
    let encipher_only = Spec {
        usage: Some(KeyUsage(KeyUsages::KeyEncipherment.into())),
        ..leaf_spec()
    };
    let without_usage = Spec {
        usage: None,
        ..leaf_spec()
    };
    let unknown_critical = Spec {
        extra: vec![extension(
            ObjectIdentifier::new_unwrap("1.3.6.1.4.1.99999.1"),
            true,
            vec![0x05, 0x00],
        )],
        ..leaf_spec()
    };

    for spec in [ca_leaf, encipher_only, without_usage, unknown_critical] {
        let xml = note_with_certificate(&spec, &keys().leaf);
        assert_eq!(
            verdict(&xml, &anchors()),
            invalid(SignatureProblem::UntrustedChain)
        );
        assert_eq!(
            verdict(&xml, &TrustAnchors::empty()),
            invalid(SignatureProblem::UntrustedChain),
            "the leaf profile is checked even without anchors"
        );
    }
    let usage_without_non_repudiation = Spec {
        usage: Some(KeyUsage(KeyUsages::DigitalSignature.into())),
        ..leaf_spec()
    };
    assert_eq!(
        verdict(
            &note_with_certificate(&usage_without_non_repudiation, &keys().leaf),
            &anchors()
        ),
        valid_for(ISSUER_CNPJ)
    );
}

fn leaf_under(ca: &Spec) -> Spec {
    Spec {
        issuer: ca.subject.clone(),
        signer: ca_signer(ca),
        ..leaf_spec()
    }
}

fn ca_signer(ca: &Spec) -> PrivateKey {
    if ca.public == keys().ca.to_public_key() {
        keys().ca.clone()
    } else {
        keys().other.clone()
    }
}

#[test]
fn an_intermediate_that_may_not_issue_breaks_the_chain() {
    let without_key_cert_sign = Spec {
        subject: "CN=AC Sem KeyCertSign,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        usage: Some(KeyUsage(KeyUsages::CRLSign.into())),
        ..ca_spec()
    };
    let not_a_ca = Spec {
        subject: "CN=AC Sem cA,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        ca: None,
        ..ca_spec()
    };
    let expired_at_issue = Spec {
        subject: "CN=AC Expirada,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        until: "2026-06-01T00:00:00Z",
        ..ca_spec()
    };
    let weak_hash = Spec {
        subject: "CN=AC SHA1,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        algorithm: SHA1_WITH_RSA,
        ..ca_spec()
    };

    for ca in [without_key_cert_sign, not_a_ca, expired_at_issue, weak_hash] {
        let intermediate = issue(&ca);
        let xml = note_with_certificate(&leaf_under(&ca), &keys().leaf);

        assert_eq!(
            verdict(&xml, &anchors_with(&[&intermediate])),
            invalid(SignatureProblem::UntrustedChain),
            "{}",
            ca.subject
        );
    }
}

#[test]
fn the_path_length_of_a_ca_is_respected() {
    // The test CA has pathLen 0: it may issue the leaf but not another CA.
    let sub = Spec {
        serial: 20,
        subject: "CN=AC Sub,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        issuer: CA_NAME.to_string(),
        public: keys().other.to_public_key(),
        signer: keys().ca.clone(),
        ca: Some(None),
        ..ca_spec()
    };
    let leaf = Spec {
        issuer: sub.subject.clone(),
        signer: keys().other.clone(),
        ..leaf_spec()
    };
    let xml = note_with_certificate(&leaf, &keys().leaf);

    assert_eq!(
        verdict(&xml, &anchors_with(&[&pki().ca, &issue(&sub)])),
        invalid(SignatureProblem::UntrustedChain)
    );

    // With a CA allowed one level below it, the same three-level path is built.
    let open_ca = Spec {
        ca: Some(Some(1)),
        ..ca_spec()
    };
    assert_eq!(
        verdict(&xml, &anchors_with(&[&issue(&open_ca), &issue(&sub)])),
        valid_for(ISSUER_CNPJ)
    );
}

#[test]
fn intermediates_come_only_from_the_bundle() {
    let pki = pki();
    // A leaf issued by a CA that is not bundled; the note cannot bring that CA along.
    let rogue_ca = Spec {
        subject: "CN=AC Fora do Pacote,OU=Testes,O=ICP-Brasil,C=BR".to_string(),
        public: keys().other.to_public_key(),
        ..ca_spec()
    };
    let xml = note_with_certificate(&leaf_under(&rogue_ca), &keys().leaf);

    assert_eq!(
        verdict(&xml, &anchors()),
        invalid(SignatureProblem::UntrustedChain)
    );
    // A root alone, without the intermediate, does not reach the leaf either.
    let roots_only_with_unrelated =
        TrustAnchors::from_der(&[&der(&pki.root)], &[&der(&pki.root)]).unwrap();
    assert_eq!(
        verdict(&signed_processed(), &roots_only_with_unrelated),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn a_1024_bit_key_is_a_bad_signature() {
    let weak = Spec {
        public: keys().weak.to_public_key(),
        ..leaf_spec()
    };

    assert_eq!(
        verdict(&note_with_certificate(&weak, &keys().weak), &anchors()),
        invalid(SignatureProblem::BadSignature)
    );
}

#[test]
fn a_4096_bit_key_verifies_and_a_larger_one_is_a_bad_signature() {
    let verdict_with = |label: &str, bits: usize| {
        let leaf = key(label, bits);
        let spec = Spec {
            public: leaf.to_public_key(),
            ..leaf_spec()
        };
        verdict(&note_with_certificate(&spec, &leaf), &anchors())
    };

    assert_eq!(
        verdict_with("test 4096-bit leaf", 4096),
        valid_for(ISSUER_CNPJ)
    );
    assert_eq!(
        verdict_with("test 4097-bit leaf", 4097),
        invalid(SignatureProblem::BadSignature)
    );
}

#[test]
fn the_san_must_hold_exactly_one_identity_of_the_issuer() {
    let two_identities = Spec {
        names: vec![e_cnpj(ISSUER_CNPJ), e_cpf(FARMER_CPF)],
        ..leaf_spec()
    };
    let two_cnpjs = Spec {
        names: vec![e_cnpj(ISSUER_CNPJ), e_cnpj(ISSUER_CNPJ)],
        ..leaf_spec()
    };
    let neither = Spec {
        names: vec![
            responsible(OTHER_CPF),
            GeneralName::Rfc822Name(
                x509_cert::der::asn1::Ia5String::new("nfe@example.com").unwrap(),
            ),
        ],
        ..leaf_spec()
    };
    let no_san = Spec {
        names: Vec::new(),
        ..leaf_spec()
    };
    let malformed_cnpj = Spec {
        names: vec![e_cnpj("1122233300018")],
        ..leaf_spec()
    };
    let other_company = Spec {
        names: vec![e_cnpj(OTHER_CNPJ)],
        ..leaf_spec()
    };
    let e_cpf_for_a_company = e_cpf_leaf(FARMER_CPF);

    for spec in [
        two_identities,
        two_cnpjs,
        neither,
        no_san,
        malformed_cnpj,
        other_company,
        e_cpf_for_a_company,
    ] {
        assert_eq!(
            verdict(&note_with_certificate(&spec, &keys().leaf), &anchors()),
            invalid(SignatureProblem::SignerNotIssuer),
            "{:?}",
            spec.names
        );
    }
    let e_cnpj_for_a_producer = sign_with(
        &processed_unsigned(&farmer_info()),
        &keys().leaf,
        &pki().leaf,
        &Template::nfe(),
    );
    assert_eq!(
        verdict(&e_cnpj_for_a_producer.xml, &anchors()),
        invalid(SignatureProblem::SignerNotIssuer)
    );
}

// ---------------------------------------------------------------------------------------------
// Tamper cases (each DigestMismatch or BadSignature, never Valid)
// ---------------------------------------------------------------------------------------------

fn assert_tampered(xml: &str, expected: SignatureProblem, case: &str) {
    match read_verified(xml.as_bytes(), &anchors()) {
        Ok((_, verdict)) => assert_eq!(verdict, invalid(expected), "{case}"),
        Err(error) => panic!("{case}: the tampered note should still read, got {error:?}"),
    }
}

fn once(xml: &str, from: &str, to: &str) -> String {
    assert!(xml.contains(from), "{from}");
    xml.replacen(from, to, 1)
}

#[test]
fn changing_any_field_the_reader_reads_is_a_digest_mismatch() {
    let xml = signed_processed();
    let cases = [
        ("vNF", "<vNF>21960.5</vNF>", "<vNF>21960.6</vNF>"),
        (
            "emit CNPJ",
            &format!("<CNPJ>{ISSUER_CNPJ}</CNPJ>") as &str,
            &format!("<CNPJ>{HEAD_OFFICE_BRANCH}</CNPJ>") as &str,
        ),
        (
            "dest CNPJ",
            &format!("<CNPJ>{RECIPIENT_CNPJ}</CNPJ>"),
            &format!("<CNPJ>{OTHER_CNPJ}</CNPJ>"),
        ),
        (
            "dest CPF",
            &format!("<CNPJ>{RECIPIENT_CNPJ}</CNPJ>"),
            &format!("<CPF>{OTHER_CPF}</CPF>"),
        ),
        ("nNF", "<nNF>1234</nNF>", "<nNF>1235</nNF>"),
        ("serie", "<serie>1</serie>", "<serie>2</serie>"),
        (
            "dhEmi",
            "<dhEmi>2026-10-01T22:30:00",
            "<dhEmi>2026-10-01T22:31:00",
        ),
        (
            "tpAmb",
            "<tpNF>1</tpNF><tpAmb>1</tpAmb>",
            "<tpNF>1</tpNF><tpAmb>2</tpAmb>",
        ),
        ("mod", "<mod>55</mod>", "<mod>65</mod>"),
        ("tpNF", "<tpNF>1</tpNF>", "<tpNF>0</tpNF>"),
        (
            "first vDup",
            "<vDup>10980.25</vDup></dup>\n        <dup>",
            "<vDup>10980.26</vDup></dup>\n        <dup>",
        ),
        (
            "last vDup",
            "<vDup>10980.25</vDup></dup>\n      </cobr>",
            "<vDup>10980.24</vDup></dup>\n      </cobr>",
        ),
        (
            "first dVenc",
            "<dVenc>2026-11-01</dVenc>",
            "<dVenc>2026-11-02</dVenc>",
        ),
        (
            "last dVenc",
            "<dVenc>2026-12-01</dVenc>",
            "<dVenc>2026-12-02</dVenc>",
        ),
        (
            "emit xNome",
            "Cerealista Boa Safra Ltda",
            "Cerealista Boa Safra Ltdb",
        ),
        ("dest xNome", "Fazenda Dois Irmãos", "Fazenda Dois Irmãoz"),
        (
            "xFant",
            "<xFant>Boa Safra</xFant>",
            "<xFant>Boa Safrb</xFant>",
        ),
        ("emit IE", "<IE>9012345678</IE>", "<IE>9012345679</IE>"),
        ("dest IE", "<IE>ISENTO</IE>", "<IE>ISENTA</IE>"),
        ("emit street", "Rua das Flores", "Rua das Florez"),
        ("emit number", "<nro>100</nro>", "<nro>101</nro>"),
        ("emit zip", "<CEP>80010000</CEP>", "<CEP>80010001</CEP>"),
        (
            "emit phone",
            "<fone>4133334444</fone>",
            "<fone>4133334445</fone>",
        ),
        (
            "dest city",
            "<xMun>Cascavel</xMun>",
            "<xMun>Cascavem</xMun>",
        ),
        (
            "dest city code",
            "<cMun>4104808</cMun>",
            "<cMun>4104809</cMun>",
        ),
        ("whitespace", "<ide><cUF>", "<ide> <cUF>"),
    ];
    for (case, from, to) in cases {
        assert_tampered(
            &once(&xml, from, to),
            SignatureProblem::DigestMismatch,
            case,
        );
    }
}

#[test]
fn changing_the_signed_info_the_digest_value_or_the_signature_value_is_caught() {
    let xml = signed_processed();
    let parsed = Xml::parse(&xml).unwrap();
    let digest = find(&parsed, "DigestValue").text().unwrap().to_string();
    let value = find(&parsed, "SignatureValue").text().unwrap().to_string();
    let flip = |text: &str| {
        let first = if text.starts_with('A') { 'B' } else { 'A' };
        format!("{first}{}", &text[1..])
    };

    assert_tampered(
        &once(
            &xml,
            "<SignedInfo><CanonicalizationMethod",
            "<SignedInfo> <CanonicalizationMethod",
        ),
        SignatureProblem::BadSignature,
        "SignedInfo",
    );
    assert_tampered(
        &once(&xml, "<SignedInfo>", "<SignedInfo Id=\"x\">"),
        SignatureProblem::BadSignature,
        "SignedInfo attribute",
    );
    assert_tampered(
        &once(
            &xml,
            &format!("<DigestValue>{digest}"),
            &format!("<DigestValue>{}", flip(&digest)),
        ),
        SignatureProblem::DigestMismatch,
        "DigestValue",
    );
    assert_tampered(
        &once(&xml, &value, &flip(&value)),
        SignatureProblem::BadSignature,
        "SignatureValue",
    );
    let longer = BASE64.encode(
        [0u8]
            .into_iter()
            .chain(BASE64.decode(&value).unwrap())
            .collect::<Vec<u8>>(),
    );
    assert_tampered(
        &once(&xml, &value, &longer),
        SignatureProblem::BadSignature,
        "SignatureValue longer than the modulus",
    );
}

#[test]
fn replacing_the_certificate_is_a_bad_signature() {
    let xml = signed_processed();
    let replacement = issue(&Spec {
        public: keys().other.to_public_key(),
        ..leaf_spec()
    });
    let original = BASE64.encode(der(&pki().leaf));

    assert_tampered(
        &once(&xml, &original, &BASE64.encode(der(&replacement))),
        SignatureProblem::BadSignature,
        "certificate",
    );
}

// ---------------------------------------------------------------------------------------------
// Signature wrapping (each Malformed or ReferenceMismatch; a document the reader refuses is
// refused before any verdict, which is stronger)
// ---------------------------------------------------------------------------------------------

#[derive(Debug)]
enum Outcome {
    Refused,
    Verdict(SignatureVerdict),
}

fn outcome(xml: &str) -> Outcome {
    match read_verified(xml.as_bytes(), &anchors()) {
        Ok((_, verdict)) => Outcome::Verdict(verdict),
        Err(DomainError::Invalid { field: "xml", .. }) => Outcome::Refused,
        Err(other) => panic!("unexpected error {other:?}"),
    }
}

fn assert_wrapped(xml: &str, case: &str) {
    match outcome(xml) {
        Outcome::Refused => {}
        Outcome::Verdict(SignatureVerdict::Invalid(
            SignatureProblem::Malformed | SignatureProblem::ReferenceMismatch,
        )) => {}
        other => {
            panic!("{case}: expected Malformed, ReferenceMismatch or a refusal, got {other:?}")
        }
    }
}

#[test]
fn a_second_infnfe_anywhere_is_never_verified() {
    let key = the_key();
    let xml = signed_processed();
    let copy = info(&key);
    let foreign = copy.replace("<infNFe ", "<infNFe xmlns=\"urn:evil\" ");
    let signature_start = xml.find("<Signature").unwrap();
    let cases = [
        (
            "before, same namespace",
            once(&xml, "<NFe xmlns", &format!("{copy}<NFe xmlns")),
        ),
        (
            "after, same namespace",
            once(&xml, "</NFe>", &format!("</NFe>{copy}")),
        ),
        (
            "inside NFe before",
            once(&xml, "<infNFe ", &format!("{copy}<infNFe ")),
        ),
        (
            "another namespace",
            once(&xml, "</NFe>", &format!("</NFe>{foreign}")),
        ),
        (
            "inside a foreign element",
            once(
                &xml,
                "</NFe>",
                &format!("</NFe><wrap xmlns=\"urn:evil\">{copy}</wrap>"),
            ),
        ),
        (
            "inside Signature/Object",
            once(
                &xml,
                "</KeyInfo>",
                &format!("</KeyInfo><Object>{copy}</Object>"),
            ),
        ),
        (
            "unsigned copy first",
            format!("{}{}", &xml[..signature_start], &xml[signature_start..]).replacen(
                "<NFe xmlns",
                &format!("<NFe xmlns=\"{NFE_NS}\">{copy}</NFe><NFe xmlns"),
                1,
            ),
        ),
        (
            "nfeProc with two NFe",
            once(
                &xml,
                "</NFe>",
                &format!(
                    "</NFe><NFe xmlns=\"{NFE_NS}\">{}</NFe>",
                    info(&nfe_key(ISSUER_CNPJ, 99))
                ),
            ),
        ),
    ];
    for (case, wrapped) in cases {
        assert_wrapped(&wrapped, case);
    }
}

#[test]
fn a_duplicate_id_in_any_spelling_or_namespace_is_a_reference_mismatch() {
    let key = the_key();
    let xml = signed_processed();
    let id = format!("NFe{key}");
    for (case, attribute) in [
        ("Id", format!("Id=\"{id}\"")),
        ("ID", format!("ID=\"{id}\"")),
        ("id", format!("id=\"{id}\"")),
        ("x:Id", format!("xmlns:x=\"urn:x\" x:Id=\"{id}\"")),
        ("xml:id", format!("xml:id=\"{id}\"")),
    ] {
        let wrapped = once(&xml, "<protNFe ", &format!("<protNFe {attribute} "));
        assert_eq!(
            verdict(&wrapped, &anchors()),
            invalid(SignatureProblem::ReferenceMismatch),
            "{case}"
        );
    }
    let on_signature = once(&xml, "<Signature ", &format!("<Signature Id=\"{id}\" "));
    assert_eq!(
        verdict(&on_signature, &anchors()),
        invalid(SignatureProblem::ReferenceMismatch)
    );
}

#[test]
fn a_reference_to_anything_but_the_located_node_is_a_reference_mismatch() {
    let key = the_key();
    let xml = signed_processed();
    let uri = format!("URI=\"#NFe{key}\"");
    let elsewhere = once(&xml, "<protNFe ", "<protNFe Id=\"other\" ");
    for (case, document, replacement) in [
        (
            "another element",
            elsewhere.as_str(),
            "URI=\"#other\"".to_string(),
        ),
        ("empty", xml.as_str(), "URI=\"\"".to_string()),
        (
            "xpointer root",
            xml.as_str(),
            "URI=\"#xpointer(/)\"".to_string(),
        ),
        (
            "xpointer id",
            xml.as_str(),
            format!("URI=\"#xpointer(id('NFe{key}'))\""),
        ),
        (
            "external http",
            xml.as_str(),
            format!("URI=\"http://evil.example/n.xml#NFe{key}\""),
        ),
        (
            "external file",
            xml.as_str(),
            "URI=\"file:///etc/passwd\"".to_string(),
        ),
        ("no hash", xml.as_str(), format!("URI=\"NFe{key}\"")),
        ("missing", xml.as_str(), String::new()),
    ] {
        assert_eq!(
            verdict(&once(document, &uri, &replacement), &anchors()),
            invalid(SignatureProblem::ReferenceMismatch),
            "{case}"
        );
    }
}

#[test]
fn a_repeated_moved_or_foreign_signature_is_malformed() {
    let xml = signed_processed();
    let parsed = Xml::parse(&xml).unwrap();
    let signature = &xml[find(&parsed, "Signature").range()];
    let reference = &xml[find(&parsed, "Reference").range()];
    let without = xml.replacen(signature, "", 1);

    let cases = [
        (
            "two References",
            once(&xml, "</SignedInfo>", &format!("{reference}</SignedInfo>")),
        ),
        (
            "two Signatures",
            once(&xml, "</NFe>", &format!("{signature}</NFe>")),
        ),
        (
            "Signature inside infNFe",
            once(&without, "</infNFe>", &format!("{signature}</infNFe>")),
        ),
        (
            "Signature under nfeProc",
            once(&without, "</nfeProc>", &format!("{signature}</nfeProc>")),
        ),
        (
            "Signature in another namespace",
            xml.replacen(
                &format!("<Signature xmlns=\"{DSIG_NS}\""),
                "<Signature xmlns=\"urn:evil\"",
                1,
            ),
        ),
        (
            "Signature with Object",
            once(&xml, "</KeyInfo>", "</KeyInfo><Object>x</Object>"),
        ),
        (
            "two certificates",
            once(
                &xml,
                "</X509Data>",
                "<X509Certificate>AAAA</X509Certificate></X509Data>",
            ),
        ),
        (
            "no KeyInfo",
            xml.replacen(&xml[find(&parsed, "KeyInfo").range()], "", 1),
        ),
        (
            "text in SignedInfo",
            once(&xml, "<SignedInfo>", "<SignedInfo>text"),
        ),
        (
            "foreign element in SignedInfo",
            once(&xml, "<SignedInfo>", "<SignedInfo><x xmlns=\"urn:x\"/>"),
        ),
        ("bad base64", once(&xml, "<DigestValue>", "<DigestValue>*")),
        (
            "oversized base64",
            once(
                &xml,
                "<X509Certificate>",
                &format!("<X509Certificate>{}", "A".repeat(MAX_BASE64)),
            ),
        ),
        (
            "element in a value",
            once(&xml, "<DigestValue>", "<DigestValue><b/>"),
        ),
    ];
    for (case, wrapped) in cases {
        assert_wrapped(&wrapped, case);
        assert!(
            !matches!(
                outcome(&wrapped),
                Outcome::Verdict(SignatureVerdict::Valid { .. })
            ),
            "{case}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Algorithms (each UnsupportedAlgorithm with nothing canonicalized)
// ---------------------------------------------------------------------------------------------

fn canonicalizations_during(run: impl FnOnce()) -> usize {
    let before = CANONICALIZATIONS.with(std::cell::Cell::get);
    run();
    CANONICALIZATIONS.with(std::cell::Cell::get) - before
}

#[test]
fn only_the_listed_nfe_algorithms_are_accepted_and_nothing_else_runs() {
    let xml = signed_processed();
    let transforms = format!(
        "<Transforms><Transform Algorithm=\"{ENVELOPED}\"/><Transform Algorithm=\"{C14N}\"/></Transforms>"
    );
    let with_transforms = |replacement: &str| once(&xml, &transforms, replacement);
    let method = |from: &str, to: &str| {
        once(
            &xml,
            &format!("Algorithm=\"{from}\""),
            &format!("Algorithm=\"{to}\""),
        )
    };
    let xslt = "<Transform Algorithm=\"http://www.w3.org/TR/1999/REC-xslt-19991116\"><xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" version=\"1.0\"><xsl:template match=\"/\"><x/></xsl:template></xsl:stylesheet></Transform>";
    let xpath = "<Transform Algorithm=\"http://www.w3.org/TR/1999/REC-xpath-19991116\"><XPath>not(ancestor-or-self::infNFe)</XPath></Transform>";
    let cases = [
        (
            "XSLT",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{ENVELOPED}\"/>{xslt}</Transforms>"
            )),
        ),
        (
            "XPath",
            with_transforms(&format!(
                "<Transforms>{xpath}<Transform Algorithm=\"{C14N}\"/></Transforms>"
            )),
        ),
        (
            "XPath filter 2",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{ENVELOPED}\"/><Transform Algorithm=\"http://www.w3.org/2002/06/xmldsig-filter2\"/></Transforms>"
            )),
        ),
        (
            "base64",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{ENVELOPED}\"/><Transform Algorithm=\"http://www.w3.org/2000/09/xmldsig#base64\"/></Transforms>"
            )),
        ),
        (
            "no enveloped",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{C14N}\"/></Transforms>"
            )),
        ),
        ("no transforms", with_transforms("")),
        (
            "reversed",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{C14N}\"/><Transform Algorithm=\"{ENVELOPED}\"/></Transforms>"
            )),
        ),
        (
            "three transforms",
            with_transforms(&format!(
                "<Transforms><Transform Algorithm=\"{ENVELOPED}\"/><Transform Algorithm=\"{C14N}\"/><Transform Algorithm=\"{C14N}\"/></Transforms>"
            )),
        ),
        (
            "transform without algorithm",
            with_transforms(&format!(
                "<Transforms><Transform/><Transform Algorithm=\"{C14N}\"/></Transforms>"
            )),
        ),
        (
            "HMAC",
            once(
                &xml,
                &format!("<SignatureMethod Algorithm=\"{RSA_SHA1}\"/>"),
                "<SignatureMethod Algorithm=\"http://www.w3.org/2000/09/xmldsig#hmac-sha1\"><HMACOutputLength>40</HMACOutputLength></SignatureMethod>",
            ),
        ),
        (
            "HMAC without length",
            method(RSA_SHA1, "http://www.w3.org/2000/09/xmldsig#hmac-sha1"),
        ),
        (
            "DSA",
            method(RSA_SHA1, "http://www.w3.org/2000/09/xmldsig#dsa-sha1"),
        ),
        (
            "ECDSA",
            method(
                RSA_SHA1,
                "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256",
            ),
        ),
        (
            "RSA-MD5",
            method(RSA_SHA1, "http://www.w3.org/2001/04/xmldsig-more#rsa-md5"),
        ),
        (
            "MD5 digest",
            method(SHA1, "http://www.w3.org/2001/04/xmldsig-more#md5"),
        ),
        (
            "unknown canonicalization",
            once(
                &xml,
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}\"/>"),
                "<CanonicalizationMethod Algorithm=\"urn:unknown\"/>",
            ),
        ),
        (
            "C14N with comments",
            once(
                &xml,
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}\"/>"),
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}#WithComments\"/>"),
            ),
        ),
        (
            "exclusive C14N",
            once(
                &xml,
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}\"/>"),
                "<CanonicalizationMethod Algorithm=\"http://www.w3.org/2001/10/xml-exc-c14n#\"/>",
            ),
        ),
        (
            "C14N 1.1",
            once(
                &xml,
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}\"/>"),
                "<CanonicalizationMethod Algorithm=\"http://www.w3.org/2006/12/xml-c14n11\"/>",
            ),
        ),
        (
            "canonicalization with parameters",
            once(
                &xml,
                &format!("<CanonicalizationMethod Algorithm=\"{C14N}\"/>"),
                &format!(
                    "<CanonicalizationMethod Algorithm=\"{C14N}\"><x/></CanonicalizationMethod>"
                ),
            ),
        ),
        ("rsa-sha1 with sha256", method(SHA1, SHA256)),
        ("rsa-sha256 with sha1", method(RSA_SHA1, RSA_SHA256)),
        (
            "sha512 digest",
            method(SHA1, "http://www.w3.org/2001/04/xmlenc#sha512"),
        ),
        (
            "upper case URI",
            method(SHA1, "HTTP://WWW.W3.ORG/2000/09/XMLDSIG#SHA1"),
        ),
    ];
    for (case, altered) in cases {
        let runs = canonicalizations_during(|| {
            assert_eq!(
                verdict(&altered, &anchors()),
                invalid(SignatureProblem::UnsupportedAlgorithm),
                "{case}"
            );
        });
        assert_eq!(runs, 0, "{case}: nothing may be canonicalized");
    }
    assert!(
        canonicalizations_during(|| {
            verdict(&xml, &anchors());
        }) >= 2
    );
}

// ---------------------------------------------------------------------------------------------
// C14N inside real notes (signed, then verified)
// ---------------------------------------------------------------------------------------------

#[test]
fn notes_exercising_c14n_edge_cases_still_verify() {
    let key = the_key();
    let base = info(&key);
    let infos = [
        (
            "comment and whitespace inside infNFe",
            base.replace("<ide>", "<!-- emitido pelo sistema -->\n\t <ide>")
                .replace("</emit>", "</emit>\r\n   "),
        ),
        (
            "tab, newline and CR references in attributes",
            base.replace(
                "</cobr>",
                "</cobr><infAdic><obsCont xCampo=\"a&#9;b&#10;c&#13;d\"><xTexto>x</xTexto></obsCont></infAdic>",
            ),
        ),
        (
            "CR, greater-than and ampersand in text",
            base.replace("<xFant>Boa Safra</xFant>", "<xFant>Boa &amp; Safra &gt; 1&#xD;</xFant>"),
        ),
        (
            "CDATA",
            base.replace("<xFant>Boa Safra</xFant>", "<xFant><![CDATA[Boa <Safra> & Cia]]></xFant>"),
        ),
        (
            "a default namespace undeclared inside infNFe",
            base.replace("</cobr>", "</cobr><extra xmlns=\"\"><x a=\"1\"/></extra>"),
        ),
        (
            "attributes out of order and single quotes",
            base.replace("<infNFe Id=", "<infNFe versao='4.00' b='2' Id=").replace(" versao=\"4.00\">", ">"),
        ),
    ];
    for (case, note) in infos {
        let signed = signed_with_protocol(&note, &key);
        assert_eq!(
            verdict(&signed, &anchors()),
            valid_for(ISSUER_CNPJ),
            "{case}"
        );
    }

    let wrappers = [
        (
            "inherited xml: attributes",
            processed_unsigned(&base).replace("<NFe xmlns=", "<NFe xml:lang=\"pt-BR\" xmlns="),
        ),
        (
            "unused prefixed namespaces on ancestors",
            processed_unsigned(&base).replace(
                "<nfeProc xmlns=",
                "<nfeProc xmlns:u=\"urn:unused\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns=",
            ),
        ),
    ];
    for (case, unsigned) in wrappers {
        let signed = with_protocol(&sign(&unsigned), &key);
        assert_eq!(
            verdict(&signed, &anchors()),
            valid_for(ISSUER_CNPJ),
            "{case}"
        );
        let without_context = signed
            .replace(" xml:lang=\"pt-BR\"", "")
            .replace(" xmlns:u=\"urn:unused\"", "");
        assert_eq!(
            verdict(&without_context, &anchors()),
            invalid(SignatureProblem::DigestMismatch),
            "{case}: the context is part of the inclusive canonical form"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Issue date (M7) and shape
// ---------------------------------------------------------------------------------------------

#[test]
fn a_key_whose_aamm_is_not_the_month_of_dh_emi_is_malformed() {
    let key = the_key();
    for (case, note) in [
        (
            "next month",
            info(&key).replace(
                "<dhEmi>2026-10-01T22:30:00-03:00",
                "<dhEmi>2026-11-01T22:30:00-03:00",
            ),
        ),
        (
            "previous year",
            info(&key).replace(
                "<dhEmi>2026-10-01T22:30:00-03:00",
                "<dhEmi>2025-10-01T22:30:00-03:00",
            ),
        ),
        (
            "dEmi only",
            info(&key).replace(
                "<dhEmi>2026-10-01T22:30:00-03:00</dhEmi>",
                "<dEmi>2026-10-01</dEmi>",
            ),
        ),
    ] {
        let signed = signed_with_protocol(&note, &key);
        assert_eq!(
            verdict(&signed, &anchors()),
            invalid(SignatureProblem::Malformed),
            "{case}"
        );
    }
    // The month is the one written with its own offset: 31 Oct 23:30 at -03:00 is October.
    let late = info(&key).replace(
        "<dhEmi>2026-10-01T22:30:00-03:00",
        "<dhEmi>2026-10-31T23:30:00-03:00",
    );
    let late_leaf = Spec {
        until: "2027-01-01T00:00:00Z",
        ..leaf_spec()
    };
    let signed = with_protocol(
        &sign_with(
            &processed_unsigned(&late),
            &keys().leaf,
            &issue(&late_leaf),
            &Template::nfe(),
        ),
        &key,
    );
    assert_eq!(verdict(&signed, &anchors()), valid_for(ISSUER_CNPJ));
}

// ---------------------------------------------------------------------------------------------
// Verdict policy and anchors (H1, M1)
// ---------------------------------------------------------------------------------------------

#[test]
fn without_a_checked_chain_a_valid_signature_is_only_valid_unchained() {
    let verdict = verdict(&signed_processed(), &TrustAnchors::empty());

    assert_eq!(
        verdict,
        SignatureVerdict::Valid {
            signer: Document::new(ISSUER_CNPJ).unwrap(),
            chain: ChainTrust::Unchecked,
        }
    );
    assert!(
        !verdict.is_valid(),
        "confirm-to-keep path for import and attachments"
    );
    assert_eq!(verdict.code(), "valid_unchained");
    assert_eq!(verdict.stored(), "valid_unchained");
}

#[test]
fn anchors_that_are_empty_or_do_not_parse_refuse_to_build() {
    let pki = pki();
    let root = der(&pki.root);
    let ca = der(&pki.ca);
    let root_pem = pki.root.to_pem(LineEnding::LF).unwrap();
    let ca_pem = pki.ca.to_pem(LineEnding::LF).unwrap();
    let mut trailing = ca.clone();
    trailing.push(0);

    assert!(TrustAnchors::from_der(&[], &[&ca]).is_err());
    assert!(TrustAnchors::from_der(&[&root], &[]).is_err());
    assert!(TrustAnchors::from_der(&[&root], &[&[0x30, 0x00]]).is_err());
    assert!(TrustAnchors::from_der(&[&root], &[&trailing]).is_err());
    assert!(TrustAnchors::from_der(&[b"-----BEGIN CERTIFICATE-----"], &[&ca]).is_err());
    assert!(TrustAnchors::from_pem(&[], &[&ca_pem]).is_err());
    assert!(TrustAnchors::from_pem(&[&root_pem], &[]).is_err());
    assert!(TrustAnchors::from_pem(&[&root_pem], &["not a certificate"]).is_err());
    assert_eq!(
        TrustAnchors::from_der(&[&root], &[]).unwrap_err(),
        "the trust anchors hold no intermediate certificate"
    );

    let built = TrustAnchors::from_pem(&[&root_pem], &[&ca_pem]).unwrap();
    assert!(!built.is_empty());
    assert_eq!(built.roots().collect::<Vec<_>>(), [root.as_slice()]);
    assert_eq!(built.intermediates().count(), 1);
    assert_eq!(
        format!("{built:?}"),
        "TrustAnchors { roots: 1, intermediates: 1, legacy_sha1_root: false }"
    );
    assert!(TrustAnchors::empty().is_empty());
}

fn bundle_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fiscal/certs/icp-brasil")
}

fn pem_files(dir: &std::path::Path) -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "pem"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

fn bundled_anchors() -> TrustAnchors {
    let roots = pem_files(&bundle_dir());
    let intermediates = pem_files(&bundle_dir().join("acs"));
    let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
    let intermediates: Vec<&str> = intermediates.iter().map(String::as_str).collect();
    TrustAnchors::from_pem(&roots, &intermediates).unwrap()
}

#[test]
fn the_bundled_icp_brasil_roots_and_intermediates_load_and_link() {
    let anchors = bundled_anchors();
    assert_eq!(anchors.roots().count(), 5);
    assert!(anchors.intermediates().count() >= 150);

    let all: Vec<Certificate> = anchors
        .roots()
        .chain(anchors.intermediates())
        .map(|der| Certificate::from_der(der).unwrap())
        .collect();
    for intermediate in anchors.intermediates() {
        let certificate = Certificate::from_der(intermediate).unwrap();
        let issuer = &certificate.tbs_certificate.issuer;
        assert!(
            all.iter()
                .any(|candidate| same_name(&candidate.tbs_certificate.subject, issuer)),
            "{} has no issuer in the bundle",
            certificate.tbs_certificate.subject
        );
        assert!(
            !same_name(&certificate.tbs_certificate.subject, issuer),
            "a self-signed certificate is not an intermediate"
        );
    }
    // Every intermediate is reached from a bundled root with the verifier's own path building
    // (signatures, cA, pathLen, keyCertSign, validity), at a moment inside its own validity.
    let mut unreachable = Vec::new();
    for intermediate in anchors.intermediates() {
        let certificate = Certificate::from_der(intermediate).unwrap();
        let validity = &certificate.tbs_certificate.validity;
        let start = validity.not_before.to_unix_duration().as_secs();
        let end = validity.not_after.to_unix_duration().as_secs();
        let middle = i64::try_from(start / 2 + end / 2).unwrap();
        let at = chrono::DateTime::from_timestamp(middle, 0)
            .unwrap()
            .fixed_offset();
        if !reaches_root(&certificate, 1, &at, &anchors, &mut 0) {
            unreachable.push(certificate.tbs_certificate.subject.to_string());
        }
    }
    assert!(
        unreachable.is_empty(),
        "intermediates the verifier cannot reach: {unreachable:#?}"
    );
    // A note signed under the test PKI is untrusted against the real bundle.
    assert_eq!(
        verdict(&signed_processed(), &anchors),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn a_forged_protocol_line_is_not_shown_as_matching() {
    let key = the_key();
    let signed = sign(&processed_unsigned(&info(&key)));
    let genuine = with_protocol(&signed, &key);
    let wrong_digest = signed.xml.replace(
        PROTOCOL_SLOT,
        &protocol(&key, "AAAAAAAAAAAAAAAAAAAAAAAAAAA="),
    );
    let other_note = signed.xml.replace(
        PROTOCOL_SLOT,
        &protocol(&nfe_key(ISSUER_CNPJ, 4321), &signed.digest),
    );

    let (data, verdict_genuine) = read_verified(genuine.as_bytes(), &anchors()).unwrap();
    assert!(verdict_genuine.is_valid());
    assert!(data.protocol.unwrap().is_shown());
    for forged in [wrong_digest, other_note] {
        let (data, verdict) = read_verified(forged.as_bytes(), &anchors()).unwrap();
        assert!(
            verdict.is_valid(),
            "the protocol is outside the signed node"
        );
        assert!(!data.protocol.unwrap().is_shown());
    }
}

// ---------------------------------------------------------------------------------------------
// Real authorized notes (outside the repository)
// ---------------------------------------------------------------------------------------------

const REAL_FIXTURES: &str = "NFE_REAL_FIXTURES_DIR";

#[test]
fn real_authorized_notes_verify_against_the_bundled_icp_brasil_chain() {
    let Some(dir) = std::env::var_os(REAL_FIXTURES).map(std::path::PathBuf::from) else {
        eprintln!(
            "SKIPPED: {REAL_FIXTURES} is not set. Point it at a folder of real authorized NF-e XMLs \
             outside the repository (e.g. /srv/www/scvc-sistemas/inbox/private/nfe-fixtures/)."
        );
        return;
    };
    if !dir.is_dir() {
        eprintln!(
            "SKIPPED: {REAL_FIXTURES}={} is not a folder.",
            dir.display()
        );
        return;
    }
    let anchors = bundled_anchors();
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        })
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "{} holds no .xml file", dir.display());

    let mut failures = Vec::new();
    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        match read_verified(&bytes, &anchors) {
            Ok((data, verdict)) => {
                eprintln!("{name}: {}", verdict.code());
                if !verdict.is_valid() {
                    failures.push(format!("{name}: {}", verdict.code()));
                    continue;
                }
                let text = String::from_utf8(bytes).unwrap();
                let total = format!("<vNF>{}", data.total / 100);
                let tampered = text.replacen(&total, &format!("<vNF>{}", data.total / 100 + 1), 1);
                if tampered != text {
                    let tampered_verdict = read_verified(tampered.as_bytes(), &anchors)
                        .ok()
                        .map(|(_, verdict)| verdict.code());
                    if tampered_verdict != Some("digest_mismatch") {
                        failures.push(format!("{name}: tampered vNF gave {tampered_verdict:?}"));
                    }
                }
            }
            Err(error) => failures.push(format!("{name}: refused {error:?}")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_hostile_xml_set_is_refused_by_read_verified_with_real_anchors_before_any_verdict() {
    // The signed note writes `<NFe xmlns=...>`, so a hostile edit keyed on S0a's bare `<NFe>`
    // is applied here to that spelling; the set is otherwise the reader's own.
    let valid = signed_processed().replace(&format!("<NFe xmlns=\"{NFE_NS}\">"), "<NFe>");
    assert_eq!(verdict(&valid, &anchors()), valid_for(ISSUER_CNPJ));
    for (case, hostile) in super::tests::hostile_set(&valid) {
        assert_ne!(hostile, valid.as_bytes(), "{case} changed nothing");
        let started = Instant::now();
        assert!(
            matches!(
                read_verified(&hostile, &anchors()),
                Err(DomainError::Invalid { field: "xml", .. })
            ),
            "{case}"
        );
        assert!(started.elapsed() < Duration::from_secs(1), "{case}");
    }
}

// ---------------------------------------------------------------------------------------------
// An expired root anchors only notes issued while it was valid (ADR 0018 Erratum 2)
// ---------------------------------------------------------------------------------------------

fn key_issued(year_month: &str, number: u32) -> String {
    let body = format!("41{year_month}{ISSUER_CNPJ}55001{number:09}1{number:08}");
    format!("{body}{}", check_digit(body.as_bytes()))
}

#[test]
fn an_old_root_anchors_a_note_issued_while_it_was_valid_and_not_after() {
    const OLD_ROOT: &str = "CN=AC Raiz Teste Antiga,OU=Testes,O=ICP-Brasil,C=BR";
    const OLD_CA: &str = "CN=AC Teste Antiga,OU=Testes,O=ICP-Brasil,C=BR";
    let old_root = Spec {
        serial: 30,
        subject: OLD_ROOT.to_string(),
        issuer: OLD_ROOT.to_string(),
        public: keys().other.to_public_key(),
        signer: keys().other.clone(),
        from: "2015-01-01T00:00:00Z",
        until: "2021-01-01T00:00:00Z",
        ..root_spec()
    };
    // The CA and the leaf stay valid in 2022, so only the root's expiry decides.
    let old_ca = Spec {
        serial: 31,
        subject: OLD_CA.to_string(),
        issuer: OLD_ROOT.to_string(),
        public: keys().ca.to_public_key(),
        signer: keys().other.clone(),
        from: "2016-01-01T00:00:00Z",
        until: "2024-01-01T00:00:00Z",
        ..ca_spec()
    };
    let leaf = Spec {
        issuer: OLD_CA.to_string(),
        signer: keys().ca.clone(),
        from: "2018-01-01T00:00:00Z",
        until: "2023-12-31T00:00:00Z",
        ..leaf_spec()
    };
    let leaf = issue(&leaf);
    let anchors = TrustAnchors::from_der(
        &[&der(&pki().root), &der(&issue(&old_root))],
        &[&der(&pki().ca), &der(&issue(&old_ca))],
    )
    .unwrap();
    let note = |year_month: &str, issued_at: &str| {
        let key = key_issued(year_month, 501);
        let body = info(&key).replace("2026-10-01T22:30:00-03:00", issued_at);
        with_protocol(
            &sign_with(
                &processed_unsigned(&body),
                &keys().leaf,
                &leaf,
                &Template::nfe(),
            ),
            &key,
        )
    };

    assert_eq!(
        verdict(&note("1906", "2019-06-10T10:00:00-03:00"), &anchors),
        valid_for(ISSUER_CNPJ)
    );
    assert_eq!(
        verdict(&note("2203", "2022-03-10T10:00:00-03:00"), &anchors),
        invalid(SignatureProblem::UntrustedChain)
    );
    // Near the root's expiry (2021-01-01T00:00:00Z): one hour before is valid, one hour after
    // is not, both written in December 2020 at -03:00 (review CR-L1).
    assert_eq!(
        verdict(&note("2012", "2020-12-31T20:00:00-03:00"), &anchors),
        valid_for(ISSUER_CNPJ)
    );
    assert_eq!(
        verdict(&note("2012", "2020-12-31T22:00:00-03:00"), &anchors),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn of_the_signature_only_acs_exactly_the_raiz_v2_tree_is_reachable() {
    let signature = bundle_dir().join("../icp-brasil-signature");
    let roots: Vec<String> = pem_files(&bundle_dir())
        .into_iter()
        .chain(pem_files(&signature.join("roots")))
        .collect();
    let old_acs = pem_files(&signature.join("acs"));
    let intermediates: Vec<String> = pem_files(&bundle_dir().join("acs"))
        .into_iter()
        .chain(old_acs.iter().cloned())
        .collect();
    let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
    let intermediates: Vec<&str> = intermediates.iter().map(String::as_str).collect();
    let anchors = TrustAnchors::from_pem(&roots, &intermediates).unwrap();

    let mut reached = 0;
    for pem in &old_acs {
        let certificate = <Certificate as x509_cert::der::DecodePem>::from_pem(pem.trim()).unwrap();
        let validity = &certificate.tbs_certificate.validity;
        let start = validity.not_before.to_unix_duration().as_secs();
        let end = validity.not_after.to_unix_duration().as_secs();
        let at = chrono::DateTime::from_timestamp(i64::try_from(start / 2 + end / 2).unwrap(), 0)
            .unwrap()
            .fixed_offset();
        if reaches_root(&certificate, 1, &at, &anchors, &mut 0) {
            reached += 1;
            assert!(
                certificate
                    .tbs_certificate
                    .issuer
                    .to_string()
                    .contains("Raiz Brasileira v2")
                    || !certificate
                        .tbs_certificate
                        .issuer
                        .to_string()
                        .contains("Raiz"),
                "{}",
                certificate.tbs_certificate.subject
            );
        }
    }
    // Raiz v2's 79 ACs (sha512WithRSA); v1's 39 (SHA-1) and v6's 3 (Ed448) are not accepted.
    assert_eq!(reached, 79);

    // With the real Raiz v1 root pinned (Erratum 3), its 39 SHA-1 ACs are reachable on the
    // legacy path at an instant before the cutoff, and nothing else is.
    let legacy = anchors
        .clone()
        .with_legacy_sha1_root(RAIZ_V1_SHA256, true)
        .unwrap();
    let cutoff = chrono::DateTime::parse_from_rfc3339("2021-07-29T19:17:10Z")
        .unwrap()
        .timestamp();
    let mut legacy_reached = 0;
    for pem in &old_acs {
        let certificate = <Certificate as x509_cert::der::DecodePem>::from_pem(pem.trim()).unwrap();
        let validity = &certificate.tbs_certificate.validity;
        let start = i64::try_from(validity.not_before.to_unix_duration().as_secs()).unwrap();
        let end = i64::try_from(validity.not_after.to_unix_duration().as_secs()).unwrap();
        let at = (start / 2 + end / 2).min(cutoff - 86_400).max(start);
        let at = chrono::DateTime::from_timestamp(at, 0)
            .unwrap()
            .fixed_offset();
        if !reaches_root(&certificate, 1, &at, &legacy, &mut 0)
            && super::signature::reaches_legacy_root(&certificate, 1, &at, &legacy, &mut 0)
        {
            legacy_reached += 1;
        }
    }
    assert_eq!(legacy_reached, 39);
}

/// The SHA-256 of the real Raiz v1 DER, as pinned in `fiscal`.
const RAIZ_V1_SHA256: &str = "CBD8ED38D4A2D677D453D70DD8890AF4F6374CBA6299943F1AB3A6936C6FD795";

// ---------------------------------------------------------------------------------------------
// Review conditions: SSL/equipment leaves (SEC-M1) and roots that are not self-signed (SEC-L1 b)
// ---------------------------------------------------------------------------------------------

const SERVER_AUTH: &str = "1.3.6.1.5.5.7.3.1";
const CLIENT_AUTH: &str = "1.3.6.1.5.5.7.3.2";
const EMAIL_PROTECTION: &str = "1.3.6.1.5.5.7.3.4";
const CODE_SIGNING: &str = "1.3.6.1.5.5.7.3.3";

fn eku(purposes: &[&str]) -> Extension {
    let usage = x509_cert::ext::pkix::ExtendedKeyUsage(
        purposes
            .iter()
            .map(|oid| ObjectIdentifier::new_unwrap(oid))
            .collect(),
    );
    extension(
        ObjectIdentifier::new_unwrap("2.5.29.37"),
        false,
        usage.to_der().unwrap(),
    )
}

fn dns(name: &str) -> GeneralName {
    GeneralName::DnsName(x509_cert::der::asn1::Ia5String::new(name).unwrap())
}

#[test]
fn an_ssl_or_equipment_leaf_carrying_the_e_cnpj_is_never_valid() {
    let ssl_ev = Spec {
        names: vec![e_cnpj(ISSUER_CNPJ), dns("www.boasafra.com.br")],
        extra: vec![eku(&[SERVER_AUTH, CLIENT_AUTH])],
        ..leaf_spec()
    };
    let server_auth_only = Spec {
        extra: vec![eku(&[SERVER_AUTH])],
        ..leaf_spec()
    };
    let server_and_client = Spec {
        extra: vec![eku(&[CLIENT_AUTH, SERVER_AUTH])],
        ..leaf_spec()
    };
    let host_name_without_eku = Spec {
        names: vec![e_cnpj(ISSUER_CNPJ), dns("nfe.boasafra.com.br")],
        ..leaf_spec()
    };
    let ip_address = Spec {
        names: vec![
            e_cnpj(ISSUER_CNPJ),
            GeneralName::IpAddress(OctetString::new([10u8, 0, 0, 1]).unwrap()),
        ],
        ..leaf_spec()
    };
    let code_signing = Spec {
        extra: vec![eku(&[CODE_SIGNING])],
        ..leaf_spec()
    };

    for (case, spec) in [
        ("SSL-EV shaped", ssl_ev),
        ("serverAuth", server_auth_only),
        ("clientAuth and serverAuth", server_and_client),
        ("dNSName", host_name_without_eku),
        ("iPAddress", ip_address),
        ("codeSigning only", code_signing),
    ] {
        let xml = note_with_certificate(&spec, &keys().leaf);
        assert_eq!(
            verdict(&xml, &anchors()),
            invalid(SignatureProblem::UntrustedChain),
            "{case}"
        );
        assert!(!verdict(&xml, &TrustAnchors::empty()).is_valid(), "{case}");
    }

    for (case, purposes) in [
        ("clientAuth", &[CLIENT_AUTH][..]),
        ("emailProtection", &[EMAIL_PROTECTION][..]),
        (
            "clientAuth and emailProtection (e-CNPJ A1/A3)",
            &[CLIENT_AUTH, EMAIL_PROTECTION][..],
        ),
    ] {
        let spec = Spec {
            extra: vec![eku(purposes)],
            ..leaf_spec()
        };
        assert_eq!(
            verdict(&note_with_certificate(&spec, &keys().leaf), &anchors()),
            valid_for(ISSUER_CNPJ),
            "{case}"
        );
    }
}

#[test]
fn a_root_that_is_not_self_signed_is_refused() {
    let pki = pki();
    let ca_pem = pki.ca.to_pem(LineEnding::LF).unwrap();

    assert_eq!(
        TrustAnchors::from_der(&[&der(&pki.root), &der(&pki.ca)], &[&der(&pki.ca)]).unwrap_err(),
        "root certificate 1 is not self-signed"
    );
    assert!(TrustAnchors::from_pem(&[&ca_pem], &[&ca_pem]).is_err());
    assert!(TrustAnchors::from_der(&[&der(&pki.leaf)], &[&der(&pki.ca)]).is_err());
}

// ---------------------------------------------------------------------------------------------
// Legacy SHA-1 chain under the pinned Raiz v1 root (ADR 0018 Erratum 3)
// ---------------------------------------------------------------------------------------------

const MD5_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.4");
const V1_ROOT: &str = "CN=AC Raiz Teste v1,OU=Testes,O=ICP-Brasil,C=BR";
const V1_CA: &str = "CN=AC Teste v1 RFB,OU=Testes,O=ICP-Brasil,C=BR";

fn sha256_hex(der: &[u8]) -> String {
    sha2_v0_10::Sha256::digest(der)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The "v1" test root (RSA, expiring 2021-07-29 like the real one), a CA under it signing with
/// `algorithm`, and a leaf issued by that CA with `algorithm`. `ca_key` is the CA's key pair.
struct LegacyTree {
    root: Certificate,
    ca: Certificate,
    leaf: Certificate,
}

fn legacy_tree(
    root_until: &'static str,
    algorithm: ObjectIdentifier,
    ca_key: &PrivateKey,
    under_v2: bool,
) -> LegacyTree {
    let root = issue(&Spec {
        serial: 40,
        subject: V1_ROOT.to_string(),
        issuer: V1_ROOT.to_string(),
        public: keys().other.to_public_key(),
        signer: keys().other.clone(),
        from: "2008-07-29T00:00:00Z",
        until: root_until,
        algorithm: SHA1_WITH_RSA,
        ..root_spec()
    });
    let (issuer, issuer_key) = if under_v2 {
        (ROOT_NAME, keys().root.clone())
    } else {
        (V1_ROOT, keys().other.clone())
    };
    let ca = issue(&Spec {
        serial: 41,
        subject: V1_CA.to_string(),
        issuer: issuer.to_string(),
        public: ca_key.to_public_key(),
        signer: issuer_key,
        from: "2010-01-01T00:00:00Z",
        until: "2024-01-01T00:00:00Z",
        algorithm,
        ..ca_spec()
    });
    let leaf = issue(&Spec {
        serial: 42,
        issuer: V1_CA.to_string(),
        signer: ca_key.clone(),
        from: "2019-01-01T00:00:00Z",
        until: "2023-12-31T00:00:00Z",
        algorithm,
        ..leaf_spec()
    });
    LegacyTree { root, ca, leaf }
}

fn legacy_anchors(tree: &LegacyTree, allow: bool) -> TrustAnchors {
    TrustAnchors::from_der(
        &[&der(&pki().root), &der(&tree.root)],
        &[&der(&pki().ca), &der(&tree.ca)],
    )
    .unwrap()
    .with_legacy_sha1_root(&sha256_hex(&der(&tree.root)), allow)
    .unwrap()
}

fn legacy_note(tree: &LegacyTree, year_month: &str, issued_at: &str) -> String {
    let key = key_issued(year_month, 777);
    let body = info(&key).replace("2026-10-01T22:30:00-03:00", issued_at);
    with_protocol(
        &sign_with(
            &processed_unsigned(&body),
            &keys().leaf,
            &tree.leaf,
            &Template::nfe(),
        ),
        &key,
    )
}

const REAL_V1_UNTIL: &str = "2021-07-29T19:17:10Z";

#[test]
fn a_sha1_chain_under_the_pinned_v1_root_before_the_cutoff_is_valid_legacy_chain() {
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().ca, false);
    let legacy = verdict(
        &legacy_note(&tree, "1906", "2019-06-10T10:00:00-03:00"),
        &legacy_anchors(&tree, true),
    );

    assert_eq!(legacy, valid_legacy_for(ISSUER_CNPJ));
    assert!(legacy.is_valid());
    assert_eq!(legacy.code(), "valid_legacy_chain");
    assert_eq!(legacy.stored(), "valid_legacy_chain");
    // A strict chain stays plain `valid` with the legacy root pinned.
    assert_eq!(
        verdict(&signed_processed(), &legacy_anchors(&tree, true)),
        valid_for(ISSUER_CNPJ)
    );
}

#[test]
fn the_same_sha1_chain_after_the_cutoff_is_untrusted() {
    // After the root's notAfter (July 2021).
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().ca, false);
    assert_eq!(
        verdict(
            &legacy_note(&tree, "2109", "2021-09-10T10:00:00-03:00"),
            &legacy_anchors(&tree, true)
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
    // A root expiring exactly at the hard cap: a note an hour before is legacy-valid, one a
    // second after the cap is not.
    let at_cap = legacy_tree("2022-01-01T02:59:59Z", SHA1_WITH_RSA, &keys().ca, false);
    let anchors = legacy_anchors(&at_cap, true);
    assert_eq!(
        verdict(
            &legacy_note(&at_cap, "2112", "2021-12-31T23:00:00-03:00"),
            &anchors
        ),
        valid_legacy_for(ISSUER_CNPJ)
    );
    assert_eq!(
        verdict(
            &legacy_note(&at_cap, "2201", "2022-01-01T00:00:00-03:00"),
            &anchors
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn a_sha1_chain_under_the_v2_test_root_is_untrusted() {
    // The CA is SHA-1-signed by the ordinary test root; only the pinned "v1" root allows SHA-1.
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().ca, true);
    assert_eq!(
        verdict(
            &legacy_note(&tree, "1906", "2019-06-10T10:00:00-03:00"),
            &legacy_anchors(&tree, true)
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn an_md5_chain_under_the_pinned_v1_root_is_untrusted() {
    let tree = legacy_tree(REAL_V1_UNTIL, MD5_WITH_RSA, &keys().ca, false);
    assert_eq!(
        verdict(
            &legacy_note(&tree, "1906", "2019-06-10T10:00:00-03:00"),
            &legacy_anchors(&tree, true)
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn a_1024_bit_key_in_the_v1_chain_is_untrusted() {
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().weak, false);
    assert_eq!(
        verdict(
            &legacy_note(&tree, "1906", "2019-06-10T10:00:00-03:00"),
            &legacy_anchors(&tree, true)
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn with_the_kill_switch_off_the_sha1_chain_is_untrusted() {
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().ca, false);
    let anchors = legacy_anchors(&tree, false);

    assert!(!anchors.allows_legacy_sha1_chain());
    assert_eq!(
        verdict(
            &legacy_note(&tree, "1906", "2019-06-10T10:00:00-03:00"),
            &anchors
        ),
        invalid(SignatureProblem::UntrustedChain)
    );
}

#[test]
fn a_legacy_pin_that_names_no_root_refuses_to_build() {
    let tree = legacy_tree(REAL_V1_UNTIL, SHA1_WITH_RSA, &keys().ca, false);
    let base = || TrustAnchors::from_der(&[&der(&pki().root)], &[&der(&pki().ca)]).unwrap();

    assert!(
        base()
            .with_legacy_sha1_root(&sha256_hex(&der(&tree.root)), true)
            .is_err()
    );
    assert!(
        base()
            .with_legacy_sha1_root(&sha256_hex(&der(&tree.ca)), true)
            .is_err()
    );
    assert!(
        !base()
            .with_legacy_sha1_root("00", false)
            .unwrap()
            .allows_legacy_sha1_chain()
    );
    assert!(legacy_anchors(&tree, true).allows_legacy_sha1_chain());
}

// ---------------------------------------------------------------------------------------------
// The computed content digest handed to finance (ADR 0016 Amendment 5, M8; review SEC-M2)
// ---------------------------------------------------------------------------------------------

/// The stored text of a digest, for assertions only.
fn stored(digest: Option<&ContentDigest>) -> Option<&str> {
    digest.map(ContentDigest::as_str)
}

#[test]
fn read_verified_computes_the_content_digest_only_when_the_digest_matched() {
    let key = the_key();
    let signed = sign(&processed_unsigned(&info(&key)));
    let xml = with_protocol(&signed, &key);
    let (data, verdict) = read_verified(xml.as_bytes(), &anchors()).unwrap();

    assert!(verdict.is_valid());
    assert_eq!(
        stored(data.content_digest.as_ref()),
        Some(format!("sha1:{}", signed.digest).as_str())
    );
    assert!(
        read(xml.as_bytes()).unwrap().content_digest.is_none(),
        "read never computes it"
    );

    // Spacing inside DigestValue does not change the computed digest.
    let spaced = once(
        &xml,
        &format!("<DigestValue>{}</DigestValue>", signed.digest),
        &format!("<DigestValue>\n  {} \n</DigestValue>", signed.digest),
    );
    let (spaced_data, _) = read_verified(spaced.as_bytes(), &anchors()).unwrap();
    assert!(same_content(
        spaced_data.content_digest.as_ref(),
        data.content_digest.as_ref()
    ));

    // Another note's content differs.
    let other_key = nfe_key(ISSUER_CNPJ, 4321);
    let other = with_protocol(&sign(&processed_unsigned(&info(&other_key))), &other_key);
    let (other_data, _) = read_verified(other.as_bytes(), &anchors()).unwrap();
    assert!(!same_content(
        other_data.content_digest.as_ref(),
        data.content_digest.as_ref()
    ));

    // A problem after the digest step keeps it: the content is known, the signer is not.
    let untrusted = TrustAnchors::from_der(&[&der(&pki().root)], &[&der(&pki().root)]).unwrap();
    let (late_data, late_verdict) = read_verified(xml.as_bytes(), &untrusted).unwrap();
    assert_eq!(late_verdict, invalid(SignatureProblem::UntrustedChain));
    assert!(same_content(
        late_data.content_digest.as_ref(),
        data.content_digest.as_ref()
    ));
    assert!(!late_verdict.is_valid(), "an upgrade also needs is_valid()");
}

#[test]
fn the_content_digest_names_its_algorithm_and_round_trips_through_storage() {
    let key = the_key();
    let sha256 = sign_with(
        &processed_unsigned(&info(&key)),
        &keys().leaf,
        &pki().leaf,
        &Template::sha256(),
    );
    let (data, verdict) = read_verified(sha256.xml.as_bytes(), &anchors()).unwrap();
    assert!(verdict.is_valid());
    let digest = data.content_digest.unwrap();
    assert_eq!(digest.as_str(), format!("sha256:{}", sha256.digest));

    let back = ContentDigest::parse(digest.as_str()).unwrap();
    assert!(same_content(Some(&back), Some(&digest)));

    // The same content signed with SHA-1 is a different value: never "same content".
    let sha1 = sign(&processed_unsigned(&info(&key)));
    let (sha1_data, _) = read_verified(sha1.xml.as_bytes(), &anchors()).unwrap();
    assert!(!same_content(
        sha1_data.content_digest.as_ref(),
        Some(&digest)
    ));
}

#[test]
fn a_tampered_infnfe_carrying_a_genuine_digest_value_never_matches_the_genuine_note() {
    let key = the_key();
    let signed = sign(&processed_unsigned(&info(&key)));
    let genuine = with_protocol(&signed, &key);
    let (genuine_data, _) = read_verified(genuine.as_bytes(), &anchors()).unwrap();

    // Same Signature (so the same DigestValue), different infNFe content.
    let tampered = once(&genuine, "<vNF>21960.5</vNF>", "<vNF>99960.5</vNF>");
    assert!(tampered.contains(&format!("<DigestValue>{}</DigestValue>", signed.digest)));
    let (tampered_data, verdict) = read_verified(tampered.as_bytes(), &anchors()).unwrap();

    assert_eq!(verdict, invalid(SignatureProblem::DigestMismatch));
    assert!(tampered_data.content_digest.is_none());
    assert!(!same_content(
        tampered_data.content_digest.as_ref(),
        genuine_data.content_digest.as_ref()
    ));
    assert!(!same_content(
        tampered_data.content_digest.as_ref(),
        tampered_data.content_digest.as_ref()
    ));
}

#[test]
fn there_is_no_content_digest_before_the_digest_step() {
    let key = the_key();
    let unsigned = processed_unsigned(&info(&key))
        .replace(SIGNATURE_SLOT, "")
        .replace(PROTOCOL_SLOT, "");
    let xml = signed_processed();
    let parsed = Xml::parse(&xml).unwrap();
    let signature = &xml[find(&parsed, "Signature").range()];
    let reference_uri = format!("URI=\"#NFe{key}\"");
    for (case, note) in [
        ("unsigned", unsigned),
        (
            "two signatures",
            once(&xml, "</NFe>", &format!("{signature}</NFe>")),
        ),
        ("not base64", once(&xml, "<DigestValue>", "<DigestValue>*")),
        (
            "unsupported algorithm",
            xml.replacen(SHA1, "http://www.w3.org/2001/04/xmldsig-more#md5", 1),
        ),
        ("reference mismatch", once(&xml, &reference_uri, "URI=\"\"")),
        (
            "key month",
            xml.replacen("2026-10-01T22:30:00-03:00", "2026-11-01T22:30:00-03:00", 1),
        ),
    ] {
        let (data, verdict) = read_verified(note.as_bytes(), &anchors()).unwrap();
        assert!(data.content_digest.is_none(), "{case}");
        assert!(!verdict.is_valid(), "{case}");
    }
}

#[test]
fn only_a_sha1_era_root_expiring_by_the_hard_cap_can_be_pinned() {
    // A test root valid past the hard cap, and a SHA-256 root: both refused (review SEC-L5).
    let late = legacy_tree("2025-01-01T00:00:00Z", SHA1_WITH_RSA, &keys().ca, false);
    let late_anchors = TrustAnchors::from_der(
        &[&der(&pki().root), &der(&late.root)],
        &[&der(&pki().ca), &der(&late.ca)],
    )
    .unwrap();
    assert_eq!(
        late_anchors
            .with_legacy_sha1_root(&sha256_hex(&der(&late.root)), true)
            .unwrap_err(),
        "the legacy SHA-1 root expires after the hard cap"
    );
    let strict = TrustAnchors::from_der(&[&der(&pki().root)], &[&der(&pki().ca)]).unwrap();
    assert_eq!(
        strict
            .with_legacy_sha1_root(&sha256_hex(&der(&pki().root)), true)
            .unwrap_err(),
        "the legacy SHA-1 root is not signed with sha1WithRSA"
    );
}

#[test]
fn pinning_the_real_raiz_v2_or_v5_fails_and_raiz_v1_succeeds() {
    const RAIZ_V2_SHA256: &str = "FB47D92A9909FD4FA9BEC02737543E1F3514CED747407A8D9CFA397B0915067C";
    const RAIZ_V5_SHA256: &str = "CAA53FC6091C6951887C976E378F6EF89AA6377C55D97B6475422B71ED7E9B17";
    let signature = bundle_dir().join("../icp-brasil-signature");
    let roots: Vec<String> = pem_files(&bundle_dir())
        .into_iter()
        .chain(pem_files(&signature.join("roots")))
        .collect();
    let intermediates = pem_files(&bundle_dir().join("acs"));
    let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
    let intermediates: Vec<&str> = intermediates.iter().map(String::as_str).collect();
    let anchors = TrustAnchors::from_pem(&roots, &intermediates).unwrap();

    // v2 is sha512WithRSA (expired 2023); v5 is sha512WithRSA (valid until 2029).
    assert!(
        anchors
            .clone()
            .with_legacy_sha1_root(RAIZ_V2_SHA256, true)
            .is_err()
    );
    assert!(
        anchors
            .clone()
            .with_legacy_sha1_root(RAIZ_V5_SHA256, true)
            .is_err()
    );
    assert!(
        anchors
            .with_legacy_sha1_root(RAIZ_V1_SHA256, true)
            .unwrap()
            .allows_legacy_sha1_chain()
    );
}
