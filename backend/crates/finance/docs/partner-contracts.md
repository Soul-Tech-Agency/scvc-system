# Partner contracts (contratos de sócio)

A sócio's sale of his own grain, kept in the company's warehouse, to a buyer, in his own name (Marco → Trading Y). ADR 0019 (`docs/adr/0019-partner-contracts.md` at the repository root) holds the decisions; this file holds the rules as built. Slice S1a is built: the aggregate, numbering, permissions, routes, eligible sellers, audit, export, and purge. The link on the withdrawal, the reversal unlink, the linkable read, and the harvest position section are slice S1b; the attachments are slice S1c (see Pending).

A partner contract is **not** a company contract: it lives in its own table, so no company read (contracts, totals, coverage, the harvest position's company figures, receiving capacity, the harvest closing, the export's `contratos.csv`, the assistant) ever sums it. It creates no title, settlement, commission, or transaction.

## Entity

### PartnerContract

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | |
| company_id | `Uuid` | |
| number | `ContractNumber` | always set; its own sequence (see Number) |
| seller_id | `Uuid` | a current sócio of the finance settings whose partner exists, at register; never changes |
| buyer_id | `Uuid` | a partner of the company, `≠ seller_id` (`invalid` on `buyer_id`, "O comprador não pode ser o próprio vendedor.") |
| product_id | `Uuid` | a `Grain` product (`product_not_grain`) |
| harvest_id | `Uuid` | a harvest of the product's crop (`harvest_crop_mismatch`) |
| quantity | `i64` | grams, `> 0` |
| price_per_sack | `i64` | cents, `≥ 0`, fixed; capped at R$ 100 bilhões |
| delivery_from, delivery_until | `NaiveDate` | `delivery_until ≥ delivery_from` |
| notes | `Option<String>` | the contract notes' rule (trimmed, up to 200 characters, no control character) |
| closed | `Option<Stamp>` | `at` and `by`; open while `None` |
| removed | `Option<Stamp>` | soft removal |
| version | `i64` | optimistic concurrency; every write route takes it |
| created | `Stamp` | `at` and `by` (the member) |

A closed contract refuses changes to the buyer, quantity, price, period, and notes (`partner_contract_closed`, "O contrato está encerrado."); its number still changes.

### Number

The company contracts' rules (`docs/contracts.md`, Contract number), with a sequence of its own per company and year of registration: a company's sale `001/2026` and partner contract `001/2026` are two documents, and the screens always show the label "Contrato de sócio" (`label` in every answer). A `register` without `number` takes a transaction-level advisory lock on `finance.contract_number:<company_id>:partner_contract:<year>`, checks the suggestion again inside the transaction, and retries up to 5 times before the generic 409 `conflict`. A typed number in use by a contract not removed, compared trimmed and without case, answers 409 `partner_contract_number_in_use`; removed contracts count for the suggestion, so it never gives their numbers again, but a typed number may repeat one.

## Figures

- `delivered`: the sum of the `quantity` of the withdrawals linked to the contract (`finance.withdrawals.partner_contract_id`). Every linked withdrawal is a load that left (a reversal unlinks it, slice S1b), so no status filter applies.
- `to_deliver`: `max(quantity − delivered, 0)`; `over_delivered`: `max(delivered − quantity, 0)`.
- `loads` (get and the write answers, not the list): each linked withdrawal, by date, with `withdrawn_on`, `ticket_id` and `ticket_scale_code` (`TicketDirectory`), `quantity`, `harvest_id`, `harvest_name`, `harvest_differs` (its harvest is not the contract's, or it has none), and `fee_status` (the withdrawal's `status`).
- `seller_is_shareholder`: whether the seller is still a sócio of the settings.

## Usecases

