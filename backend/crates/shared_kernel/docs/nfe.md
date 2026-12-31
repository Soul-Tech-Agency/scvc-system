# NF-e reader (feature `nfe`)

The one NF-e/CT-e XML reader of the project (ADR 0016 Decision 6, ADR 0018 Decision 2 and Amendments 1 and 2). It is pure: `roxmltree`, no IO. `fiscal`'s received-note attach and, later, finance's documents and fiscal's import all read through it. Feature `nfe-testing` adds `TrustAnchors::empty()` for other crates' tests.

## API

```rust
pub const MAX_XML_BYTES: usize = 1024 * 1024;
pub const MAX_DUPLICATAS: usize = 120;
pub const MAX_ITEMS: usize = 990;

pub struct AccessKey;                     // new(&str) (a paste: cleaned), parse_strict(&str) (as written), as_str, parts() -> KeyParts, model() -> u8
pub fn check_digit(characters: &[u8]) -> u8;
pub struct KeyParts { state_code, year, month, issuer: String, model, series, number, emission_type, numeric_code, check_digit }
                                          // issuer_document() -> KeyIssuer
pub enum KeyIssuer { Cnpj(Document), Cpf(Document), Either { cnpj, cpf }, Unknown }   // names(&Document) -> bool
pub enum NfeKind { Nfe, Cte }
pub enum Environment { Production, Homologation }   // tpAmb 1 / 2
pub enum NoteDirection { Inbound, Outbound }        // tpNF 0 / 1; a CT-e is Outbound
pub enum FutureDelivery { Invoice, Trip }           // the note of the whole value / of each trip; code() invoice | trip
pub struct NoteReading { direction, future_delivery: Option<FutureDelivery> }   // what fiscal tells finance about a kept note
pub struct Party { document: Document, name, trade_name, state_registration, address: Option<RawAddress>, phone }
pub struct RawAddress { street, number, complement, district, city, city_code, state, zip }   // all Option<String>, as printed
pub struct Duplicata { position: u16 /* 1.. */, number: Option<String>, due_on: NaiveDate, amount: i64 /* cents > 0 */ }
pub enum Duplicatas { None, Read(Vec<Duplicata>), Unreadable }
pub struct NoteItem { description, ncm: Option<String> /* 8 digits */, unit, quantity: i64 /* 1/10^4 of unit */, unit_price: i64 /* 1/10^10 of a real */,
                      kilograms: Option<i64> /* 1/10^4 kg */ }
pub enum NoteItems { None, Read(Vec<NoteItem>), Unreadable }
pub struct Protocol { status: u16, number, received_at, digest_matches: bool, key_matches: bool }   // is_shown()
pub struct NfeData { kind, model, environment, direction, access_key, number, series, issued_on, issued_at,
                     issuer: Party, recipient: Option<Party>, total, duplicatas, nature: Option<String>, items: NoteItems, future_delivery: Option<FutureDelivery>, protocol: Option<Protocol>,
                     content_digest: Option<ContentDigest> }   // computed digest of the signed infNFe; read_verified only, Some only when it matched (M8)
pub struct ContentDigest;                 // as_str() "sha1:<b64>" | "sha256:<b64>"; parse(stored); no PartialEq (SEC-L6)
pub fn same_content(a: Option<&ContentDigest>, b: Option<&ContentDigest>) -> bool;   // false if either is None
pub fn read(bytes: &[u8]) -> Result<NfeData, DomainError>;
pub fn named_notes(bytes: &[u8]) -> Vec<AccessKey>;   // the notes that an NF-e names
pub fn read_verified(bytes: &[u8], anchors: &TrustAnchors) -> Result<(NfeData, SignatureVerdict), DomainError>;
pub fn cents(value: &str) -> Option<i64>;
pub enum ChainTrust { Checked /* valid */, Legacy /* valid_legacy_chain */, Unchecked /* valid_unchained, tests only */ }
pub enum SignatureVerdict { Valid { signer: Document, chain: ChainTrust }, Invalid(SignatureProblem), Absent }
                                          // is_valid() for Checked and Legacy; code(); stored(): valid | valid_legacy_chain | valid_unchained | invalid | absent
pub enum SignatureProblem { Malformed, UnsupportedAlgorithm, ReferenceMismatch, DigestMismatch, BadSignature,
                            SignerNotIssuer, CertificateNotValidAtIssue, UntrustedChain }   // code()
pub struct TrustAnchors;                  // from_der / from_pem(roots, intermediates) -> Result<_, String> (both lists required, parsed eagerly); empty() in tests only
pub enum CompanyRole { Recipient, Issuer }
pub fn company_role(data: &NfeData, company_documents: &[Document]) -> Option<CompanyRole>;
pub mod depth { MAX_DEPTH = 64, MAX_ATTRIBUTES = 64, MAX_NAMESPACES_PER_ELEMENT = 4, MAX_NAMESPACES = 16, MAX_NAMESPACE_TAG_BYTES = 4_096, MAX_ELEMENTS = 100_000, within_limit(bytes), within_limits(bytes) }
```

