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
| document | `Document` | required; CPF or CNPJ; unique within the company |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| state_registration | `Option<String>` | the inscrição estadual: 1 to 14 digits, or `ISENTO`; typed with or without dots, dashes, slashes, and spaces, which are dropped, and `isento` in any case; a blank value means none; needed on the notes the company issues to the partner, when he has one |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to the partner |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Personal data:** every partner audit record (`party.partner.register`, `.update`, `.remove`, and `.purge`) marks as `personal_fields` `/name`, `/phone`, `/phones` (the whole list, numbers and labels), `/document`, `/state_registration`, `/address/street`, `/address/number`, `/address/complement`, `/address/district`, and `/address/zip`, for every partner, a natural person or a legal entity, so `PartnerPurged` anonymizes them. The address's `city`, `city_code`, and `state` are not marked: they don't identify a person on their own.

### Value objects

- `PartnerPhones` / `PartnerPhone` / `PhoneLabel`: the partner's phones (see the `phones` field). Errors are `DomainError::Invalid` on `phones`: "Um parceiro pode ter até 5 telefones.", "Escolha qual telefone é o principal.", "Marque só um telefone como principal.", "Este telefone já está na lista.", "Telefone inválido.", "O rótulo do telefone deve ter no máximo 30 caracteres.", "O rótulo do telefone tem caracteres inválidos.".
- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, `driver`, `broker` (corretor), `employee` (funcionário: his employment data lives in `staff`, his pay in `finance`), or `supplier` (fornecedor: a store or company the company buys from). Companies cannot create their own types. A partner can have several types.

## Usecases

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | document unique within the company; at least one type, no duplicates; the state registration and the address are optional; phones come in `phones` (the list) or in `phone` (one phone, the main, for old clients); with both, `phone` must be the list's main ("O telefone deve ser o principal da lista." on `phone`); with neither (or an empty `phones`), the partner is saved with no phone; the document stays required |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation), or, when the term is only digits and phone punctuation (`+ ( ) - .` and spaces) with at least 4 digits, one of whose phones starts with those digits, with or without the country code 55 (AC-22a); a blank or punctuation-only `search` returns every partner |
| update | owner or `partner:update` | same rules as `register`; a blank `phone` without `phones` removes the only phone, and is refused on `phone` ("Informe o telefone principal ou remova os outros telefones.") while other phones remain; `phones` replaces the whole list (an empty list removes every phone), and an item without the `label` key keeps the label already stored for the same number (after normalizing) of that partner, while `"label": null` or a blank label clears it, a text sets it, and a new or changed number has no label (AC-22d); `phone` alone replaces only the main number (or becomes the only phone when there was none) and keeps the other phones (refused with "Este telefone já está na lista." on `phone` when it is one of the others) |
| remove | owner or `partner:delete` | |
| purge | owner only | also works on a removed partner; deletes his payment accounts (`docs/payment-accounts.md`) and his phones in the same transaction; publishes `PartnerPurged` |

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `partner_document_in_use` | 409 | Já existe um parceiro com este CPF ou CNPJ nesta companhia. | partner `register` or `update` with the document of another partner of the company, not removed |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration` and `deleted_at` are the only nullable columns |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.partner_phones` | the phones of each partner, 0 to 5 (`position` 1 to 5, the main is written at 1), at most one row with `is_main` (partial unique index), the number unique per partner; `company_id` is in the composite foreign key to `party.partners (company_id, id)`; `label` is its only nullable column. Release R1 of #65 also writes the main phone in `party.partners.phone` (dual write; an empty string when the partner has no phone, as the legacy column is `NOT NULL`: no migration) and reads the main from that column, so old pods keep working during the deploy; the column is dropped only in R3, with the user's approval |

### Deploy rules for the optional phone (AC-48 to AC-51)

- A phoneless partner is stored with `party.partners.phone = ''`. Any API built before this revision fails to read that row (`Phone::new('')`), and one such row breaks the partner list, search, get and update of its company.
- So the deploy must not overlap old and new API instances (no rolling deploy with both versions serving), and there is no rollback below this revision once any phoneless partner exists.
- The R2/R3 migration checks and the post-deploy proofs of #65 must skip `phone = ''` (it means "no phone", and such a partner has no `party.partner_phones` rows).
