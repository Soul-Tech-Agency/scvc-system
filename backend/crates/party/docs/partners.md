# party: partners

## Entities

### Partner

A person or company the company does business with. Belongs to a company.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| normalized_name | `String` | derived from `name`, used only for searching: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed |
| phone | `Phone` | required |
| document | `Document` | required; CPF or CNPJ; unique within the company |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| state_registration | `Option<String>` | the inscrição estadual: 1 to 14 digits, or `ISENTO`; typed with or without dots, dashes, slashes, and spaces, which are dropped, and `isento` in any case; a blank value means none; needed on the notes the company issues to the partner, when he has one |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to the partner |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Personal data:** every partner audit record (`party.partner.register`, `.update`, `.remove`, and `.purge`) marks as `personal_fields` `/name`, `/phone`, `/document`, `/state_registration`, `/address/street`, `/address/number`, `/address/complement`, `/address/district`, and `/address/zip`, for every partner, a natural person or a legal entity, so `PartnerPurged` anonymizes them. The address's `city`, `city_code`, and `state` are not marked: they don't identify a person on their own.

### Value objects

- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, `driver`, `broker` (corretor), `employee` (funcionário: his employment data lives in `staff`, his pay in `finance`), or `supplier` (fornecedor: a store or company the company buys from). Companies cannot create their own types. A partner can have several types.

## Usecases

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | document unique within the company; at least one type, no duplicates; the state registration and the address are optional |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation); a blank or punctuation-only `search` returns every partner |
| update | owner or `partner:update` | same rules as `register` |
| remove | owner or `partner:delete` | |
| purge | owner only | also works on a removed partner; deletes his payment accounts (`docs/payment-accounts.md`) in the same transaction; publishes `PartnerPurged` |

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