## Access key (NT Conjunta 2025.001)

- 44 characters, `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`: positions 7 to 20 hold the issuer's CNPJ, whose first 12 may be letters (its check digits, positions 19 and 20, are always digits). `new` takes a paste: spaces and dots are dropped and lowercase becomes uppercase. `parse_strict` takes the key exactly as written and is what the reader uses for the `Id` (and `chNFe`).
- The check digit is modulo 11 over the first 43 characters, each valued at its ASCII code minus 48 (`'0'` is 0, `'A'` is 17, `'Z'` is 42), with weights 2 to 9 from the right; a remainder of 0 or 1 gives 0. This is the NT's Annex II (checked against the official PDF); for digit-only keys it is the old rule.
- A key with letters must hold a valid alphanumeric CNPJ (`Document`), otherwise it is "Chave de acesso inválida. Confira os números.". A digit-only key is not checked against `Document`, because a rural producer's key holds `000` plus the CPF.
- `KeyParts::issuer_document()` never guesses: a key with letters is a `Cnpj`; a digit-only key is `Cnpj` or `Cpf` (`000` + the CPF) when only one reading is valid, `Either { cnpj, cpf }` when both are (every CPF starting with `00` is also a valid CNPJ `000…`), and `Unknown` otherwise. The caller decides with the note's `emit` (`KeyIssuer::names`).
- Messages, on `access_key`: "Informe a chave de acesso.", "A chave de acesso tem 44 números.", "Chave de acesso inválida. Confira os números.".

## Reading

Before any parse, in this order, each refusal being `invalid` on `xml`:
1. more than `MAX_XML_BYTES` (1 MB): "O XML passa de 1 MB. Escolha um arquivo menor.";
2. a NUL byte (UTF-16 without a BOM), or the linear pre-scan of `depth::within_limits`: deeper than 64, an element with more than 64 attributes, more than 100 000 elements (a 990-item NF-e has far fewer), more than 4 namespace declarations (`xmlns`, `xmlns:*`) on one element or more than 16 in the document (a real NF-e declares 2 to 5), more than 4 KB in all the tags that declare a namespace (in a real NF-e, a few hundred bytes), a `<!` other than a comment or CDATA, or markup left open;
3. not UTF-8, or an XML declaration naming another encoding.

Every other refusal is "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e.".

**The locator (ADR 0018 Amendment 1, H2).** `read` and the verifier share it, and the verifier never searches the document again:
- the document holds exactly one element named `infNFe` (in any namespace, anywhere) and none named `infCte`, or the reverse for a CT-e;
- it is in the NF-e namespace and its parent is the only `NFe` element of the document, which is the root or the child of a root `nfeProc`, all in that namespace (`cteProc/CTe/infCte` in the CT-e namespace);
- `Signature`: no element of that name is `Absent`; exactly one, a direct child of that `NFe`, in the xmldsig namespace and without an `Object` child, is the signature; anything else (two, inside `infNFe`, under `nfeProc`, another namespace, an `Object`) is `Malformed`. `read` still reads such a note; the verdict is the verifier's;
- `protNFe`: exactly one, child of the root `nfeProc`, in the NF-e namespace; otherwise there is no protocol.

