# party: partners

## Entities

### Partner

A person or company the company does business with. Belongs to a company.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| normalized_name | `String` | derived from `name`, used only for searching: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed; the rule is the kernel's `shared_kernel::text::normalize_for_search`, which `NormalizedName` delegates to |
| phones | `PartnerPhones` | 0 to 5 phones (a partner may have none, AC-48); a non-empty list has exactly one main (`is_main`), the same number at most once (compared after normalizing to E.164); each phone is a `Phone` with an optional `label` (trimmed, blank means none, at most 30 characters, no control characters and no Unicode format characters such as bidi overrides or zero-width characters, refused with "O rótulo do telefone tem caracteres inválidos."); the main is kept first, the others in the order given (decision D3, `docs/product/features/contract-and-partner-improvements.md` section 3) |
| phone | `Phone` | the main phone (read only, derived from `phones`), `null` when the partner has no phone; the one used for WhatsApp and printed on contracts |
| document | `Option<Document>` | CPF or CNPJ, optional (#79, ADR 0026 D1); omitted, `null`, or blank means none; a non-blank value must be a valid CPF/CNPJ (`invalid` on `document`); unique within the company among partners not removed, only when present (two partners without a document never collide) |
| person_kind | `PersonKind` | `individual` (pessoa física) or `company` (pessoa jurídica), always set (ADR 0026 D2): taken from the document when there is one (CPF → `individual`, CNPJ → `company`); otherwise the given kind, required then ("Informe se é pessoa física ou jurídica." on `person_kind`); a given kind that disagrees with the document is refused ("O CPF/CNPJ não corresponde ao tipo de pessoa." on `document`); clearing the document keeps the kind |
| missing_fields / incomplete | derived | `missing_fields()` lists `document` when there is no document (who has several CNPJs has an empty `document` and misses none: `several_cnpjs`, an empty `document` with a `document_root`) and `phone` when there is no phone, in that order; `incomplete()` is true when the list is not empty; nothing is stored (AC-6) |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| state_registration | `Option<String>` | the inscrição estadual: 1 to 14 digits, or `ISENTO`; typed with or without dots, dashes, slashes, and spaces, which are dropped, and `isento` in any case; a blank value means none; needed on the notes the company issues to the partner, when he has one |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to the partner |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Personal data:** every partner audit record (`party.partner.register`, `.update`, `.remove`, and `.purge`) marks as `personal_fields` `/name`, `/phone`, `/phones` (the whole list, numbers and labels), `/document` (`null` when the partner has none), `/state_registration`, `/address/street`, `/address/number`, `/address/complement`, `/address/district`, and `/address/zip`, for every partner, a natural person or a legal entity, so `PartnerPurged` anonymizes them. The address's `city`, `city_code`, and `state` are not marked: they don't identify a person on their own.

### Value objects

- `PersonKind`: `individual` or `company`; `PersonKind::effective(document, requested)` holds the D2 rule. `MissingField`: `document` or `phone`.
- `PartnerPhones` / `PartnerPhone` / `PhoneLabel`: the partner's phones (see the `phones` field). Errors are `DomainError::Invalid` on `phones`: "Um parceiro pode ter até 5 telefones.", "Escolha qual telefone é o principal.", "Marque só um telefone como principal.", "Este telefone já está na lista.", "Telefone inválido.", "O rótulo do telefone deve ter no máximo 30 caracteres.", "O rótulo do telefone tem caracteres inválidos.".
- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, `driver`, `broker` (corretor), `employee` (funcionário: his employment data lives in `staff`, his pay in `finance`), or `supplier` (fornecedor: a store or company the company buys from). Companies cannot create their own types. A partner can have several types.

### PartnerDocument (fiscal documents, #139, ADR 0044)

A partner's fiscal document: a CPF or CNPJ (`document`), an optional `state_registration` (as the partner's), an optional `address` (the kernel's `Address`), and an optional `unit_name`; `version` for concurrency; soft removed (`removed_at`). **None is principal, primary or default.** `PartnerDocuments` is the set of a partner's active documents and holds the rules:

- `unit_name`: trimmed, blank means none, 1 to 200 characters, no control or invisible (Unicode format) characters (the phone label's rule): "O nome da unidade tem caracteres inválidos." / "O nome da unidade deve ter entre 1 e 200 caracteres." on `unit_name` (texts proposed, Maestro 2026-12-15).
- A second active document is refused with 422 `partner_documents_not_open`, "Mais de um documento por parceiro estará disponível em breve." (proposed), while `SEVERAL_DOCUMENTS_OPEN` is `false` (ADR 0044 R2.1, CR R-1: until `fiscal` 3-B is in production).
- Same root: every document has the root of the others (a CNPJ's first 8 characters; a CPF is its own root), else 422 `document_root_mismatch`, "O CNPJ deve ter a mesma raiz (8 primeiros dígitos) do parceiro." (a CPF: "O CPF deve ser o mesmo dos outros documentos do parceiro.", proposed). The only document may change to any document.
- A CNPJ once per partner; a CPF once per numeric IE and at most once without IE or `ISENTO`: 422 `state_registration_taken`, "Este CPF já tem um documento com esta inscrição estadual.".
- A CPF or CNPJ active on another partner of the company (in its documents or in its single `document`) is 422 `document_taken`, "Já existe um parceiro com este CPF ou CNPJ nesta companhia." (proposed; the ADR's `details.partner_id` needs a kernel error with details, not built). The write takes a transaction advisory lock on the company and document and checks again, answering 409 `conflict` on a race.
- `fiscal_missing_fields`: `address` and `state_registration` when absent.
- **Mirror (ADR 0044 R2.1):** after every document write, `partners.document`, `state_registration` and the address follow the active documents: exactly one: that document and its IE (`NULL` when it has none), and its address only when it has one: a document without an address keeps the partner's address, never clearing it (Maestro, 2026-12-15); the partner's `person_kind` follows its kind; several CPF documents: the CPF, no IE, address kept; several CNPJ documents or none: no document, no IE, address and `person_kind` kept. The repository applies the mirror itself to the partner row it locked (never a partner read before the lock), in the document's transaction, and refuses the write (409) when the set of the partner's active documents and their versions changed since they were read.
- **Partner routes keep it in sync:** `register`/`update`/`remove` of a partner with at most one active document write that document too (created from the partner's document, IE and address; changed in place, keeping its id, and taking the address only when this edit changed it: the partner keeps the address of a removed document, so the one that stayed without an address stays without it; soft removed when the document is cleared; removed with the partner's `deleted_at` when the partner is removed). With several documents, a partner `update` that changes `document` or `state_registration` is refused with 422 `partner_has_several_documents`, "Este parceiro tem mais de um documento fiscal: altere-os em Documentos fiscais." (proposed). The save carries the `document` it read: when it isn't the stored one anymore (somebody added, changed or removed a document meanwhile), or the partner was removed meanwhile, it is 409 `conflict` and nothing is written. The server reads the partner when it saves and the form sends only what changed, so this happens only when two writes cross at the same instant; a request that sends the `document` still writes it over the stored one, however old the form is.
- `partners.document_root`: the root of the active documents; with none, the root of `partners.document`; `NULL` when neither.
- Order (AC-37): `unit_name` by its bytes (Postgres `COLLATE "C"`, the same in the fakes), unnamed last, then the document, then the id.

## Usecases

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | the document is optional (a blank one is none), and `person_kind` is required without it; a present document is unique within the company; at least one type, no duplicates; the state registration and the address are optional; phones come in `phones` (the list) or in `phone` (one phone, the main, for old clients); with both, `phone` must be the list's main ("O telefone deve ser o principal da lista." on `phone`); with neither (or an empty `phones`), the partner is saved with no phone. A partner without a document or without a phone is saved and answered as incomplete (`incomplete`, `missing_fields`). The rule "the document stays required" of AC-48 is superseded by #79. With an `Idempotency-Key`, the same request again answers the partner it saved (see Retries of a register) |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation), or, when the term is only digits and phone punctuation (`+ ( ) - .` and spaces) with at least 4 digits, one of whose phones starts with those digits, with or without the country code 55 (AC-22a); a blank or punctuation-only `search` returns every partner; `incomplete=true` keeps only the incomplete partners (no document or no phone, the phone read from `party.partners.phone = ''` as `Partner::phone()` reads it in #65 R1), `incomplete=false` only the complete ones, combined with `type` and `search`; any other value is 400 `bad_request`; a partner without a document is never found by a document `search` |
| update | owner or `partner:update` | same rules as `register`; an absent `document` keeps it, `null` or blank clears it (the partner keeps its kind and becomes incomplete again, QA-2), a text sets it; `person_kind` is checked against the resulting document; a blank `phone` without `phones` removes the only phone, and is refused on `phone` ("Informe o telefone principal ou remova os outros telefones.") while other phones remain; `phones` replaces the whole list (an empty list removes every phone), and an item without the `label` key keeps the label already stored for the same number (after normalizing) of that partner, while `"label": null` or a blank label clears it, a text sets it, and a new or changed number has no label (AC-22d); `phone` alone replaces only the main number (or becomes the only phone when there was none) and keeps the other phones (refused with "Este telefone já está na lista." on `phone` when it is one of the others). An edit of a partner that somebody else changed since it was read is 409 `conflict`, whatever changed |
| remove | owner or `partner:delete` | |
| documents: list | owner or `partner:read` | `GET /partners/{id}/documents`: the active documents in order; `include_removed=true` adds the removed ones; 404 when the partner is not the company's |
| documents: register | owner or `partner:update` | `POST /partners/{id}/documents`, 201; the rules of `PartnerDocument`; audit `party.partner_document.register` |
| documents: update | owner or `partner:update` | `PATCH /partners/{id}/documents/{document_id}` with the whole document and its `version` (another one is 409 `conflict`); a document that is not this partner's, or of another company, is 404 `not_found`; nothing changed writes nothing; audit `party.partner_document.update` |
| documents: remove | owner or `partner:update` | `DELETE /partners/{id}/documents/{document_id}`, 204, soft; 404 as in update; audit `party.partner_document.remove`. The refusal `document_in_use` (a processing note, an open contract) waits for the ports of slices 3-B and 3-C |
| purge | owner only | also works on a removed partner; deletes his payment accounts (`docs/payment-accounts.md`), his phones, and his fiscal documents (`party.partner_documents`, their addresses by cascade, removed ones included) in the same transaction, the documents before the partner (ADR 0044 R2.4); publishes `PartnerPurged`. **Blocked while (user, 2026-11-27, backlog #95, [ADR 0058](../../../../docs/adr/0058-partner-purge-open-items.md)):** the partner has a grain balance other than zero (positive or negative, any product and harvest, in `inventory`), an open title (a receivable or payable not fully settled, or a commission of his that is in no bill yet, in `finance`), or an open contract (a contract not closed and not removed: purchase, sale, sócio, or service contract, in `finance`; as the partner, an additional buyer, the seller, the buyer, or a broker by sack or percentage, replaced or not); an installment owed to him because he paid it for the company is an open title too. Only the same company counts. `PartnerPurgeGuard` checks at the request and again inside the deletion's transaction, with the partner's row locked; answered 422 `partner_has_open_items`, and nothing is deleted or published |

**Document audit (ADR 0044 D2.6, Security F-3):** `subject_ids` = the partner; `before` holds the document as it was (`null` fields on a register) and, under `partner`, the partner's name, `document`, `state_registration` and address before the write; `after` the same after the write and its mirror; `personal_fields` are `/document`, `/state_registration`, `/unit_name`, `/address/street|number|complement|district|zip`, and the same under `/partner/` with `/partner/name`.

**Reads:** `GET /partners/{id}` answers `documents[]` (active, in order); `GET /partners` answers `documents_count` and, when `search` matched the start of an active document, `matched_document` (`id`, `unit_name`, `masked`: a CNPJ `11.222.***/0001-**`, a CPF `529.***.***-25`); `search` also finds a partner by any active document. The data export has `companhia/documentos_fiscais.csv` (id, partner id, unit name, document, IE, the address, created at, removed at; removed ones included).

Through an assistant connection, `GET /partners` leaves out the partners of type `employee` and those the `EmployeeHistory` port names, in `data` and in `meta.total`.

## Retries of a register

`POST /partners` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `party.write_idempotency` for 7 days. The same key and body again answers 200 with the partner it saved, with or without a document, and saves nothing: no other partner or action. A caller with `partner:read` gets the partner as it is now. Without it, the partner is shown only while it still has exactly the data of the request, so the answer never tells anything the caller didn't send; one changed since answers 422 `idempotency_key_reused`. A partner removed since answers 422 `idempotency_record_removed`. The table keeps the SHA-256 of the request and the partner's id, never the request. The purge of a partner overwrites that SHA-256 with zeros and keeps the key, so a late retry answers `idempotency_key_reused` and doesn't register the person again.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `partner_document_in_use` | 409 | Já existe um parceiro com este CPF ou CNPJ nesta companhia. | partner `register` or `update` with the document of another partner of the company, not removed |
| `partner_has_open_items` | 422 | Não é possível excluir este parceiro de vez: ele ainda tem {saldo de grãos / conta em aberto / contrato em aberto}. Resolva antes de excluir. (approved by the user 2026-11-27, Phase 0 review, V-PURGE) | partner `purge` while one of the blocks of the purge holds (#95); the list names every block that holds, in that order, joined with commas and "e" |
| `partner_documents_not_open` | 422 | Mais de um documento por parceiro estará disponível em breve. (proposed) | a second active document while several are not open (until `fiscal` 3-B) |
| `document_root_mismatch` | 422 | O CNPJ deve ter a mesma raiz (8 primeiros dígitos) do parceiro. / O CPF deve ser o mesmo dos outros documentos do parceiro. (proposed) | a document of another root than the partner's other documents |
| `document_taken` | 422 | Já existe um parceiro com este CPF ou CNPJ nesta companhia. (proposed) | a document register or update with a CPF/CNPJ active on another partner, or a CNPJ the partner already has |
| `state_registration_taken` | 422 | Este CPF já tem um documento com esta inscrição estadual. | a CPF document with the IE (or no IE / `ISENTO`) of another of the partner's documents |
| `partner_has_several_documents` | 422 | Este parceiro tem mais de um documento fiscal: altere-os em Documentos fiscais. (proposed) | partner `update` changing `document` or `state_registration` while the partner has several active documents |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration`, `deleted_at`, `document`, `person_kind`, `document_root` (the document's root: a CNPJ's first 8 characters or the whole CPF, filled by `20261215100000`) and `merged_into_partner_id` (ADR 0044 D7, unused until the merge: `partners_merged_into_check` allows it only on a removed partner and never itself, `partners_merged_into_fkey` keeps it in the same company) are the only nullable columns. `document` is `NULL` when the partner has none, never `''` (`partners_document_not_blank_check`); `person_kind` (`partners_person_kind_check`: `individual` or `company`) holds the effective kind, written on every register and save; rows written before #79 had `NULL`, and migration `20261215100000_add_partner_documents` filled it from the document length (11 → `individual`, 14 → `company`), so no partner with a document keeps `NULL`; `partners_document_or_person_kind_check` requires one of the two (migration `20261112100000_make_partner_document_optional`) |
| `party.write_idempotency` | the `Idempotency-Key` of each partner register that sent one (see Retries of a register) |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.partner_phones` | the phones of each partner, 0 to 5 (`position` 1 to 5, the main is written at 1), at most one row with `is_main` (partial unique index), the number unique per partner; `company_id` is in the composite foreign key to `party.partners (company_id, id)`; `label` is its only nullable column. Release R1 of #65 also writes the main phone in `party.partners.phone` (dual write; an empty string when the partner has no phone, as the legacy column is `NOT NULL`: no migration) and reads the main from that column, so old pods keep working during the deploy; the column is dropped only in R3, with the user's approval |
| `party.partner_documents` | the partner's fiscal documents (#139, ADR 0044 D4), 0..N per partner, none principal; `unit_name`, `state_registration` (digits 1 to 14 or `ISENTO`, as `StateRegistration`, `partner_documents_ie_check`) and `removed_at` nullable; one active CNPJ per company (`partner_documents_cnpj_key`), a CPF active once per numeric IE and at most once without IE or `ISENTO` (`partner_documents_cpf_ie_key`), plus the plain index `partner_documents_cpf_idx` for the rule "a CPF on one partner only"; composite foreign key to `party.partners (company_id, id)`. Migration `20261215100000_add_partner_documents` filled one document per partner with a document (removed partners included, with `removed_at` = the partner's `deleted_at`), copied from `partners.document`, `state_registration` and `partner_addresses`, and filled a `NULL` `person_kind` from the document length. Migration `20261216100000_resync_partner_documents` (3-A2) re-syncs what partners written between the 3-A1 deploy and 3-A2 left behind (missing rows created, the single-document rows re-copied from the partner, removed partners' rows removed, roots recomputed), with the same two-way `DO` proof. Written by `PartnerDocumentRepository::write` and by the partner writes (see `PartnerDocument`) |
| `party.partner_document_addresses` | the address of a document, 1:1 (primary key `document_id`), foreign key `(document_id, company_id)` to `party.partner_documents` `ON DELETE CASCADE`; `complement` is its only nullable column |

### Deploy rules for the optional phone (AC-48 to AC-51)

- A phoneless partner is stored with `party.partners.phone = ''`. Any API built before this revision fails to read that row (`Phone::new('')`), and one such row breaks the partner list, search, get and update of its company.
- So the deploy must not overlap old and new API instances (no rolling deploy with both versions serving), and there is no rollback below this revision once any phoneless partner exists.
- The R2/R3 migration checks and the post-deploy proofs of #65 must skip `phone = ''` (it means "no phone", and such a partner has no `party.partner_phones` rows).

### Deploy rules for the optional document (#79, ADR 0026 D6)

- The migration alone is compatible with the previous binary, but once a partner without a document exists, an older API fails to read it: no overlap of old and new API instances, and no rollback below this revision after the first `NULL` document.
- The down migration refuses while any partner, removed ones included, has no document.

### Deploy rules for partner documents (3-A2, ADR 0044)

- **No overlap of old and new API instances:** an instance from before 3-A2 writes `partners.document` without its document row. Turn off EasyPanel's zero-downtime (rolling) deploy for this release, so the old instance stops before the new one serves.
- **Rollback:** going back to 3-A1 lets partner writes drift from their documents again; going forward again needs a **new** re-sync migration (`20261216100000` has run and won't run again).
- **A future re-sync** must drop the `d.version = 0` filter of `20261216100000`: after 3-A2, rows written by the document routes have other versions and may hold a unit name.
