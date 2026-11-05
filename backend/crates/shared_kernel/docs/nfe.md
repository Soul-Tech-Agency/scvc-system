# NF-e reader (feature `nfe`)

The one NF-e/CT-e XML reader of the project (ADR 0016 Decision 6, ADR 0018 Decision 2 and Amendments 1 and 2). It is pure: `roxmltree`, no IO. `fiscal`'s received-note attach and, later, finance's documents and fiscal's import all read through it. Feature `nfe-testing` adds `TrustAnchors::empty()` for other crates' tests.

## API

```rust
pub const MAX_XML_BYTES: usize = 1024 * 1024;
pub const MAX_DUPLICATAS: usize = 120;
pub const SIGNATURE_UNAVAILABLE: &str = "signature_verification_unavailable";

pub struct AccessKey;                     // new(&str) -> Result<_, DomainError>, as_str, parts() -> KeyParts, model() -> u8
pub fn check_digit(characters: &[u8]) -> u8;
pub struct KeyParts { state_code, year, month, issuer: String, model, series, number, emission_type, numeric_code, check_digit }
                                          // issuer_document() -> Option<Document>: the CNPJ, or the CPF after "000"
pub enum NfeKind { Nfe, Cte }
pub enum Environment { Production, Homologation }   // tpAmb 1 / 2
pub enum NoteDirection { Inbound, Outbound }        // tpNF 0 / 1; a CT-e is Outbound
pub struct Party { document: Document, name, trade_name, state_registration, address: Option<RawAddress>, phone }
pub struct RawAddress { street, number, complement, district, city, city_code, state, zip }   // all Option<String>, as printed
pub struct Duplicata { position: u16 /* 1.. */, number: Option<String>, due_on: NaiveDate, amount: i64 /* cents > 0 */ }
pub enum Duplicatas { None, Read(Vec<Duplicata>), Unreadable }
pub struct Protocol { status: u16, number, received_at, digest_matches: bool, key_matches: bool }   // is_shown()
pub struct NfeData { kind, model, environment, direction, access_key, number, series, issued_on, issued_at,
                     issuer: Party, recipient: Option<Party>, total, duplicatas, protocol: Option<Protocol> }
pub fn read(bytes: &[u8]) -> Result<NfeData, DomainError>;
pub fn read_verified(bytes: &[u8], anchors: &TrustAnchors) -> Result<(NfeData, SignatureVerdict), DomainError>;
pub fn cents(value: &str) -> Option<i64>;
pub enum SignatureVerdict { Valid { signer: Document, chain_checked: bool }, Invalid(SignatureProblem), Absent }
                                          // is_valid() only with chain_checked; code(); stored(): valid | valid_unchained | invalid | absent
pub enum SignatureProblem { Malformed, UnsupportedAlgorithm, ReferenceMismatch, DigestMismatch, BadSignature,
                            SignerNotIssuer, CertificateNotValidAtIssue, UntrustedChain }   // code()
pub struct TrustAnchors;                  // from_der(roots, intermediates) -> Result<_, String>; empty() in tests only
pub enum CompanyRole { Recipient, Issuer }
pub fn company_role(data: &NfeData, company_documents: &[Document]) -> Option<CompanyRole>;
pub mod depth { MAX_DEPTH = 64, MAX_ATTRIBUTES = 64, within_limit(bytes), within_limits(bytes) }
```

## Access key (NT Conjunta 2025.001)

- 44 characters, `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`: positions 7 to 20 hold the issuer's CNPJ, which may be alphanumeric. Spaces and dots of a paste are dropped and lowercase becomes uppercase.
- The check digit is modulo 11 over the first 43 characters, each valued at its ASCII code minus 48 (`'0'` is 0, `'A'` is 17, `'Z'` is 42), with weights 2 to 9 from the right; a remainder of 0 or 1 gives 0. This is the NT's Annex II (checked against the official PDF); for digit-only keys it is the old rule.
- A key with letters must hold a valid alphanumeric CNPJ (`Document`), otherwise it is "Chave de acesso inválida. Confira os números.". A digit-only key is not checked against `Document`, because a rural producer's key holds `000` plus the CPF.
- Messages, on `access_key`: "Informe a chave de acesso.", "A chave de acesso tem 44 números.", "Chave de acesso inválida. Confira os números.".

