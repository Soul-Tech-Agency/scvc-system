# party: partners

## Several fiscal documents per partner (#139)

**Decided by the user, 2026-12-14 (evening) and 2026-12-15 (U-7, U-11 to U-13); not built.** Spec `docs/product/features/contract-reconciliation.md` (Part 3), design: ADR 0040 revised (Software Architect). Replaces the rule of 2026-11-03 ("each CNPJ of a company is its own partner") and the default establishment of #124 (2026-12-02). Until built, a partner has the one document of the fields below.

- **Documents:** a partner has **0 to N fiscal documents** ("Documentos fiscais"): a CPF or a CNPJ, an IE (or `ISENTO`), an address, its fiscal data (UF, contribuinte), and a unit name. **None is principal, primary or default**, none is first; the screens list them all equal (by unit name, then document), with no "Principal" badge or action. A partner with none stays incomplete (see Incomplete partner). Documents are created and edited only in the partner's "Documentos fiscais" section and its routes; other screens only pick one or send the user there ("Adicionar como documento") (U-11).
- **Same root:** a CNPJ document has the partner's CNPJ root (first 8 digits); another root is another partner. A CPF partner's documents share its CPF and differ by IE (a producer's farms). A full CNPJ belongs to at most one partner of the company.
- **Release:** every existing partner with a CPF/CNPJ gets one document from its current fields; no value changes anywhere. The partner's single fields and their unique key stay for old readers until a later release; dropping or changing them needs the user's explicit approval.
- **Choosing a document:** an NF-e requires one, chosen by the user (a partner with one document shows it filled; with several, nothing is filled; see `fiscal`'s `docs/issuing.md`). A settlement and a fixation may name one ("Não informado" otherwise, never filled by the system). A scale participant alias maps to a partner and optionally to one document, which is only a suggestion.
- **Out of the rule:** a partner's primary payment account (`docs/payment-accounts.md`) and principal phone keep their mark.
- **Merging duplicates:** owner only, on the screen, per group, with a preview of everything that moves and the totals before and after; the assistant may only preview it. Each merged partner's document becomes a document of the survivor; its NF-e keep the CNPJ they carry; its old settlements and fixations get a document only when certain (the merged partner had one), else "Não informado". Merged partners are removed (soft) with "Unificado em {parceiro} em {data}". Nothing is deleted, so the owner can undo a merge from its audit record: what existed at the merge goes back, what was recorded on the survivor afterwards is listed for the owner to assign, with no limit on the records listed (U-12). A merged partner can be purged only after the owner chooses "Tornar unificação definitiva" for its merge, which ends the undo (U-13). A merge in production runs only after the user's "pode aplicar" on that group's preview.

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
| missing_fields / incomplete | derived | `missing_fields()` lists `document` when there is no document and `phone` when there is no phone, in that order; `incomplete()` is true when the list is not empty; nothing is stored (AC-6) |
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

## Usecases

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | the document is optional (a blank one is none), and `person_kind` is required without it; a present document is unique within the company; at least one type, no duplicates; the state registration and the address are optional; phones come in `phones` (the list) or in `phone` (one phone, the main, for old clients); with both, `phone` must be the list's main ("O telefone deve ser o principal da lista." on `phone`); with neither (or an empty `phones`), the partner is saved with no phone. A partner without a document or without a phone is saved and answered as incomplete (`incomplete`, `missing_fields`). The rule "the document stays required" of AC-48 is superseded by #79 |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation), or, when the term is only digits and phone punctuation (`+ ( ) - .` and spaces) with at least 4 digits, one of whose phones starts with those digits, with or without the country code 55 (AC-22a); a blank or punctuation-only `search` returns every partner; `incomplete=true` keeps only the incomplete partners (no document or no phone, the phone read from `party.partners.phone = ''` as `Partner::phone()` reads it in #65 R1), `incomplete=false` only the complete ones, combined with `type` and `search`; any other value is 400 `bad_request`; a partner without a document is never found by a document `search` |
| update | owner or `partner:update` | same rules as `register`; an absent `document` keeps it, `null` or blank clears it (the partner keeps its kind and becomes incomplete again, QA-2), a text sets it; `person_kind` is checked against the resulting document; a blank `phone` without `phones` removes the only phone, and is refused on `phone` ("Informe o telefone principal ou remova os outros telefones.") while other phones remain; `phones` replaces the whole list (an empty list removes every phone), and an item without the `label` key keeps the label already stored for the same number (after normalizing) of that partner, while `"label": null` or a blank label clears it, a text sets it, and a new or changed number has no label (AC-22d); `phone` alone replaces only the main number (or becomes the only phone when there was none) and keeps the other phones (refused with "Este telefone já está na lista." on `phone` when it is one of the others) |
| remove | owner or `partner:delete` | |
| purge | owner only | also works on a removed partner; deletes his payment accounts (`docs/payment-accounts.md`) and his phones in the same transaction; publishes `PartnerPurged`. **Blocked while (user, 2026-11-27, not built, backlog #95):** the partner has a grain balance other than zero (positive or negative, any product and harvest, in `inventory`), an open title (a receivable or payable not fully settled, in `finance`), or an open contract (a contract not closed and not removed: purchase, sale, sócio, or service contract, in `finance`); answered 422 `partner_has_open_items` |

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `partner_document_in_use` | 409 | Já existe um parceiro com este CPF ou CNPJ nesta companhia. | partner `register` or `update` with the document of another partner of the company, not removed |
| `partner_has_open_items` | 422 | Não é possível excluir este parceiro de vez: ele ainda tem {saldo de grãos / conta em aberto / contrato em aberto}. Resolva antes de excluir. (approved by the user 2026-11-27, Phase 0 review, V-PURGE) | partner `purge` while one of the blocks of the purge holds (#95, not built); the list names every block that holds |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration`, `deleted_at`, `document`, and `person_kind` are the only nullable columns. `document` is `NULL` when the partner has none, never `''` (`partners_document_not_blank_check`); `person_kind` (`partners_person_kind_check`: `individual` or `company`) holds the effective kind, written on every register and save; rows written before #79 keep `NULL` and read the kind from their document; `partners_document_or_person_kind_check` requires one of the two (migration `20261112100000_make_partner_document_optional`) |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.partner_phones` | the phones of each partner, 0 to 5 (`position` 1 to 5, the main is written at 1), at most one row with `is_main` (partial unique index), the number unique per partner; `company_id` is in the composite foreign key to `party.partners (company_id, id)`; `label` is its only nullable column. Release R1 of #65 also writes the main phone in `party.partners.phone` (dual write; an empty string when the partner has no phone, as the legacy column is `NOT NULL`: no migration) and reads the main from that column, so old pods keep working during the deploy; the column is dropped only in R3, with the user's approval |

### Deploy rules for the optional phone (AC-48 to AC-51)

- A phoneless partner is stored with `party.partners.phone = ''`. Any API built before this revision fails to read that row (`Phone::new('')`), and one such row breaks the partner list, search, get and update of its company.
- So the deploy must not overlap old and new API instances (no rolling deploy with both versions serving), and there is no rollback below this revision once any phoneless partner exists.
- The R2/R3 migration checks and the post-deploy proofs of #65 must skip `phone = ''` (it means "no phone", and such a partner has no `party.partner_phones` rows).

### Deploy rules for the optional document (#79, ADR 0026 D6)

- The migration alone is compatible with the previous binary, but once a partner without a document exists, an older API fails to read it: no overlap of old and new API instances, and no rollback below this revision after the first `NULL` document.
- The down migration refuses while any partner, removed ones included, has no document.