**Fields.** Every field except the protocol is read from inside that `infNFe`. A child is taken only in the parent's namespace. Every element the reader reads (`ide`, `emit`, `dest`, `enderEmit`, `enderDest`, `cobr`, `total`, `infProt` and every leaf) must appear at most once, or the note is refused, so a foreign `vNF` does not shadow the real one and a repeated one is not ignored. A leaf it reads holds only text, at most one text node (CDATA joins the text): a comment, a processing instruction or an element inside it refuses the note, because C14N and SEFAZ see the joined text (`<vNF>1<!---->2</vNF>` is `12` to them). Comments between elements are fine. The access key in `Id` is parsed strictly (no paste cleaning).
- Required, or the note is refused: `Id` = `NFe`/`CTe` + a valid key, `ide`, `emit` with `CNPJ` or `CPF` (validated by `Document`) and `xNome`, `mod`, `tpAmb` (1 or 2), `tpNF` (0 or 1, NF-e only), `nNF`/`nCT`, `dhEmi` or `dEmi`, and `total/ICMSTot/vNF` (or `vPrest/vTPrest`) as cents.
- `model` is the printed `mod`; the key's model is `access_key.model()`. The verifier compares the key's AAMM with `dhEmi` (`Malformed` when they differ, Amendment 1 M7); the model-55 policy is the callers'.
- `dest` without `CNPJ`/`CPF` (a foreign buyer) gives no recipient; a `dest` with an invalid one refuses the note, as before.
- `Party` reads `xFant`, `IE`, and `enderEmit`/`enderDest` (with its `fone`).
- **Duplicatas** (`infNFe/cobr/dup`): none is `None`; more than 120, or any `dup` with a missing or bad `dVenc`, a `vDup` not above zero, or an `nDup` over 60 characters, is `Unreadable`; a bad value never refuses the note, but a split leaf or a repeated `cobr` does. A CT-e has none.
- **Future delivery** (`infNFe/det/prod/CFOP`, backlog #109): any item with 5922 or 6922 is the `Invoice` note; otherwise any with 5116, 5117, 6116 or 6117 is a `Trip` note. A complementary note (`ide/finNFe` 2) is neither, whatever its codes: it charges something more. A debit note (6) goes by its codes, because a payment made before the delivery has a note of its own, with 5922 or 6922 (Ajuste SINIEF 49/2025).
- **Notes it names** (`ide/NFref/refNFe`, then `ide/gPagAntecipado/refNFe`, NT 2025.002): `named_notes` answers their keys, in the file's order and each once, under the same limits as `read`. Only a normal note (`ide/finNFe` 1) answers any: a complementary, an adjustment or a return one names the note it is about, not its sale. It is asked apart, and `NfeData` doesn't carry them. An odd key is left out, and a file that can't be read names none.
- **Items** (`infNFe/det/prod`, #154): `xProd` (up to 120 characters), `NCM`, `uCom` (up to 6), `qCom` with its 4 decimals and `vUnCom` with its 10, as integers so that nothing is rounded; `kilograms` is `qTrib` when `uTrib` is KG, the only thing in a note that tells the weight of a sack or a bag. None is `None`; more than 990, or one item without its description, unit, quantity or price, makes them all `Unreadable`. An `NCM` that isn't eight digits is only left out.
- **Natureza** (`ide/natOp`): as printed, up to 60 characters.
- The CFOP, the items and the natureza are the exception to the rule above: one that is missing, repeated, split or odd never refuses the note.
- **CT-e OS** (model 67, root `CTeOS`/`infCte` under it) is not a shape the locator takes, so it is refused; the old fiscal reader took any `infCte`. Listed for the PO.
- **Protocol** (`protNFe/infProt`): `cStat`, `nProt`, `dhRecbto`; `key_matches` when `chNFe` is the note's key, `digest_matches` when `digVal` equals the located signature's `DigestValue`. `is_shown()` (status 100, both matching) is the only case the screens may print "Protocolo informado no arquivo (não consultado na SEFAZ)". It drives no decision.

## Verification

`read_verified` runs the same pre-scan, locator and fields as `read` (so it refuses exactly what `read` refuses), then verifies the XMLDSig signature of the very `infNFe` node the fields were read from (`signature.rs`, `c14n.rs`). Steps, first failure wins:

1. no `Signature` → `Absent`; a misplaced or repeated one (locator) → `Malformed`;
2. the key's AAMM is not the year/month of `dhEmi` (or there is no `dhEmi`), the signature is not the fixed NF-e shape (`SignedInfo`, `SignatureValue`, `KeyInfo/X509Data/X509Certificate`, one `Reference`, every element in the xmldsig namespace, no stray text), or a base64 value is bad or over 16 KB → `Malformed`;
3. anything but C14N 1.0 `http://www.w3.org/TR/2001/REC-xml-c14n-20010315`, transforms exactly `[enveloped-signature, C14N 1.0]`, and the pairs `rsa-sha1`+`sha1` or `xmldsig-more#rsa-sha256`+`xmlenc#sha256` → `UnsupportedAlgorithm`, before anything is canonicalized (no transform ever runs; exclusive C14N, C14N 1.1 and "with comments" are unsupported);
4. `Reference URI` is not `#` + the located `infNFe`'s `Id`, or an attribute named `Id`/`ID`/`id` (any namespace) with that value exists anywhere else → `ReferenceMismatch`;
5. inclusive C14N (no comments) of the `infNFe` hashes to another value → `DigestMismatch`;
6. leaf key not RSA ≥ 2048 bits, `SignatureValue` length ≠ modulus length, or PKCS#1 v1.5 over the canonical `SignedInfo` fails → `BadSignature`;
7. the leaf's SubjectAltName holds not exactly one ICP-Brasil e-CNPJ (`2.16.76.1.3.3`, root compared with `emit`'s) or e-CPF (`2.16.76.1.3.1`, positions 9–19, equal to `emit`'s), or the access key does not name `emit`'s document → `SignerNotIssuer`;
8. `dhEmi` outside the leaf's validity → `CertificateNotValidAtIssue`;
9. the leaf is a CA, lacks `digitalSignature`/`nonRepudiation`, is an SSL or equipment certificate (EKU with `serverAuth`, or an EKU without `clientAuth`/`emailProtection`, or a `dNSName`/`iPAddress` in its SAN), carries an unknown critical extension, or no path of at most 6 CAs (each `cA`, `pathLen`, `keyCertSign`, valid at `dhEmi`, signed with `sha256`/`sha512WithRSAEncryption`, names compared per RFC 5280 7.1) reaches a root through the bundled intermediates → `UntrustedChain`. With `TrustAnchors::empty()` (tests only) the path is skipped and the best verdict is `valid_unchained`, which `is_valid()` never accepts (H1).

**Content digest (ADR 0016 Amendment 5, M8; reviews SEC-M2, SEC-L6, SEC-I5).** `NfeData.content_digest: Option<ContentDigest>` is the digest of the canonical signed `infNFe`, **computed** by `read_verified`. It is `Some` only when the digest step ran and matched the signature's `DigestValue`; it is `None` on `DigestMismatch`, on every earlier problem, without a signature, and always from `read`. A problem found after the digest step (`BadSignature`, `SignerNotIssuer`, `CertificateNotValidAtIssue`, `UntrustedChain`) keeps it. The file's own `DigestValue` is never exposed.

- `ContentDigest::as_str()` is the stored form, `"sha1:<base64>"` or `"sha256:<base64>"` (the algorithm of the signature's `DigestMethod`). `ContentDigest::parse(stored)` reads it back, and only accepts a known prefix with canonical base64 of the right length.
- `ContentDigest` has **no `PartialEq`**, so `Option`'s equality cannot treat two `None` as equal. `NfeData` is therefore not `PartialEq` either.

Rules for callers:
- **"Same content"** uses only `nfe::same_content(a, b)`. It is false whenever either side is `None`, and false across algorithms (the same note signed with SHA-1 and with SHA-256 counts as different).
- **"Upgrade to verified"** needs `same_content` **and** `verdict.is_valid()` on the new file.

**Legacy SHA-1 chain (ADR 0018 Erratum 3).** `TrustAnchors::with_legacy_sha1_root(sha256_hex, allow)` pins one root (in production the Raiz v1, `fiscal::RAIZ_V1_SHA256`). When the strict path fails, a second path may also use `sha1WithRSAEncryption` certificate signatures, ends only at that root, and applies only when `dhEmi` is earlier than the root's `notAfter` and `LEGACY_SHA1_HARD_CAP` (`2021-12-31T23:59:59-03:00`). RSA keys stay ≥ 2048 bits and every M7 check holds. The verdict is `Valid { chain: ChainTrust::Legacy }`, code and stored value `valid_legacy_chain`, `is_valid()` true. MD5 and every other algorithm stay refused. `fiscal::ALLOW_LEGACY_SHA1_CHAIN` is the kill switch, **false** until the user accepts the residual risk; with `allow` true a pin is an error when it names no root, or a root not itself signed with sha1WithRSA, or one expiring after the hard cap (review SEC-L5).

No revocation is checked (no CRL, no OCSP; ADR 0018 Risk 2). The certificate in the note is only ever the leaf.

`TrustAnchors::from_pem` / `from_der` parse every certificate eagerly (strict DER) and fail when the roots or the intermediates are empty or one does not parse, so `app` can refuse to start (H1). The production bundle is `crates/fiscal/certs/icp-brasil/*.pem` (roots) plus `crates/fiscal/certs/icp-brasil/acs/*.pem` (intermediates, provenance in its README); wiring it into `app` is `app`'s. `empty()` exists only under `cfg(test)` or the `nfe-testing` feature.


## Company role

`company_role` compares the issuer's and the recipient's documents with every document of the company (a list, for multi-CNPJ): the recipient's is `Recipient`, the issuer's is `Issuer`, neither is `None` (the PO's warning). A note between two of the company's own documents follows its printed `tpNF`: `Inbound` is `Recipient`, `Outbound` is `Issuer`.

## Calling it

Parsing up to 1 MB is CPU work: a caller inside a request runs `read` (and later `read_verified`) on `tokio::task::spawn_blocking`, never directly on the async runtime. Today's call site is `fiscal`'s `AttachInvoiceUseCase` (`read_off_runtime` in `attach.rs`). ADR 0016 S1 (finance documents, `POST /documents` and `xml-preview`) and ADR 0018 S2 (import upload, and each zip entry in the job) must do the same.