## Reading

Before any parse, in this order, each refusal being `invalid` on `xml`:
1. more than `MAX_XML_BYTES` (1 MB): "O XML passa de 1 MB. Escolha um arquivo menor.";
2. a NUL byte (UTF-16 without a BOM), or the linear pre-scan of `depth::within_limits`: deeper than 64, an element with more than 64 attributes (roxmltree's duplicate-attribute check is quadratic: 60 000 attributes took 185 s), a `<!` other than a comment or CDATA (so a DOCTYPE, an entity or billion laughs never reach the parser), or markup left open;
3. not UTF-8, or an XML declaration naming another encoding.

Every other refusal is "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e.".

**The locator (ADR 0018 Amendment 1, H2).** `read` and the verifier share it, and the verifier never searches the document again:
- the document holds exactly one element named `infNFe` (in any namespace, anywhere) and none named `infCte`, or the reverse for a CT-e;
- it is in the NF-e namespace and its parent is the only `NFe` element of the document, which is the root or the child of a root `nfeProc`, all in that namespace (`cteProc/CTe/infCte` in the CT-e namespace);
- `Signature`: no element of that name is `Absent`; exactly one, a direct child of that `NFe`, in the xmldsig namespace and without an `Object` child, is the signature; anything else (two, inside `infNFe`, under `nfeProc`, another namespace, an `Object`) is `Malformed`. `read` still reads such a note; the verdict is the verifier's;
- `protNFe`: exactly one, child of the root `nfeProc`, in the NF-e namespace; otherwise there is no protocol.

**Fields.** Every field except the protocol is read from inside that `infNFe`. A child is taken only in the parent's namespace and only when it is the only child of its name, so a foreign or repeated `vNF` does not shadow the real one.
- Required, or the note is refused: `Id` = `NFe`/`CTe` + a valid key, `ide`, `emit` with `CNPJ` or `CPF` (validated by `Document`) and `xNome`, `mod`, `tpAmb` (1 or 2), `tpNF` (0 or 1, NF-e only), `nNF`/`nCT`, `dhEmi` or `dEmi`, and `total/ICMSTot/vNF` (or `vPrest/vTPrest`) as cents.
- `model` is the printed `mod`; the key's model is `access_key.model()`. Comparing them, and the key's AAMM with `dhEmi`, is the verifier's (S0b, Amendment 1 M7).
- `dest` without `CNPJ`/`CPF` (a foreign buyer) gives no recipient; a `dest` with an invalid one refuses the note, as before.
- `Party` reads `xFant`, `IE`, and `enderEmit`/`enderDest` (with its `fone`).
- **Duplicatas** (`infNFe/cobr/dup`): none is `None`; more than 120, or any `dup` with a missing or bad `dVenc`, a `vDup` not above zero, or an `nDup` over 60 characters, is `Unreadable`; a bad `cobr` never refuses the note. A CT-e has none.
- **Protocol** (`protNFe/infProt`): `cStat`, `nProt`, `dhRecbto`; `key_matches` when `chNFe` is the note's key, `digest_matches` when `digVal` equals the located signature's `DigestValue`. `is_shown()` (status 100, both matching) is the only case the screens may print "Protocolo informado no arquivo (não consultado na SEFAZ)". It drives no decision.

## Verification

`read_verified` runs the same pre-scan, locator and fields, then, **until S0b lands**, always answers `DomainError::Rule { code: SIGNATURE_UNAVAILABLE, message: "Não foi possível verificar a assinatura digital deste XML." }`, so no caller can treat an unverified note as verified. S0b replaces the stub with the verifier (ADR 0018 Decision 2 steps 1 to 9, Amendment 1 H1, H2, M7, L1) and its gate test list.

`TrustAnchors::from_der` keeps DER copies and refuses an empty root list or bytes that are not a DER sequence; S0b parses them. `empty()` exists only under `cfg(test)` or the `nfe-testing` feature, so a production build cannot hand the verifier no anchors.

## Company role

`company_role` compares the issuer's and the recipient's documents with every document of the company (a list, for multi-CNPJ): the recipient's is `Recipient`, the issuer's is `Issuer`, neither is `None` (the PO's warning). A note between two of the company's own documents follows its printed `tpNF`: `Inbound` is `Recipient`, `Outbound` is `Issuer`.