Every write is audited. Every usecase refuses an assistant connection (403), whatever the member's permissions; the routes are also `closed` to the assistant.

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner_contract:create` | the permission first, then the body's shape, then the seller (`partner_contract_seller_not_shareholder`, "Só um sócio cadastrado nas configurações pode ser o vendedor.", by the same rule as eligible sellers, checked again inside the transaction with the sócio's row `FOR SHARE`), then the buyer (404), product, and harvest; with an `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes), the same request again answers the contract it saved, with no other number: as it is now for a caller with `partner_contract:read`, and as registered without it, or `idempotency_key_reused` when it changed since; one removed since answers `idempotency_record_removed` |
| update | owner or `partner_contract:update` | `version`; while open: buyer, quantity (may go below delivered), price, period, notes; the number at any time, never `null`; the seller never changes, and his leaving the sócios does not block it; an update that changes nothing writes nothing |
| close / reopen | owner or `partner_contract:update` | `version`; idempotent |
| remove | owner or `partner_contract:update` | `version`; only without a linked withdrawal, else 422 `partner_contract_has_loads` ("Este contrato tem cargas ligadas. Encerre o contrato em vez de remover."); the contract's row is locked by its version bump, then its links are counted, so a link that committed first is seen |
| get / list | owner or `partner_contract:read` | `contract:read` does not grant it; filters `status` (`open`, `closed`), `seller_id`, `buyer_id`, `product_id`, `harvest_id`, `number` (the whole number, trimmed, without case); latest first |
| next number | owner or `partner_contract:create` | the suggestion; read-only |
| sellers | owner or `partner_contract:read` | every seller of a contract not removed, former sócios included: `partner_id`, `name` (`null` when purged), `is_shareholder`; by name |
| eligible sellers | owner or `partner_contract:create` | the current sócios whose partner still exists: `partner_id` and `name` only, by name |
| seller balance | owner, `partner_contract:create`, or `partner_contract:update` | advisory, never enforced: `balance` (`StockDirectory.quantity` of the seller, product, and harvest; may be negative), `open_to_deliver` (the `to_deliver` of his other open contracts of that product and harvest, without `exclude_id`), `available` (`balance − open_to_deliver`). `data` is `null` without `stock_balance:read` (the owner always has it), decided before any lookup; with it, an id of another company answers 404 |

`partner_contract:update` reads what it writes: the write answers carry the whole contract, as `contract:update` does.

## Routes

`POST /partner-contracts` (201), `GET /partner-contracts`, `GET /partner-contracts/next-number`, `GET /partner-contracts/sellers`, `GET /partner-contracts/eligible-sellers`, `GET /partner-contracts/seller-balance?seller_id=&product_id=&harvest_id=[&exclude_id=]`, `GET` and `PATCH /partner-contracts/{id}`, `POST /partner-contracts/{id}/close` and `/reopen` (body `{ version }`), and `DELETE /partner-contracts/{id}?version=` (204).

## Errors

| Code | Status | Message |
|---|---|---|
| `partner_contract_seller_not_shareholder` | 422 | Só um sócio cadastrado nas configurações pode ser o vendedor. |
| `partner_contract_number_in_use` | 409 | Já existe um contrato de sócio com o número {número}. |
| `partner_contract_has_loads` | 422 | Este contrato tem cargas ligadas. Encerre o contrato em vez de remover. |
| `partner_contract_closed` | 422 | O contrato está encerrado. |

## Audit

- `finance.partner_contract.create`, `.update`, `.close`, `.reopen`, `.remove`, entity `partner_contract`: the contract's fields (`before` and `after` but on create).
- **Subjects:** the seller and the buyer; on a buyer change, the old and the new one.
- **Personal fields:** `/notes`, `/price_per_sack`, `/quantity`. **`read_permission`:** `partner_contract:read`. The audit hides these values from an assistant connection whatever the member's permissions (`crates/audit`, Protected values).

## Export and purge

