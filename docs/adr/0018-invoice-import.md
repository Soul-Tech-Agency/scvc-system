# ADR 0018: Invoice import by XML or PDF (`fiscal` import batches, shared NF-e reader, notes in the bucket)

**Status:** Accepted (2026-11-05). The user approved it with decisions 1a, 2a and 3a; see "User decisions on acceptance" at the end. The amendments and the erratum are part of what was accepted. History: Proposed (2026-11-05). **Amendment 1 (2026-11-05)** adopts the QA [Security] design review (`inbox/reports/sec-review-adr-0018.md`, approved with conditions: 0 critical, 2 high, 8 medium, 7 low). **Amendment 2 (2026-11-05)** adopts the Database Architect's review (`inbox/reports/dba-review-adr-0018.md`, approved with conditions: 2 high, 9 medium, 12 low) and the alphanumeric CNPJ finding. **Amendment 3 (2026-11-06, accepted by the Architect after the fiscal backend dev's feasibility check; additions 1–4)** answers the import design's API questions (Q-A1 to Q-A10) and the PO's alignment items. Where the amendments and the text below differ, the later amendment wins. Waiting for the user's approval of the schema and the migration plan, then for the Database Architect's review (migrations M1 and M2, the expand/contract of `fiscal.invoice_files`) and QA [Security]'s review (signature verification, zip, PDF reading in the browser).
**Spec:** [invoice-import](../product/features/invoice-import.md) (PO, `build/po-invoice-import` @ dba98637), AC-1 to AC-33. Every business question was answered on 2026-11-05.
**User decisions:** [decisions](../delivery/decisions.md), 2026-11-05: "invoice import Q-1..Q-9", the "never moves stock" rule, and the attachments decisions Q-4, Q-5, D-3 and D-4 (with the 1a 2b follow-ups).
**Aligned with:** [ADR 0016](0016-document-attachments.md) (document attachments, `build/arch-attachments` @ 6be57436), Decisions 6 and 14 and the extension points (a) to (e). The payroll ADR 0017 (`build/arch-payroll`) owns `PAYROLL_READ`.
**Related:**
- `fiscal`: [invoices](../../backend/crates/fiscal/docs/invoices.md) ("Keeping a note issued elsewhere"), [integration](../../backend/crates/fiscal/docs/integration.md), [issuing](../../backend/crates/fiscal/docs/issuing.md)
- the kernel's [file storage](../../backend/crates/shared_kernel/docs/file-storage.md)
- `party`: [partners](../../backend/crates/party/docs/partners.md)
- `finance`: [titles and settlements](../../backend/crates/finance/docs/titles-and-settlements.md)
- the assistant: ADR [0004](0004-mcp-full-access.md), with its preview and enricher model and Decision 6 (NF-e preview)
- [company-data-export](../product/features/company-data-export.md)

## Context

What exists today, and what this ADR reuses:

- **Received notes.** `fiscal` keeps one received note per request, the "issued elsewhere" note (`POST /invoices`, `AttachInvoiceUseCase`):
  - an XML (up to 1 MB), a PDF (up to 5 MB), or both;
  - fields read by `received_xml::read`, which uses roxmltree, a linear depth guard of 64 and refuses a DOCTYPE;
  - fields typed by the member when there is only a PDF;
  - an optional link to a sale, a purchase, a freight or an input purchase (`fiscal.invoice_operations`).
- **One note per key.** A repeated access key answers 409. Uniqueness is `(company_id, access_key)` among notes not removed. `remove` is soft and `purge` (owner) is physical.
- **Files.** All note files sit in `fiscal.invoice_files` as BYTEA, issued and received alike, with the SHA-256 alongside.
- **Crypto in the workspace.** Nothing verifies an XML signature today.
  - `fiscal-crypto` 0.5 only *signs*. Its whole API is `sign_*`, `load_certificate` and `rsa_sha1_base64`.
  - It brings `rsa` 0.9.10, `sha1` 0.10, `sha2` 0.10, `x509-cert` 0.2, `der` and `spki` into `Cargo.lock`.
  - `fiscal` bundles the ICP-Brasil roots in `crates/fiscal/certs/icp-brasil/` (`build.rs`).
- **Zip.** `zip` 9 (deflate on flate2) is already a workspace dependency, used for the export.
- **PDF.** The kernel rule is that the server never parses or renders a PDF; it only sniffs `%PDF-`. The frontend has no PDF library today.
- **Assistant.** There is no file upload path: the mcp-assistant spec, Q-C, says "attachments/XML later via upload link". Writes go through `preview_write` / `apply_confirmed` with enrichers for sensitive operations (ADR 0004).
- **Partner names.** No document in the repository writes the "migration naming rule" the user refers to (spec AC-28 gap). `party` only derives `normalized_name` for search.
- **Stock.** `inventory` moves stock only from its own inputs: `TicketStockRequested`, `PurchaseRegistered`, `InputPurchaseRegistered`, `FieldApplication*`, `HarvestClosed`, and its own usecases. No fiscal event exists.

## Decision drivers

1. **One note record per access key** across import and attachments (user Q-4, AC-19, AC-33). One NF-e reader.
2. **Nothing beyond the note is created without a member's confirmation** (AC-8, AC-18, AC-24/25). Above all, **stock never moves** (user rule).
3. **Hostile input:** XML, zip and PDF come from outside. Parse as little as possible, in the smallest number of places, with bounded memory and CPU.
4. **Reuse** the kernel storage, media sniffing, upload middleware, outbox audit, jobs, export and purge, plus ADR 0016's shared pieces. Add no parallel mechanism.
5. **Module boundaries:** no cross-module JOIN, FK or write. Reads go through ports and changes through events.
6. **No new crates where possible.** Every crypto crate this ADR needs is already compiled into the binary.

## Decision 1: module ownership