- `contratos_de_socios.csv`: id, number, seller, buyer, product, and harvest ids, quantity in kg, price per saca, the period, notes, closed at/by, removed at/by, created at/by. `retiradas.csv` carries each withdrawal's `partner_contract_id`, linked at, and linked by. Delivered is not exported.
- The company purge deletes `finance.partner_contract_attachments` before `finance.withdrawals`, and `finance.partner_contracts` right after them (the withdrawals' foreign key is `NO ACTION`); both tables are in `CompanyFinanceCounts`.
- `PartnerPurged` is not consumed: the contract keeps `seller_id` and `buyer_id`, and the name shows `null`.

## Tables

| Table | Description |
|---|---|
| `finance.partner_contracts` | the contracts; `version`; unique `(company_id, lower(number))` among those not removed; `UNIQUE (id, company_id)` for the composite foreign keys; `CHECK`s for quantity, price, period, seller ≠ buyer, and `closed_*` and `removed_*` set together; indexes for the harvest position, the open contracts of a seller and product, and the list |
| `finance.withdrawals` (columns) | `partner_contract_id`, `partner_contract_linked_at`, `partner_contract_linked_by`, set together (`CHECK`); `(partner_contract_id, company_id)` → `finance.partner_contracts (id, company_id)`; partial index on `partner_contract_id`; `UNIQUE (id, company_id)` |
| `finance.partner_contract_attachments` | the `contract_attachments` shape plus `withdrawal_id`, with composite foreign keys to the contract and the withdrawal; empty until slice S1c |

Migration `20261108100000_add_partner_contracts` runs in one transaction; its down migration refuses while any partner contract, attachment, or link exists.

## Pending (do not implement until its slice)

- Slice S1b: `PUT` and `DELETE /withdrawals/{id}/partner-contract`, the reversal unlink in `ApplyMovementUseCase`, `StockDirectory::is_reversed`, `GET /partner-contracts/linkable`, the withdrawal's `partner_contract` and `partner_contract_linkable`, `GET /withdrawals?partner_contract_id=`, and the harvest position's `partner_contracts`.
- Slice S1c: the attachment pipeline shared with contract attachments, the attachment routes, `attachments` on the contract, its export (`anexos_dos_contratos_de_socios.csv` and the files), the removal of a contract's attachments on `remove`, and `finance.partner_contract_attachment.*` audit.

## Attachments (the sócio's note, slice S1c)

A partner contract takes up to 10 files not removed (a PDF up to 20 MB, a photo up to 10 MB), on a closed contract too. They live in `finance.partner_contract_attachments`: the contract attachments' file rules (`ContractAttachment`: kind from the bytes, SHA-256, keys `finance/<company_id>/<attachment_id>[.preview]`, the same bytes twice answer 200) plus `withdrawal_id`, the load the file covers.

- **Code.** `PartnerContractAttachment` wraps a `ContractAttachment` and adds the load. The storage pipeline (`sniff`, `store_upload`, `Meter`, `Unsaved` with a `SavedProbe`) is shared with `contract_attachment`, which is unchanged; the partner use cases (`partner_contract/attachment/`) only authorize, build the entity, call their own repository and audit. The multipart streaming, limits, `ETag`/304 and headers of the HTTP layer are the contract attachments' (`infra/http/contract_attachment.rs`); `app` times the route out like a contract's (`is_media_upload`).
- **Routes** (`/partner-contracts/{id}/attachments…`): `POST` (multipart `file`, or `upload_id` and `file_name`, `docs/staged-uploads.md`), `GET …/{attachment_id}` and `…/preview`, `PATCH …/{attachment_id}` with `{ withdrawal_id: uuid | null }` (required field), `DELETE …/{attachment_id}` (204). Writes: the owner or `partner_contract:update`, a user (no key), never an assistant connection. Views: the owner or `partner_contract:read`. All `closed` for the assistant.
- **The load** must be linked to this contract (422 `invalid` on `withdrawal_id`, "Esta carga não está ligada a este contrato."; 404 when it is not a withdrawal of the company). An unlink keeps it, as history; the answers carry `withdrawal_ticket_scale_code` and `withdrawal_linked` (read-time, ADR 0019 D1-2).
- **File name:** `contrato-socio-<número>-<n>.<ext>`, worked out on every answer.
- **Contract `remove`** marks its attachments removed in the same transaction and then deletes their objects (`RemovePartnerContractUseCase::with_files`); the company purge clears the rest.
- **Audit:** `finance.partner_contract_attachment.create`, `.remove` and `.update` (the load changed), with `read_permission = partner_contract:read` and the contract's seller and buyer as subjects. Never the content, the key or a file name the user's file had.
- **Answers:** the attachment writes answer the attachment (`{ data }`), like contract attachments; `GET /partner-contracts/{id}` and the other full answers carry `attachments`. (ADR 0019 D2-9 spoke of returning the full contract; the frontend was built on the attachment shape.)
- **Export** (`export_company`, Decision 9): `financeiro/anexos_dos_contratos_de_socios.csv` lists every attachment of the company's partner contracts, removed ones included (id, contract id, "Sócio", number, load id, path in the .zip, kind, type, size, SHA-256, who sent it and when, who removed it and when), and the files of those not removed, of a contract not removed, are stored entries at `financeiro/contratos-de-socios/<file_name>` (`-<the contract's full id>` is added to both if two names collide, case aside; a prefix of a UUIDv7 would repeat for contracts made in the same minute). They share the pages of the contracts' signed copies, sorted by path. **Purge:** `CompanyFinanceCounts.partner_contract_attachments` counts them and the purge deletes the rows before the withdrawals (the folder `finance/<company_id>/` goes first).