| Concern | Owner | Why |
|---|---|---|
| Import batches, staged files, per-file analysis, confirmation, the note record, its files, signature verdict, duplicatas read from the XML | **`fiscal`** (new topic `docs/import.md`) | the note record is fiscal's (ADR 0016 Decision 6.2); import is "keep a note issued elsewhere" in bulk |
| NF-e reading (parser, signature, duplicatas, protocol, `AccessKey`) | **`shared_kernel::nfe`** (feature `nfe`, pure, no IO) | used by `fiscal` (import, attach) and `finance` (attachments' XML) |
| Partner display-name rule | **`shared_kernel::text::business_name`** (pure) | used by `fiscal` (partner draft) and `party` (CNPJ lookup, AC-8 of contract-and-partner-improvements) |
| Creating the partner | **`party`**, through its existing `POST /partners` | `fiscal` only builds a *draft* and never writes `party` |
| "Criar conta a pagar a partir das duplicatas" | **`finance`** (new usecase `CreateTitleFromFiscalNote`) | it creates a title; it reads the note through a port; fiscal never writes finance (ADR 0016 extension point (e)) |
| Link suggestion | **`fiscal`** decides; **`finance`** answers a read port | the link is a fiscal fact (`invoice_operations`) |
| Upload link for the assistant | **`fiscal`** (the batch) + **frontend** page + **`mcp`** enrichers | no bearer link: the page is behind the member's session |

No new crate. `fiscal` gains the kernel features `storage` and `nfe`.

## Decision 2: the shared NF-e module `shared_kernel::nfe` (proposed shared module, ADR 0016 S0)

This **extends** ADR 0016 Decision 6.1. It keeps that ADR's names where they exist and adds what import needs. ADR 0016's S0 builds it once, for both features.

### Location and files

```
backend/crates/shared_kernel/src/nfe/
  mod.rs          // pub API below
  access_key.rs   // AccessKey + check_digit (moved from fiscal, unchanged) + parts()
  depth.rs        // within_limit (moved from fiscal xml_depth.rs, unchanged)
  read.rs         // read(bytes) -> NfeData (moved received_xml::read, extended)
  c14n.rs         // inclusive C14N 1.0 (no comments) over a roxmltree subtree
  signature.rs    // verify(doc, anchors, at) -> SignatureVerdict
  anchors.rs      // TrustAnchors (DER certificates handed in by the caller)
  fixtures/       // real authorized NF-e XMLs from both companies (anonymised where needed), hostile shapes
```

Feature `nfe` in `shared_kernel/Cargo.toml` adds these dependencies:
- `roxmltree`, `base64` and `chrono`, all already in the kernel or the workspace;
- `rsa = "0.9"`, `sha1 = "0.10"`, `sha2-v0-10`, `x509-cert = "0.2"` and `der = "0.7"`.

All of these are **already in `Cargo.lock`** at the same versions through `fiscal-crypto`, so `cargo tree` gains no new package. `rsa` and `x509-cert` become direct workspace dependencies; `rsa` is pinned `0.9`, the version `fiscal-crypto` uses.

### API (the exact interface attachments must adopt; see also the report's section "Shared interface")

```rust
pub const MAX_XML_BYTES: usize = 1024 * 1024;          // moved from fiscal attach.rs

pub struct AccessKey(String);                          // 44 digits, mod-11, as today
impl AccessKey {
    pub fn new(input: &str) -> Result<Self, DomainError>;          // unchanged messages, field "access_key"
    pub fn as_str(&self) -> &str;
    pub fn parts(&self) -> KeyParts;                   // cUF, AAMM, issuer CNPJ/CPF, model, series, number, tpEmis
    pub fn model(&self) -> u8;                         // 55 NF-e, 65 NFC-e, 57 CT-e
}

pub enum NfeKind { Nfe, Cte }                          // read() still reads CT-e for fiscal's existing attach
pub enum Environment { Production, Homologation }      // tpAmb
pub enum NoteDirection { Inbound, Outbound }           // tpNF 0 / 1, as printed on the note

pub struct Party { pub document: Document, pub name: String, pub trade_name: Option<String>,
                   pub state_registration: Option<String>, pub address: Option<RawAddress>, pub phone: Option<String> }
pub struct RawAddress { pub street, number, complement, district, city, city_code, state, zip: Option<String> }

pub struct Duplicata { pub position: u16, pub number: Option<String>, pub due_on: NaiveDate, pub amount: i64 /* cents > 0 */ }
pub enum Duplicatas { None, Read(Vec<Duplicata>) /* 1..=120 */, Unreadable }   // a bad cobr never refuses the note

pub struct Protocol { pub status: u16 /* cStat */, pub number: Option<String>, pub received_at: Option<DateTime<FixedOffset>>,
                      pub digest_matches: bool /* infProt/digVal == the note's DigestValue */, pub key_matches: bool }

pub struct NfeData {
    pub kind: NfeKind, pub model: u8, pub environment: Environment, pub direction: NoteDirection,
    pub access_key: AccessKey, pub number: String, pub series: Option<String>,
    pub issued_on: NaiveDate, pub issued_at: Option<DateTime<FixedOffset>>,
    pub issuer: Party, pub recipient: Option<Party>, pub total: i64,
    pub duplicatas: Duplicatas, pub protocol: Option<Protocol>,
}

pub fn read(bytes: &[u8]) -> Result<NfeData, DomainError>;            // depth guard + UTF-8 + no DOCTYPE + parse, field "xml" / "file"
pub fn read_verified(bytes: &[u8], anchors: &TrustAnchors) -> Result<(NfeData, SignatureVerdict), DomainError>;

pub enum SignatureVerdict {
    Valid { signer: Document /* from the certificate */ },
    Invalid(SignatureProblem),
    Absent,
}
pub enum SignatureProblem {
    Malformed, UnsupportedAlgorithm, ReferenceMismatch, DigestMismatch /* tampered */,
    BadSignature, SignerNotIssuer, CertificateNotValidAtIssue, UntrustedChain,
}
impl SignatureVerdict { pub fn is_valid(&self) -> bool; pub fn code(&self) -> &'static str; }   // "valid", "absent", "digest_mismatch", ...

pub struct TrustAnchors { /* parsed once at startup */ }
impl TrustAnchors { pub fn from_der(roots: &[&[u8]], intermediates: &[&[u8]]) -> Result<Self, String>; pub fn empty() -> Self; }

pub enum CompanyRole { Recipient, Issuer }
pub fn company_role(data: &NfeData, company_documents: &[Document]) -> Option<CompanyRole>;  // None = neither (AC-3/AC-23)
```

- `read` is today's `received_xml::read`, reading more fields. Fiscal's `ReceivedData` becomes a mapping from `NfeData`, and `fiscal`'s tests and fixtures move with it, unchanged in behaviour for the existing attach.
- The **company check helper** compares against *all* the company's documents (a list), so the multi-CNPJ work can hand in several.

### Signature verification (the smallest safe choice)

NF-e 4.00 uses an XMLDSig enveloped signature. The `<Signature>` is a sibling of `<infNFe>` under `<NFe>`, with `Reference URI="#NFe<key>"`. Its transforms are `enveloped-signature` and C14N `http://www.w3.org/TR/2001/REC-xml-c14n-20010315`. It uses RSA-SHA1 and a SHA-1 digest, and carries a single `X509Certificate`: the emitter's A1/A3.

`verify` does, in order (each failure is the `SignatureProblem` named):

1. **Absent.** If there is no `ds:Signature` element under the `NFe` that holds the `infNFe`, the verdict is `Absent`.
2. **Shape** (`Malformed`). The signature must hold exactly one `SignedInfo`, one `Reference`, one `SignatureValue` and one `X509Certificate`. The base64 must be valid, with at most 16 KB per value.
3. **Algorithms** (`UnsupportedAlgorithm`):
   - canonicalization: C14N 1.0, with or without comments;
   - signature: RSA-SHA1 or RSA-SHA256;
   - digest: SHA-1 or SHA-256;
   - transforms: exactly `[enveloped-signature, C14N 1.0]` in that order.

   Anything else is unsupported, and no other transform (XSLT, XPath) is ever run.
4. **Reference** (`ReferenceMismatch`). The URI must be exactly `#` plus the `Id` of the `infNFe` that `read` used, and that `Id` must be `NFe` plus the access key. There must be exactly one element with that `Id` in the document, which defeats signature-wrapping.
5. **Digest** (`DigestMismatch`, meaning tampered). C14N the referenced `infNFe` subtree, hash it, and compare with `DigestValue`. The enveloped transform removes only the `Signature` that holds the Reference, which in NF-e is outside `infNFe`. A `Signature` inside `infNFe` is `Malformed` (Amendment 1, H2).
6. **Signature** (`BadSignature`):
   - C14N the `SignedInfo`, which inherits the `xmldsig` default namespace.
   - Parse the certificate with `x509-cert` and take its RSA public key (`rsa::RsaPublicKey` from SPKI). The modulus must be at least 2048 bits.
   - Verify PKCS#1 v1.5 with `rsa::pkcs1v15::VerifyingKey<Sha1|Sha256>`.
   - This is a public-key operation only. `deny.toml`'s RUSTSEC-2023-0071 reason keeps saying that `fiscal-crypto` signs with private keys (a local operation with no oracle) and adds that the verifier uses only public keys. It never says the advisory does not apply to the workspace (Amendment 1, L2).
7. **Signer is the issuer** (`SignerNotIssuer`). The ICP-Brasil `otherName` in the certificate's SubjectAltName names the signer:
   - OID `2.16.76.1.3.3` holds an e-CNPJ, and its first 8 digits (the root) must equal the root of the `emit` CNPJ. A head office's certificate signs its branches' notes.
   - OID `2.16.76.1.3.1` holds an e-CPF, at positions 9 to 19, which must equal the `emit` CPF exactly.
   - A certificate with neither OID fails.
8. **Validity at issue** (`CertificateNotValidAtIssue`). `notBefore ≤ dhEmi ≤ notAfter`. An expired certificate today is fine, because old notes stay valid.
9. **Chain** (`UntrustedChain`):
   - Build the path from the leaf to a bundled ICP-Brasil root through bundled intermediate ACs, verifying each certificate's signature: RSA-SHA256 or SHA-512 with `rsa` and `sha2`, at most 6 levels.
   - The roots are the 5 PEMs `fiscal` already bundles. The intermediates are added from the same ITI `ACcompactado.zip` the README already verified, as a new folder `crates/fiscal/certs/icp-brasil/acs/` with the same provenance rules.
   - There is **no revocation check** (no CRL or OCSP). It would need network access and would add little for this use; see Risk 2.
   - Until the intermediates are bundled, `fiscal` hands in `TrustAnchors::empty()` and the verifier skips step 9. The verdict code still says whether the chain was checked: `valid` vs `valid_unchained` in the audit, a `SignatureVerdict::Valid` field `chain_checked: bool`.

**Why own C14N instead of a crate.**
- `xmlsec` binds libxmlsec1, libxml2 and OpenSSL: a C attack surface and system libraries in the Docker image.
- The pure-Rust XMLDSig crates are small, single-maintainer projects that would enter the supply chain for a security verdict.
- NF-e needs only inclusive C14N 1.0 over an infoset that roxmltree already gives:
  - no DTD, so no default attributes;
  - entities are resolved;
  - CDATA becomes text;
  - line ends are normalized.

  That is about 200 lines: in-scope namespace declarations on the apex element, then only the changed ones, namespace declarations sorted before attributes, attributes sorted by (namespace URI, local name), and C14N text and attribute escaping.
- It is tested against:
  - the W3C C14N examples that apply (3.1 to 3.4, plus 3.6 for the UTF-8 output);
  - **real authorized NF-e** of both companies, received and issued (the issued ones signed by `fiscal-crypto` itself, a round trip);
  - single-byte tampering of every field, which must give `DigestMismatch`;
  - wrapping attacks: a duplicate `Id`, a `Reference` to another element, a second `Signature`;
  - a self-signed certificate with the right CNPJ, which must give `UntrustedChain` once anchors exist.

**Cost.** One RSA-2048 verify is about 0.1 ms, and C14N of a 1 MB XML takes a few ms. It runs inline, in the request or the job.

### Duplicatas

`infNFe/cobr/dup` gives `nDup` (optional text ≤ 60), `dVenc` (date) and `vDup` (cents > 0, up to 120 entries; NF-e schema). `cobr/fat` is ignored.
- **`Unreadable`** when any `dup` has a missing or bad date or amount. The note is still kept, and the duplicatas action is not offered ("As duplicatas desta nota não puderam ser lidas.").
- **`None`** when there is no `cobr/dup`. The action is hidden (AC-25).

### Verdict policy (owned here, applies to import **and** attachments)

| Verdict | Import (AC-29) | Attachment (ADR 0016 `POST /documents`, `xml-preview`) |
|---|---|---|
| `Valid` with `chain_checked = true` | kept, "Assinatura verificada" | kept |
| `Valid` with `chain_checked = false` (`valid_unchained`) | the confirm-to-keep path below; stored and audited as `valid_unchained` (Amendment 1, H1) | same |
| `Invalid(_)` or `Absent` | row shows "A assinatura digital desta nota não confere." Kept **only if the member confirms** per file (`keep_unverified_signature: true`), then marked **"Assinatura não verificada"** with who/when | same: a 422 `signature_not_verified` on `file` unless the request sends `confirm_unverified_signature=true`; the satellite `document_invoices` gets `signature TEXT NOT NULL` ('valid','invalid','absent') and the screen shows the same mark |
| `Environment::Homologation` (`tpAmb = 2`) | refused, "Esta nota é de homologação e não tem valor fiscal." | same refusal |
| Model ≠ 55, or CT-e | refused, "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota." | `nota_fiscal` takes model 55 only, as ADR 0016 says |

This replaces ADR 0016's interim "Invalid or Absent answers 422" with **confirm-to-keep**. The user's AC-29 makes a failed verification soft, which also absorbs verifier false negatives such as an intermediate not yet bundled.

## Decision 3: import batches (screen and assistant share one flow)

### Model: stage, analyse, then confirm

1. **Create a batch.** `POST /invoice-imports` takes `{}` and answers `201 { id, upload_url, expires_at }`.
   - A batch belongs to its creator and the active company. It is open for 24 h.
   - A user may have at most 3 open batches, and a company at most 10 (`invoice_import_limit`).
2. **Add files.** `POST /invoice-imports/{id}/files` is multipart, with one `file` part per request and an `Idempotency-Key` header (ADR 0016 pattern).
   - **Before reading the body:** permission, the batch is open and the caller's, and fewer than 100 files are in it.
   - **Type, sniffed from the bytes** (kernel `MediaPolicy` `IMPORT_POLICY`): XML (`MediaType::Xml` from ADR 0016) up to 1 MB, PDF up to 5 MB, and **ZIP** up to 50 MB. ZIP is a new kernel `MediaType::Zip`: `PK\x03\x04` at offset 0, `MediaKind::Archive`, accepted only by this policy.
   - **Storage:** streamed to the bucket at `fiscal/<company_id>/<file_id>` with the size and SHA-256 computed while storing. `original_name` comes from the part's `filename` through the kernel `OriginalName` (ADR 0016 Decision 14).
   - **Analysis:** an **XML** is analysed **inline** (≤ 1 MB, milliseconds) and the answer carries its result row. A **PDF** gets the row "PDF: confira os dados" (Decision 5). A **ZIP** answers `202` with the row `expanding`; the job expands it (below) and the screen polls.
   - **Same bytes:** the same SHA-256 already in the batch answers `200` with the existing row, so "the same file twice counts once" (AC-4).
3. **Read the batch.** `GET /invoice-imports/{id}` gives the batch with `progress { total, analysed }` and one row per file, paged ≤ 100. `GET /invoice-imports` lists the caller's batches. The owner sees every batch of the company.
4. **Review.** The member decides per row on the screen:
   - keep an unverified signature;
   - restore a removed note;
   - confirm or type a PDF's fields: `PATCH /invoice-imports/{id}/files/{file_id}` with `{ fields }`, the typed fields of today's attach;
   - skip the row.
   - The partner is created through party's own form, pre-filled from the row's `partner_draft` (Decision 6).
5. **Confirm.** `POST /invoice-imports/{id}/confirm` takes `{ analysis_sha256, items: [ { file_id, action: "import"|"skip", keep_unverified_signature?: bool, restore?: bool } ] }`.
   - **Freshness.** `analysis_sha256` is the hash of the batch rows as last read. When rows changed (a file added, a row re-analysed), the answer is 409 `invoice_import_changed` and nothing is written. This is the same idea as ADR 0004 Decision 6's `document_sha256`.
   - **Re-check.** Each item is **re-checked authoritatively** (key, duplicates, company role, signature) and committed in **its own transaction**, so one file's failure never stops the others (AC-1).
   - **Writes per kept note:**
     - the `fiscal.invoices` row;
     - `received_invoice_details`;
     - `invoice_duplicatas`;
     - `invoice_files` rows pointing at the **same staged object**, which is not copied;
     - the audit record;
     - `FiscalNoteChanged`.
   - **Result.** The batch status becomes `confirmed`. The answer is the final summary per row: `imported`, `already_imported`, `already_attached` (with the account), `restored`, `refused` (with code and message), or `skipped`. The screen offers it as a CSV download (AC-12): `GET /invoice-imports/{id}/summary.csv`, with system names only and the original names as a column.
   - **Idempotency.** A second confirm of a confirmed batch answers `200` with the same summary. A concurrent duplicate key loses to the unique index and its row becomes `already_imported`.
6. **Expiry.** The job `Expired invoice imports` (hourly) deletes the staged objects of every row not imported in batches past `expires_at` or confirmed more than 24 h ago, then marks the rows. Imported objects belong to their notes from then on.

### Per-file analysis (inline for XML, in the job for zip entries; advisory, re-done on confirm)

In order; the first refusal ends the row:

1. **Read:** `nfe::read_verified(bytes, anchors)`. A file that does not read as an XML is refused as `invalid` on `file`, not stored past the batch, and its object is deleted with the batch (AC-5).
2. **Not importable:** homologation, a model other than 55, or a CT-e is refused (Decision 2 policy).
3. **Company role:** `nfe::company_role(data, company_documents)`, where the company documents come from the existing `CompanyDirectory`. `None` is refused with "Esta nota não é desta empresa." (AC-3, AC-23: neither the recipient nor the issuer).
4. **Duplicates, by key:**
   - in the same batch, `duplicate_in_batch`, pointing at the first row;
   - in fiscal, among live notes: `already_imported`, with a link (AC-4);
   - in fiscal among **removed** notes: `removed`, offering "Restaurar a nota" (`restore: true`, see below);
   - in finance only, as an attachment: `already_attached`, read through `DocumentDirectory::by_access_key` (ADR 0016 extension point (c)). See the AC-33 handling below.
5. **Signature:** `valid`, or `signature_not_verified` with the problem code (needs `keep_unverified_signature`).
6. **Enrichment** (never blocks):
   - the protocol line: "Protocolo informado no arquivo (não consultado na SEFAZ)" only when `protocol.status == 100 && key_matches && digest_matches`, otherwise "Sem protocolo no arquivo" (AC-11; Amendment 1, M1). The protocol never drives a decision;
   - `has_duplicatas`;
   - `partner` (the existing partner's id and name, or a `partner_draft`);
   - `link_suggestion` (Decision 7).

**A removed note imported again (AC-4).** The **existing record is restored**: `deleted_at` is cleared, the files are kept, and an XML is added if the note had only a PDF, which then locks the fields (`invoice_read_from_xml`). This is one record per key over time. Audit: `fiscal.invoice.restore`. The existing attach keeps creating new records when a removed key is attached by hand; aligning it is a follow-up for the PO.

**A key that exists only as a finance attachment (AC-19, AC-33).**
- Fiscal **creates the note record**, because the note record is fiscal's (ADR 0016 Decision 6.2) and the import exists to fill fiscal's books.
- `FiscalNoteChanged` then makes finance fill `document_invoices.fiscal_invoice_id`. The attachment and the note become **one record**, and no "possível duplicidade" warning is shown.
- The result row says **"Importada; já era anexo da conta {descrição}"** with a link. The spec words it "Já cadastrada como anexo da conta X"; that wording is for the PO, and the mechanism is the same.
- The XML exists twice (finance's copy and fiscal's copy). See Decision 8.

### Zip handling (zip bombs; AC-12)

The job `Invoice import zips` runs every 10 s under an advisory lock, one zip at a time per server, with `FOR UPDATE SKIP LOCKED` on rows in `expanding`. It reads the zip object (≤ 50 MB) into memory inside `spawn_blocking` and opens it with `zip::ZipArchive`.

**Batch-level limits.** Any breach marks the zip row `refused` with its reason and adds no entries:
- the central directory has at most 100 entries, counting directories;
- the batch total, zip entries plus loose files, is at most **100 files**;
- the sum of the **declared** uncompressed sizes is at most **50 MB** (AC-12);
- no entry is encrypted;
- every entry uses Stored or Deflate (others are refused).

**Per entry:**
- **Skipped silently:** directories, `__MACOSX/`, names starting with `.`, and `Thumbs.db`.
- **Read with a hard cap:** at most `limit + 1` bytes are read through `take()`, whatever the header says. The limit is 1 MB for an XML and 5 MB for a PDF, and the running total across entries is at most 50 MB. The compression ratio must be ≤ 200:1, or the entry is refused as `zip_entry_too_large`.
- **No zip inside a zip:** a nested zip is refused (`zip_nested`).
- **Sniffed and stored:** the type is sniffed (XML or PDF only) and each entry becomes **its own file row**, `parent_file_id` = the zip. It is stored at `fiscal/<company_id>/<entry_file_id>` and analysed as above.
- **Names:** the entry name is used **only** as `original_name`, after `OriginalName` keeps the last segment. It never goes into a key or a path, so zip-slip cannot happen.

**Afterwards.** The zip's own object is deleted after expansion. Its row stays as `expanded` for the summary.

The time budget is 60 s per zip; past it, the row becomes `refused` with `zip_timeout`. The job's memory peak is one zip (50 MB) plus one entry (5 MB).

### Limits and middleware

- **Upload route.** `POST /invoice-imports/{id}/files` gets a 51 MB body limit, the 10-minute upload time limit and the **streaming** upload counts shared with contracts and documents: 16 per server, 2 per caller, 6 per company. The reverse proxy needs the body timeout and minimum rate on this route as well (deploy note).
- **Confirm** writes at most 100 small transactions with no IO beyond Postgres; the 30 s default is enough.
- **Hours budget.** The assistant's 300 write items an hour (ADR 0004 Decision 8) counts the confirm as **one** item. The batch size limit of 100 is what bounds it.

## Decision 4: data model (schema `fiscal`, migration M1, additive)

### `fiscal.invoice_imports` (the batch, a transient work area)

| Column | Type | Rule |
|---|---|---|
| id | UUID PK | v7 |
| company_id | UUID NOT NULL | |
| created_by | UUID NOT NULL | |
| assistant_connection_id | UUID NULL | set when the assistant created the batch |
| status | TEXT NOT NULL | `CHECK IN ('open','confirmed','expired')` |
| created_at, expires_at | TIMESTAMPTZ NOT NULL | `expires_at = created_at + 24 h` |
| confirmed_at, confirmed_by | NULL | set together (`CHECK`) |

Indexes: `(company_id, created_by, status)`, and `(expires_at) WHERE status = 'open'`.

### `fiscal.invoice_import_files`

| Column | Type | Rule |
|---|---|---|
| id | UUID PK | also names the object `fiscal/<company_id>/<id>` |
| company_id | UUID NOT NULL | |
| import_id | UUID NOT NULL FK → invoice_imports ON DELETE CASCADE | |
| parent_file_id | UUID NULL FK → invoice_import_files | the zip an entry came from |
| media | TEXT NOT NULL | `CHECK IN ('xml','pdf','zip')` |
| size_bytes | BIGINT NOT NULL `> 0` | |
| sha256 | TEXT NOT NULL `~ '^[0-9a-f]{64}$'` | `UNIQUE (import_id, sha256)` |
| original_name | TEXT NULL | `OriginalName`, 1..255 |
| status | TEXT NOT NULL | `CHECK IN ('expanding','expanded','analysed','refused','imported','already_imported','already_attached','restored','skipped','discarded')` |
| result_code | TEXT NULL | e.g. `not_this_company`, `signature_not_verified`, `duplicate_in_batch`, `zip_nested` |
| access_key | TEXT NULL `~ '^[0-9]{44}$'` | index `(import_id, access_key)` |
| analysis | JSONB NULL | the row the screen and the assistant read: number, series, issuer (name, document), total, issued_on, role, signature code, protocol, has_duplicatas, partner / partner_draft, link_suggestion, typed fields of a PDF. Transient and never exported; deleted with the batch |
| invoice_id | UUID NULL | the note created or found |
| object_deleted_at | TIMESTAMPTZ NULL | set by expiry |
| created_at | TIMESTAMPTZ NOT NULL | |

JSONB is acceptable here because the table is a staging area with a 24 h life and is never queried by field. The facts that live on are columns in the tables below.

### `fiscal.received_invoice_details` (1:1 satellite of a received note; PK `invoice_id`)

| Column | Type | Rule |
|---|---|---|
| invoice_id | UUID PK FK → invoices ON DELETE CASCADE | |
| company_id | UUID NOT NULL | |
| company_role | TEXT NOT NULL | `CHECK IN ('recipient','issuer')`, where `issuer` is an own note issued elsewhere |
| source | TEXT NOT NULL | `CHECK IN ('xml','pdf_typed')` |
| signature | TEXT NOT NULL | `CHECK IN ('valid','valid_unchained','invalid','absent')` |
| signature_problem | TEXT NULL | the `SignatureProblem` code when `invalid` |
| signature_kept_by, signature_kept_at | NULL | set together, required when `signature IN ('invalid','absent')` (`CHECK`) |
| protocol_status | SMALLINT NULL | cStat |
| protocol_number | TEXT NULL | |
| import_id | UUID NULL | the batch (no FK: batches are purged) |

Notes attached before this ADR have no row, and the API answers `signature: "not_checked"` for them. There is **no back-fill**. A note kept from a PDF alone has `source = 'pdf_typed'` and `signature = 'absent'`, with no confirmation needed: "Sem XML" is its own mark (AC-9).

### `fiscal.invoice_duplicatas`

`(invoice_id FK ON DELETE CASCADE, position SMALLINT, company_id, number TEXT NULL, due_on DATE NOT NULL, amount BIGINT NOT NULL CHECK (amount > 0))`, PK `(invoice_id, position)`. These are facts read from the XML, immutable and stored once. The action reads them without fetching the XML from the bucket.

### Changes to existing tables

- **`fiscal.invoice_operations`:** the `CHECK` gains `'title'`, a link to a **manual account** (AC-7, AC-27: "operation or account").
  - `FinanceDirectory::operation_ids` gains `Title`, which accepts only titles of origin `manual`.
  - Done as drop and re-add `NOT VALID`, then `VALIDATE`, on a table of a few thousand rows.
- **`fiscal.invoice_files`** (expand step of Decision 8):
  - `ADD COLUMN storage_key TEXT NULL`;
  - `ADD COLUMN original_name TEXT NULL` (`CHECK 1..255`);
  - `ALTER COLUMN content DROP NOT NULL`;
  - `ADD CONSTRAINT invoice_files_one_place CHECK ((content IS NULL) <> (storage_key IS NULL)) NOT VALID`, then `VALIDATE`.
- **`fiscal.invoices`:** no column change. The list gains the filter `operation=none` ("Sem operação", AC-8), which uses `invoice_operations`.

## Decision 5: PDF (DANFE): stored, key read in the browser, fields confirmed by the member

**Choice.** The **frontend** reads the PDF's text layer with **`pdfjs-dist`** (Apache-2.0, exact version pinned ≥ 4.2.67, the fix for CVE-2024-4367). It runs with `isEvalSupported: false`, in its worker, and with no fonts or scripts from the network.

  > **Amendment (2026-12-11, PR #7): pdfjs-dist 6.** The text above stays as the original decision. From pdfjs-dist 6.x the version is still pinned exactly (≥ the CVE-2024-4367 fix), but `isEvalSupported` no longer exists. The no-eval guarantee now comes from the library itself, whose builds have no `eval` or `Function` code, plus the production CSP, which has neither `'unsafe-eval'` nor `'wasm-unsafe-eval'`. The reader passes `useWasm: false` and sets no `wasmUrl`, `cMapUrl` or `standardFontDataUrl`, so nothing is fetched from the network. Any change that adds `'wasm-unsafe-eval'` to the CSP needs a QA [Security] review.

- **The search.** It looks for 44 digits, allowing spaces and dots between groups, on the first two pages. It accepts a candidate only if it passes mod-11 and has model `55` at positions 21–22 (the same check as the kernel `AccessKey`).
- **What the key pre-fills.** From `AccessKey::parts()`: the issuer document, series, number, and year and month. The issuer name comes from the partner match.
- **What the member types or confirms.** Issue date and total, as in today's PDF-only attach.
- **On the server:** `PATCH /invoice-imports/{id}/files/{fid}` with `fields`. The server validates everything again (key mod-11 and model, the documents, the cents cap). It never trusts the browser.

**Where it runs.** On the import screen and on the upload page the assistant links to. For a PDF that came inside a zip, the review downloads the staged PDF through `GET /invoice-imports/{id}/files/{fid}/content` (behind the session, `Content-Disposition: attachment`, closed to the assistant) and runs the same read.

**Results.**
- **Key found:** fields pre-filled, and the member confirms. The note is kept with `source = 'pdf_typed'` and marked **"Sem XML"** (AC-9).
- **No key** (a scanned or image-only PDF): AC-9 applies. The PDF is kept and the member types the fields. The key is optional here: without one, the note is kept with kind `other`, as today's typed path allows.
- **Never shown as read from the XML:** `source = 'pdf_typed'`, the fields stay editable (today's rule), and the screen labels them "digitados".
- **A PDF with the key of an XML in the same batch** is attached to that XML's note as `received_pdf`: one note, two files. A PDF whose key matches an existing live note answers `already_imported` and creates nothing (AC-4).

**Alternatives rejected.**
- **Server-side `lopdf` or `pdf-extract`.** They put an untrusted-PDF parser in the API process (decompression bombs, panics, CPU), which breaks the kernel rule "the server never parses a PDF". They add a new crate family.
- **Reading the Code-128C barcode.** It needs rendering (pdfium, native) for vector DANFEs. It adds nothing over the text layer, which every digital DANFE prints.
- **OCR** of scanned PDFs is phase 2 (ADR 0016 Decision 12 hooks; `source = 'extracted'` + confirmation).

Feasibility: digital DANFEs from every emitter software print the key as text, so the expected hit rate on the accountant's files is high. Scanned ones fall back to typing.

## Decision 6: unknown partner: pre-filled draft and the partner naming rule

### Draft (fiscal builds it, party creates it)

**Who the partner is.**
- When the company is the recipient, the partner is the **issuer** (`emit`).
- When the company is the issuer, it is the **recipient** (`dest`).

**Looking for an existing partner.** It goes through a new party public query `find_partners_by_document(company_id, documents) -> Vec<PartnerRef { id, name, document, removed }>`, used by the `PartnerDirectory::by_documents` port. The match is the **exact** document, removed partners included: "parceiro removido" is shown and nothing is created.

**When none exists,** the row carries `partner_draft`:
- `name`: `business_name::suggest(xNome)` (rule below);
- `document`;
- `types`: `supplier` when the issuer has a CNPJ and the company is the recipient; `producer` when the issuer has a CPF; `customer` when the company is the issuer;
- `state_registration`: the `IE`, with `ISENTO` kept;
- `address`: from `enderEmit`/`enderDest`, each piece dropped if party's validation would refuse it;
- `phone`: from `fone` when present.

The screen opens party's normal partner form with these values. The member edits and saves through `POST /partners`, so every party rule applies and nothing is created unconfirmed (AC-6, AC-28). Confirming the batch never creates a partner.

**Each CNPJ is its own partner.** A branch's CNPJ (same 8-digit root) never matches the head office. `partner_document_in_use` stays the guard.

### The partner naming rule (written once; `shared_kernel::text::business_name`)

`pub fn suggest(raw: &str) -> String` is pure and deterministic, with tests pinning every example below. It is used by this import and by party's CNPJ lookup (Receita data comes in capitals). It **suggests only**: the member's typed name is always kept as typed (party's normal name rules apply).

1. **Clean.** Unicode NFC, trim, collapse inner whitespace, remove control and bidi characters, and cut at 200 characters on a word boundary.
2. **Keep what is already in mixed case.** If the text has both upper- and lower-case letters, it is kept as written except for step 5 (legal forms). Only text written all in capitals, or all in lower case, is re-cased.
3. **Re-case word by word.** Words are split on spaces, and also inside words on `-`, `/`, `'` and `.`. Each part gets its first letter upper and the rest lower, Unicode-aware: `ÇÃ` becomes `çã`, and `D'ÁVILA` becomes `D'Ávila`.
4. **Connectives in lower case** unless first: `a, à, ao, aos, as, às, com, da, das, de, do, dos, e, em, na, nas, no, nos, o, os, para, per, por, sob, sobre`. "COMERCIO DE GRAOS E CEREAIS" becomes "Comércio de Grãos e Cereais".
5. **Legal forms and company words**, canonical spellings, recognised as whole tokens anywhere:

   | Input forms | Output |
   |---|---|
   | `LTDA`, `LTDA.`, `Ltda`, `LIMITADA` as the last word | `Ltda` |
   | `S/A`, `S.A.`, `S.A`, `SA` (last word) | `S.A.` |
   | `ME`, `M.E.` (last word) | `ME` |
   | `EPP`, `E.P.P.` | `EPP` |
   | `EIRELI` | `Eireli` |
   | `MEI` | `MEI` |
   | `S/S`, `SS` (last word) | `S/S` |
   | `CIA`, `CIA.`, `Cia` | `Cia.` (so `& CIA` → `& Cia.`) |
   | a trailing ` - ME`, ` - EPP`, ` - LTDA` | the dash is kept: `Fulano Comércio - ME` |
6. **These stay in capitals:**
   - tokens with no vowel (`JBS`, `BRF`, `MT`, `PR`, `SC`);
   - Roman numerals (`II` to `XX`);
   - tokens with digits (`3M`, `BR163`);
   - the 27 UF codes as standalone two-letter tokens (`GO`, `PA`, `AM`, `ES`...), except where a token is also a connective (none collide).
7. **Accents are never removed.** When the source has no accents, which is typical of all-capital XML, a **fixed dictionary** restores them for unambiguous words only:
   - business words: Comércio, Indústria, Agropecuária, Agrícola(s), Agroindústria, Serviços, Distribuição, Distribuidora (unchanged), Importação, Exportação, Grãos, Máquinas, Peças, Veículos, Logística, Elétrica, Mecânica, Técnica, Química, Nutrição, Rações, Produção, Produtos (unchanged), Representações, Administração, Participações, Construção, Armazém, Armazéns, Associação, Irmãos, Fertilizantes (unchanged), Cerealista (unchanged), Transportes (unchanged);
   - proper names: São, João, José, Antônio, Conceição, Sebastião, Estêvão, Simões, Magalhães, Guimarães.
   - Words not in the list stay as they come, unaccented: no guessing (`LUIS` stays `Luis`).
   - The list lives in code, is extended by PR with a test, and is never learned from data.
8. **Name source.** The razão social (`xNome`), never the trade name. `xFant` goes to nothing in phase 1: party has no trade-name field.

Pinned examples:

| Input | Suggested |
|---|---|
| `AGROPECUARIA SAO JOAO LTDA` | `Agropecuária São João Ltda` |
| `COMERCIO DE PECAS E MAQUINAS AGRICOLAS DO PARANA LTDA - ME` | `Comércio de Peças e Máquinas Agrícolas do Parana Ltda - ME` (state names are not in the dictionary, so `PARANA` loses only its capitals) |
| `JOAO DA SILVA` | `João da Silva` |
| `BRF S.A.` / `BRF SA` | `BRF S.A.` |
| `TRANSPORTES IRMAOS XAVIER EIRELI` | `Transportes Irmãos Xavier Eireli` |
| `Cerealista Boa Safra Ltda.` (already mixed) | `Cerealista Boa Safra Ltda` |
| `COOPERATIVA AGROINDUSTRIAL C.VALE` | `Cooperativa Agroindustrial C.Vale` (`AGROINDUSTRIAL` stays, since only `Agroindústria` is listed) |

The Database Architect's review applies this rule to the companies' current partner names in a read-only check, to report how many existing names it would change. Nothing is rewritten: existing partners are never renamed by this ADR.

## Decision 7: link suggestion (AC-7, AC-27)

A new read port, `FinanceDirectory::matching_operations(company_id, partner_id, total_cents, role) -> Vec<OperationRef { kind, id, date, label }>` (at most 20). It is implemented over a finance public query and returns operations that are:
- **of the note's partner:**
  - the purchase's producer, the input purchase's supplier, the freight's carrier;
  - for an own note issued elsewhere, the sale's buyer;
  - a manual title's `partner_id`: a payable when the company is the recipient, a receivable when it is the issuer;
- **for exactly the note's total:** the purchase or sale `value`, the input purchase or freight total, the title `amount`, to the cent;
- **alive:** not canceled, reverted or removed.

Fiscal then removes the operations that **already have a live note** (its own `invoice_operations`). If **exactly one** remains, the row and the note carry `link_suggestion`. Otherwise there is none: zero, or two or more, gives no suggestion.

The suggestion is shown, never applied: the member links with the existing `PATCH /invoices/{id}` `{ operation, operation_id }`, which gains `operation = 'title'`. It is computed again on `GET /invoices/{id}` for a note without an operation, so a note imported before the operation existed gets a suggestion later.

## Decision 8: storage (Q-11 settled): received notes' files move to the bucket

**Decision:**
- **Received notes** (import and the existing attach): files go to the bucket at **`fiscal/<company_id>/<invoice_id>.<kind>`**, with `kind` = `received_xml` or `received_pdf`. The fixed suffix follows the kernel rule "a file made from an id: same key with a suffix", and makes the move idempotent. Imported files keep their staged key `fiscal/<company_id>/<import_file_id>`, recorded in `storage_key`.
- **Issued notes' files** (signed and authorized XML, DANFE, cancellation XML) **stay in the database**. They are written inside the SEFAZ issuing transaction, where adding bucket IO adds failure modes for no gain. A later ADR may move them.

**Why the bucket:**
- 100-file batches of up to 5 MB PDFs would grow the database and its backups by gigabytes a year;
- the kernel has one file store, and ADR 0016 driver 2 says not to add a second;
- export and purge already stream from it.

**Viewing.** Viewing is through the API only, behind the session: `GET /invoices/{id}/xml` and `/pdf`, unchanged. There are **no signed URLs**, by user decision D-3 for attachments, applied here too.

**XML stored twice (ADR 0016's Q-11).** The finance attachment keeps **its own copy**, and fiscal keeps its own. Reasons:
- one module never reads another module's prefix;
- the two have different lifecycles: a finance document can be purged when its links go, a fiscal note by its own retention;
- the cost is at most 1 MB per note that is both imported and attached.

**Recommendation to Maestro:** drop ADR 0016's "later step: finance points at fiscal's object". The *record* is one, through `fiscal_invoice_id`; the *bytes* may be two.

### Expand / contract (the existing BYTEA rows)

| Step | Release | What | Reversible |
|---|---|---|---|
| **E1** | R1 (migration M1 + code) | columns as in Decision 4; readers handle both `content` and `storage_key`; **writers still write BYTEA**; fiscal gains the kernel `storage` feature and its company purge first deletes `fiscal/<company_id>/` (`delete_prefix`), then rows, as the kernel rule says; export emits **stored entries** for rows with `storage_key` | yes (M1 down refuses if any `storage_key` is set) |
| **E2** | R2 (code only) | writers of received files write to the bucket (attach and import) | yes: R1 code still reads both |
| **B** | R2, one-off job `Move invoice files to bucket` (startup `Job::once`, then hourly until done) | batches of 50 received rows `WHERE content IS NOT NULL`, each in turn: `put` to `fiscal/<company>/<invoice_id>.<kind>` streaming the BYTEA, comparing the SHA-256 computed on the way with the stored one (mismatch: logged by id, row left), then `UPDATE ... SET storage_key = $k, content = NULL WHERE invoice_id = $i AND kind = $k AND content IS NOT NULL`. Idempotent: a repeated `put` of the same key is harmless; a row already moved is skipped | yes until C |
| **C** | R3, **user approval** | after `SELECT count(*) ... kind IN ('received_xml','received_pdf') AND content IS NOT NULL` is 0 in production: `ADD CONSTRAINT invoice_files_received_in_bucket CHECK (kind NOT IN ('received_xml','received_pdf') OR content IS NULL) NOT VALID`, then `VALIDATE`. `content` stays, for issued files | no |

TOAST space is given back to Postgres by autovacuum. No `VACUUM FULL` is needed at today's volume (a few hundred notes).

## Decision 9: "Criar conta a pagar a partir das duplicatas" (AC-25), owned by `finance`

**Read port.** `finance` gains `FiscalNoteReader::note_for_title(company_id, invoice_id) -> Option<NoteForTitle { invoice_id, number, issued_on, total, company_role, counterpart_document, duplicatas: Vec<Duplicata>, operation: Option<(kind, id)>, active }>`, implemented in `app` over a fiscal public query that reads `invoice_duplicatas`.

**Change to `finance.titles`** (one additive migration, `finance` M2): `ADD COLUMN fiscal_invoice_id UUID NULL`, plus `CREATE UNIQUE INDEX titles_fiscal_invoice_key ON finance.titles (company_id, fiscal_invoice_id) WHERE fiscal_invoice_id IS NOT NULL AND deleted_at IS NULL`.
- It is set **only** by this usecase, and only on a **manual** title. This is the existing pattern of `purchase_request_id` and `planting_id`.
- No `TitleOrigin` variant is added, so the title stays an ordinary editable manual account.

**Routes:**
- `GET /fiscal-notes/{invoice_id}/title-draft` is the preview, a pure read. It answers:
  - `kind`: `payable` when the company is the recipient, `receivable` when it is the issuer;
  - `partner { id, name }` or `partner_missing`;
  - `installments [ { number, due_on, amount } ]`, sorted by due date and numbered 1..n;
  - `total`, `note_total`;
  - warnings: `total_differs` (the installments' sum ≠ the note's total), `past_due { count }` (old notes);
  - `existing_title` when one exists;
  - `draft_sha256`.
- `POST /titles/from-fiscal-note` takes `{ invoice_id, category_id, description?, draft_sha256 }`.
  - **It refuses:**
    - 409 `fiscal_note_draft_changed` when the draft no longer hashes the same;
    - 422 `partner_missing`, "Cadastre o parceiro da nota antes de criar a conta.";
    - 422 `fiscal_note_without_duplicatas`;
    - 422 `invoice_operation_has_title`, "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.", when the note is linked to an operation that generates its own title;
    - 422 `invoice_linked_to_title`, when the note is already linked to a manual account;
    - the category kind check, as today.
  - **It creates** one title: Payable with an Expense category, or Receivable with an Income category. The description defaults to "NF-e {número} – {parceiro}", and the installments are the duplicatas'.
  - **Second confirm:** it answers **200 with the existing title** and `created: false`, using the unique index. A concurrent race is caught by that index and answers the same.

**Permissions.** Owner, or both `title:create` and `invoice:read` (the spec says `invoice:create`; `invoice:read` is enough to *read* the note and is what finance can check; **the PO confirms**). The payroll category rules of ADR 0016 Decision 9 apply to the title as to any other.

**Locking the other direction.** Fiscal's `PATCH /invoices/{id}` refuses to link a note that has a live title from its duplicatas, with 422 `invoice_has_title`, "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.". It checks through `FinanceDirectory::title_by_fiscal_invoice`.
- This stops a payable being counted twice: once from the duplicatas and once from a purchase.
- A race between the link and the create is possible in theory (two members, the same note, the same second). It is accepted and logged as Risk 6.

**"Sem nota fiscal" (ADR 0016 Decision 3).** Finance's view adds `OR (t.fiscal_invoice_id IS NOT NULL AND EXISTS active fiscal_notes WHERE invoice_id = t.fiscal_invoice_id)`. A note linked to a manual account with `operation = 'title'` arrives in the projection as `operation = 'title', operation_id = title_id`, which finance maps to the projection's `title_id` column.

## Decision 10: stock invariant (user rule, 2026-11-05)

**Invariant.** Importing, restoring, removing, purging or linking a note (to a purchase, sale, freight, input purchase or account), and creating a title from its duplicatas, **never moves stock**. Stock changes only through `inventory`'s own flows: tickets and receiving, pickups (withdrawals), transfers, and the movements of the operations registered in their own screens.

**Every path that could move stock as a side effect, and why none does:**

| Path | What it writes | Events it publishes | Can it reach `inventory`? |
|---|---|---|---|
| Batch upload, analysis, zip job | `fiscal.invoice_import*`, bucket objects | `ActionPerformed` | no |
| Confirm (import, restore) | `fiscal.invoices`, details, duplicatas, files | `ActionPerformed`, `FiscalNoteChanged` | no: `inventory` does not subscribe to `FiscalNoteChanged` (only `finance` does) |
| Link or unlink a note (`PATCH /invoices/{id}`), including to a purchase or input purchase whose stock already moved | `fiscal.invoice_operations` | `ActionPerformed`, `FiscalNoteChanged` | no: `FinanceDirectory::operation_ids` is a read; no purchase or input purchase is created or changed, so `PurchaseRegistered` / `InputPurchaseRegistered` are never published |
| Create a title from the duplicatas | `finance.titles`, `installments` | `ActionPerformed` | no: title registration publishes nothing `inventory` consumes; it never creates a purchase or an input purchase |
| Partner creation from the draft | `party.partners` (party's own route) | party's own | no |
| Note items (`det/prod`, quantities, NCM) | **not read** for anything in phase 1 | | no |
| Remove, purge, retention purge | fiscal rows, objects | `ActionPerformed`, `FiscalNoteChanged` | no |

**Rule for later work.** Any future "create a purchase / input purchase from a note" is out of scope (spec, Out of scope). It would need its own ADR, and the imported note's link must then never re-publish an operation's stock event. For a grain purchase, that is [ADR 0060](0060-grain-purchase-from-a-note.md) (#154).

**Tests that pin it:**

1. **`app` integration test (real Postgres, full event wiring):** `an_old_imported_note_linked_to_a_purchase_leaves_stock_balances_unchanged`.
   - **Setup:** seed a purchase that already moved grain through `PurchaseRegistered`, and an input purchase. Snapshot `inventory.stock_balances` and the count and checksum of `inventory.movements`.
   - **Steps:**
     - import an XML of an old note (issued last year) and confirm it;
     - link it to the purchase, then to the input purchase;
     - create the payable from the duplicatas of a second imported note;
     - restore a removed note;
     - run every subscriber until the outbox is empty.
   - **Assert:** the balances and movements are byte-equal to the snapshot.
2. **`fiscal` unit test:** `import_link_and_restore_publish_no_stock_event`. The outbox of each usecase holds only `ActionPerformed` and `FiscalNoteChanged`.
3. **`app` wiring test:** `inventory_consumes_only_its_known_inputs`. It asserts that the exact set of event types `inventory` subscribes to equals today's seven. Adding `FiscalNoteChanged`, or any fiscal or title event, fails it.
4. **`finance` unit test:** `creating_a_title_from_a_fiscal_note_publishes_no_stock_event`.

ADR 0016's `attaching_or_linking_a_document_never_moves_stock` covers attachments. Together these pin the user's rule on every path.

## Decision 11: assistant (AC-15, AC-31): upload link, preview, one confirmation per batch

**The upload link** is a page, not a token.
- `POST /invoice-imports` from the assistant (class `write`, label "Criar lote de importação de notas", generic preview: "Cria um link para você enviar os arquivos. Nada é importado até você confirmar.") answers `upload_url = <FRONTEND_URL>/fiscal/importar/<import_id>`.
- The page is a normal frontend route **behind the member's login**. Only the batch's creator, in the batch's company, sees it; anyone else gets 404.
- The URL carries no secret: forwarding it gives nothing to someone not logged in as that member.
- It runs the same upload and review UI as the screen, PDF key reading included. Files never pass through the chat (mcp-assistant Q-C).

**Operations** (`backend/assistant-operations.txt`):

| operation_id | Class | Label |
|---|---|---|
| `fiscal_invoice_import_register` | write | Criar lote de importação de notas |
| `fiscal_invoice_import_get` | read | Consultar lote de importação de notas |
| `fiscal_invoice_import_list` | read | Listar lotes de importação de notas |
| `fiscal_invoice_import_file_upload` | closed | - |
| `fiscal_invoice_import_file_content` | closed | - |
| `fiscal_invoice_import_file_update` | closed | - (PDF fields are checked by the member on the page) |
| `fiscal_invoice_import_summary` | closed | - (CSV bytes) |
| `fiscal_invoice_import_confirm` | **write_s** | Importar notas do lote |
| `finance_fiscal_note_title_draft` | read | Prévia da conta a partir das duplicatas |
| `finance_title_from_fiscal_note` | **write_s** | Criar conta a partir das duplicatas |

**Both `finance` rows stay `closed` for now (2026-12-30):** the create has no enricher in `mcp` yet, the preview leads nowhere without the create, and the catalog is close to its ceiling of 300,000 bytes. A person does it on the note's page.

**Enrichers** (`mcp`):
- **`fiscal_invoice_import_confirm`** reads `GET /invoice-imports/{id}` and lists one line per file: number, series, issuer name, total, and the result ("nova", "já importada", "já anexada à conta …", "removida: será restaurada", "recusada: motivo", "assinatura não verificada: só importa se você confirmar"). It adds the batch counts and sends `analysis_sha256`.
  - The assistant may set `keep_unverified_signature` only for items the member named in the chat. The preview shows those items in their own section.
  - PDF-only rows without member-confirmed fields are refused at apply with "Confira os dados do PDF na página de envio."
  - It is **one confirmation for the batch** (AC-15), up to 100 files: the confirm is one item, and the Q-D "one sensitive item" rule holds.
- **`finance_title_from_fiscal_note`** shows the partner, every installment (due date and amount), the total, the note total and the warnings, and sends `draft_sha256`.

**Privacy.**
- The assistant reads the note data (number, issuer, total, key), never file contents: byte routes are `closed` and the catalog keeps only JSON GETs.
- `original_name` is readable, as for attachments (D-4).
- `partner_draft` and `issuer.document` pass through `privacy.rs`'s `*_document` rule: dropped in lists, kept on a get.
- The audit carries the assistant mark through `assistant_connection_id` (AC-14).

The api and the mcp are redeployed together.

## Decision 12: permissions (AC-13, AC-21)

| Action | Who |
|---|---|
| Create a batch, upload, review, confirm, read **own** batches | owner or `invoice:create` (checked before any body is read; 403 otherwise) |
| Read any batch of the company | owner |
| Read imported notes, their files, summaries of confirmed batches | owner or `invoice:read` (existing) |
| Link or unlink a note | owner or `invoice:update` (existing) |
| Create the title from the duplicatas | owner, or `title:create` + `invoice:read` (Decision 9; PO to confirm vs `invoice:create`) |
| Create the partner | party's own (`partner:create`) |
| Restore a removed note through import | owner or `invoice:create` (restoring undoes a removal and creates nothing new; the member confirms it per row) |

Another company's batch, file or note answers 404, and no session answers 401 (AC-13).

**Payroll (AC-21).** A note linked to a manual title that finance says is a payroll title is hidden from fiscal's list, get, files and assistant reads for callers without `PAYROLL_READ`. The check uses the port `FinanceDirectory::payroll_titles(company_id, title_ids)` over ADR 0016's `finance.payroll_titles` view. The owner always sees it. As decided for attachments, counts and filters are computed over all notes.

## Decision 13: audit (AC-14) and personal data

The audit is written through the outbox in the same transaction. It carries metadata only: never content and never the object key.

| Action | Entity | `after` holds |
|---|---|---|
| `fiscal.invoice_import.create` | `invoice_import` | id, source (screen / assistant) |
| `fiscal.invoice_import.file_add` | `invoice_import_file` | id, media, size, sha256, `original_name`, parent zip |
| `fiscal.invoice_import.confirm` | `invoice_import` | counts per result, item decisions (ids, `keep_unverified_signature`, `restore`) |
| `fiscal.invoice.import` | `invoice` | the note (existing `invoice_json`) + `import_id`, files' sha256, `signature` and its problem, `signature_kept_by`, `company_role`, protocol status, duplicatas count |
| `fiscal.invoice.restore` | `invoice` | before / after `deleted_at`, files added |
| `fiscal.invoice.purge` (actor `System`, `reason: "retention"`) | `invoice` | id, key, files purged |
| `finance.title.register` (existing) | `title` | + `fiscal_invoice_id` |

- **`personal_fields`:** the existing invoice ones (issuer name and document, recipient document) plus `original_name`.
- **`subject_ids`:** the partner ids found.

## Decision 14: retention (AC-22), export, purge (AC-16)

**Retention.**
- **Constant.** `shared_kernel::retention::FISCAL_DOCUMENT_YEARS: i32 = 5`, flagged "confirmar com o contador". This proposes moving ADR 0016's `finance::documents::RETENTION_YEARS` to this shared constant, so the two cannot drift.
- **Retention end.** `retain_until = issued_on + 5 years`, computed and never stored. A note always has `issued_on`, so the "from upload when undated" clause never applies here.
- **Removal** of a received note stays soft (hidden) and also **deletes its operation link**, with the link in the audit's `before` ("removal hides and unlinks").
- **The retention job.** A daily `app` job, "Expired fiscal notes", at 03:30 Brasília, purges **removed** received notes whose `retain_until` has passed: objects first, then rows, audited as `System`.
- **The existing owner `purge`** of a received note **within** retention answers 422 `invoice_retained`, "Esta nota fica guardada até {data} (prazo legal). Ela já está removida das telas.". This follows the answered AC-22 and is flagged to the PO, because it changes today's behaviour of an existing route.
- Notes not removed stay while the company exists.

**Export (AC-16).** `fiscal`'s `export_company_page` keeps its folders and names:
- rows with `storage_key` become **stored entries** streamed from the bucket, as finance does; BYTEA rows stay inline until step B finishes;
- page weights are unchanged, because the sizes are known;
- `notas.csv` gains `Papel da empresa`, `Origem dos dados` (XML / PDF digitado), `Assinatura`, `Protocolo`, `Nome original do arquivo`;
- new `duplicatas.csv` (note id, position, number, due date, amount).

Batches are transient and not exported.

**Company purge.** `CompanyPurged` (which comes after the recorded .zip download, user D-2) runs `delete_prefix("fiscal/<company_id>/")` first, then the rows, as the kernel rule says. That covers staged files and note files.

**LGPD.** Notes carry the issuer's and recipient's names and CPFs (rural producers), so they are personal data. They leave the platform by removal plus the retention purge, or by the company purge. `analysis` JSONB holds the same data for at most 24 h and is deleted with the batch.

## Decision 15: company kinds (AC-32)

`fiscal::COMPANY_KINDS` is already `[Farm, GrainMerchant]`, and the new routes inherit it. The upload page and the assistant operations are listed only for those kinds, through the existing kind filter of `list_operations`.

## API sketch (for parallel frontend work with MSW)

```
POST   /invoice-imports                               -> 201 { data: { id, status, upload_url, expires_at } }
GET    /invoice-imports?status=                       -> { data: [batch], meta }
GET    /invoice-imports/{id}?page=                    -> { data: { id, status, expires_at, progress: { total, analysed }, counts: { new, already_imported, already_attached, removed, refused, unverified, pdf_pending },
                                                          analysis_sha256, files: [row] }, meta }
POST   /invoice-imports/{id}/files   (multipart file; Idempotency-Key) -> 201 row | 200 row (same bytes) | 202 row (zip expanding)
PATCH  /invoice-imports/{id}/files/{file_id}  { fields: { access_key?, number, series?, issuer_document, issuer_name, recipient_document?, issued_on, total } } -> row
GET    /invoice-imports/{id}/files/{file_id}/content  -> bytes (PDF/XML, attachment)
POST   /invoice-imports/{id}/confirm  { analysis_sha256, items: [ { file_id, action, keep_unverified_signature?, restore? } ] } -> { data: { summary: [result] } }
GET    /invoice-imports/{id}/summary.csv
GET    /fiscal-notes/{invoice_id}/title-draft          (finance)
POST   /titles/from-fiscal-note                        (finance)
GET    /invoices?operation=none                        ("Sem operação")
PATCH  /invoices/{id} { operation: "title", operation_id }  (new operation kind)
```

Row:

```json
{ "id", "parent_file_id", "media": "xml|pdf|zip", "original_name", "size_bytes", "status", "result_code", "message",
  "note": { "access_key", "number", "series", "issued_on", "total", "issuer": { "name", "document" }, "recipient": { "name", "document" }, "company_role": "recipient|issuer" } | null,
  "signature": "valid|valid_unchained|invalid|absent|null", "signature_problem", "protocol": { "status", "number" } | null,
  "has_duplicatas": true, "source": "xml|pdf_typed",
  "partner": { "id", "name", "removed" } | null, "partner_draft": { "name", "document", "types", "state_registration", "address", "phone" } | null,
  "existing": { "invoice_id", "removed": false } | null, "attached_to": [ { "title_id", "description" } ],
  "link_suggestion": { "kind": "purchase|input_purchase|freight|sale|title", "id", "label", "date" } | null,
  "invoice_id": null }
```

Errors:
- `invoice_import_limit` (422), `invoice_import_closed` (422), `invoice_import_changed` (409);
- `invalid` on `file` (type, size, empty, not an NF-e, homologation, model);
- `not_this_company`, `signature_not_verified`, `duplicate_in_batch`, `zip_*`: row result codes, not HTTP errors;
- `invoice_has_title`, `invoice_retained`, `fiscal_note_draft_changed`, `partner_missing`, `fiscal_note_without_duplicatas`, `invoice_operation_has_title`, `invoice_linked_to_title`.

## Migration plan

**M1, `fiscal` (`<ts>_add_invoice_import.{up,down}.sql`)**, with `SET LOCAL lock_timeout = '5s'`:
1. `CREATE TABLE` `invoice_imports`, `invoice_import_files`, `received_invoice_details` and `invoice_duplicatas`, with their indexes.
2. `invoice_files`: add `storage_key` and `original_name`; drop NOT NULL on `content`; add `invoice_files_one_place` `NOT VALID` + `VALIDATE`.
3. `invoice_operations`: replace the operation `CHECK` to add `'title'` (`NOT VALID` + `VALIDATE`).
- **Down:** it refuses (raises) if any `storage_key` is set or any operation is `'title'`, then drops everything in reverse.

**M2, `finance`:** `titles ADD COLUMN fiscal_invoice_id UUID NULL` (metadata only) plus the partial unique index; a small table, created inside the lock timeout. This joins ADR 0016's finance migration if the two ship together; the Database Architect decides.

**Data movement:** only step B of Decision 8, a job with checks, never a migration. Contract step C needs the user's approval.

**No back-fill** of `received_invoice_details` for old notes: they show "não verificada (anterior à importação)". Importing their XML again verifies it, and the row answers `upgrade_available` (Amendment 1, M8, with the exact rules in Amendment 2, M10). That gives an old note a details row and a verdict.

## Slices and file ownership (parallel plan)

The rule is one writer per module per wave. S0 is **shared with ADR 0016**, and the invoice-import build starts from it.

| Slice | Owner | Files | Depends on | Parallel with |
|---|---|---|---|---|
| **S0a Kernel NF-e reader** (ADR 0016 S0 + extensions) | backend-dev K (kernel integration) | `shared_kernel/src/nfe/{mod,access_key,depth,read}.rs`, fixtures; `storage/media.rs` (`Xml`, `Zip`, `Archive`); `storage/original_name.rs` (0016 D14); `events/fiscal.rs` (`FiscalNoteChanged`, with `operation` incl. `title`); `retention.rs`; `crates/fiscal` switches to `nfe::read` with identical behaviour | ADR 0016 + 0018 approval | S0b, S0c, design |
| **S0b Signature verification** | backend-dev S (security-sensitive, top tier) | `shared_kernel/src/nfe/{c14n,signature,anchors}.rs` + tests; `crates/fiscal/certs/icp-brasil/acs/` + README provenance; `deny.toml` reason text | S0a's `mod.rs` skeleton (a stub `verify` merged first, one hour) | S0a, S0c |
| **S0c Business name** | backend-dev K2 (fast tier) | `shared_kernel/src/text/business_name.rs` + table tests | none | S0a, S0b |
| **S1 Fiscal storage expand (E1)** | backend-dev F (`Owns: fiscal`) | M1 `invoice_files` part, `infra/database/invoice_repository.rs` dual read, `export/`, `company_fiscal/purge.rs` (`delete_prefix`), `Cargo.toml` features | S0a merged | S3, S4 |
| **S2 Fiscal import** | same backend-dev F (after S1) | M1 rest, `docs/import.md`, `application/usecases/import/*`, `infra/http/import.rs`, `infra/jobs/{zip,expire,retention,move_files}.rs` (the job bodies; `app` schedules them), `invoice update` (`title` op, `invoice_has_title`), `remove`/`purge` retention, `PERSONAL_FIELDS`, fiscal docs | S1, S0b, S0c | S3, S4, S6 |
| **S3 Finance title from note** | finance backend-dev (the ADR 0016 finance owner; scheduled in that owner's queue after 0016 S1, or a second finance instance with disjoint files if Maestro prefers) | M2, `usecases/title/from_fiscal_note.rs`, `ports/fiscal_note_reader.rs`, `infra/http/title_from_fiscal_note.rs`, `matching_operations` public query, `title_by_fiscal_invoice`, the view predicate in 0016's `title_document_flags` | S0a | S2 |
| **S4 Party lookup by document** | party backend-dev | `party::find_partners_by_document` public query; CNPJ lookup adopts `business_name::suggest` when that feature is built | S0c | S1–S3 |
| **S5 App integration** | backend-dev (integration) | `app/src/adapters/*` (ports: `PartnerDirectory::by_documents`, `FinanceDirectory::{matching_operations, title_by_fiscal_invoice, payroll_titles, operation_ids(Title)}`, `FiscalNoteReader`), `jobs/` schedule (zip 10 s, expire hourly, retention daily, move-files once + hourly), `router.rs` limits (51 MB, streaming counts), `TrustAnchors` from fiscal's bundle at startup, `assistant-operations.txt`, `openapi.json`, `mcp` enrichers (`fiscal_invoice_import_confirm`, `finance_title_from_fiscal_note`), the stock wiring test | S2, S3, S4 | S6, S7 |
| **S6 FE import screen + upload page** | frontend-dev (fiscal area) | `features/fiscal/import/*` (drop zone, per-file rows, progress, review, partner form hand-off, unverified confirm, restore, summary CSV), `app/fiscal/importar/[id]` route, `pdfjs-dist` (exact version, through FE integration for `package.json`) | design spec + API sketch (MSW) | S1–S5 |
| **S7 FE note detail** | same frontend-dev | "Sem operação" filter, link suggestion, signature / "Sem XML" marks, duplicatas action dialog (preview, category, confirm) | S6 | S5 |
| **E2 + B** (write to bucket + move job) | backend-dev F | flip in `attach.rs` / import writers; job body | R1 deployed | — |
| **C** contract | backend-dev F, after the user's approval | M3 constraint | B done in production | — |
| Design | Product Designer | `frontend/docs/design/screens/fiscal/import.md` | spec | S0–S5 |

**Gates:**
- QA [Backend] and QA [Frontend] per slice, and the Code Reviewer.
- **QA [Security]** on S0b (crypto, C14N, wrapping), S2 (zip, upload, isolation), S6 (`pdfjs-dist` supply chain, PDF in the browser), S5 (assistant classification).
- The Database Architect on M1, M2 and the expand/contract.
- QA [Integration & E2E] on the import → partner → link → title journey, the assistant upload-link journey, and the stock invariant test.

## Consequences

- `fiscal` gains a topic (import), 4 tables, 4 jobs and the bucket. Received files leave the database.
- The kernel gains `nfe` (reader, signature, C14N), `business_name`, `Zip` media, a retention constant and an event. No new crate enters `Cargo.lock`.
- Finance gains one column and one usecase. Party gains one public query.
- The assistant gains a file path through a page behind login, with no tokens in links.
- The frontend gains one dependency (`pdfjs-dist`).

## Risks

1. **Own C14N and signature code.** A bug gives false "tampered" verdicts (recoverable: the member confirms to keep) or false "valid" ones (serious). Mitigations:
   - real fixtures from both companies;
   - a round trip with `fiscal-crypto`'s own signatures;
   - tamper and wrapping tests;
   - QA [Security] review;
   - one implementation serves both features.
2. **"Valid" is not "authorized".** Without the chain check, a forger can re-sign a tampered XML with a self-made certificate naming the right CNPJ. The chain check (step 9) closes that, except for revoked certificates (no CRL). The protocol is shown separately. Full assurance is the SEFAZ lookup by key (user 6c, later). The screen's wording, "Assinatura verificada", must not say "autorizada na SEFAZ".
3. **The ICP-Brasil intermediate bundle goes stale.** A new AC gives `UntrustedChain`, so notes show "não verificada" until the bundle is updated. It is soft (confirm to keep). There is an update procedure in the certs README, and an alert when the `UntrustedChain` rate is above 10 % in a day.
4. **Zip bombs and hostile PDFs.** Hard caps are read, not trusted from headers. The PDF is never parsed on the server. pdf.js runs in the user's browser with eval off, a pinned version, and a supply-chain review.
5. **The expand/contract move.** A failed `put` leaves BYTEA in place, and a SHA mismatch is left and logged. The contract waits for a zero count and the user's approval. The export reads both forms throughout.
6. **Double payable.** A note linked to a purchase plus a payable from its duplicatas is guarded both ways (Decision 9). The concurrent race is accepted. QA adds a test for each guard.
7. **The naming dictionary is wrong for some name.** The rule only suggests, the member edits, and existing partners are never renamed.
8. **Owner purge refused within retention** (AC-22) changes an existing route. It is flagged to the PO and the user.
9. **Multi-CNPJ companies.** `company_role` takes a list of documents. Until the multi-CNPJ work lands, only the company's main document counts, and a branch's notes are refused as "not this company".

## Validation expectations

- **Kernel:**
  - `AccessKey::parts`;
  - read: every field, duplicatas (none, read, unreadable), protocol, tpAmb, model;
  - C14N against the W3C examples;
  - signature: real valid notes, every tamper, wrapping, unsupported algorithms, a signer that is not the issuer, a certificate expired at issue, an untrusted chain;
  - `business_name`, every example in Decision 6;
  - zip sniffing.
- **Fiscal:**
  - batch limits, the same bytes, the zip bomb suite (ratio, declared vs real size, nested, encrypted, 101 entries, 50 MB + 1);
  - per-row results, confirm idempotency and freshness, concurrent confirm, restore;
  - retention refusal, dual-read export, purge `delete_prefix`, the move job's idempotency and SHA mismatch.
- **Finance:** the draft, create, second create (200), every refusal, payable vs receivable, and "sem nota fiscal" via `fiscal_invoice_id`.
- **HTTP:** 401 / 403 / 404 per route (AC-13), another company's batch, a batch of another user (404 for a member, visible to the owner).
- **Stock:** the four tests of Decision 10.
- **MCP:** classification tests; enricher lines; `analysis_sha256` change gives 409; byte routes absent from the catalog.
- **E2E:** 40 XMLs plus one zip, with an unknown partner, a link suggestion, the duplicatas payable and the assistant's upload link.

## Amendment 1 (2026-11-05): QA [Security] design review conditions

Source: `inbox/reports/sec-review-adr-0018.md` (QA [Security], on 35520d63). Verdict: **approved with conditions**, with 0 critical, 2 high, 8 medium and 7 low findings. Every condition is adopted as written. Each item below names what it changes in the decisions above.

### H1. An unchecked chain is never "verified" (changes Decision 2)

- `SignatureVerdict::is_valid()` returns `true` only for `Valid { chain_checked: true }`.
- `Valid { chain_checked: false }` goes down the **confirm-to-keep** path, for import and for attachments (ADR 0016 `POST /documents` and `xml-preview`):
  - the member must confirm;
  - the note is marked "Assinatura não verificada";
  - the stored value and the audit keep `valid_unchained`.
- `xml-preview` returns the real verdict, and shows `valid_unchained` as not verified.
- **Startup.** In a production build, `app` refuses to start when the fiscal anchor bundle (roots plus intermediates in `crates/fiscal/certs/icp-brasil/`) is empty or fails to parse. `TrustAnchors::empty()` exists only under `#[cfg(test)]` or a test feature. The earlier text, "until the intermediates are bundled, fiscal hands in `TrustAnchors::empty()`", is withdrawn. S0b therefore ships with the intermediate bundle.

### H2. Node-identity binding (changes Decision 2, steps 1 to 5, and `read`)

`nfe::read` and `nfe::read_verified` share one locator. The verifier never searches the document again.

**`infNFe`**
- The document holds **exactly one** element whose local name is `infNFe`, in any namespace and anywhere in the document.
- It is in `http://www.portalfiscal.inf.br/nfe` and sits at the fixed path `NFe/infNFe`, where `NFe` is the root, or at `nfeProc/NFe/infNFe`, where `NFe` is a child of the root `nfeProc`.

**`NFe`, `Signature` and `protNFe`**
- The same "exactly one, at its fixed path, in its namespace" rule holds for each of them.
- `Signature` is a direct child of that same `NFe`, in the xmldsig namespace, and appears exactly once in the whole document.
- `protNFe` sits at `nfeProc/protNFe`.

**Reference**
- The `Reference` URI is resolved to **the same `roxmltree` node** that the reader used, compared by node identity.
- Id uniqueness counts every attribute named `Id`, `ID` or `id`, in any namespace, and needs exactly one match.
- An empty URI, an `#xpointer(...)` URI and any external URI give `ReferenceMismatch`.

**Enveloped-signature transform**
- It removes only the `Signature` that holds the Reference, which in NF-e is outside `infNFe`.
- Any `Signature` inside `infNFe` is `Malformed`, never silently excluded.
- A `Signature` with an `Object` child is `Malformed`.

**Where the data comes from**
- Every field of `NfeData` except `protocol` is read from inside that signed `infNFe` node.

### M1. Protocol wording (changes Decisions 2 and 3)

- The line is shown only when `status == 100 && key_matches && digest_matches`.
- Its text is "Protocolo informado no arquivo (não consultado na SEFAZ)". It never says "autorizada".
- The protocol is display only and drives no decision.
- Verifying the `protNFe` SEFAZ signature against the ICP chain is a follow-up.

### M2. Byte routes (changes Decisions 5 and 8)

The rule covers `GET /invoice-imports/{id}/files/{fid}/content`, `/invoices/{id}/xml` and `/invoices/{id}/pdf`, whether served from the bucket or from BYTEA.

- Each answer carries:
  - `Content-Disposition: attachment`, with a system file name;
  - `X-Content-Type-Options: nosniff`;
  - `Content-Security-Policy: default-src 'none'; sandbox`;
  - a fixed `Content-Type` taken from the sniffed media.
- `original_name` never goes into a header (D-4).

### M3. Visibility inside the company (changes Decisions 3, 7 and 11)

The rule covers `attached_to`, `link_suggestion`, `matching_operations` and the assistant enricher.

- They apply ADR 0016's visibility rules: `title:read` / `settlement:read`, and `PAYROLL_READ` for Folha titles.
- When the caller may not see a match, the row shows a generic text ("já anexada a uma conta") or a count, with no description and no id.
- `matching_operations` takes the caller's permissions and filters by them and by payroll.

### M4. Zip limits before the zip crate allocates (changes "Zip handling")

- Before `ZipArchive::new` runs, the server reads the EOCD record, and the ZIP64 EOCD when present. It refuses:
  - a declared entry count above 100;
  - a central directory above **64 KB**.
- `extract` is never called. Entries are read one at a time with `take(limit + 1)`.
- The compression ratio is computed on the bytes actually read, never on header sizes.
- The 60 s budget is enforced cooperatively, checked between entries and between read chunks, since a `spawn_blocking` thread cannot be cancelled.
- `deny.toml` / `cargo audit` track RUSTSEC advisories for `zip`.

### M5. Staged-bytes caps (changes Decision 3)

- Per batch: at most **200 MB** of stored bytes, and at most **5 zips not yet expanded**.
- Both are checked before the body is read, from the declared `Content-Length` when present, and again after storing. A breach answers 422 `invoice_import_limit` and deletes the object just stored.

### M6. Integrity of the move and of expiry (changes Decision 8 step B and Decision 3 expiry)

- **Step B.** After `put`, the stored object is verified by reading it back with `get` and hashing the stream. The provider's multipart checksum is never used, because it is not the file's SHA-256 (Amendment 2, M4). Only then is `content = NULL` set.
- **Serving and export.** A bucket-backed received file is hashed while it streams and compared with `invoice_files.sha256`. On a mismatch the request is aborted, the export build fails, and an alert is logged by id.
- **Expiry.** The job deletes a staged object only when no `invoice_files.storage_key` references it. This is checked in the same transaction as the row's status update.
- **Test.** An expired batch with imported and refused rows deletes only the refused objects.

### M7. Certificate and chain checks, stated (changes Decision 2 steps 6 to 9)

**Each CA certificate in the path**
- `basicConstraints cA=true`, with `pathLen` respected;
- `keyUsage keyCertSign`;
- its subject name equals the issuer name of the certificate below it;
- its validity covers `dhEmi`.

**The leaf certificate**
- it is not a CA;
- its `keyUsage` includes `digitalSignature` or `nonRepudiation`;
- the length of `SignatureValue` equals the modulus length.

**Where the certificates come from**
- Intermediates come **only** from the bundle.
- The single `X509Certificate` in the file is used only as the leaf.

**SubjectAltName**
- It must hold exactly one identifying ICP-Brasil `otherName`: an e-CNPJ or an e-CPF.
- Two of them, or a malformed one, gives `SignerNotIssuer`.
- The DER is parsed strictly, accepting the string types the ACs use.

**Issue date**
- The AAMM in the access key must equal the year and month of `dhEmi`. Otherwise the verdict is `Malformed`.

**Accepted limit (added to Risk 2)**
- There is no CRL check, so a leaked key that has since expired can still sign backdated notes.

### M8. A later verified XML can upgrade the record (changes Decision 3 duplicates and AC-33 handling)

**A verified XML for a key that already has a weaker record**
- This applies when the existing record for the key is unverified (`invalid`, `absent`, `valid_unchained`), `pdf_typed`, or an older note without a details row.
- The row answers `upgrade_available`, "Este XML confirma a nota já cadastrada", instead of stopping at `already_imported`.
- On confirm, with `upgrade: true` on the item:
  - the XML is added, or replaces the old one; the old file is kept and marked superseded;
  - the fields are re-read from the XML and locked;
  - the signature becomes `valid`;
  - the change is audited as `fiscal.invoice.upgrade`, with `before` and `after`.

**A different XML for the same key**
- When the signed digest, or the SHA-256, differs from the existing XML of the same key, the row answers `conflicting_content`, "Conteúdo diferente da nota já cadastrada". The new file is not kept.

**The same rules on the AC-33 path**
- They hold when the key exists only as a finance attachment.
- They also hold when the finance copy and the fiscal copy of the same key differ. Finance reports the attachment's digest through `DocumentDirectory::by_access_key`, which gains `xml_sha256` and `signed_digest`.

**Schema (M1)**
- `invoice_import_files.status` gains `upgrade_available`, `upgraded` and `conflicting_content`.
- `invoice_files` keeps the superseded XML as kind `received_xml_superseded`, added to the kind `CHECK`.

### Low items

- **L1. Algorithms.**
  - Only the exact NF-e URIs are accepted:
    - C14N `http://www.w3.org/TR/2001/REC-xml-c14n-20010315` (the "with comments" variant is dropped);
    - `enveloped-signature`;
    - `rsa-sha1` with `sha1`;
    - `rsa-sha256` with `sha256`, as a listed pair.
  - Any other pair, HMAC, DSA, ECDSA, MD5 or an unknown URI gives `UnsupportedAlgorithm`.
- **L2. `deny.toml`.** As stated in Decision 2 step 6: the reason text still says `fiscal-crypto` signs with private keys. It never says the advisory does not apply.
- **L3. pdf.js.**
  - Pin the exact version in the lockfile, ≥ 4.2.67, with `npm audit` and Dependabot.
  - Options: `isEvalSupported: false`, `enableXfa: false`, scripting off, text content only (no canvas or annotation layer), the first two pages only, and a worker timeout of 10 s.
  - Serve the worker, cmaps and standard fonts from `'self'`.
  - Add `worker-src 'self'` explicitly to the CSP. No `blob:` worker fallback and no `unsafe-eval`.
  - Extracted text never goes into `innerHTML`.
  - The optional Node `canvas` dependency is not installed in CI or production.
- **L4. Assistant text hygiene.** `xNome`, `original_name` and addresses have control and bidi characters stripped and are capped at 120 characters in enricher lines. They stay inside the preview's data fields, never in its instruction text.
- **L5. Concurrency.**
  - Confirm takes `SELECT ... FOR UPDATE` on the batch row and sets the status `confirming`, which is added to the `CHECK`.
  - An upload or PATCH into a batch that is `confirming` or `confirmed` answers 422 `invoice_import_closed`.
  - The apply object binds `analysis_sha256` and every item carrying `keep_unverified_signature`, `restore` or `upgrade`. The preview lists those items in their own section.
- **L6. Title preview.** The duplicatas preview, on the screen and in the enricher, shows the note's mark ("Assinatura não verificada" / "Sem XML") next to the installments.
- **L7. Logs.**
  - Parse, signature, zip and move errors log ids and fixed codes only.
  - They never log XML content, names, CPF/CNPJ, `original_name` or object keys.
  - The `UntrustedChain` alert counts codes only.

### S0b definition of done: the security gate test list (verbatim from the review)

S0b, and the S2 and S6 parts listed here, are done only when every item below exists and passes. QA [Security] gates against this list.


**Fixtures** (in `shared_kernel/src/nfe/fixtures/`, anonymised only outside the signed bytes, or re-signed with a test ICP chain):
- at least 3 real authorized NF-e 4.00 from each company, received and issued, from at least 2 different emitter programs;
- a branch note signed with the head office's e-CNPJ;
- a note signed with an e-CPF (rural producer);
- an issued note signed by `fiscal-crypto` (round trip);
- one with an `nfeProc` wrapper and one bare `NFe`;
- one with a prefixed xmldsig namespace, and one with an extra namespace declared on an ancestor.

**A test PKI** (generated, never a real key in the repository): test root, intermediate and leaf, with e-CNPJ and e-CPF SANs. Variants:
- expired at `dhEmi`;
- not yet valid;
- self-signed with the right CNPJ;
- a leaf with `cA=true`;
- an intermediate without `keyCertSign`;
- a 1024-bit key;
- two SAN identities;
- neither SAN OID.

**Tamper cases** (each must give `DigestMismatch` or `BadSignature`, never `Valid`):
- change one byte in each field the reader reads (`vNF`, `CNPJ`/`CPF` of emit and dest, `nNF`, `serie`, `dhEmi`, `tpAmb`, `mod`, `tpNF`, each `dup/vDup` and `dVenc`, `xNome`, `IE`, the address);
- change one byte in `SignedInfo`, in `DigestValue` and in `SignatureValue`;
- replace the certificate.

**Signature-wrapping cases** (each `Malformed` or `ReferenceMismatch`):
- a second `infNFe` before or after the signed one, in the same or another namespace, inside a foreign element or inside `Signature/Object`;
- a duplicate `Id`, including `ID`, `id` and a namespaced `x:Id`;
- a Reference URI pointing to another element, an empty URI, `#xpointer(...)` and external URIs;
- two `Reference` elements, two `Signature` elements, and a `Signature` moved inside `infNFe`;
- a `Signature` in the wrong namespace, a `Signature` with an `Object` element;
- an `nfeProc` holding two `NFe`;
- a fake `infNFe` with an unsigned copy placed first.

**Algorithm cases:**
- XSLT, XPath and base64 transforms;
- a missing enveloped transform, and the transforms in reverse order;
- HMAC-SHA1 with `HMACOutputLength`;
- DSA, ECDSA and MD5 URIs;
- an unknown canonicalization;
- a mismatched digest/signature pair.
Each must give `UnsupportedAlgorithm`, with no transform executed.

**C14N cases:**
- the W3C examples 3.1 to 3.4 and 3.6;
- attribute values containing tab, newline and CR character references;
- text containing `&#xD;`, `>`, `&`;
- a comment and whitespace inside `infNFe` (still valid);
- inherited `xml:` attributes;
- unused prefixed namespaces on ancestors;
- a default namespace being undeclared.

**Verdict policy:**
- `valid_unchained` goes down the confirm-to-keep path for import *and* for attachments (H1);
- production startup with empty anchors fails;
- a protocol line that is forged (wrong `digVal`, or a protocol taken from another note) is not shown as matching (M1).

**XML hostile set**, moved from fiscal and run through `read_verified`:
- billion laughs, external entity, DOCTYPE, depth 65, 1 MB + 1, UTF-16, an invalid UTF-8 byte;
- a 1 MB file of attributes on one element, and a 1 MB flat file of siblings, each within a time bound.

**S2 zip suite:**
- a declared count above 100 refused before `ZipArchive` opens (M4);
- a central directory above the byte cap;
- declared sizes that lie (small header, large stream);
- a ratio above 200:1;
- overlapping local entries;
- 50 MB + 1 in total;
- an encrypted entry, the bzip2/lzma methods, a nested zip;
- `../` and absolute names, and names with control or bidi characters;
- a ZIP64 EOCD;
- the time budget, using a slow-entry test hook;
- the staged-bytes caps (M5);
- expiry never deleting a referenced object (M6).

**S2 isolation and permissions:**
- 401 / 403 / 404 on every route;
- another company's batch, and another user's batch;
- `attached_to` and `link_suggestion` for a caller without `title:read` or `PAYROLL_READ` (M3);
- the byte-route headers (M2).

**S6:** a unit test of the pdf.js options, and CSP header tests (`worker-src`, no `unsafe-eval`); a malicious PDF with JavaScript and a font payload that the text-only path never executes; a PDF with a forged key that the server rejects.


### Follow-ups recorded

- Verify the `protNFe` SEFAZ signature against the ICP chain (M1).
- Expect Amendment 2 from the Database Architect's review of M1, M2 and the expand/contract.


## Amendment 2 (2026-11-05): Database Architect review conditions and the alphanumeric access key

Source: `inbox/reports/dba-review-adr-0018.md` (on 35520d63). Verdict: **approved with conditions**, with 2 high, 9 medium and 12 low findings. Every condition is adopted as written. The items below name what changes. **The DBA has not yet reviewed Amendment 1's schema additions**:
- the statuses `upgrade_available`, `upgraded`, `conflicting_content` and `confirming`;
- the kind `received_xml_superseded`;
- the `DocumentDirectory` fields `xml_sha256` and `signed_digest`.

Those go to the DBA at the S2 gate, or earlier on request.

### H1. A fresh object key for every write (replaces Decision 8's key scheme)

- **Keys.** Every write of a received file, by an E2 writer, the move job, a restore, an upgrade (Amendment 1, M8) or a re-attach, stores at a **fresh key** `fiscal/<company_id>/<file_uuid_v7>`, recorded in `invoice_files.storage_key`.
  - An object is never overwritten.
  - Idempotency comes from the column, not from the key's name.
  - The key `fiscal/<company_id>/<invoice_id>.<kind>` is withdrawn.
  - An imported file keeps its staged key, which is already a file id.
- **The move job's update:** `UPDATE fiscal.invoice_files SET storage_key = $new WHERE invoice_id = $i AND kind = $k AND sha256 = $sha_read AND content IS NOT NULL`.
  - It writes `storage_key` only; `content` is kept for B1 (see M4).
  - When it matches 0 rows, the job deletes the object it just put.
- **A replace** (upgrade, a restore adding a file) enqueues the previous key in `pending_object_deletions` inside its transaction. The object is deleted after the commit (H2 pattern).
- **Index:** `CREATE UNIQUE INDEX invoice_files_storage_key ON fiscal.invoice_files (storage_key) WHERE storage_key IS NOT NULL`.
- **Test:** `a_file_replaced_while_the_move_job_runs_keeps_the_new_bytes`, using two connections.

### H2. Purges delete the rows first, under a lock, and leave tombstones (replaces Decision 14's "objects first, then rows")

New table **`fiscal.pending_object_deletions`** `(storage_key TEXT PK, company_id UUID NOT NULL, reason TEXT NOT NULL CHECK IN ('retention','owner_purge','replace','batch_expiry'), created_at TIMESTAMPTZ NOT NULL)`, with an index on `(created_at)`.

**Retention purge.** Each note runs in one transaction:
1. `SELECT … FROM fiscal.invoices WHERE company_id = $1 AND id = $2 AND direction = 'received' AND deleted_at IS NOT NULL FOR UPDATE SKIP LOCKED`.
2. Re-check that the note is purgeable, with the shared retention function (L8).
3. Collect the note's `storage_key`s.
4. `DELETE` the invoice. The cascades remove its files, details, duplicatas and operation link.
5. Insert one tombstone per key.
6. Enqueue the audit record and `FiscalNoteChanged` (with the version bumped, M5).
7. Commit.

After the commit, the job deletes the objects and then their tombstones. **Every run starts by retrying the leftover tombstones.**

**Selection** uses keyset order, `ORDER BY issued_on, id`, in batches of 500. It is served by the index `invoices (issued_on, id) WHERE direction = 'received' AND deleted_at IS NOT NULL` (L3).

**Restore** (import, and the hand attach, M3):
- It takes `FOR UPDATE` on the target row, without `SKIP LOCKED`.
- It runs `UPDATE fiscal.invoices SET deleted_at = NULL, version = version + 1 WHERE id = $1 AND deleted_at IS NOT NULL RETURNING id`.
- Zero rows means the note was purged meanwhile, and the item becomes a new import.

The **owner `purge`**, replaces, and the **batch expiry** (M1) use the same tombstone table.

**Tests:**
- `a_restore_committed_during_the_retention_purge_keeps_the_files`;
- `a_failed_object_delete_after_a_purge_is_retried`.

### M1. A staged object is owned by reference, and expiry locks the batch

This replaces the status-based list in Decision 3's "Expiry" and refines Amendment 1, M6.

**Ownership.** A staged object is deleted only when `NOT EXISTS (SELECT 1 FROM fiscal.invoice_files WHERE storage_key = $key)`. The H1 unique index serves this check.

**Expiry order:**
1. Lock the batch `FOR UPDATE`.
2. Set `status = 'expired'` (a confirmed batch stays `confirmed`).
3. Enqueue the unreferenced keys as tombstones, with reason `batch_expiry`.
4. Commit.
5. Delete the objects.
6. Stamp `object_deleted_at`.

### M2. Confirm is serialized by a `confirming` status

This gives the `confirming` status from Amendment 1, L5 its exact semantics.

**Claiming the confirm.** The first statement is `UPDATE fiscal.invoice_imports SET status = 'confirming', confirm_started_at = now() WHERE id = $1 AND company_id = $2 AND status = 'open' AND expires_at > now() RETURNING id`. Only one caller wins. The losers get:
- on `confirming`: 409 `invoice_import_in_progress`, "A importação deste lote já está em andamento.";
- on `confirmed`: the stored summary (200).

**Each item** runs in its own transaction. It:
- locks the batch `FOR SHARE`;
- writes the note;
- writes the row's **final status and result**.

A crashed confirm can therefore be resumed, and rows already final are skipped.

**The last statement** sets `confirmed`, `confirmed_at` and `confirmed_by`.

**Expiry and confirm** do not race. Expiry ignores a `confirming` batch younger than 1 h. It resumes an older one through the same usecase, as `System` on behalf of `confirmed_by = created_by`, with the decisions already stored per row in M1 (column `decision JSONB NULL` on `invoice_import_files`, written at confirm start).

**Schema:**
- `invoice_imports` gains `confirm_started_at TIMESTAMPTZ NULL`;
- the status `CHECK` includes `confirming`;
- `CHECK ((status = 'confirmed') = (confirmed_at IS NOT NULL))`;
- `CHECK ((confirmed_at IS NULL) = (confirmed_by IS NULL))`.

### M3. One record per access key: the restore target, the error mapping, issued notes, and the hand attach

- **Restore target.** It is deterministic: `ORDER BY deleted_at DESC, id DESC LIMIT 1` among the removed records of the key, locked as in H2.
- **Error mapping.** A `23505` on `invoices_access_key_key` maps to `already_imported`. This holds both for the import `INSERT` and for the restore `UPDATE`, inside the item's transaction.
- **Issued notes.** The key index also covers notes the system **issued**. Analysis looks across both directions. An imported XML of a note the system issued answers `already_imported`, with the wording "Esta nota foi emitida pelo sistema." (the PO confirms the text).
- **Hand attach of a removed key.** **The existing hand attach (`POST /invoices`) also restores**, in the **same release** as the import (S2), not as a follow-up. Decision 3's sentence "aligning it is a follow-up for the PO" is withdrawn.
  - Why: without this, a second `invoice_id` per key appears, and `titles_fiscal_invoice_key` would then allow a second payable from the same duplicatas.
  - The PO is told; only the wording is the PO's.
- **Tests:**
  - `two_batches_confirming_the_same_key_create_one_note`;
  - `a_restore_racing_a_new_import_of_the_key_yields_one_live_note`;
  - `a_hand_attach_of_a_removed_key_restores_the_note`.

### M4. Expand/contract phases and their rollback (replaces Decision 8's table and Amendment 1's M6 step B)

| Phase | What | Rollback |
|---|---|---|
| **E1** (R1, migration M1) | `CHECK (content IS NOT NULL OR storage_key IS NOT NULL)` ("at least one place") **instead of** `invoice_files_one_place`; `CHECK (storage_key IS NULL OR kind IN ('received_xml','received_pdf','received_xml_superseded'))`; readers prefer `storage_key` when set | R1 → R0 only while no `storage_key` exists (M1 down refuses otherwise) |
| **E2** (R2) | received-file writers put to a fresh key and write `storage_key` with `content = NULL` | R2 → R1 any time (R1 reads both) |
| **B1** copy (job) | put to a fresh key, **read back with `get` and hash the stream**; on a match set `storage_key` (H1 guarded update) and **keep `content`**; on a mismatch log the id and delete the object; `pg_try_advisory_lock` so two servers never run it | `UPDATE … SET storage_key = NULL` + delete the objects |
| **B2** release (separate run, recorded in the delivery log) | only after B1 covers every received row **and a fresh base backup exists**: `UPDATE … SET content = NULL WHERE storage_key IS NOT NULL AND content IS NOT NULL AND kind IN (…) AND sha256 = $sha` in batches of 50; then `VACUUM (ANALYZE) fiscal.invoice_files` once, sizes before/after recorded (L7) | only by a reverse job (bucket → BYTEA), kept in the code until C, or from the pre-B2 backup |
| **C** (R3, migration M3, **user approval**) | `invoice_files_received_in_bucket CHECK (kind NOT IN ('received_xml','received_pdf') OR content IS NULL)` with the DO-block proof (zero count) | `DROP CONSTRAINT` |

### M5. `fiscal.invoices.version` is bumped on every write

- **Ordering.** M1 sorts **after**, and depends on, ADR 0016 S0's fiscal migration that adds `invoices.version BIGINT NOT NULL DEFAULT 0`. Decision 4's "no column change" refers only to this ADR's own changes.
- **The bump.** The repository's `save` always sets `version = version + 1`, and `FiscalNoteChanged` carries the value after the bump. This covers every write: import insert, restore, upgrade, link or unlink (including `title`), removal (which unlinks), retention purge and owner purge. Purge events carry `version + 1`, read under the H2 lock.
- **Finance's projection:**
  - it maps `operation = 'title'` to `fiscal_notes.title_id`, with `operation` and `operation_id` set to NULL;
  - `CHECK (NOT (operation IS NOT NULL AND title_id IS NOT NULL))`;
  - upserts use `WHERE source_version < EXCLUDED.source_version`.

### M6. A per-key lock links an attachment and a note atomically (finance side, recorded in both ADRs)

- **The lock.** Finance's document attach transaction and its `FiscalNoteChanged` subscriber transaction both take `pg_advisory_xact_lock(hashtextextended('finance-nfe:' || company_id || ':' || access_key, 0))`.
- **The attach** then fills `fiscal_invoice_id` from `finance.fiscal_notes` (active, same key), falling back to the port.
- **The subscriber** updates `document_invoices` and upserts the projection in one transaction.
- **Test:** `an_attach_racing_an_import_of_the_same_key_ends_linked`.
- **ADR 0016** must carry this as well. It is for the Maestro to reconcile.

### M7. The `received_invoice_details` CHECKs (replaces Decision 4's rule)

- `CHECK (source = 'pdf_typed' OR signature = 'valid' OR (signature_kept_by IS NOT NULL AND signature_kept_at IS NOT NULL))`. A `valid_unchained` note needs the member's confirmation, exactly like `invalid` and `absent` (Amendment 1, H1), and the database enforces it.
- `CHECK ((signature_kept_by IS NULL) = (signature_kept_at IS NULL))`.
- `CHECK ((signature = 'invalid') = (signature_problem IS NOT NULL))`.
- `CHECK (source <> 'pdf_typed' OR signature = 'absent')`.
- `CHECK (protocol_status IS NULL OR protocol_status BETWEEN 100 AND 999)`.

A restore or upgrade that adds an XML **upserts** the row.

### M8. Batches are deleted 7 days after expiry or confirmation

- **The job.** The expiry job deletes `invoice_imports` rows, which cascade their files and `analysis`, once `status IN ('expired','confirmed')`, `coalesce(confirmed_at, expires_at) < now() - interval '7 days'`, and no tombstone of the batch remains.
- **The summary CSV** stays downloadable for those 7 days. **The PO confirms the 7 days.**
- **Indexes:** `(expires_at) WHERE status = 'expired'` and `(confirmed_at) WHERE status = 'confirmed'`.
- **What survives.** `received_invoice_details.import_id` has no FK and outlives the batch.
- This corrects Decision 14's sentence "deleted with the batch" (it now has a job behind it).

### M9. Alphanumeric CNPJ in the access key: confirmed, cross-cutting

**What the rule is.** NT Conjunta 2025.001 v1.00 (Receita Federal / ENCAT, 25 Apr 2025), in force from **July 2026**, says:
- The key stays 44 characters, with the layout `^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$`. Positions 7 to 20 hold the issuer's CNPJ: 12 alphanumeric characters and 2 numeric check digits.
- The key's check digit stays **mod-11 over all 43 characters, each valued at its ASCII code − 48** (`'0'..'9'` → 0..9, `'A'` → 17, `'Z'` → 42), with the same weights 2..9 from the right. For digit-only keys the result is identical to today's.
- The DANFE barcode can no longer be CODE-128C (digits only) for such keys. The NT's Annex covers the barcode change.
- Authorizers reject alphanumeric keys before the activation date.

These sources are secondary summaries of the official NT; the backend dev of S0a checks the official PDF's Annex II before coding: the [official NT on the NF-e portal](https://www.nfe.fazenda.gov.br/portal/exibirArquivo.aspx?conteudo=5ZkvIZt10mQ%3D), [Tecnospeed](https://blog.tecnospeed.com.br/novo-cnpj-nota-tecnica/), [NS Tecnologia](https://blog.nstecnologia.com.br/nt-2025-001-v1-00-cnpj-alfanumerico/), [NFE.io](https://nfe.io/docs/release-notes/2026-3-cnpj-alfanumerico/documentacao-tecnica/).

**What it changes, and where.** This is a cross-cutting item. The kernel `Document` already accepts an alphanumeric CNPJ (`shared_kernel/docs/value-objects.md`), so `party` partner documents are already correct.

| Where | Today | Change | Slice |
|---|---|---|---|
| `shared_kernel::nfe::AccessKey` (moved from `fiscal/enterprise/value_objects/access_key.rs`) | digits only; `check_digit` uses `digit - b'0'` | accept `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`, uppercase input, value = ASCII − 48; `parts()` returns the CNPJ as text; the CNPJ inside the key is validated with the kernel `Document` | **S0a (both features)** |
| `fiscal.invoices.access_key` CHECK `^[0-9]{44}$` | | widen to `^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$` in M1; widening is additive, so a superset needs only the trivial DO block | M1 |
| `invoice_import_files.access_key` (this ADR) | | the widened pattern | M1 |
| ADR 0016 `document_invoices.access_key` and `document_receipts.nfce_access_key` | | the widened pattern | ADR 0016 S1 (Maestro to reconcile) |
| pdf.js key search (Decision 5) | 44 digits | the alphanumeric pattern, validated by the same algorithm | S6 |
| XMLDSig signer check (Decision 2, step 7) | compares the 8-digit root | compares the 8-character alphanumeric root; the e-CNPJ `otherName` may carry letters | S0b |
| **existing** `fiscal/infra/gateways/certificate_reader.rs` | `digits()` drops every non-digit from the e-CNPJ SAN, so an alphanumeric certificate yields no CNPJ and the company's A1 is refused | keep `[0-9A-Z]`, validate with `Document` | **outside this ADR** (issuing) |
| **existing** `fiscal/infra/gateways/danfe/barcode.rs` (`code128c`) | digits only, so a key with letters gets no barcode | CODE-128 set B (or the NT's layout) for alphanumeric keys | **outside this ADR** (issuing) |
| **existing** `fiscal/infra/gateways/danfe/data.rs::document` | formats only all-digit documents | format alphanumeric CNPJs too | outside this ADR |
| **existing** issuing through `fiscal-core` 0.7's `xml_builder` | not known whether it builds keys and check digits for alphanumeric CNPJs | verify upstream; a fork or an update may be needed | outside this ADR (Plugin Researcher or Architect) |
| `fiscal`'s CT-e attach (`received_xml::read`) | | same `AccessKey`, so it benefits automatically | S0a |

**Fixtures.**
- An access key with an alphanumeric CNPJ, built from the kernel's test CNPJ `12ABC34501DE35`.
- A tampered letter, which must fail the check digit.
- Lowercase input, which `new` normalizes to uppercase.

**Flag to Maestro.** The four "existing" rows concern the company **issuing** with an alphanumeric CNPJ of its own. New companies have been able to get one since July 2026. They likely need an Architect or backend slice of their own in `fiscal` issuing, outside this ADR.

### Low items

- **L1. Company-scoped composite foreign keys.**
  - `fiscal.invoices` gains `UNIQUE (id, company_id)`. It is a superset of the PK, so it cannot reject an existing row; the migration says so.
  - `received_invoice_details` and `invoice_duplicatas` point at `(invoice_id, company_id) → invoices (id, company_id) ON DELETE CASCADE`.
  - `invoice_import_files`:
    - `(import_id, company_id) → invoice_imports (id, company_id)`, which needs `UNIQUE (id, company_id)` on `invoice_imports`;
    - `UNIQUE (id, import_id)` and `(parent_file_id, import_id) → invoice_import_files (id, import_id)`.
  - `invoice_files`:
    - `CHECK (storage_key IS NULL OR storage_key ~ '^fiscal/[0-9a-f-]{36}/[0-9a-f-]{36}$')`;
    - every read joins `invoices` and adds `AND (f.storage_key IS NULL OR f.storage_key LIKE 'fiscal/' || i.company_id || '/%')`.
- **L2. Constraints are added plainly.** On these small tables, constraints are a plain `ADD CONSTRAINT`, not `NOT VALID` plus `VALIDATE` in the same transaction (this corrects Decision 4 and the migration plan). Each CHECK added over existing rows carries the DO-block proof from `production-data.md`. `DROP NOT NULL` changes metadata only.
- **L3. Indexes to add.**
  - `invoice_import_files (parent_file_id) WHERE parent_file_id IS NOT NULL`;
  - `invoice_import_files (created_at) WHERE status = 'expanding'`;
  - `fiscal.invoices (issued_on, id) WHERE direction = 'received' AND deleted_at IS NOT NULL`;
  - the unique `storage_key` index (H1).
- **L4. Limit races.**
  - Batch creation takes `pg_advisory_xact_lock` per company before counting open batches.
  - An upload re-checks the 100-file limit and the byte caps (Amendment 1, M5) in its insert transaction, with the batch `FOR UPDATE`.
  - Identical bytes use `INSERT … ON CONFLICT (import_id, sha256) DO NOTHING RETURNING id`. The loser deletes its own object and answers the winner's row.
  - A failed insert after the put deletes the object on a best-effort basis; the company purge covers what remains.
- **L5. `finance.titles.fiscal_invoice_id` (M2).**
  - Add `CHECK (fiscal_invoice_id IS NULL OR origin = 'manual')`, with the trivial DO block.
  - The usecase catches `23505` on `titles_fiscal_invoice_key` and answers the existing title with `created: false`. It does not use `ON CONFLICT` inference.
  - The precedent is `planting_id`, not `purchase_request_id` (Decision 9 corrected).
  - The down migration refuses while any value is set.
  - "Sem nota fiscal" gets a **third `NOT EXISTS`** inside ADR 0016's set-shaped `finance.titles_missing_invoice`, not an `OR`. It is included in the generic-plan EXPLAIN test.
- **L6. The double-payable race is closed.** Fiscal's link (`PATCH /invoices/{id}`) and finance's `CreateTitleFromFiscalNote` both take `pg_advisory_xact_lock(hashtextextended('nfe-title:' || invoice_id, 0))` before reading the other side through the port.
  - **Risk 6 is closed** and no longer accepted.
  - Test: `linking_and_creating_a_title_for_the_same_note_at_once_leaves_one_payable`, using two connections.
- **L7. Sizes are measured before B.** Before B1, the operator runs `SELECT kind, count(*), sum(size), max(size) FROM fiscal.invoice_files GROUP BY kind`, plus `pg_total_relation_size` of the table and of its TOAST, and records counts only in the delivery log.
  - After B2, run `VACUUM (ANALYZE)`.
  - `VACUUM FULL` or pg_repack is used only if the measured TOAST is large, and only with the user's approval.
- **L8. One retention rule, used by both ADRs.**
  - **The module** is `shared_kernel::retention` (replacing the bare constant of Decision 14), with:
    - `pub const FISCAL_DOCUMENT_YEARS: i32 = 5;`
    - `pub enum Counting { FromDocumentDate, FromNextJanuaryFirst }` and `pub const COUNTING: Counting = Counting::FromDocumentDate;`
    - `pub fn retained_until(document_date: NaiveDate) -> NaiveDate`, for display: "Guardada até {data}";
    - `pub fn purgeable_through(today_brasilia: NaiveDate) -> NaiveDate`, the latest document date that may be purged today.
  - **How the counting modes work.**
    - `FromDocumentDate`: `retained_until = document_date + 5 years`, and a document is purgeable when `retained_until < today`.
    - `FromNextJanuaryFirst` follows CTN art. 173 I: `retained_until = make_date(year(document_date) + 6, 1, 1) - 1 day`, which can be up to a year longer.
  - **SQL never computes the period.** Fiscal's retention job and finance's documents job (ADR 0016) pass `purgeable_through(today)` as a parameter (`WHERE document_date <= $1`). ADR 0016's `finance.document_retention` view therefore exposes the document date only, and the API computes `retained_until` in Rust.
  - A property test pins that `retained_until(d) < today ⇔ d <= purgeable_through(today)` for both modes over 20 years of dates.
  - **For the accountant:** which counting the law requires. Switching means changing `COUNTING` in one place, with the same DB shape.
- **L9. Migration order.**
  - Fiscal M1 sorts after ADR 0016 S0's fiscal `version` migration.
  - Finance M2 is a migration of its own, not merged into ADR 0016's. It sorts after `20261105120000_add_employee_payment_origin` and after ADR 0016 S1's documents migration, since it edits that view.
  - Timestamps are picked at rebase.
  - C is a separate fiscal migration, M3.
- **L10. Fiscal company purge order.**
  1. `delete_prefix("fiscal/<company_id>/")`;
  2. `pending_object_deletions`;
  3. `invoice_import_files`, then `invoice_imports`;
  4. `invoice_duplicatas` and `received_invoice_details`;
  5. `invoices` (with its cascades), then today's tax tables.

  Every new table is added to `CompanyFiscalCounts` and to the purge test, with a second company left intact.
- **L11. Party lookup by document, removed partners included.**
  - Add `CREATE INDEX partners_company_document_removed_idx ON party.partners (company_id, document) WHERE deleted_at IS NOT NULL` (party S4).
  - `find_partners_by_document` is a `UNION ALL` of the live probe and the removed probe, one query per batch (`document = ANY($docs)`).
  - Documents are passed in canonical `Document` form, and removed matches are ordered `deleted_at DESC`.
- **L12. The link-suggestion query.**
  - It runs once per batch with `unnest($partner_ids, $totals)`, over a ± 365-day window around `issued_on`, so the existing date indexes apply.
  - Input-purchase and freight totals come from a stored value or a grouped subquery limited to that window, never from a sum over the whole company.

### Folded in from the DBA's review of Amendment 1 (same report, section "Amendment 1 (9a137b3b)")

**M2, the rest: the confirm claim is committed.**
- The claim is the committed `UPDATE … SET status = 'confirming' … WHERE status = 'open' AND expires_at > now() RETURNING` from M2 above. It is never a lock held across items.
- Each item's transaction re-checks `status = 'confirming'` under `FOR SHARE`, then writes the row's final status.
- A batch that stays in `confirming` for more than 1 h is **resumed** by the expiry job. It is **never expired**.
- `confirmed_at` and `confirmed_by` are tied to `confirmed` only.

**M4, the rest: the move job.**
- **Read-back.** Read-back means `get` plus hashing the stream. The S3 multipart checksum is never accepted, because it is a checksum of part checksums.
- **Backup.** A fresh base backup is taken and recorded **before B starts** (B1), and again before B2.
- **Rollback.** The rollback table in M4 above is part of the ADR.
- **Reverse job.** The reverse job (bucket → BYTEA) stays in the code until C.
- **Concurrency.** The job holds `pg_try_advisory_lock`.
- **Phasing.** The DBA now accepts the single-step `<>` CHECK when a read-back and a backup are in place. This ADR keeps B1/B2 with "at least one place" as the safer option. The backend dev may collapse it only with the DBA's agreement at the E2/B gate.

**M1, the rest: expiry.**
- **Lock and transition.** Expiry takes `FOR UPDATE` on the batch.
  - An `open` batch past `expires_at` is first moved to `expired` in that transaction. After that no confirm can claim it, since the claim needs `status = 'open' AND expires_at > now()`.
  - A `confirming` batch is skipped, and resumed as above.
- **Which batches.** Objects are released only for batches in `expired` or `confirmed`, and only when no `invoice_files` row references them.
- **Deletion.** Deletion is IO. It runs **after the commit**, through `pending_object_deletions`, and never inside the transaction.

**M10. Exact rules for upgrade and conflict.** These replace Amendment 1, M8's sentence "when the signed digest, or the SHA-256, differs → `conflicting_content`".

| Signed `DigestValue` vs the existing XML | SHA-256 | Existing record | Result |
|---|---|---|---|
| equal | equal | verified (`valid`) | `already_imported` |
| equal | equal | weaker (`invalid`, `absent`, `valid_unchained`, or no details row) | `upgrade_available`, no new file; only the verdict is re-computed (for example, the anchors were updated) |
| equal | different (whitespace, a different `nfeProc` wrapper or protocol) | any | `upgrade_available`. The old `received_xml` row is **re-kinded in place** to `received_xml_superseded`: an `UPDATE` of `kind` that reuses its object, so nothing is copied. Then the new `received_xml` row is inserted |
| different | any | any | `conflicting_content` (the new file is not kept) |
| (the existing note has no XML: `pdf_typed`, or an old note without a file) | — | — | `upgrade_available`; the XML is added |

- **At most one superseded XML per note.** The PK `(invoice_id, kind)` stays as it is and is never widened. A second upgrade that would need another superseded row answers `already_imported`, "Esta nota já foi atualizada por um XML; para trocar de novo, remova e importe.".
- **`received_xml_superseded` joins every list of received kinds:**
  - the storage-allowed `CHECK`;
  - the C constraint `invoice_files_received_in_bucket`;
  - the move job's filter;
  - the retention and owner purges (tombstones);
  - the export (`notas/recebidas/<key>-substituido.xml`);
  - the company purge.

  The kind `CHECK` is widened in M1, with its DO block.
- **The upgrade runs in one transaction.** It:
  - locks the invoice `FOR UPDATE`;
  - re-reads the fields from the XML and locks them;
  - upserts `received_invoice_details`, with `signature_kept_*` set back to NULL when the note becomes `valid`;
  - replaces `invoice_duplicatas` **only** when no title exists from them; otherwise it keeps them and warns;
  - bumps `version`;
  - publishes `FiscalNoteChanged`;
  - is audited as `fiscal.invoice.upgrade`.
- **It never changes a title or a link.** When the re-read changes `total`, `issued_on` or the duplicatas while the note has a link or a title, the row and the audit carry `total_differs` / `dates_differ` for the member to act on. Retention is derived from `issued_on`, so a changed date needs no data fix.
- **Statuses.** `upgrade_available` is an analysis result and `upgraded` a final one. Both follow the reference-based object ownership of M1, so the new object of an `upgraded` row is kept. The object of a `conflicting_content` file is released with the batch.

**L13. The staged-bytes caps are counted under the batch lock.** This refines Amendment 1, M5.
- The authoritative check runs in the row's insert transaction, with the batch `FOR UPDATE`. Including the new row:
  - `SELECT coalesce(sum(size_bytes), 0) FROM fiscal.invoice_import_files WHERE import_id = $1 AND object_deleted_at IS NULL` must be ≤ 200 MB;
  - `count(*) … WHERE media = 'zip' AND status = 'expanding'` must be ≤ 5.
- On a breach, the transaction rolls back and the object just stored is deleted: first on a best-effort basis, then through `pending_object_deletions`.
- A zip counts until its object is deleted after expansion. Its entries count from their insert.
- No new index is needed. `UNIQUE (import_id, sha256)` serves the scan.

**L14** (`document_invoices.signed_digest` and `valid_unchained` in ADR 0016's `signature` `CHECK`) belongs to ADR 0016's S1. The Maestro sends it to the attachments developer.

### Also changed

- **Risks.** Risk 6 is closed (L6). Risk 9 gains "multi-CNPJ", and the alphanumeric CNPJ of the company itself, for issuing (M9).
- **Not done by the DBA, handed on.** `business_name::suggest` over the current partner names will be run after S0c by whoever holds the authorized read-only access, reporting counts only and never names.
- **DBA gates re-run on:**
  - S1: the `invoice_files` part of M1, the dual read and the purge order;
  - S2: M1's tables, the job queries, the confirm locking, the retention purge, **and Amendment 1's schema additions**;
  - S3: M2 and the EXPLAIN test;
  - E2/B: the job, the read-back and the measured sizes;
  - C: the zero count.

## Erratum 1 (2026-11-05): the partner naming rule depends on the document kind

The Code Review of S0c (cac413a4) found a bug in the rule: a person's name ending in `SA` or `ME`, such as "JOAO DE SA", was turned into a legal form. The Maestro ruled on it, and this erratum changes Decision 6 as follows.

- **Signature.** The function is now `pub fn suggest(raw: &str, kind: NameKind) -> String`, with `pub enum NameKind { Person, Company }`.
- **`NameKind::Person`, for a CPF.** Steps 1 to 4, 6 and 7 apply.
  - **No legal-form rule (step 5) applies.** `SA`, `ME`, `EPP`, `LTDA`, `CIA` and the others are re-cased as ordinary words.
  - "JOAO DE SA" therefore becomes "João de Sa". `Sa` is not in the accent dictionary, so no accent is guessed.
- **`NameKind::Company`, for a CNPJ.** Every rule applies, as in Decision 6.
- **The partner pre-fill passes the kind.** In Decision 6, "Draft", the name is computed as `business_name::suggest(xNome, kind)`. `kind` is `Person` when the counterpart's document is a CPF and `Company` when it is a CNPJ, both read from the kernel `Document`.
- **The CNPJ lookup.** Party's lookup always passes `Company`.
- **New pinned examples:**

  | Input | Kind | Suggested |
  |---|---|---|
  | `JOAO DE SA` | Person | `João de Sa` |
  | `MARIA ME` | Person | `Maria Me` |
  | `BRF SA` | Company | `BRF S.A.` |


## User decisions on acceptance (2026-11-05)

The user approved this ADR, Amendments 1 and 2 and Erratum 1, with the following decisions. They are recorded in `docs/delivery/decisions.md` by the Maestro.

1. **1a: retention of a received note.** A received note cannot be purged before 5 years.
   - Removing it takes it off the screens and unlinks it.
   - The note is purged automatically once the retention period ends: the daily job, Decision 14 and Amendment 2 H2/L8.
   - The owner's `purge` within the period answers 422 `invoice_retained` (Decision 14).
   - Rejected: the owner purges at any time.
2. **2a: a key that is only an attachment.** Importing a note whose key exists only as a finance attachment **creates the fiscal note**. The attachment points to it through `fiscal_invoice_id` and `FiscalNoteChanged`, so there is one record (Decision 3, Amendment 2 M6).
   - The result row reads "Importada; já era anexo da conta X". The PO owns the final wording.
   - Rejected: create nothing and only report the attachment.
3. **3a: permission for the duplicatas action.** "Criar conta a partir das duplicatas" needs the owner, or `title:create` **and** `invoice:read` (Decisions 9 and 12).
   - The PO updates AC-25, which currently says `invoice:create`.
   - Rejected: also requiring `invoice:create`.

## Erratum 2 (2026-11-06): ICP-Brasil roots for old notes (signature only)

**Question.** S0b (`build/be-attach-s0b` @ c5d4997d, report `be-attach-s0b.md`) raised it. The ACs under the expired ICP-Brasil roots are not bundled: Raiz v1, v2, v3, v4, v6 and v7, all expired between 2011 and 2023. A note signed under those chains, from before about 2021–2023, therefore verifies as `untrusted_chain`, which takes the confirm-to-keep path.

**Ruling: bundle the old roots, in a separate folder used only for signatures.**

- **Folder.** The new folder is `crates/fiscal/certs/icp-brasil-signature/`. It holds the expired roots under `roots/` and their ACs under `acs/`. Its README gives the same provenance as `icp-brasil/` (the ITI download, a SHA-256 per file) and has one owner, the fiscal backend dev.
- **Kept away from TLS.** `build.rs` embeds the folder into a **separate constant**, `SIGNATURE_ONLY_ROOTS`. That constant is passed only to `TrustAnchors::from_der`, together with the current roots and the `acs/` intermediates. It is **never** passed to the SEFAZ client.
  - A test pins this: `signature_only_roots_are_not_tls_anchors`. It asserts that the TLS root set equals the current `icp-brasil/*.pem` set exactly.
- **No new trust rule.** Amendment 1, M7 already requires every CA in the path to be valid at `dhEmi`, so an expired root anchors only notes issued while it was valid.
- **Residual risk.** The forged-backdated-note risk already accepted in Risk 2 now extends to the old roots' keys, and stays accepted. The key's AAMM must still match `dhEmi`. The verdict is shown as "Assinatura verificada", never as "autorizada" (Amendment 1, M1).
- **Why this is the default.** The user has not said whether old history will be imported in bulk.
  - Without these roots, every note from the farm's older history would show "Assinatura não verificada", and members would get used to confirming warnings.
  - The cost is a handful of PEM files with no TLS exposure.
  - If the user later says old history will not be imported, the folder can simply be left empty, with no other change.
- **Rejected:** accepting the soft path for every old note; adding the roots to `icp-brasil/` (which would widen SEFAZ TLS trust).
- **Slice and tests.** This is an S0b delta. Its tests:
  - an old-root test chain: a root valid until 2021 signs a note from 2019, which gives `valid`, and a note from 2022, which gives `UntrustedChain`;
  - the TLS-separation test above.

## Erratum 3 (2026-11-06): SHA-1 in the Raiz v1 chain; which old roots are expired

**Correction to Erratum 2.** The S0b report delta at 9863c4d2 shows that only Raiz **v1** (expired 2021) and **v2 and v3** (expired 2023) are expired. **v4** (valid until 2035), **v6** and **v7** (until 2038) are *current* roots that are not RSA:

| Root | Algorithm |
|---|---|
| v3, v4 | ECDSA |
| v6 | Ed448 |
| v7 | an OID not yet registered |

The RSA-only verifier cannot use these four. They stay bundled, and they do no harm. Today only the Raiz v2 tree verifies (79 ACs). The first root, "Autoridade Certificadora Raiz Brasileira" (2001–2011), stays out: no note under it is needed for history.

**Question.** The Raiz v1 tree (39 ACs, 2008–2021) signs its certificates with sha1WithRSA. Step 9 accepts only SHA-256 and SHA-512 in certificate signatures, so v1-era notes verify as `untrusted_chain`.

**Ruling: allow sha1WithRSA in certificate signatures only for the Raiz v1 tree, only for notes issued before the cutoff below, and with a distinct verdict.**

**Why it is safe enough.**
- The practical attack on SHA-1 is a chosen-prefix collision. It needs the CA to *sign* a certificate the attacker prepared, at the time that certificate is issued.
- The v1 ACs stopped issuing when v1 expired in 2021, so no new colliding certificate can be obtained now.
- A second-preimage attack on an existing SHA-1 certificate is not feasible.
- What remains is a colliding certificate obtained before 2021. That is accepted, in the same category as Risk 2.
- The note signature itself may be RSA-SHA1, which NF-e 4.00 requires (Amendment 1, L1).

**Conditions.** All of them must hold, or the result stays `UntrustedChain`:
1. **Exact root.** The chain ends at the Raiz v1 root, identified by its **SHA-256 fingerprint**, pinned as a constant in `fiscal` next to `SIGNATURE_ONLY_ROOTS`. Any other root never accepts SHA-1.
2. **Algorithm.** Only `sha1WithRSAEncryption` is added, for the CA→AC and AC→leaf signatures of that tree. MD5 and the other legacy algorithms stay refused. RSA keys of at least 2048 bits are required. A v1 certificate with a 1024-bit key is refused.
3. **Cutoff.** `dhEmi` must be **earlier than the Raiz v1 root's `notAfter`**, read from the pinned certificate, and also earlier than the hard cap **`2021-12-31T23:59:59-03:00`**. The stricter of the two applies. The AAMM of the access key must match `dhEmi`, as Amendment 1, M7 already requires.
4. **Every M7 check holds unchanged:** validity covers `dhEmi` at every level, `cA`/`pathLen`, `keyUsage`, the name chain, and a single SAN identity.

**Verdict.**
- `SignatureVerdict::Valid { chain_checked: true, legacy_sha1_chain: true }`, with the stored and audited code `valid_legacy_chain`.
- `is_valid()` is **true**, so the note is kept without a confirmation.
- The screen shows "Assinatura verificada (cadeia ICP-Brasil antiga)".
- The protocol rules (Amendment 1, M1) are unchanged.
- `received_invoice_details.signature` and ADR 0016's `document_invoices.signature` `CHECK`s gain `valid_legacy_chain`. This is additive. The DBA notes it at the S2 gate, and the attachments developer applies it in ADR 0016 S1.

**Recommended default: enable it.**
- The farm's history from 2008 to 2021 would otherwise show "não verificada" on every note.
- Most of those notes are already past the 5-year retention, so this matters for history, not for the books.
- Kill switch: a code constant, `ALLOW_LEGACY_SHA1_CHAIN: bool = true` in `fiscal`, passed into `TrustAnchors`. Setting it to false returns those notes to the soft path, with no schema change.

**Rejected:** keeping the soft path for every v1-era note; accepting SHA-1 for any chain.

**Slice and gate.** This is S0b delta 2. **QA [Security] reviews it** before merge.

**Tests** (in the test PKI):
- a SHA-1 chain under a pinned "v1" test root with `dhEmi` before the cutoff gives `valid_legacy_chain`;
- the same chain after the cutoff gives `UntrustedChain`;
- a SHA-1 chain under the v2 test root gives `UntrustedChain`;
- an MD5 chain gives `UntrustedChain`;
- a 1024-bit v1 key gives `UntrustedChain`;
- the kill switch set to false gives `UntrustedChain`.

## Amendment 3 (2026-11-06): API contract answers for the import screen (design Q-A1 to Q-A9)

**Source.** The Product Designer's import design (`build/design-invoice-import` @ 73332459, `frontend/docs/design/screens/fiscal/import.md`, section 14, Q-A1 to Q-A9). Each answer below is contract-level: it fixes routes, fields, codes and authorization, so S6/S7 can mock it with MSW and S2 builds the same shape. **Where this amendment and the API sketch, Decision 3, Decision 12 or Amendments 1–2 differ, this amendment wins.** Business wording stays the PO's; every user-facing text below is the ADR's existing text or a placeholder the PO may change.

**State.** **Accepted (Architect, 2026-11-06)**, after the fiscal backend dev's feasibility check on d61611cf, whose three changes and two notes are folded in as addition 3. Nothing in it needs the user: it narrows access (A3), adds routes and fields, and leaves user question U-1 (retention counting) untouched. It narrows access (A3) and adds routes and fields; it widens nothing the user decided. It also adopts the PO's alignment items from `build/po-invoice-import` @ 6c34482c (section "PO alignment" below).

### A1. Discarding a batch or a row (new routes)

**`DELETE /invoice-imports/{id}`** discards an open batch.
- **Who:** the batch's creator, with owner or `invoice:create` (A3); anyone else 404.
- **Effect** (the expiry path of Amendment 2, M1, with a new final status): lock the batch `FOR UPDATE`; `status = 'discarded'`; enqueue the keys no `invoice_files` row references as tombstones (`reason = 'batch_expiry'`, which now means "a batch released its staged objects"); commit; delete the objects after the commit; stamp `object_deleted_at`.
- **Answers:**
  - `204` on `open`, and `204` again on an already `discarded` batch (idempotent);
  - `409 invoice_import_in_progress` on `confirming`;
  - `422 invoice_import_closed` on `confirmed` or `expired`.
- **Limits.** A discarded batch no longer counts towards the 3 per member or 10 per company (`invoice_import_limit` counts `status = 'open'` only).
- **Schema.** `invoice_imports.status` `CHECK` gains `discarded`. Amendment 2, M8's 7-day deletion covers `discarded` too, keyed on a new `discarded_at TIMESTAMPTZ NULL` (`CHECK ((status = 'discarded') = (discarded_at IS NOT NULL))`).
- **Audit:** `fiscal.invoice_import.discard` (entity `invoice_import`; `after`: id, rows count).

**`DELETE /invoice-imports/{id}/files/{file_id}`** discards one row of an open batch.
- **Who:** as above. The batch must be `open` (`422 invoice_import_closed` otherwise; `409 invoice_import_in_progress` on `confirming`).
- **Effect:** in one transaction with the batch `FOR UPDATE`: the row becomes `status = 'discarded'`; a zip row discards its entries with it; a zip still `expanding` is discarded too (the job skips rows no longer `expanding`); its object, if unreferenced, is tombstoned and deleted after the commit. A PDF row paired with this XML (A5) goes back to `pdf_pending`.
- **Answers:** `204`; `204` again on an already discarded row.
- **Same bytes again.** `UNIQUE (import_id, sha256)` becomes `UNIQUE (import_id, sha256) WHERE status <> 'discarded'`, so the member can send the same file again after discarding it. The staged-bytes sum (Amendment 2, L13) keeps its `object_deleted_at IS NULL` predicate; the DBA confirms the plan at the S2 gate (a plain `(import_id)` index serves the scan if the partial unique one does not).
- **Counts.** A discarded row leaves `counts`, the 100-file limit and the confirm; it is not listed in `files` and not in the summary CSV. It changes `analysis_sha256` (the page refetches anyway).
- **Audit:** `fiscal.invoice_import.file_discard` (id, media, sha256).

**Assistant.** `fiscal_invoice_import_discard` and `fiscal_invoice_import_file_discard` are `closed` in phase 1: the page does it; an abandoned assistant batch expires in 24 h.

### A2. The assistant's batch: who confirms, and how the page knows

- The batch answer (get and list) gains **`source: "screen" | "assistant"`**, derived from `assistant_connection_id IS NOT NULL`. The connection id itself is never exposed.
- **Either may confirm:** the member on the page, or the assistant in the chat on that member's behalf. Both run the same `POST /invoice-imports/{id}/confirm`; Amendment 2, M2's committed claim makes the first one win, the other gets `409 invoice_import_in_progress` or the stored summary (200). This is the design's choice and it stands.
- **Decisions are not shared.** Page checkboxes and "Não importar" live in the page until its confirm; the chat never sees them. In the chat, the assistant keeps an unverified signature only for items the member named there (Decision 11). PDF fields saved by `PATCH` are server state, so both see them.
- AC-15 ("one confirmation per batch") holds either way: exactly one confirm commits.

### A3. Batches belong to their creator, the owner included (changes Decisions 3 and 12)

**Ruling: every batch route serves only the batch's creator, in the batch's company.** Another member's batch answers **404**, also for the owner. `GET /invoice-imports` lists only the caller's own batches, so it needs no `created_by` and no `mine` filter.

- **Withdrawn:** Decision 3's "The owner sees every batch of the company" and Decision 12's rows "Read any batch of the company: owner" and "summaries of confirmed batches: owner or `invoice:read`". The summary CSV is the creator's too.
- **Why:**
  - Decision 11 already says only the creator sees the upload page; one rule for screen, page and assistant is simpler to build and to test (Amendment 1's S2 isolation list).
  - A batch is a 24 h personal work area with undecided rows and personal data (`analysis`). What the company keeps (the notes, the audit records with `import_id`) stays visible to the owner through `/invoices` and the audit.
- **Cost accepted:** the owner cannot open or discard another member's abandoned batch; it expires in 24 h and is released then. If oversight is wanted later, an owner read-only view is additive.
- **Permissions after this amendment:** creator **and** (owner or `invoice:create`) for create, upload, `PATCH`, `content`, discard, confirm, get, list and summary. A creator who lost `invoice:create` gets 403 on their own batches.

### A4. Partner after it is created: enrichment is read-time and outside the hash

- **`partner`, `partner_draft`, `link_suggestion` and `attached_to` are computed on every `GET /invoice-imports/{id}`**, per page: one `PartnerDirectory::by_documents` call and one `FinanceDirectory::matching_operations` call for the page's rows (Amendment 2, L11, L12), with Amendment 1, M3's visibility. `analysis` JSONB stores only what comes from the file (the counterpart's document, the draft fields read from the XML); the match is made at read time.
- So after `POST /partners`, the next `GET` shows `partner` on **every** row with that document, and `partner_draft` disappears.
- **`analysis_sha256` covers only what confirm binds.** It is the SHA-256 of the canonical JSON array, rows ordered by `id`, of: `id`, `parent_file_id`, `media`, `sha256`, `status`, `result_code`, `access_key`, `signature`, `signature_problem`, `source`, `existing` (`invoice_id`, `removed`), `paired_with` (A5) and the saved PDF `fields`. Discarded rows are left out. **Enrichment is excluded**, so creating a partner or a new matching operation never causes `409 invoice_import_changed`.
- The enricher (Decision 11) reads the same `GET`, so its preview lines show the current partner, and it sends the same hash.

### A5. A PDF whose key is already in the batch or in the company

The browser reads the key; the server decides what it means.

**`PATCH /invoice-imports/{id}/files/{file_id}`** accepts two bodies for a PDF row:
- **key only:** `{ "fields": { "access_key": "…" } }`;
- **full:** `{ "fields": { access_key?, number, series?, issuer_document, issuer_name, recipient_document?, issued_on, total } }` (as before).

The key is always validated (alphanumeric pattern, mod-11, model 55: `422 invalid` on `fields.access_key`, "Importe aqui só NF-e (modelo 55)." for another model). Then, in this order:

| Key matches | Row answer (`200`, the row) | At confirm, item `import` |
|---|---|---|
| the first XML row of the key in this batch (not a `duplicate_in_batch` repeat), not refused or discarded | `result_code = "pdf_with_xml"`, `paired_with: <xml file_id>`; no fields needed | processed **after** that XML's item: the PDF is added as `received_pdf` to the note the XML ended as (`imported`, `restored`, `upgraded`) → final `imported`. When the XML item ended otherwise, or that note already has a `received_pdf` → final `skipped`, `result_code = "pdf_not_attached"` |
| another PDF row of this batch already paired or with saved fields | `duplicate_in_batch` | `skipped` |
| a live note | `already_imported`, `existing` set | `already_imported`; nothing created (Decision 5, AC-4) |
| a removed note | `removed`, `existing.removed = true` | with `restore: true`: restored (Decision 3), and the PDF added if the note has no `received_pdf`; without it, `skipped` |
| nothing | `pdf_pending`, key saved, fields still missing | `refused` with "Confira os dados do PDF." until the full fields are saved |

- A full body on a key that matches the first four rows is accepted and answers the same row: the key decides, the typed fields are ignored and not stored.
- A key-only body is how the page asks; the page shows the form only when the answer is `pdf_pending`.
- Discarding the paired XML row (A1) sends the PDF row back to `pdf_pending`, key kept.
- The same rules run again authoritatively at confirm (Decision 3's re-check).

### A6. Row vocabulary (replaces the sketch's row `status`, `counts` and confirm item)

**`status`** (lifecycle; this is also the `invoice_import_files.status` `CHECK`, replacing Decision 4's list and Amendment 1, M8's additions):

| Before confirm | After confirm |
|---|---|
| `expanding`, `expanded` (a zip's own row), `analysed`, `refused`, `discarded` (never listed) | `imported`, `restored`, `upgraded`, `already_imported`, `refused`, `skipped` |

`already_attached` is **withdrawn** as a status: by user decision 2a such a key is imported (final `imported`, with `attached_to` non-empty).

**`result_code`** (one per row, the first that applies in this order; `null` only while `expanding`):

| Group | Codes |
|---|---|
| refused (`status = refused`) | `invalid_file` (stored, but not a readable NF-e XML), `homologation`, `not_model_55` (also CT-e), `not_this_company`, `conflicting_content`, `unsupported_media` (zip entry not XML or PDF), `zip_too_many_entries`, `zip_too_large`, `zip_encrypted`, `zip_method`, `zip_nested`, `zip_entry_too_large`, `zip_timeout`, `zip_invalid` |
| no new note (`analysed`, sent as `skip`) | `duplicate_in_batch`, `already_imported` (with `existing.issued_by_system: true` for a note the system issued, Amendment 2 M3) |
| needs the member (`analysed`) | `removed`, `upgrade_available`, `pdf_pending`, `signature_not_verified` |
| ready (`analysed`) | `new`, `new_attached` (key only on a finance attachment; `attached_to` set), `pdf_ready` (full fields saved), `pdf_with_xml` |
| final (`refused`, `skipped`) | the codes above, plus `pdf_not_attached`, `pdf_fields_missing` |

- `signature` is reported on every XML row, **independently** of `result_code`: `valid | valid_legacy_chain | valid_unchained | invalid | absent`, `null` for PDF and zip rows. A `removed` or `new_attached` row whose signature is not `valid`/`valid_legacy_chain` also needs `keep_unverified_signature: true` to be imported; the page reads that from `signature`, not from the code.
- Every row carries `message` (the API's text for its code).
- **HTTP 422 vs a row.** A loose upload refused **before it is stored** (sniffed type, size, empty body, the caps) answers `422 invalid` on `file` (or `invoice_import_limit`) and creates **no row**, so it is not in the CSV. Anything **stored** and then refused by analysis answers `201` with a `refused` row (`invalid_file`, `homologation`, `not_model_55`, `not_this_company`, …) and **is** in the CSV. Zip entries are always rows. This corrects the sketch's `invalid` on `file` list ("not an NF-e, homologation, model" are row codes).

**`counts`** on the batch (mutually exclusive by `result_code`, refused codes summed): `{ total, expanding, new, new_attached, pdf_ready, pdf_with_xml, duplicate_in_batch, already_imported, removed, upgrade_available, pdf_pending, signature_not_verified, refused, needs_decision }`, where `needs_decision` counts rows in `removed`, `upgrade_available`, `pdf_pending`, `signature_not_verified`, or with an unverified `signature`. After confirm, `counts` also carries `{ imported, restored, upgraded, skipped }`, and the pre-confirm keys count 0.

**Confirm item:** `{ file_id, action: "import" | "skip", keep_unverified_signature?: bool, restore?: bool, upgrade?: bool }`.
- Rows not listed are `skipped`. `import` on a row that cannot be imported never fails the request: the row gets its authoritative result.
- An unknown `file_id`, or one of another batch, answers `422 invalid` on `items` and nothing is written.

**Batch answer** (get; list without `files`): `{ id, status: "open"|"confirming"|"confirmed"|"expired"|"discarded", source, created_at, expires_at, confirmed_at, progress, counts, analysis_sha256, files }`.

### A7. What `GET /invoices` and `GET /invoices/{id}` add

| Field | List | Get | Values |
|---|---|---|---|
| `source` | yes | yes | `"xml" \| "pdf_typed" \| null` (null: issued note, or a received note without a details row) |
| `signature` | yes | yes | `"valid" \| "valid_legacy_chain" \| "valid_unchained" \| "invalid" \| "absent" \| "not_checked" \| null` (`not_checked`: received note without a details row; null: issued note) |
| `company_role` | yes | yes | `"recipient" \| "issuer" \| null` |
| `signature_problem` | no | yes | the `SignatureProblem` code or null |
| `signature_kept_by`, `signature_kept_by_name`, `signature_kept_at` | no | yes | uuid, the member's name (the `{x}_by_name` pattern), timestamp; all null unless kept unverified |
| `protocol` | no | yes | `{ status, number } \| null`; non-null **only** when the M1 rule held (status 100, key and digest match): S2 stores protocol columns only then |
| `duplicatas` | no | yes | `{ state: "none" \| "read" \| "unreadable" \| "not_checked", count, total }` (`count`/`total` only for `read`) |
| `title` | no | yes | the title made from the duplicatas: `{ id, kind: "payable"\|"receivable", description } \| { hidden: true } \| null` (Amendment 1 M3: `title:read`, payroll) |
| `link_suggestion` | no | yes | as the batch row; only on a note with no operation, for owner or `invoice:update` (null otherwise) |
| `retained_until`, `retention_ended` | yes | yes | for a **received** note: `retention::retained_until(issued_on)` (Amendment 2, L8, computed in Rust, never stored) and whether it is before today in Brasília; both null for an issued note. The screen's removal text (spec AC-36) reads them; it never computes the period itself |

- **Schema.** `received_invoice_details` gains `duplicatas TEXT NOT NULL CHECK (duplicatas IN ('none','read','unreadable'))`, written at import; a note without a details row answers `not_checked`. DBA at the S2 gate.
- `files[].kind` may now be `received_xml_superseded`.
- The list's filters gain nothing beyond `operation=none`. The list stays one query plus the existing labels: the three list fields come from `received_invoice_details` by `invoice_id` in fiscal's own schema.

### A8. Partner draft from a note (new route)

**`GET /invoices/{id}/partner-draft`** answers `{ data: { partner: { id, name, removed } | null, partner_draft: { name, document, types, state_registration, address, phone } | null } }` for a **received** note (an issued note answers `422 invalid`, "Esta nota foi emitida pelo sistema.").
- **Who:** owner or `invoice:read`, payroll rule of Decision 12 applied (404 when hidden).
- **How:** the counterpart (Decision 6) from the note's stored documents; `party` match through `PartnerDirectory::by_documents`. When there is none and the note has a stored `received_xml`, the draft is built from that XML, read again on request from the bucket (or BYTEA) with `nfe::read` (≤ 1 MB, milliseconds); nothing new is stored. A `pdf_typed` note gives a draft with `name` (Decision 6's rule on the stored name), `document` and `types` only.
- **Party form hand-off:** `/parceiros/novo?nota={invoice_id}&retorno=…`, the same pattern as the design's `lote`/`arquivo` (no personal data in the URL). That is a change to `partner-form.md` (design owner, through the Maestro).
- `title-draft` is unchanged: finance does not build partner drafts. Its `partner_missing` leads to this route.
- **Assistant:** `fiscal_invoice_partner_draft` is `closed` in phase 1.

### A9. `kind` is never sent in the PATCH

Confirmed as the design inferred. The import `PATCH` has no `kind`. The note's kind is derived:
- a key (read or typed) → validated as model 55 → `nfe`;
- no key → `other` (Decision 5).
A key of another model is refused on `fields.access_key`, so an import never creates a `cte` or a keyed `other`.

### A10. The hand attach says when it restored (design @ 6eefc7d0)

`POST /invoices` on a removed key answers **`200` with `restored: true`** and `ignored: [...]` (rules in "PO alignment", item 5). A new note still answers `201`, and its body carries `restored: false`, so the screen can always read the field. This is what lets the screen show spec AC-38's notice. The same design revision's widened Q-A7 (the end of the retention period and whether it has passed) is answered by A7's `retained_until` and `retention_ended`.

### API sketch delta (for MSW)

```
DELETE /invoice-imports/{id}                          -> 204 | 409 invoice_import_in_progress | 422 invoice_import_closed      (A1)
DELETE /invoice-imports/{id}/files/{file_id}          -> 204 | 409 invoice_import_in_progress | 422 invoice_import_closed      (A1)
GET    /invoice-imports                               -> the caller's own batches only, each with source                    (A2, A3)
PATCH  /invoice-imports/{id}/files/{file_id}  { fields: { access_key } } | { fields: { …full } } -> 200 row                  (A5)
POST   /invoice-imports/{id}/confirm  items[]: { file_id, action, keep_unverified_signature?, restore?, upgrade? }           (A6)
GET    /invoices, /invoices/{id}                      -> + source, signature, company_role; get: + the A7 fields             (A7)
GET    /invoices/{id}/partner-draft                   -> { partner | null, partner_draft | null }                             (A8)
POST   /invoices  (hand attach)                       -> 201 { restored: false } | 200 { restored: true, ignored: [...] }   (A10)
```

Row (replaces the sketch's row): the sketch's fields, with `status` and `result_code` from A6, `signature` adding `valid_legacy_chain`, plus `paired_with: file_id | null` (A5), `existing: { invoice_id, removed, issued_by_system } | null`, and `fields` (the saved PDF fields, or null).

New error codes: none beyond `invoice_import_in_progress` (Amendment 2, M2) on the new routes. New row codes: A6's table.

### Validation added

- **HTTP:** discard of a batch and of a row (open, already discarded, confirming, confirmed, expired, another member's: 404, the owner on another member's: 404); a discarded row's bytes sent again (201, a new row); `GET /invoice-imports` as the owner lists only the owner's own batches.
- **Hash:** creating a partner between `GET` and confirm does not give 409; saving PDF fields or discarding a row does.
- **A5:** key-only PATCH for each table row; a paired PDF imported after its XML, skipped when the XML is skipped; the paired XML discarded.
- **A7:** list and get fields for an imported XML note, a `pdf_typed` note, a pre-ADR received note (`not_checked`), an issued note (nulls); `title` hidden without `title:read`.
- **A8:** partner found, draft from XML, draft from `pdf_typed`, issued note 422, payroll-hidden 404.
- **Assistant:** the new routes are `closed` (absent from the catalog).

### Affected slices and owners

- **S2 (fiscal, Forja):** A1 routes and the `discarded` statuses, A3 creator-only, A4 read-time enrichment and the hash definition, A5 PATCH, A6 vocabulary and `CHECK`s, A7 fields and the `duplicatas` column, A8 route, A9. DBA gate at S2 gains: `discarded`/`discarded_at`, the partial unique index, the A6 `CHECK`, `received_invoice_details.duplicatas`.
- **S5 (app/mcp):** `assistant-operations.txt` gains the three `closed` operations; the enricher reads `source`; `openapi.json`.
- **S6/S7 (frontend):** mock this amendment; the "Descartar lote" and row discard actions; "Cadastrar parceiro" from a note uses `nota=`.
- **Design (`partner-form.md`):** `nota` parameter (A8), through the Maestro.
- **PO:** the texts of `pdf_not_attached`, `pdf_fields_missing`, the discard actions, and A3's narrower owner access are informed, not asked.

### PO alignment (spec @ 6c34482c, AC-33 and AC-35 to AC-39)

1. **Assistant preview text (AC-33).** In Decision 11's `fiscal_invoice_import_confirm` enricher, the result "já anexada à conta …" becomes **"já é anexo da conta …"** (before the confirmation), "já é anexo de {n} contas" for several, and "já é anexo de uma conta" without visibility (Amendment 1, M3). After the confirmation the summary line is "Importada; já era anexo da conta …".
2. **Retention in the API and the purge text (AC-22, AC-36).**
   - `retained_until` and `retention_ended` are added to the note (A7 table).
   - `invoice_retained`'s message (Decision 14) becomes **"Esta nota fica guardada até {data} (prazo de guarda). Ela já está removida das telas."** "prazo legal" is not used anywhere.
   - **The counting stays undecided (user question U-1).** `shared_kernel::retention::COUNTING` (Amendment 2, L8) remains the single switch; this amendment does not change its value. Every place that shows or uses the period (`retained_until`, `invoice_retained`, the retention job's `purgeable_through`) goes through that module, so the user's answer is a one-line change.
3. **A restored note does not get its link back: confirmed.** Removal deletes the operation link and records it in the audit's `before` (Decision 14). A restore, through the import (Decision 3, Amendment 2 H2/M3) or the hand attach (item 5), clears `deleted_at` only; it never re-creates `invoice_operations`. The member links again (`PATCH /invoices/{id}`), and the link suggestion (Decision 7) is computed again on `GET`. Test: `a_restored_note_comes_back_without_its_link`. **Changed on 2026-12-31 for a purchase:** a removed note keeps the link to its purchase and comes back linked to it, unless that one was canceled ([note-to-purchase](../product/features/note-to-purchase.md), AC-47). Any other link is still deleted.
4. **Amendment 2, M10's second-upgrade text** becomes **"Esta nota já foi atualizada por um XML e não aceita outra troca."** The behaviour (`already_imported`, no second superseded row) is unchanged.
5. **A hand attach (`POST /invoices`) of a removed key** (Amendment 2, M3) restores the deterministic target note under the H2 lock, then treats what the form sent as follows, all in one transaction:

   | Sent in the form | Restored note has | Result |
   |---|---|---|
   | XML | an XML with the same signed digest | not stored again (the note keeps its file) |
   | XML | an XML with a different signed digest | the request fails: `409 conflicting_content` on `xml`, "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada." (addition 2); **nothing is restored** |
   | XML | no XML (`pdf_typed`, or a pre-ADR note) | added as in Amendment 2, M10's last row: fields re-read from the XML and locked, `received_invoice_details` upserted with the verdict. A verdict other than `valid`/`valid_legacy_chain` needs the form field `keep_unverified_signature=true`, else `422 signature_not_verified` on `xml` and nothing is restored (Decision 2's policy, the same field name as the import item) |
   | PDF | a `received_pdf` | not stored; the old PDF stays (spec AC-38, user question U-3 (a)) |
   | PDF | no `received_pdf` | added |
   | typed fields | (any) | **ignored**: the note keeps its fields. Changing typed data is "Editar" (AC-38) |
   | `operation` + `operation_id` | (none: the link was removed) | **applied**, as a new link chosen in this form, with every check of `PATCH /invoices/{id}` (`invoice_has_title`, the nfe-title lock of Amendment 2, L6). A refused link fails the request and nothing is restored |

   - **Answer:** `200` (not `201`) with the note and `restored: true`, plus `ignored: [ "fields" | "xml" | "pdf" ]` listing what was sent and not used, so the screen can show AC-38's "A nota {número} estava removida e voltou para a lista com os arquivos que já tinha." and say which inputs were kept out.
   - **Audit:** `fiscal.invoice.restore` with the files added and `ignored`; a link applied is audited as the existing link change.
   - **Tests:** one per table row, plus `a_hand_attach_restore_with_a_conflicting_xml_restores_nothing`.

### Feasibility

The brief asked for a feasibility check with the fiscal backend dev before commit. `maestri ask "Forja @ Dev6"` answered "Terminal not found", so **no check was made**. The questions sent (A1 routes and the partial unique index, A4 read-time enrichment, A6 status/result split, A5 key-only PATCH, A7 `duplicatas` column, A8 XML re-read) go to him through the Maestro. Fiscal's S2 branch (`build/be-invoice-import` @ e18edd01) holds only the `invoice_files` expand migration so far, so A6's `CHECK` lists can still be written once, as stated here.

### Amendment 3, addition 1 (2026-11-06): the partner of a PDF row (design Q-A11), and reading zip PDFs automatically

**Q-A11. A PDF row answers `partner` or `partner_draft` from its key** (adds to A4 and A5).

The key carries the issuer's document (`AccessKey::parts()`), and A5's key-only `PATCH` stores it in `analysis`. On `GET`, the row gets the same read-time enrichment as an XML row (A4), with the counterpart worked out from the key:

| PDF row | Counterpart document | `partner` / `partner_draft` |
|---|---|---|
| `pdf_pending` with a key, or `pdf_ready` with a key; the key's issuer is **not** one of the company's documents | the key's issuer (the company is taken as the recipient) | `partner { id, name, removed }` when `PartnerDirectory::by_documents` finds it; otherwise `partner_draft { name: null, document, types, state_registration: null, address: null, phone: null }` (`types` by Decision 6: `supplier` for a CNPJ, `producer` for a CPF) |
| same, but the key's issuer **is** one of the company's documents (own note issued elsewhere) | the typed `recipient_document`, when saved | matched or drafted as above; both null while no recipient document is saved |
| `pdf_ready` (full fields saved) | as above | as above, and the draft's `name` is `business_name::suggest(issuer_name, kind)` (Erratum 1) from the typed name |
| no key (`pdf_pending`, `pdf_ready` without a key) | the typed `issuer_document`, once saved | as above; both null before |
| `pdf_with_xml`, `duplicate_in_batch`, `already_imported`, `removed` | — | both null: the XML row or the existing note carries the partner |

- A draft from a key alone has **no name**: the PDF's text is never sent to the server (Decision 5), so there is nothing to suggest one from. The party form opens with the document and types pre-filled, and the member types the name. When `partner` is found, the PDF form pre-fills `issuer_name` from `partner.name`, as the design (d83540e6) does.
- Enrichment stays outside `analysis_sha256` (A4). The key and the saved fields are inside it already.
- Decision 6's "nothing is created unconfirmed" is unchanged: the draft only pre-fills party's own form.

**Design choice 2 (d83540e6, section 5.3): keys of zip PDFs read automatically. Checked against Decision 5: it fits**, under these conditions, which the design already meets or S6 keeps:
- **Same route, same reader.** The bytes come from `GET /invoice-imports/{id}/files/{file_id}/content` (session only, Amendment 1, M2 headers, closed to the assistant), and the read is Decision 5's pdf.js text-only read with Amendment 1, L3's options (eval off, first two pages, 10 s worker limit). Reading on arrival instead of on opening the dialog changes when it runs, not what runs.
- **Load.** At most 2 downloads and reads at a time, only while the tab is visible. A batch holds at most 200 MB (Amendment 1, M5), so the worst case is bounded. No server change is needed: the byte route has no streaming-upload count.
- **The automatic step only reports a key.** The browser sends A5's key-only `PATCH`, and the server validates it again. None of A5's outcomes creates anything without the member: `pdf_with_xml` takes its fields from the verified XML, `already_imported` creates nothing, `removed` needs the restore checkbox, and `pdf_pending` still needs the form. Confirm stays the only write.
- **"Importar" waits, and must not wait forever.** Waiting is required, because a saved key changes `analysis_sha256`. Every read must end in one of two states: a key saved, or the "no key" path (failure or the 10 s limit). A hidden tab pauses the queue; the button's line says why. S6 tests: a stuck worker gives "no key" after 10 s; a reload resumes only the rows with no key saved.
- **Accepted risk.** A PDF whose text holds another note's key, for example a DANFE of a different note dropped into the zip, is paired with that key's XML (`pdf_with_xml`). It then joins that note as `received_pdf` at confirm. The row shows "Vai com o XML" with the file name, and the member can leave it out ("Não importar" or discard). The PDF is never treated as evidence (`source` stays the XML's). This is the same trust Decision 5 gives a key read in the browser.

### Amendment 3, addition 2 (2026-11-06): repeats after a discard, and the hand-attach conflict (spec @ 31ecbddb)

**(a) A row discarded while other rows repeat it** (changes A1).

When a discarded row is the one that other rows point at as `duplicate_in_batch` (same access key, the first of the key in the batch):
- **The first remaining repeat takes its place,** ordered by `(created_at, id)`. It is **analysed again in full** (Decision 3's steps 1 to 6) and gets its own `result_code`. That code is not necessarily `new`: it may be `removed`, `upgrade_available`, `signature_not_verified`, `conflicting_content`, `pdf_pending`, and so on. Its file may be a different XML of the same key, with different bytes. The spec's "Nova" is the usual case, not a rule. The other repeats now point at it (`duplicate_of`, the row they repeat).
- **Paired PDFs** (A5) of the discarded XML pair with the promoted row when it is an XML that is not refused. Otherwise they return to `pdf_pending`, keeping the key. This refines A1's last sentence on paired PDFs.
- **When it runs, atomically.**
  1. The `DELETE` reads the candidate's bytes first, outside the transaction: an XML of at most 1 MB, a few ms. A PDF row needs only its stored key.
  2. It then analyses the candidate, also outside the transaction.
  3. In the discard transaction, with the batch `FOR UPDATE`, it checks again that the candidate is still the first remaining row of the key. It then writes the discard and the promoted row's analysis together.

  If the check fails, because a concurrent request changed the rows, the request repeats once and then answers `409 invoice_import_changed`. No row is left pointing at a discarded row, so no fallback job is needed.
- **Discarding a repeat** changes nothing else.
- Both cases change `analysis_sha256` (A4); the page refetches.
- **Tests:**
  - discard the first of three repeats: the second is promoted with its own result, and the third points at the second;
  - the promoted row has an unverified signature: `signature_not_verified`;
  - a paired PDF moves to the promoted XML;
  - discarding a repeat leaves the first untouched.

**(b) The hand attach's content conflict has its own text.**
- **The hand attach:** `POST /invoices` on a removed key with an XML whose signed digest differs answers **`409 conflicting_content`** on `xml`, "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada.". Nothing is restored. This replaces the `422` and the text in "PO alignment", item 5; 409 matches the route's existing answer for a key conflict.
- **The import row** keeps `result_code = conflicting_content` with "Conteúdo diferente da nota já cadastrada." (Amendment 1, M8; spec AC-38).
- The code is the same in both places; only the message differs by route. The PO owns both texts.

### Amendment 3, addition 3 (2026-11-06): the fiscal backend dev's feasibility check (on d61611cf)

**Verdict:** feasible, with three changes and two notes. All five are adopted, and this closes the "Feasibility" section above.

**Change 1. `new` and `new_attached` (changes A4 and A6).**
- **The problem.** `attached_to` is read-time enrichment (A4), but `new_attached` was a stored `result_code` inside the hash.
- **The change:**
  - the stored and hashed code is **`new`**;
  - `GET` answers `new_attached` when the read-time `attached_to` is not empty, and `new` otherwise;
  - `counts.new` and `counts.new_attached` are split the same way, at read time;
  - finance attaching or detaching the key between `GET` and confirm never gives 409.
- **Unchanged.** Confirm's re-check already handles AC-33, and the final status stays `imported` with `attached_to`.

**Change 2. Member names for `signature_kept_by_name` (changes A7).**
- **The port.** `fiscal` gains `MemberDirectory::names(company_id, user_ids) -> HashMap<Uuid, String>`, with the same shape as `finance`'s and `procurement`'s existing `MemberDirectory`, so `app` can reuse that adapter's query. The trait lives in `fiscal` (S2); the adapter lives in `app` (S5), over the existing member/user read.
- **Unknown member.** An id with no name (a member removed from the company) answers `signature_kept_by_name: null`, and the screen shows "um membro".
- **Load.** It is called once per get. The list does not carry the name (A7).

**Change 3. Signed digests are stored, so no bucket IO runs under a lock (changes A10 / "PO alignment" item 5, and Amendment 2, M10).**
- **New column.** `received_invoice_details.signed_digest TEXT NULL` (base64 `DigestValue` of the signed `infNFe`). It is written at import, upgrade, and a hand-attach restore that adds an XML. M10's table and the hand attach compare this column, under the H2 `FOR UPDATE` lock, with no bucket read.
- **Notes from before this ADR, or with no details row.** The usecase reads and hashes the note's stored XML **before** taking the lock. Under the lock it checks that `invoice_files.sha256` is unchanged. If it changed, the usecase retries once, then answers `409 invoice_import_changed` (import) or `409 conflict` (hand attach). A successful upgrade or restore then upserts the details row, filling `signed_digest`.
- **DBA gate at S2:** the column, and the read-before-lock retry.

**Note on A1 (zip job and discards).**
- **The status check.** The zip job checks `status = 'expanding'` again under the batch `FOR UPDATE` before it inserts each entry row.
- **A zip discarded mid-expansion.** The job stops, and every entry object it already put is enqueued as a tombstone (`batch_expiry`).
- **Same-bytes upsert.** It uses `ON CONFLICT (import_id, sha256) WHERE status <> 'discarded' DO NOTHING`, naming the partial index's predicate, so the conflict target infers the partial unique index (Amendment 2, L4).

**Note on A5 (pairing with a repeated key).**
- A PDF whose key matches several XML rows of the batch pairs with **the first XML row of the key**: the one the others point at as `duplicate_in_batch`, never a repeat.
- A5's table, first line, reads that way.
- Addition 2 (a) moves the pairing when that row is discarded.

### Amendment 3, addition 4 (2026-11-06): the verdict on the hand attach's `signature_not_verified` (design Q-A12, @ d79bc055)

**The problem.** `POST /invoices` (the hand-attach restore of "PO alignment", item 5) refuses an XML whose verdict is not `valid` or `valid_legacy_chain` with `422 signature_not_verified` on `xml`, unless the form sends `keep_unverified_signature=true`. The kernel's `ErrorDetail` has only `code`, `message` and `field`, so the form cannot tell which of spec AC-35's texts applies.

**Ruling.**
- **Kernel change.** `shared_kernel::http::ErrorDetail` gains `reason: Option<String>`, a machine sub-code, serialized only when set (`skip_serializing_if`). The change is additive: every existing error body is byte-identical.
- **The answer:**

  ```json
  { "error": { "code": "signature_not_verified", "field": "xml", "reason": "<verdict>", "message": "<AC-35 text>" } }
  ```

  - `reason` is `absent`, `valid_unchained`, or the `SignatureProblem` code (`malformed`, `unsupported_algorithm`, `reference_mismatch`, `digest_mismatch`, `bad_signature`, `signer_not_issuer`, `certificate_not_valid_at_issue`, `untrusted_chain`). These are the same values the batch row reports in `signature` / `signature_problem`.
  - `message` is AC-35's text for that verdict, so a client that does not map `reason` still shows the right sentence.
- **Same rule elsewhere.** It also applies to ADR 0016's `POST /documents` `signature_not_verified`. The Maestro hands that to the attachments developer; it is optional there and additive.
- **Ownership.** The `ErrorDetail` field is a one-line kernel change. The Maestro assigns it to the kernel owner or to S2, whichever is first.
- **Test:** each verdict gives its `reason`, and an error without a reason serializes exactly as before.

**Not added: whether the restored note had a link.** The PO chose the neutral text "Ela voltou sem vínculo." (spec @ 01157daa), so `restored: true` (A10) stays as it is, with no previous-link field.

## User decisions U-1 to U-3 and the SHA-1 switch (2026-11-07)

**Source.** The user's answers of 2026-11-07, recorded by the Maestro in `docs/delivery/decisions.md`. The questions are the PO's U-1 to U-3 (`docs/product/features/invoice-import.md` @ `build/po-invoice-import`). **This section is canonical; where it differs from Decision 14, Amendment 2 L8, Erratum 3 or Amendment 3, it wins.**

1. **U-1 (b): retention counts 5 years from 1 January of the year after issuance** (CTN art. 173, I).
   - `shared_kernel::retention::COUNTING = Counting::FromNextJanuaryFirst` (Amendment 2, L8). `retained_until(d) = make_date(year(d) + 6, 1, 1) - 1 day`. `FISCAL_DOCUMENT_YEARS` stays 5.
   - The module is shared, so ADR 0016's documents retention uses the same counting (L8: one rule for both ADRs).
   - **Automatic purge is disabled until the accountant confirms the period in writing.**
     - A deployment setting, `FISCAL_RETENTION_PURGE_ENABLED` (bool, read in `app`), **defaults to false and is not set in production**.
     - While it is false, `app` does **not** register the "Expired fiscal notes" job (Decision 14). No retention tombstone (`reason = 'retention'`) is written and no note file is deleted for retention.
     - Turning it on needs the accountant's written confirmation, recorded in `decisions.md`, and the user's go-ahead. It is a config change, not a code change.
     - Not affected (they are not retention): the owner purge rules (the `invoice_retained` 422 within the period stays), the company purge after the recorded .zip (user D-2), `replace` and `batch_expiry` tombstones.
   - Tests: the property test of L8 runs with `FromNextJanuaryFirst` pinned; `the_retention_job_is_not_registered_when_purge_is_disabled`; `the_default_config_disables_retention_purge`.
2. **U-2 (a): a note removed after its period ended is purged the next day, after the warning to the member** (AC-36, "Period already over" text). This applies **only once U-1's purge is enabled**.
   - **Contract addition (A7 note fields):** `purge_on_removal: bool` = `retention_ended && FISCAL_RETENTION_PURGE_ENABLED`.
     - The removal dialog shows AC-36's "Period already over" text ("serão apagados em definitivo em até um dia") **only** when `purge_on_removal` is true.
     - While purge is disabled, a note past its period shows a text that does not promise deletion. **The PO owns that wording** (placeholder: "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}; os arquivos continuam guardados.").
   - Rejected: (b) a grace period after removal.
3. **U-3 (a): no PDF replacement in this delivery.** Amendment 3, "PO alignment" item 5 stands: a PDF sent for a note that already has a `received_pdf` is not stored and is listed in `ignored`. No route or state is added for it.
4. **SHA-1 legacy chain: OFF.** The user does not accept the risk of Erratum 3.
   - `fiscal`'s `ALLOW_LEGACY_SHA1_CHAIN = false`. Raiz v1-era notes (sha1WithRSA certificate signatures) verify as `untrusted_chain` and take the confirm-to-keep path (Decision 2's verdict policy), shown as "Assinatura não verificada".
   - Erratum 3's code path, pinned root and tests stay; its "Recommended default: enable it" is **superseded**. The kill-switch test (`false` gives `UntrustedChain`) becomes the default-behaviour test. `valid_legacy_chain` stays in the `CHECK` lists (additive, unused while off).
   - Unchanged: the NF-e's own RSA-SHA1 note signature, which NF-e 4.00 requires (Amendment 1, L1), and Erratum 2's signature-only roots.

**Affected slices:** S0b (SHA-1 default), the `shared_kernel::retention` owner (counting), S5 / `app` (config and job registration), S2 (`purge_on_removal`), S6/S7 (removal dialog text), ADR 0016's documents job (shared counting; whether its own purge is also held behind the setting is for the Maestro and the user, see below).

**Open for the Maestro:** "nothing deletes files in production" is read here as the **fiscal retention purge**. ADR 0016's finance documents retention job is not covered by this answer; confirm with the user whether it is held behind the same setting.

## Amendment 4 (2026-11-07, proposed): import by an integration key

**Status of this amendment:** **Accepted** (2026-11-07). The user answered **K-1 (a)**: a key cannot confirm an unverified signature or a restore. The user answered **K-2 (a)**: the new permission `invoice_import:create`, which imports and attaches only and never issues (`docs/delivery/decisions.md`, 2026-11-07). K-A to K-I apply, and the later sections rule where they differ. History: proposed by the Software Architect; the DBA approved (K-F, K-H, K-I); QA [Security] approved (K-G).

**Requirement.** User decision 2026-11-07 (`decisions.md`, "invoice import from the member's own computer"): the user runs Claude Code on their own PC. It reads local XML, PDF and zip files and sends them to the import endpoint in batches, authenticated with an integration key that was created on the screen with invoice permission. The MCP connector is not used for this. The key stays on the PC.

**What the code does today** (checked 2026-11-07):

| Path | Integration key today | Where |
|---|---|---|
| Authentication | accepted on every route. The key's company and permissions build `Actor::integration`, and `X-Company-Id` is ignored | `app/docs/middleware.md`, authentication step; `shared_kernel` `CallerKind::Integration` |
| **Import batches (this ADR)** | **refused, 403.** `import::member()` requires `actor.user_id()`, which is `None` for a key | `build/be-invoice-import` @ f5fdbc35, `crates/fiscal/src/application/usecases/import/mod.rs` |
| Single received note `POST /invoices` (`AttachInvoiceUseCase`) | accepted with `invoice:create`. One note per request, no batch, no per-file summary | `crates/fiscal/src/application/usecases/invoice/attach.rs` |
| ADR 0016 documents `POST /documents` | accepted. `acting_user` → `contract_attachment::remover` maps `Integration(id)` to the uploader id | `build/be-attachments-s1` @ e66ccff7, not yet merged |
| Upload concurrency | already counts a key as one caller: 2 per caller, 6 per company on streaming routes (Decision 3, "Limits and middleware") | `app/docs/middleware.md` item 10 |
| Rate limit | none per key on these routes. Per-user limits cover only `POST /members` and the certificate upload; the assistant limits do not apply to keys | `app/docs/middleware.md` items 11 and 12 |

So only the import batch flow blocks a key. The fix is to make the batch's **creator** a caller (a user or a key) instead of a user. No new route, endpoint or shape is needed.

### K-A. A batch's creator may be an integration key

- Every batch route (create, upload, `PATCH` file, `content`, discard, get, list, confirm, summary) requires: the creator **and** (owner, or `invoice:create`; a key is never owner). That is A3 with "creator" meaning the **caller**: `User(id)` or `Integration(id)`.
- **Schema (M1, not yet deployed, so it changes in place):** `fiscal.invoice_imports` gains `created_by_kind TEXT NOT NULL CHECK IN ('user','integration')`. The ownership check compares `(created_by_kind, created_by)` with the caller. The index becomes `(company_id, created_by_kind, created_by, status)`. `confirmed_by` follows the same rule, with `confirmed_by_kind`. DBA to review with the rest of M1.
- **Limits, unchanged in value:** 3 open batches per creator (a key counts as one creator), 10 per company (keys and members share them), 100 files per batch, the same sizes (XML 1 MB, PDF 5 MB, zip 50 MB), 2 uploads at once per caller and 6 per company. A program sends one file at a time and opens a new batch per 100 files. No new rate limit: these bounds already cap what one key can hold. If abuse shows up, a per-key upload budget is additive.
- **Names:** wherever the batch shows its creator's name, a key shows the key's `name` through the existing `audit::ActorDirectory` adapter (`auth::find_integration_keys`). A member never sees a key's batch anyway (A3).
- **Audit:** actor `Integration`, as today. `fiscal.invoice_import.create` records `source: "integration"`, next to `screen` and `assistant`.

### K-B. What a key may confirm (K-1: the user chose (a))

Decision 2's rule says nothing beyond the note is created without a member's confirmation. Two per-row confirmations accept a risk instead of only keeping the note: `keep_unverified_signature: true` and `restore: true`.

- **Recommended (a): a key cannot send them.** At confirm, an item from a key with either flag is not processed. It ends as `refused`, with `result_code` `signature_not_verified` or `removed_note_needs_member` and the row's message. The member finishes those files by **re-sending them in a batch of their own** on the import screen, where the risk text is shown. The key's batch is invisible to them (A3), so the summary CSV is the list of those files (K-G, G-5). Everything else goes through: `imported`, `already_imported`, `already_attached`, the PDF pairing and `skipped`.
- (b) A key may send them, so the script decides for the member.
- Under (a), the same rule applies to ADR 0016's `confirm_unverified_signature=true` on `POST /documents` from a key (422 `signature_not_verified`), so both paths agree. Owner: the attachments backend dev, as a small delta.

### K-C. PDFs without the browser

The server still never parses a PDF (Decision 5). A program does what the browser does: it reads the key from the PDF's text layer locally and sends `PATCH /invoice-imports/{id}/files/{fid}` with `{ "fields": { "access_key": "…" } }` (A5). The server validates the key as for the screen.
- With the key's XML in the same batch, the PDF pairs as `received_pdf`.
- A PDF alone needs the full `fields` (A5's full body), since "Sem XML" notes are typed. If the program cannot fill them, it sends `action: "skip"`, and the member imports that PDF on the screen.

### K-D. Re-sending a batch and the per-file answer

Everything needed is already in this ADR:
- **Within a batch:** the same bytes answer `200` with the existing row. `Idempotency-Key` makes a retried upload safe. It is a UUID (ADR 0016 pattern); recommended: a UUID v5 derived from the file's SHA-256, so a re-run sends the same key (K-G, G-7).
- **Across batches:** one note per access key (Driver 1). Re-running the whole folder in a new batch gives `already_imported` (or `already_attached`) for every note already kept, and creates nothing.
- **Per-file result:** the confirm answer and `GET /invoice-imports/{id}/summary.csv` give one row per file: `imported`, `already_imported`, `already_attached`, `restored`, `refused` (code and message), `skipped`. Under K-1 (a), `refused` includes the two member-only cases.
- **Confirm by a program:** `GET` the batch until no row is `expanding` (zips), then confirm with `analysis_sha256` and `import` for every row that is not refused. A `409 invoice_import_changed` means the program re-reads and confirms again. A second confirm answers the same summary.

### K-E. Who builds it

| Item | Owner | Slice |
|---|---|---|
| `import::member()` → `import::creator()` accepting `Integration`; `created_by_kind` / `confirmed_by_kind` in M1; K-B refusal at confirm; `source: "integration"`; tests (a key creates, uploads, confirms; another key and a member get 404 on its batch; a key without the import right gets 403; K-B flags refused); **plus K-G: G-1 (K-B on `POST /invoices`), G-2 (`invoice_import:create`, under K-2 (a)), G-3, G-4 (resume and revocation), G-5 (key cap), G-6** | Forja | **S2** (in progress; M1 not deployed) |
| OpenAPI: the batch routes list the `integration_key` security scheme, as other key-callable routes do; nothing in `assistant-operations.txt` changes; **K-G: the `invoice_import:create` catalogue wiring (G-2) and the revoked-key port adapter (G-4)** | backend integration | **S5** |
| K-B on `POST /documents` (only under (a)) | attachments backend dev | ADR 0016 delta |
| Guide and example script for the user's PC (create a key with **`invoice_import:create` only** under K-2 (a); one key per PC, named, revoked when the PC is retired; folder → batches of ≤ 100; PDF key read; confirm; summary CSV; re-send the refused files from the screen) | after release; PO/Docs, with DevOps | after S5 |
| Permission screen label and the key-form warning (G-2) | frontend | with S6 |

**Not changed:** the routes, the shapes, the limits' values, the assistant flow (Decision 11), and the stock invariant (Decision 10). Partner and title creation keep their own routes and permissions, so a key without `partner:create` or `title:create` cannot create them.

**QA [Security] to review:** K-A ownership by `(kind, id)`, K-B, and that a key's batch is invisible to members and other keys.

### K-F. DBA review of a93a9a4b (approved with 3 lows, 1 info)

This section replaces K-A's schema bullet where the two differ.

- **L1. Constraints.**
  - `created_by_kind TEXT NOT NULL CHECK (created_by_kind IN ('user','integration'))`, with **no `DEFAULT`**, so every insert states it.
  - `confirmed_by_kind TEXT NULL CHECK (confirmed_by_kind IN ('user','integration'))`.
  - `CHECK ((confirmed_by IS NULL) = (confirmed_by_kind IS NULL))`, next to the existing `confirmed_at`/`confirmed_by` pair.
- **L2. Index.** A partial index `(company_id, created_by_kind, created_by) WHERE status = 'open'` serves the open-batch limits. A full `(company_id, created_by_kind, created_by, status)` index is added only if the list query needs it.
- **L3. Always `(kind, id)`.** The open-batch count, the ownership check (404 for anyone else) and `GET /invoice-imports` all filter by `(created_by_kind, created_by)`, never by `created_by` alone. The count runs under the existing per-company advisory lock.
- **Info.**
  - Every path that writes `confirmed_by` copies `confirmed_by_kind` with it. That includes the expiry job's resume path, which sets `confirmed_by_kind = created_by_kind`.
  - `CHECK (assistant_connection_id IS NULL OR created_by_kind = 'user')`: an assistant batch is always a member's.
- No impact on E1.

### K-G. QA [Security] review of ae6b9518 (changes required: 2 medium, 2 low, 2 info)

Report: `inbox/reports/sec-adr0018-a4-integration-key.md`. This section rules over K-A to K-F where they differ. K-1 = (a) is assumed, as the review did.

**G-1. K-B also covers the hand attach `POST /invoices` (SEC-M1).** Otherwise a script refused at the batch confirm can re-send the same file to `POST /invoices` and get what K-1 (a) reserves for a member. From a key (`CallerKind::Integration`):
- `keep_unverified_signature=true` is ignored. A note whose signature is not `Valid` answers 422 `signature_not_verified`, as without the flag.
- A removed access key answers **409 `removed_note_needs_member`**, "Esta nota foi removida. Restaure pela tela, com seu usuário.". Nothing is restored, which replaces the automatic restore of M3 and A10 item 5 **for keys only**. Members keep A10 unchanged.
- Under K-1 (b) this item falls away.
- Tests (S2): `a_key_hand_attach_with_keep_unverified_is_refused`; `a_key_hand_attach_of_a_removed_key_answers_409_and_restores_nothing`; a member's hand attach still restores (A10 unchanged).

**G-2. A dedicated import permission, user question K-2 (SEC-M2).** `invoice:create` also issues and retries NF-e (`invoice/issue.rs:40`, `invoice/retry.rs:47`). A key that carries it, on a PC whose agent reads untrusted local files, can transmit a fiscal document to SEFAZ signed with the company's certificate.

**Proposal under K-2 (a):**
- **Name.** `invoice_import:create`, label "Notas fiscais: importar notas recebidas". Actions are fixed to CRUD (`shared_kernel` `permission.rs` `ACTIONS`), so this is a separate resource, as ADR 0017 did with `payroll_summary:read`.
- **Routes:**
  - every batch route (create, upload, `PATCH` file, `content`, discard, get, list, confirm, summary) requires the creator **and** (owner, `invoice:create` **or** `invoice_import:create`);
  - `POST /invoices` (hand attach of a received note) accepts `invoice:create` **or** `invoice_import:create`, in **both** places that check it today: the HTTP handler's `actor.require("invoice:create")` (`infra/http/invoice.rs`) and the use case's (`AttachInvoiceUseCase`, `application/usecases/invoice/attach.rs`). The QA [Security] re-review cites them at `invoice.rs:356` and `attach.rs:255`; line numbers move between revisions. A test pins that a key with only `invoice_import:create` passes both;
  - issue and retry, and every other `invoice:create` route, keep `invoice:create` only. Cancel is unaffected: it requires `invoice:update` (`invoice/cancel.rs:45`).
  - **Import-only callers attach without an operation (J2; PO AC-41 @ daa56513; only under K-2 (a)).** A caller whose only right on this route is `invoice_import:create` (a key or a member; not the owner, and without `invoice:create`) may not send `operation_id` on `POST /invoices`.
    - Answer: **403 `invoice_link_not_allowed`**, with `field: "operation_id"`: "Quem só pode importar notas não pode ligá-las a uma operação. Envie a nota sem a operação; a ligação é feita depois, na tela da nota, por quem pode ligar notas." (PO, AC-41 @ 6a277d84.)
    - It is checked when the form field is read, **before** any file is stored, so nothing is kept.
    - The owner and `invoice:create` link as today. Linking afterwards stays `PATCH /invoices/{id}` under `invoice:update`, which is unchanged.
    - The frontend hides the operation field for such a member.
    - Tests: an import-only key, and an import-only member, each with `operation_id` → 403 and nothing stored, and without it → 201; `invoice:create` with `operation_id` → linked.
  - So a key with only `invoice_import:create` imports and attaches received notes, and **cannot issue**.
- **Catalogue:** `fiscal::PERMISSIONS` gains it, with the `app` `permission_catalog()` count test and the frontend `lib/permissions.ts` label.
- **Key form (frontend copy, PO owns it):** choosing `invoice:create` for a key shows "Esta permissão também emite e reenvia NF-e na SEFAZ. Para só importar notas, use 'Importar notas recebidas'.". The key rules in `auth` are **not** changed. A user may still give a key `invoice:create`, knowingly.
- **Assistant:**
  - `invoice_import:create` is a write permission, so it is in no read scope; the `full` scope follows the member. No operation class changes.
  - The batch routes' 403 text becomes "Missing `invoice:create` or `invoice_import:create` (`forbidden`)". That wording no longer matches the single-permission parser of the registration check (`app/docs/middleware.md`, "The member's permission, at registration"), so the use case decides. `app/src/fixtures/assistant-requirements.txt` is updated, and the parser's test pins it.
- **Migration:** none.
  - The batch routes are not released, so no key or member uses them yet.
  - Members with `invoice:create` keep importing, because either permission is accepted.
  - Existing keys keep what they have. A key with `invoice:create` still issues, as today, and gains import.
  - No data is migrated.

> **K-2. A chave de integração que o script usa no seu PC precisa importar notas. Hoje a permissão "Notas fiscais: criar" também emite e reenvia NF-e na SEFAZ. Se o arquivo lido ou a própria chave cair em mãos erradas, alguém poderia emitir nota em nome da empresa. O que fazemos?**
> - **(a) Criar uma permissão só para importar notas recebidas ("Importar notas recebidas") e dar à chave só essa.** Ela importa e anexa notas, mas não emite nem reenvia NF-e. Nada muda para quem já tem "Notas fiscais: criar". **Recomendo esta.**
> - (b) Usar "Notas fiscais: criar" na chave e aceitar por escrito o risco de que quem tiver a chave possa emitir NF-e.

- **Under (b):** no new permission. The "Not changed" paragraph records the blast radius as accepted by the user, and the guide warns about it.

**G-3. Decisions stored at confirm carry no K-B flag (SEC-L1, part 1).**
- The K-B rule is applied **when the confirm writes each row's `decision`**, from the caller's kind. A key batch's stored decisions never hold `keep_unverified_signature` or `restore`.
- The expiry job's resume (it runs as `System` on behalf of `confirmed_by`) **re-checks** `created_by_kind = 'integration'` and strips both flags again, so a row needing them ends `refused`.

**G-4. A revoked key's batch stops (SEC-L1, part 2; SEC-L2).** A revoked key "stops working at once" (`auth`), so its batches stop too:
- **Discard on revocation.** The expiry job (hourly) and the resume both ask `fiscal`'s new port `IntegrationKeyDirectory::is_active(company_id, key_id) -> bool`. Its adapter lives in `app` (S5), over `auth::find_integration_keys`, and it also checks the key still holds the import right. A key batch whose key is revoked or no longer holds the right is **discarded**: open rows are released, and a `confirming` batch's remaining rows end `refused` with `result_code` `key_revoked`. Nothing more is imported on its behalf.
  - Rejected: an event from `auth` on revocation. The hourly check is enough at this scale, and no new event is needed.
- So the company cap of 10 frees within the hour after the owner revokes a runaway key.
- Test: a confirm interrupted, then the key revoked, then the expiry run → no note imported after the revocation, rows `key_revoked`, batch slots released.

**G-5. Key cap and re-send (SEC-L2).**
- **At most 1 open batch per key.** A script works one batch at a time, so this caps what keys can hold of the company's 10. Members keep 3.
- K-B now states that the member re-sends the refused files in a batch of their own, and the guide repeats it.
- The owner still cannot open a key's batch (A3). Revoking the key is the way to stop it (G-4).

**G-6. Info items.**
- **I1:** the `(kind, id)` rule of K-F L3 also applies to the upload idempotency rows when they are keyed by the caller. M3's visibility test gains a key case: a key with only the import right gets the generic `already_attached` text, with no title or Folha details.
- **I2:** the batch's audit records (`fiscal.invoice_import.create`, `.confirm`) carry `source: "integration"`. Each note's `create` and `restore` audit records carry it as **`batch_source: "integration"`**, because a note's `source` already means `xml` / `pdf_typed`. The guide recommends one named key per PC, revoked when the PC is retired.

### K-H. DBA review of K-G (approved with 2 adjustments) and where the idempotency key lives

- **H-1 (DBA medium). `key_revoked` joins the `CHECK` on `fiscal.invoice_import_files.result_code`** (unconditional). Without it, G-4's update fails with `23514`. A test runs G-4 against the real schema.
- **H-2 (DBA). One open batch per key in the database.** A partial unique index `invoice_imports_one_open_per_key ON fiscal.invoice_imports (company_id, created_by) WHERE created_by_kind = 'integration' AND status = 'open'` backs G-5. A `23505` on it maps to **422 `invoice_import_limit`**, the same answer as the use-case count, so a race between two creates gives the same error.
- **G-7. Where `Idempotency-Key` is stored (checked in the code on 2026-11-07).**
  - `build/be-invoice-import` (HEAD f5fdbc35 plus the uncommitted S2 work) does **not** store the key anywhere yet.
  - The ADR 0016 pattern is a table **owned by the module**, not a shared store: `finance.document_idempotency (company_id, user_id, key UUID, request_hash, …)`, primary key `(company_id, user_id, key)`, on `build/be-attachments-s1`.
  - **Decision:** `fiscal` gets its own `fiscal.invoice_import_idempotency` in M1, with primary key `(company_id, caller_kind, caller_id, key UUID)` (K-F L3's `(kind, id)` rule), plus `request_hash`, `import_id` and `file_id`. Forja confirmed this for S2. It is first in the company purge and expires with the batch job. Within a batch, `UNIQUE (import_id, sha256)` already answers a repeated file with `200`, so the key only covers a retry whose bytes differ.
  - The DBA reviews the table with M1.
  - **ADR 0016 (low, separate delta):** `finance.document_idempotency.user_id` holds a key's id for an integration caller, because `remover` maps `Integration(id)`. For the same `(kind, id)` uniformity, it gains a `caller_kind` in its primary key. A UUID collision between a user and a key is negligible, so this is low. Owner: the attachments backend dev, through the Maestro.

### K-I. DBA review of K-H (approved with adjustments)

This section rules over G-7's table shape.

- **L1. Keys are per batch.** `fiscal.invoice_import_idempotency` has:
  - primary key `(company_id, import_id, caller_kind, caller_id, key)`;
  - a composite foreign key `(import_id, company_id)` → `fiscal.invoice_imports (id, company_id)` `ON DELETE CASCADE` (with `UNIQUE (id, company_id)` on `invoice_imports` if not there yet);
  - `file_id` and `import_id` stored with `request_hash`.
  - So the same key in another batch is a new request, not a replay.
  - Test: the same key in two batches gives two rows and two uploads. This changes the primary key Forja confirmed (`(company_id, caller_kind, caller_id, key)`), so **Forja adjusts M1**.
- **L2. Constraints and purge.**
  - `CHECK (caller_kind IN ('user','integration'))` and `CHECK (request_hash ~ '^[0-9a-f]{64}$')`.
  - The table is counted in `CompanyFiscalCounts`, with a purge test that leaves a second company intact.
- **H-1** is unconditional (above).
- **Audit field name:** a note's audit records carry `batch_source` (G-6, I2), as built.


## Erratum 4 (2026-11-07): `fiscal_invoice_import_confirm` stays `closed` until S5 (changes Decision 11 and A1)

**Question.** The fiscal backend dev raised it at S2 (`build/be-invoice-import` @ 584b349f). Decision 11 classes `fiscal_invoice_import_confirm` as `write_s`, but its enricher is built in S5 (`mcp`). `backend/assistant-operations.txt` (header rule: "A sensitive write whose enricher does not exist yet stays closed, with its label and delete kind, until its slice makes it write_s") and `backend/mcp/src/tests/generic.rs` (every `write_s` has an enricher or is listed as pending) refuse a `write_s` line without one.

**Ruling: approved.** It follows the existing rule and fails closed.
- **S2** writes `fiscal_invoice_import_confirm  closed  -  Importar notas do lote`: class `closed`, label kept, so S5 changes only the class.
- **S5** makes it `write_s` in the same change that adds its enricher. The generic test then guards the pair. Adding it to the test's `PENDING` list instead is not used: the operation would be `write_s` with no preview.
- **Discards.** `fiscal_invoice_import_discard` and `fiscal_invoice_import_file_discard` (A1) are `closed` with delete kind `soft`: the route sets `status = 'discarded'` and keeps the row (the 7-day deletion of Amendment 2, M8 is separate).
- The other S2 lines match Decision 11 and A8 as written: `register` write; `get` and `list` read; `file_upload`, `file_content`, `file_update`, `summary` and `partner_draft` closed. `finance_title_from_fiscal_note` and `finance_fiscal_note_title_draft` belong to finance's slice and are unchanged.
- **Effect until S5.** The assistant can create a batch and read it; it cannot confirm. The member confirms on the page (A2). No contract change for the frontend.

## Note 1 (2026-11-07): an `Idempotency-Key` from another batch is a new request; K-I L1 stands (QA [Security] S2, I1)

**Question.** The QA [Security] review of S2 (`build/be-invoice-import` @ 584b349f, report `lince-sec-be-invoice-import-584b349f.md`, I1) found that `upload.rs` refuses a key already used in **another** batch (`idempotency_key_reused`). That is stricter than K-I L1.

**Ruling: K-I L1 stands, and the code changes.** The ADR is not changed.
- **Why.** K-D recommends a key derived from the file's SHA-256 (UUID v5), so that a re-run sends the same key. It also tells a program to re-run the folder, or to re-send refused files, **in a new batch** (G-5). With the stricter rule, every file of that re-run would answer `idempotency_key_reused`, and the flow K-D documents would fail. The stricter rule adds no safety: one note per access key (Driver 1) and the confirm's per-row results already stop duplicates across batches.
- **Rule (unchanged).** A key is scoped to `(company_id, import_id, caller_kind, caller_id)`, which is the primary key M1 already has.
  - The same key and the same bytes in the same batch is a replay, answered with the stored row.
  - The same key with different bytes in the same batch gives `idempotency_key_reused` (the same-batch check inside the transaction stays).
  - The same key in another batch is a new upload: a new row and a new idempotency row.
- **Code (Forja, S2).**
  - The `upload.rs` check considers only entries with `import_id = batch.id`.
  - `idempotency()` queries by the full key, `import_id` included.
  - Swap the test `an_idempotency_key_answers_its_own_file_and_never_one_of_another_batch` for two tests. First: the same key in two batches gives two rows and two uploads. Second: a replay in one batch answers that batch's row, never another batch's row.
- **Index.** Once `idempotency()` queries by `import_id`, the primary key serves it, and `invoice_import_idempotency_caller_idx` has no consumer left. Forja drops it from M1 (it is not yet applied anywhere shared), unless the DBA names another consumer. This answers the review's note for the DBA's L2.

## Note 2 (2026-11-08): S3 review (`build/be-finance-title-from-note` @ 7ce34d09, report `lince-cr-sec-be-finance-title-from-note-7ce34d09.md`), CR-I1 and CR-L1

**CR-I1. A title made from a note's duplicatas cannot be linked to another note. `operation_ids(Title)` refuses it.**
- **Why.** A title with `fiscal_invoice_id = A` is note A's account: its installments are A's duplicatas. If note B is linked to it, B looks covered ("com nota") by an account that does not hold B's amounts, and one title carries two notes.
- The rule already applies in the other direction. A note linked to a manual account cannot generate a title (`invoice_linked_to_title`), and a note with a title cannot be linked (`invoice_has_title`). This closes the last path.
- A manual title **not** made from a note (`fiscal_invoice_id IS NULL`) can still be linked to one or more notes, as today.
- **Rule.** Decision 4's line (`fiscal.invoice_operations`) "`operation_ids` gains `Title`, which accepts only titles of origin `manual`" now reads: "…only titles of origin `manual` with `fiscal_invoice_id IS NULL`".
- **Code (Bigorna, S3).**
  - `find_operation_ids(Title)` adds `AND fiscal_invoice_id IS NULL`. The fake follows.
  - Fiscal's `PATCH /invoices/{id}` then answers 404 `not_found` on the title, as it does for a non-manual title. No new error code.
  - Test: a title made from A cannot be returned by `operation_ids(Title)` for B's link. A manual title with no note is still returned.
- There is no stock or money effect: B's own duplicatas were already refused. This is about record integrity, not safety.

**CR-L1. Audit action name: the code changes, and Decision 13 stands.**
- The create-from-note usecase audits `finance.title.register` (entity `title`), not `finance.title.register_from_fiscal_note`.
- `after` is the existing title payload plus `fiscal_invoice_id`.
- **Why.** The audit screen labels by verb and filters by entity/verb (`audit-labels.ts`: `register` → "Cadastro"). The ADR name is labelled and filtered with no frontend change. A new verb would show raw and would drop out of the "Cadastro de conta" filter.
- The assistant/MCP catalog that S5 wires uses operationIds, not audit actions, so nothing else changes.
- **Code (Bigorna, S3).**
  - `from_fiscal_note.rs` uses the action `finance.title.register`.
  - Update the doc `finance/docs/titles-from-fiscal-notes.md` §Audit and the two test assertions.

## Note 3 (2026-11-08): the import right is the same for every check, by caller kind (S5 part 1 @ 0dcdedea: QA [Security] SEC-L2, Code Review M1)

**Question.** The routes and G-2 accept `invoice:create` **or** `invoice_import:create`. The S5 key adapter (`AuthIntegrationKeyDirectory::is_active`, G-4) accepts only `invoice_import:create`. So the batch of a key that holds only `invoice:create` is created and filled, and the next hourly expiry or resume then discards it. QA [Security] (`lince-sec-be-invoice-import-s5-0dcdedea.md`) and Code Review (`lupa-cr-be-invoice-import-s5-0dcdedea.md`) flagged this from opposite sides.

**Ruling: one import right, "`invoice:create` or `invoice_import:create`", at every check. G-4's "still holds the import right" means exactly that right. The adapter is corrected; the routes do not change.**

| Caller | Starts a batch, uploads, confirms (G-2) | Liveness during expiry/resume (G-4) |
|---|---|---|
| **Member** (session) | owner, or `invoice:create`, or `invoice_import:create` (`fiscal::may_import`) | unchanged. A member's batch is not checked through `IntegrationKeyDirectory`. |
| **Integration key** | `invoice:create` or `invoice_import:create` in the key's permissions. The owner does not apply, because a key is not the owner. | `is_active(company_id, key_id)` is true when the key is of that company, `revoked_at IS NULL`, **and** it holds `invoice:create` **or** `invoice_import:create` |

**Why not "keys need `invoice_import:create`":**
- K-2 (a) **created** the narrow right, and the guide tells the user to give the PC's key only that one (A4 table, Guide row). It did not forbid the broad one. G-2 "Key form" says it plainly: "A user may still give a key `invoice:create`, knowingly". Its Migration list says: "A key with `invoice:create` still issues, as today, and gains import".
- So refusing such a key at batch creation would change the user's decision. Discarding its batch an hour later is worse still: the work is accepted first and then thrown away.
- The issuing risk of a key with `invoice:create` exists whether or not it imports. The key-form warning is the user's control over it, and the guide recommends the narrow right.

**Fix (Torno, S5 delta):**
- `IMPORT_RIGHT` in `auth_integration_key_directory.rs` becomes both rights. Use `fiscal::PERMISSION` and `fiscal::IMPORT_PERMISSION`; never copy the strings, so the two checks cannot drift apart again.
- `auth::is_integration_key_active` takes a slice of permissions and tests `permissions && $3::text[]` (any of them). Company, id and `revoked_at IS NULL` are unchanged, so it still fails closed for an unknown key or another company's key.
- **Tests:**
  - adapter: a key with only `invoice:create` → true, a key with only `invoice_import:create` → true, neither → false, revoked → false, another company → false, unknown → false;
  - the job test also covers an `invoice:create`-only key, whose open batch stays `open`;
  - Torno's assertion `without_right = ["invoice:create"] -> false` is inverted.
- Nothing changes in routes, OpenAPI, the catalogue, the frontend or the migrations.

## Note 4 (2026-12-31): the link suggestion is on (backlog #182)

Decision 7 was built except for its adapter, which answered no match. The adapter now reads `finance::find_matching_operations`, and [note-operation-suggestion](../product/features/note-operation-suggestion.md) settles the rule. What changes here:

- **No bills (changes Decision 7).** A note can't be linked to one: `operation_ids(title)` is not integrated. So `fiscal` asks for none, and a bill is neither suggested nor counted.
- **30 days (replaces L12's window for the suggestion).** Only what is up to 30 days before or after the note's date counts, as in the warning of an equal bill. `fiscal` drops the rest; the query has no window yet.
- **The permission comes after counting (changes M3).** Each kind asks for its own: `purchase:read`, `input_purchase:read`, `freight:read`, `sale:read`. Filtering first would turn two matches into one, and suggest it as if it were the only one. When the only match can't be read there is no suggestion, with no generic text and no count.
- **A full answer suggests nothing.** With `MAX_MATCHES` (20) operations that near, `finance` may have left others out.
- **None once the note made an account** from its duplicatas: the link would answer 422 `invoice_has_title`. A page of the import still makes one search (Amendment 3, A4), plus one read of the account per suggested row that already has a note, at most 100, until `finance` answers for many notes at once.
