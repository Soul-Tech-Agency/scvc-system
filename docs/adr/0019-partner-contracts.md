# ADR 0019: Partner (sócio) sale contracts (`finance::partner_contract`)

**Status:** **Accepted** (2026-11-07, user approval "ADR 0019 aprovada" at f5c98502; `docs/delivery/decisions.md`), not built. History: proposed 2026-11-07 by the Software Architect; Delta 1 (DBA, design, PO wording) and Delta 2 (QA Security, PO AC-36/AC-37) apply · **Spec:** `docs/product/features/shareholder-contracts.md` on `build/po-shareholder-contracts` @ 8330394e (AC-1 to AC-35, backlog #75) · **User decisions:** `docs/delivery/decisions.md`, 2026-11-06 (variant a) and 2026-11-07 (5a to 11a) · **User answer Q-A (2026-11-07):** (a), a load bigger than the sócio's balance posts negative with the "Saldo negativo" warning (ADR 0013); this ADR is built on it · **Related:** [ADR 0011](0011-contracts-totals.md) (contracts aggregate), [ADR 0013](0013-negative-producer-balance.md) (negative producer balance), ADR 0016 (document attachments, `build/be-attachments-s1`; Decision 14 and the kernel `MediaType::Xml`), ADR 0018 (invoice import; unchanged by this ADR) · **Topic docs (rules linked, not copied):** `backend/crates/finance/docs/contracts.md`, `contract-attachments.md`, `purchases-sales-withdrawals.md`, `harvest-position.md`, `receiving-capacity.md`, `board-price-and-settings.md`, `integration.md`

## Context

A sócio sells his own grain, kept in the company's warehouse, to a buyer. The contract is in his name: **Marco → Trading Y**. Today every `finance.contracts` row has the company on one side. Every read of contracts adds them up as the company's book:

- contract totals (#70, ADR 0011);
- coverage (#63);
- the harvest position's `to_deliver` and `uncovered`;
- receiving capacity;
- the harvest closing;
- the assistant (`finance_contract_*`).

What already works and must not change:

- A sócio's load is an outbound ticket from his balance. It becomes a `Withdrawal`, with the drying and cleaning fee as a receivable from him. Amended by ADR 0039 (#123): while Settings `shareholder_withdrawals_fee_free` is on, a withdrawal created for a sócio has no fee and no receivable (`fee_exemption` = `shareholder`).
- Under ADR 0013 D1 (integrated in `build/first-round` @ a22c9210, not yet deployed), that load may take his balance below zero with a warning.
- `inventory` and `weighing` know nothing about contracts.

Facts from the code that shape the design:

1. **A reversal does not mark the withdrawal as reversed.** `ApplyMovementUseCase` (step 5, `stock-and-pricing.md`) turns a reversed withdrawal into `Canceled` when its receivable has no settlement, and into `Reverted` otherwise. A member's "Cancelar" also gives `Canceled`.
   - So `status` cannot tell "the fee was waived, the grain left" from "the movement was undone".
   - AC-13 needs exactly that difference: the first counts as delivered, the second does not.
2. **A repost is a new movement and a new `Withdrawal` row.** The old row stays `Canceled`/`Reverted`.
3. **Contract attachments** are tied to `finance.contracts` by a foreign key, under `contract:*` permissions. ADR 0016 Decision 14 adds `original_name` to them. ADR 0016 S0 adds a byte-sniffed kernel `MediaType::Xml`, with no parser.
4. **The sócios** are `finance.settings_shareholders`, in the same crate. No port is needed to check "is a sócio".

## Decision drivers

- No company figure may ever include a partner contract (AC-20). A missing filter must not be able to leak one.
- `inventory` and `weighing` stay unchanged (spec, ADR 0013 Q-B).
- No company money for the sale (7a). The only title is the existing withdrawal fee.
- Visibility is separate in both directions (AC-27, AC-31). A clerk gets a narrow read for linking (AC-32).
- Reuse the numbering and attachment rules; do not fork them.

## Decision 1: its own aggregate, not a `ContractKind`

**Decision.** `PartnerContract` is a new aggregate in `finance`. It is stored in `finance.partner_contracts`. It is **not** a third `ContractKind`.

**Why.**
- Every existing contract read leaves partner contracts out because they are in another table. With a new `kind`, each of these reads would need a filter, and one forgotten filter puts a sócio's sale into the company's results:
  - `ContractRepository::aggregate` (ADR 0011);
  - the coverage and receiving-capacity queries;
  - the harvest closing;
  - the export's `contratos.csv`;
  - the assistant's `finance_contract_*`;
  - `contract:read` lists.
- The shape differs. A partner contract has a seller **and** a buyer, both partners, and no company side. Most `Contract` invariants do not apply to it:
  - pricing modes, fixations, payment modality and terms;
  - brokerage;
  - barter;
  - several buyers;
  - quality items;
  - contract links.
- Permissions are separate (`partner_contract:*`, AC-30, AC-31). A separate aggregate and its own routes make that structural.

**Rejected:** `ContractKind::PartnerSale` on `finance.contracts`. It needs a filter in every read listed above, plus a `CHECK` web that nulls most columns. It was rejected for the leak risk.

**Shared code, not shared tables.**
- The number value object and the suggestion algorithm (`contracts.md`, "Contract number") become a function in `finance::enterprise::value_objects::contract_number`, called by both aggregates with their own sequence source.
- The attachment pipeline is shared as described in Decision 6.

### The entity

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | `now_v7` |
| company_id | `Uuid` | |
| number | `ContractNumber` | always set (Decision 2) |
| seller_id | `Uuid` | a sócio in `settings_shareholders` **at register** (AC-2, AC-5); never changes |
| buyer_id | `Uuid` | a partner of the company (`PartnerDirectory.exists`), `≠ seller_id` (AC-2) |
| product_id | `Uuid` | a `Grain` product |
| harvest_id | `Uuid` | a harvest of the product's crop; the same checks as contract `register` |
| quantity | `i64` | grams, `> 0` |
| price_per_sack | `i64` | cents, `≥ 0`, fixed (AC-34: no "a fixar") |
| delivery_from, delivery_until | `NaiveDate` | `delivery_until ≥ delivery_from`; the same names as `Contract` |
| notes | `Option<String>` | the contract notes' rule; personal field in the audit |
| closed_at, closed_by | `Option<…>` | open while `None` |
| removed_at, removed_by | `Option<…>` | soft removal; the suggestion never gives its number again, but a typed number may repeat it (Delta 1, M2) |
| version | `i64` | optimistic concurrency, as `Contract` |
| created_at, created_by | | |

**Usecases** (each one is audited, AC-33):

| Usecase | Who | Rules |
|---|---|---|
| `register` | owner or `partner_contract:create` | AC-1 and AC-2. The seller is checked against `settings_shareholders` inside the transaction. Errors: `partner_contract_seller_not_shareholder`, `invalid` on `buyer_id` ("O comprador não pode ser o próprio vendedor.") |
| `update` | owner or `partner_contract:update` | While open: buyer, quantity, price, period, notes. Number: at any time, as contracts. The seller is never changed (`invalid` on `seller_id`). The quantity may go below delivered, which AC-13 allows as over-delivery. The seller no longer being a sócio does not block an update (AC-5) |
| `close` / `reopen` | owner or `partner_contract:update` | A closed contract takes no new link, but keeps its links and attachments (AC-4) |
| `remove` | owner or `partner_contract:update` | Only with **no linked withdrawal**, else 422 `partner_contract_has_loads` ("Este contrato tem cargas ligadas. Encerre o contrato em vez de remover."). It removes its attachments as contract `remove` does (AC-7) |
| `get` / `list` | owner or `partner_contract:read` | Filters: `status`, `seller_id`, `buyer_id`, `product_id`, `harvest_id`, `number`. `contract:read` does not grant it (AC-31) |
| `next_number` | owner or `partner_contract:create` | `GET /partner-contracts/next-number` |
| `seller_balance` | owner, `partner_contract:create` or `partner_contract:update` | AC-6, advisory. See Decision 5 |

**No money (7a, AC-9).** No usecase of this aggregate creates or touches any of these:
- titles;
- settlements;
- commissions;
- transactions.

A test pins it: `partner_contract_writes_never_create_a_title`. It runs every write and the link, then asserts that `finance.titles`, `settlements`, `commissions` and `transactions` are unchanged.

## Decision 2: numbering, its own sequence

- **Sequence.** The sequence is per company and year of registration (Brasília), in the same `NNN/AAAA` format and with the same suggestion and typed-number rules as company contracts (`contracts.md`, "Contract number"). It is independent of purchase and sale contracts (AC-3).
- **Lock.** `register` without a number takes a transaction-level advisory lock on `(company_id, 'partner_contract', year)`. This namespace is distinct from contracts' `(company, kind, year)` key. It retries 5 times, then answers 409 `conflict`, as contracts do.
- **Uniqueness.** `UNIQUE (company_id, lower(number)) WHERE removed_at IS NULL`. A repeated number answers 409 `partner_contract_number_in_use`, "Já existe um contrato de sócio com o número {número}.". Removed contracts count for the suggestion, so it never repeats their numbers. A **typed** number may repeat a removed contract's number, as for company contracts (Delta 1, M2).
- **The label.** Every response carries `label: "Contrato de sócio"`. Screens never show the number without it (AC-3). Download names start with `contrato-socio-` (Decision 6).

## Decision 3: the withdrawal ↔ partner contract link

**Storage.** A nullable column on `finance.withdrawals`:

- `partner_contract_id UUID NULL`, a composite foreign key `(partner_contract_id, company_id)` → `finance.partner_contracts(id, company_id)`, `ON DELETE NO ACTION` (Delta 1);
- `partner_contract_linked_at TIMESTAMPTZ NULL` and `partner_contract_linked_by UUID NULL`, set together with the id (a `CHECK`);
- a partial index `(partner_contract_id) WHERE partner_contract_id IS NOT NULL`.

The spec's rule is one contract per withdrawal. A column states that rule directly. A link table would need a unique index to say the same thing and would add a join to every withdrawal read.

**Rejected:**
- a link table (`withdrawal_partner_contracts`): it adds nothing for 1:N;
- a column on `inventory` movements or `weighing` tickets: both modules stay unchanged.

**Routes** (`finance`):

- `PUT /withdrawals/{id}/partner-contract` takes `{ "partner_contract_id": "…" }` and answers 200 with the withdrawal. It sets or replaces the link.
- `PUT` takes the withdrawal's `version`; a stale one answers 409 `conflict`.
- `DELETE /withdrawals/{id}/partner-contract?version=` answers 200 with the withdrawal. It clears the link. It is idempotent: clearing an empty link is 200 and audits nothing.
- **Unlinking needs an open contract** (PO, @ f9bd475e): a member's unlink from a closed contract answers 422 `partner_contract_closed`. The member reopens, unlinks and closes again. The reversal unlink (below) is `System` and works on a closed contract too.
- **Who:** the owner, `partner_contract:update`, **or** `withdrawal:update` (AC-10, AC-32).
- These are separate routes and not a field of `PATCH /withdrawals/{id}`. A member with `partner_contract:update` alone can link, but must not be able to change the fee.

**Checks at link**, in one transaction, under the single lock order of Delta 1 (M1): the withdrawal `FOR UPDATE` first, then the contract(s) by **version bump** in ascending id; the checks read the contract **after** its lock:

| Check | Error (422) |
|---|---|
| the contract exists in the company and is not removed | 404 `not_found` |
| `withdrawal.producer_id = contract.seller_id` | `partner_contract_seller_mismatch`, "Esta carga não é do vendedor deste contrato." |
| `withdrawal.product_id = contract.product_id` | `partner_contract_product_mismatch`, "Produto diferente do contrato." |
| the contract is open | `partner_contract_closed`, "O contrato está encerrado." |
| the withdrawal's movement is not reversed (see below) | `withdrawal_reversed`, "Esta carga foi estornada e não pode ser ligada." |

- **Harvest (AC-11).** The withdrawal's `harvest_id` may differ from the contract's, or be `None`. The link is allowed. The answer and the contract's loads carry `harvest_differs: true` and the withdrawal's harvest name. The screen shows "Carga lançada na safra {safra}.". Delivered quantities count under the contract.
- **Fee (AC-8).** Linking does not touch the charge, the receivable or `status`. A withdrawal whose fee was canceled (`Canceled` by a member) **can** be linked and counts as delivered.

**A reversal unlinks.** This answers AC-13 without needing to tell the two `Canceled` cases apart by status.

- In `ApplyMovementUseCase`, the `Reversal` of a withdrawal's movement (step 5) also clears `partner_contract_id` in the same transaction.
  - It is audited as `finance.withdrawal.partner_contract_link` with actor `System`, `reason: "reversal"`, and the contract in `before`.
  - The contract's version is bumped, as for any link change.
- A repost creates a new withdrawal with no link, and nothing re-links it on its own (AC-13).
- **Consequence:** every linked withdrawal is a load that physically left. Delivered is simply the sum of the linked withdrawals' `quantity`. No status filter is needed, so no rule about `Canceled` versus `Reverted` can be forgotten.
- **Re-linking a reversed withdrawal** must be refused. Old reversals also exist: they were `Canceled` before this ADR and their status says nothing. So the link usecase asks `inventory`.
  - `finance`'s existing `StockDirectory` port gains `is_reversed(company_id, movement_id) -> bool`, over `inventory`'s movements (does a `Reversal` of this movement exist).
  - This is a **read-only** addition to the port's adapter in `app`. `inventory`'s behaviour does not change.
  - A race is safe in both orders. If the reversal is applied first, the port answers true and the link is refused. If the link is made first, the reversal event unlinks.
  - Rejected: a new `reversed_at` column on `finance.withdrawals`. Old rows would need a cross-schema backfill.

**The answer.** A withdrawal (get, list, and the link routes) carries `partner_contract: { id, number, label } | null`.

- It is filled only for the owner, `partner_contract:read`, `partner_contract:update`, or `withdrawal:update` (AC-25; `partner_contract:update` added by Delta 1). The PO fixed where it shows (@ f9bd475e): the withdrawal page, the withdrawals list and the ticket page. The ticket page reads it through `GET /withdrawals?ticket_id=`.
- For anyone else it is `null`. They cannot tell "not linked" from "not allowed", and they see the withdrawal as today.
- `withdrawal:update` is added to AC-25's list. That member already sees the same number in the linking read (AC-32), so this discloses nothing new. **PO to confirm the wording of AC-25.**
- **`partner_contract_linkable: bool | null`** is also on the withdrawal, for the screens' action (design). It is true when the withdrawal's producer is the seller of at least one open, not removed partner contract of the same product, and the withdrawal is not `Reverted`. It comes from one grouped query over `finance` tables for the whole page; the list does **not** call `is_reversed`. So a `Canceled` withdrawal whose movement was reversed before this ADR may show the action, and the dialog then answers `reversed: true`. It is `null` for a caller without a link permission.
- `GET /withdrawals` takes `partner_contract_id`, for owner or `partner_contract:read` only. For anyone else the filter answers 403.
- **The assistant never carries it** (AC-34). The exclusion is in the API, for assistant connections (Delta 2, D2-1); the MCP is a pass-through with no serializers of its own.

## Decision 4: the limited read for linking (AC-32)

`GET /partner-contracts/linkable?withdrawal_id=` (or `?ticket_id=`, which resolves the ticket's withdrawal) serves the link dialog on the withdrawal screen and the ticket screen.

- **Who:** the owner, `partner_contract:update` or `withdrawal:update`. The route does not need `withdrawal:read` or `partner_contract:read`, so a scale clerk with only `withdrawal:update` can use it.
- **Answer.**
  - `withdrawal`: `id`, `ticket_id`, `ticket_scale_code` (`TicketDirectory`), `withdrawn_on`, `quantity`, `harvest_id`, `harvest_name`, and the current `partner_contract` (`{ id, number, label } | null`).
  - `contracts`: the **open, not removed** contracts whose `seller_id` is the withdrawal's producer and whose `product_id` is its product, each with `id`, `number`, `label`, `seller_name`, `buyer_name`, `product_name`, `harvest_name`, `to_deliver`.
- **Never in this answer:** `price_per_sack`, `notes`, `attachments`, `quantity`, `delivered`.
  - A test pins the exact key set.
  - Another test checks that a member with only `withdrawal:update` gets 403 on `GET /partner-contracts/{id}`.
- A withdrawal reversed per Decision 3 answers `contracts: []` with `reversed: true`.
- **Names.** The seller and buyer names come from `PartnerDirectory.names`. The settings' rule that hides sócio names (`board-price-and-settings.md`, L-2) protects the **list of sócios**. Here only the name of the load's own producer appears, and the clerk already sees it on the ticket. This is accepted; noted for QA [Security].

## Decision 5: delivered, the advisory balance, and the harvest position section

**Delivered (AC-13).** `delivered = Σ quantity of withdrawals WHERE partner_contract_id = id`. Every linked withdrawal is live (Decision 3).

| Figure | Formula |
|---|---|
| `to_deliver` | `max(quantity − delivered, 0)` |
| `over_delivered` | `max(delivered − quantity, 0)`; the screen shows "Entregue acima do contrato: {n} sc." |

`loads` lists each link with `withdrawal_id`, `withdrawn_on`, `ticket_id`, `ticket_scale_code`, `quantity`, `harvest_id`, `harvest_name`, `harvest_differs` and `fee_status` (the withdrawal's `status`, for information).

These figures come from one grouped query: `PartnerContractRepository::delivered(company_id, ids)`.

**The advisory balance (AC-6).** `GET /partner-contracts/seller-balance?seller_id=&product_id=&harvest_id=[&exclude_id=]` answers `{ data: { balance, open_to_deliver, available } | null }`:

- `balance`: `StockDirectory.quantity` with `owner = seller`, product and harvest. It may be negative (ADR 0013).
- `open_to_deliver`: the `to_deliver` of the seller's other **open** partner contracts of that product and harvest, leaving out `exclude_id` when editing.
- `available`: `balance − open_to_deliver`.

The screen compares `available` with the typed quantity and shows the AC-6 text. **Nothing is refused**, and register and update never call this read.

- **Who calls it:** the owner, `partner_contract:create` or `partner_contract:update`.
- **Who sees the figures (design Q2, PO @ f9bd475e): confirmed, the PO's rule.** `data` is filled only for the owner or a member who **also** has `stock_balance:read`. For anyone else it is `null`, and the form hides the block. This is the harvest position's `owners` pattern. `partner_contract:create` alone reveals no balance. The whole block is `null`, not only `balance`, because `available` and `open_to_deliver` would give the balance away by subtraction.
  - Superseded: this ADR's first draft, which showed it to every `partner_contract:create` holder.

**The harvest position (AC-20 to AC-29).** `GET /finance/reports/harvest-position` gains one field, `partner_contracts`.

- **Visibility.** The field is `null` unless the caller is the owner or has `partner_contract:read`, in addition to the route's `finance_report:read` (AC-27).
  - When it is `null`, the frontend renders no title and no count.
  - Exports built from this answer inherit the same visibility (AC-29).
- **Shape** (the design's, adopted): `partner_contracts: [ { product_id, product_name, contracts: [ { id, number, label, status, seller_id, seller_name, buyer_id, buyer_name, quantity, delivered, to_deliver, price_per_sack } ], totals: { quantity, delivered, to_deliver } } ] | null`.
  - It holds every partner contract **of the harvest**, not removed, open or closed. Products are ordered by name, contracts by number.
  - `totals.to_deliver` sums **open** contracts only, as the company's figure does. `totals.quantity` and `totals.delivered` sum all of them.
  - An empty array means the caller may see the section and there are no partner contracts in the harvest.
  - No result, no R$ total, no money at all apart from each row's price (AC-26).
- **Isolation.** The company figures come from the existing queries, which never read `finance.partner_contracts`. A test pins it: `partner_contracts_change_no_company_figure`. It runs the position with and without partner contracts and their linked loads. Every company figure is equal, except the stock-driven `owners`, which change because of the withdrawals themselves, as today (AC-21).
- **Not changed:** the harvest closing (it neither stores nor shows the section), receiving capacity (AC-22), contract totals and coverage (AC-20), "Saldo na cerealista" (AC-19).

## Decision 6: attachments (the sócio's note) under `partner_contract:update`

**Decision.** A separate table, `finance.partner_contract_attachments`, with the **same columns, `CHECK`s, limits and rules** as `finance.contract_attachments`. That includes ADR 0016 Decision 14's `original_name` when S1 lands; whichever lands second carries it. It adds one column:

- `withdrawal_id UUID NULL` → `finance.withdrawals`. It names the load the file covers (AC-15, proposal). The design's `load_id` is renamed to `withdrawal_id`.
  - When set, at upload or later, that withdrawal must be linked to **this** contract, else 422 `invalid` on `withdrawal_id`, "Esta carga não está ligada a este contrato.".
  - A later unlink keeps it, as history. The screen shows the ticket either way.
  - It is set or cleared by `PATCH /partner-contracts/{id}/attachments/{attachment_id}` with `{ withdrawal_id }`.

**Routes.** The routes mirror contract attachments, under `/partner-contracts/{id}/attachments…`:

| Action | Who |
|---|---|
| upload, remove, set `withdrawal_id` | owner or `partner_contract:update` |
| view, preview | owner or `partner_contract:read` |

- Up to 10 files not removed. A closed contract still takes and loses files (PO @ f9bd475e).
- The same bytes twice answer 200.
- Same streaming, body limits, timeouts, `ETag` and 304 behaviour, `Content-Disposition` and upload-concurrency counts as `contract-attachments.md`.
- Keys are `finance/<company_id>/<attachment_id>[.preview]`. That is the same prefix, so the company purge's `delete_prefix` already covers them.
- File name: `contrato-socio-<número>-<n>.<ext>`.
- The attachment area's fixed text (AC-16) is the frontend's: "A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da empresa."

**Code.** Do not copy the five `contract_attachment` usecases. Extract the storage pipeline (sniff, stream, preview, store, dedup, limit check under lock, delete after a failed save) into one generic usecase over a small port, `AttachmentParent`.
- The port provides: lock the parent and count its files; the parent's number for the file name; the permission names.
- `ContractAttachment` and `PartnerContractAttachment` implement it.
- The existing contract-attachment tests must pass unchanged. That is the refactor's gate.

**Rejected:**
- making `contract_attachments.contract_id` polymorphic (it loses the foreign key);
- putting the note into ADR 0016's `finance.documents`. Those documents hang off titles and settlements, apply fiscal-note identity, and feed indicators. The sócio's note must stay out of all of these (AC-16).

**Invoice import is unchanged (AC-16).** Nothing here calls `fiscal` or the NF-e reader. Dropping Marco's XML into "Importar notas" still answers "Esta nota não é desta empresa." ADR 0018 does not change.

## Decision 7: slice 3, the sócio's XML stored without parsing (ruling on AC-17)

**Ruling: allowed, on partner contract attachments only, as an opaque file.**

- **Detection.** The kernel `MediaType::Xml` sniff from ADR 0016 S0 is used: an optional UTF-8 BOM, whitespace, then `<?xml`, `<nfeProc` or `<NFe`. It is `MediaKind::Document`. It is a byte check only, with no parser.
  - If ADR 0016 S0 has not merged when slice 3 starts, slice 3 waits for it. It does not add a second sniff.
- **Kind and limits.** It is a new kind, `xml` (`content_type = 'application/xml'`), **up to 1 MB**, which is ADR 0016's XML ceiling.
  - The table's `CHECK` on `kind` and `content_type` gains `xml` ↔ `application/xml`. This is additive.
  - `finance.contract_attachments` (company contracts) does **not** accept XML. Its `CHECK` stays.
- **Never parsed, never rendered.** The bytes are streamed to the bucket and back.
  - No XML reader, signature verifier or `fiscal` port is called. A test asserts that the fiscal reader is not linked into the usecase's path.
  - No preview is made for it.
- **Serving.** `GET` answers `Content-Type: application/xml` with:
  - `Content-Disposition: attachment` (never inline);
  - `X-Content-Type-Options: nosniff`;
  - `Content-Security-Policy: sandbox; default-src 'none'`.
  
  An XML file served from the app's origin could otherwise run script as XHTML/SVG if a browser rendered it inline.
- **Counts as one of the 10 files.** The same-bytes rule applies.
- **Gate.** QA [Security] reviews slice 3 before merge.

## Decision 8: permissions

- **New entries in `finance::PERMISSIONS`:** `partner_contract:read`, `partner_contract:create`, `partner_contract:update`. They are granted to nobody by default (AC-30); the owner always has them.
  - The permissions screen labels them "Contratos de sócios: ver / criar / alterar". That label belongs to the frontend's permission catalogue.
  - The module test `exports_exactly_the_permissions_the_module_doc_lists` is updated with them.
- **No `:delete`.** Removing a contract follows `:update`, as AC-7 says.
- **Where each one applies:**

  | Permission | Grants |
  |---|---|
  | `partner_contract:read` | get, list, `sellers`, attachments view, the harvest position section, the `partner_contract` field on withdrawals |
  | `partner_contract:create` | register, `next_number`, `seller_balance`, `eligible-sellers` (Delta 2) |
  | `partner_contract:update` | update, close, reopen, remove, attachments write, link and unlink, the linkable read, `seller_balance`, the `partner_contract` field on withdrawals (Delta 1) |
  | `withdrawal:update` (existing) | additionally: link and unlink, the linkable read, the `partner_contract` field on withdrawals |

- `contract:*` grants nothing here, and `partner_contract:*` grants nothing on `finance.contracts` (AC-31).
- **The assistant (AC-34).** No assistant operation is added in slice 1. Every new operationId is classified `closed` in `assistant-operations.txt`, and the API hides partner-contract data from assistant connections (Delta 2, D2-1 and D2-4).
- **Company kinds.** Grain merchant only, since sócios exist only there (`company-kinds.md`). A farm has no sócios, so `register` always fails AC-2 there. Whether the routes are also hidden for a farm follows the existing per-route company-kind rule; the backend dev applies the same one contracts use.

## Decision 9: audit, export, purge, personal data

**Audit (AC-33).** These actions are recorded:

| Action | Holds |
|---|---|
| `finance.partner_contract.create`, `.update`, `.close`, `.reopen`, `.remove` | the contract's fields; `before` and `after` on update |
| `finance.withdrawal.partner_contract_link` | the withdrawal, `before` and `after` contract ids and numbers, and `reason` (`member` or `reversal`) |
| `finance.partner_contract_attachment.create`, `.remove` | the contract attachments' fields |

- **Subjects:** the seller and the buyer. On a buyer change, the old and the new buyer.
- **Personal fields:** `notes`, `price_per_sack`, `quantity`, and `original_name` once ADR 0016 Decision 14 applies. `read_permission` is `partner_contract:read` (Delta 2, D2-2).
- `integration.md`'s audit section gains these lines.

**Export (`export_company`).** It adds:

- `contratos_de_socios.csv`: id, number, seller id, buyer id, product id, harvest id, quantity in kg, price per saca, period, notes, closed at/by, removed at/by, created at/by;
- `anexos_dos_contratos_de_socios.csv`, with the same columns as `anexos_dos_contratos.csv` plus `withdrawal_id`, and the files at `financeiro/contratos-de-socios/<file_name>` as stored entries;
- `retiradas.csv` gains `partner_contract_id`, `partner_contract_linked_at` and `partner_contract_linked_by`.

Only stored data; delivered is not exported.

**Company purge (`CompanyPurged`).**
- `delete_prefix("finance/<company_id>/")` already covers the files.
- Row order in `company_data_repository.rs`:
  1. `partner_contract_attachments`;
  2. then `withdrawals`, deleted as today; the foreign key on `withdrawals.partner_contract_id` is `NO ACTION`, so withdrawals go **before** `partner_contracts`;
  3. then `partner_contracts`.
- Both new tables are added to `CompanyFinanceCounts` and to `purges_every_record_of_the_company_and_only_of_it`, with a second company left intact.

**Partner purge.** `PartnerPurged` stays unconsumed. The contract keeps `seller_id` and `buyer_id` as history, and the name shows as `null` (AC-5), as the sócios list does.

**Personal data.** Attachments carry the sócio's and buyer's names, CPF and addresses. Removal and the company purge are how they leave, as for signed contracts.

## API sketch (for MSW and the Designer)

```
POST   /partner-contracts                       201 PartnerContract
GET    /partner-contracts?status&seller_id&buyer_id&product_id&harvest_id&number&page&per_page
GET    /partner-contracts/next-number           { data: { number: "001/2026" } }
GET    /partner-contracts/sellers               { data: [{ partner_id, name|null, is_shareholder }] }
GET    /partner-contracts/eligible-sellers      { data: [{ partner_id, name }] }   (owner or partner_contract:create; Delta 2)
GET    /partner-contracts/seller-balance?seller_id&product_id&harvest_id[&exclude_id]
                                                { data: { balance, open_to_deliver, available } | null }   (grams; null without stock_balance:read)
GET    /partner-contracts/linkable?withdrawal_id | ticket_id
GET    /partner-contracts/{id}                  PartnerContract
PATCH  /partner-contracts/{id}                  { version, buyer_id?, quantity?, price_per_sack?, delivery_from?, delivery_until?, notes?, number? }
POST   /partner-contracts/{id}/close            { version }
POST   /partner-contracts/{id}/reopen           { version }
DELETE /partner-contracts/{id}?version=         204
POST   /partner-contracts/{id}/attachments      multipart file [+ withdrawal_id]   201 | 200
GET    /partner-contracts/{id}/attachments/{aid}[/preview]
PATCH  /partner-contracts/{id}/attachments/{aid}  { withdrawal_id: uuid | null }
DELETE /partner-contracts/{id}/attachments/{aid}  204
PUT    /withdrawals/{id}/partner-contract       { partner_contract_id, version }   200 Withdrawal
DELETE /withdrawals/{id}/partner-contract?version=                         200 Withdrawal

PartnerContract = {
  id, label: "Contrato de sócio", number, status: "open"|"closed",
  seller_id, seller_name|null, seller_is_shareholder, buyer_id, buyer_name|null,
  product_id, product_name, harvest_id, harvest_name,
  quantity, price_per_sack, delivery_from, delivery_until, notes,
  delivered, to_deliver, over_delivered,
  loads: [{ withdrawal_id, withdrawn_on, ticket_id, ticket_scale_code, quantity, harvest_id, harvest_name, harvest_differs, fee_status }],
  attachments: [{ id, kind, content_type, size_bytes, file_name, withdrawal_id, withdrawal_ticket_scale_code, withdrawal_linked, uploaded_by, uploaded_at, removed_by, removed_at }],
  closed_at, closed_by, created_at, version
}
```

- `seller_is_shareholder` is whether the seller is still in the settings. The screen uses it for AC-5 ("não é mais sócio").
- `GET /partner-contracts/sellers` is the list filter's source for former sócios (AC-5): every seller of a contract not removed. Owner or `partner_contract:read`.
- Withdrawal additions: `partner_contract: { id, number, label } | null` and `partner_contract_linkable: bool | null` (Decision 3).
- The list's items have no `loads` or `attachments`. They have `delivered` and `to_deliver` from the grouped query.
- Quantities are in grams, money in cents.

**Errors (new):**

| Code | Status | Message |
|---|---|---|
| `partner_contract_seller_not_shareholder` | 422 on `seller_id` | Só um sócio cadastrado nas configurações pode ser o vendedor. |
| `partner_contract_number_in_use` | 409 | Já existe um contrato de sócio com o número {número}. |
| `partner_contract_has_loads` | 422 | Este contrato tem cargas ligadas. Encerre o contrato em vez de remover. |
| `partner_contract_seller_mismatch` | 422 | Esta carga não é do vendedor deste contrato. |
| `partner_contract_product_mismatch` | 422 | Produto diferente do contrato. |
| `partner_contract_closed` | 422 | O contrato está encerrado. |
| `withdrawal_reversed` | 422 | Esta carga foi estornada e não pode ser ligada. |

The texts are the spec's where the spec has one. The PO owns the wording.

## Data needs (for the Database Architect)

Migration **P1**, additive, in `finance`:

1. **`finance.partner_contracts`** with the entity's columns.
   - `CHECK`s:
     - `quantity > 0`;
     - `price_per_sack >= 0`;
     - `delivery_until >= delivery_from`;
     - `seller_id <> buyer_id`;
     - `closed_at`/`closed_by` set together;
     - `removed_at`/`removed_by` set together.
   - `UNIQUE (company_id, lower(number)) WHERE removed_at IS NULL`.
   - Indexes: `(company_id, harvest_id, product_id)` for the position, `(company_id, seller_id, product_id) WHERE closed_at IS NULL AND removed_at IS NULL` for linkable and the balance, and the list's `(company_id, created_at DESC, id DESC)`.
2. **`finance.withdrawals`:** add `partner_contract_id UUID NULL REFERENCES finance.partner_contracts(id)`, plus `partner_contract_linked_at TIMESTAMPTZ NULL` and `partner_contract_linked_by UUID NULL`.
   - A `CHECK` sets all three together.
   - A partial index `(partner_contract_id) WHERE partner_contract_id IS NOT NULL`.
   - Metadata-only `ADD COLUMN`; the foreign key is added `NOT VALID` then `VALIDATE`, since the column is all `NULL`.
3. **`finance.partner_contract_attachments`:** the `contract_attachments` shape, with a foreign key to `partner_contracts`, plus `withdrawal_id UUID NULL REFERENCES finance.withdrawals(id)`, the same `CHECK`s, the same partial unique `(partner_contract_id, sha256) WHERE removed_at IS NULL`, and an index on `partner_contract_id`.
4. **Slice 3 (P2):** widen the attachments' `kind`/`content_type` `CHECK` with `xml` ↔ `application/xml`.

**Questions for the DBA** (answered: see Delta 1):
- (a) Whether the composite `(company_id, id)` foreign-key pattern is wanted for the new foreign keys, to stop a cross-company link at the database level.
- (b) The purge order above.
- (c) Lock order for link writes: the withdrawal `FOR UPDATE`, then the contract version bump, versus the reversal path (withdrawal first). Both take the withdrawal first, so there should be no deadlock. Please confirm.

## Slices and safe parallelization

| Slice | Content | Owner | After |
|---|---|---|---|
| **P0** | DBA review of P1 | Database Architect | this ADR |
| **S1a** | Aggregate, numbering, permissions, routes, eligible sellers, audit, export/purge, assistant exclusion (Delta 2) | backend `finance` | P0 |
| **S1b** | Link routes, reversal unlink in `ApplyMovementUseCase`, `StockDirectory::is_reversed` (+ adapter in `app`), linkable read, harvest position section | the same backend dev (it touches `withdrawals`, so it does not run in parallel with S1a on the same files) | S1a's migration |
| **S1c** | Attachment pipeline refactor + partner contract attachments | backend `finance` | S1a; rebases on ADR 0016 S1 if that lands first (`original_name`) |
| **S2** | Frontend screens | frontend, after Designer | API sketch (MSW now); real API after S1a/b |
| **S3** | XML attachment kind | backend | S1c and ADR 0016 S0 (`MediaType::Xml`); QA [Security] gate |

- The frontend can start on the sketch with MSW, in parallel with S1.
- Production use waits for slice 0 (deploy of `build/first-round` @ a22c9210, ADR 0013), as the spec says.

**Contract stability.** Any change to the sketch after S2 starts is recorded as a versioned addition to this ADR, and the Maestro notifies the owners.

## Consequences

- No company report, total or assistant read can include a partner contract by accident. A future feature that wants to show both must read both on purpose.
- `inventory` and `weighing` are unchanged. `finance`'s stock port gains one read.
- A reversal now also clears a link. That is a new side effect in `ApplyMovementUseCase`, covered by tests.
- Attachments get one shared pipeline, which pays down duplication before ADR 0016 adds a third user.
- The numbering code becomes shared between the two aggregates.

## Risks

1. **Q-A: closed, the user chose (a)** (2026-11-07). Option (b), refusing tickets linked to a partner contract, could not have worked here: the link is made after the ticket posts. If it is ever asked again, it needs a pre-link on the ticket in `weighing` and a contract-aware rule in `inventory`, which re-opens this ADR and ADR 0013 Q-B.
2. **A clerk links to the wrong contract.** The seller and product checks limit the choice to the right sócio and product. Unlinking is open to the same people, and every change is audited.
3. **The producer's name is shown to linkers** (Decision 4). This is accepted and listed for QA [Security]. The sócio's balance is not exposed: it needs `stock_balance:read` (Decision 5).
4. **An old reversed withdrawal** depends on `StockDirectory::is_reversed` to be refused. If the adapter is wrong, a reversed load could be linked. The adapter has an integration test against a real reversal.

## Validation expectations

Backend tests, in addition to the ones named above:

- AC-1 to AC-7: register, update, close, reopen, remove, the seller rule at register only, the buyer different from the seller, and a removed sócio's contract can still be closed.
- Numbering: a separate sequence from sale contracts (`001/2026` exists in both), the concurrent registers get consecutive numbers, and a typed duplicate gives 409.
- Link: every row of the checks table, a harvest that differs, a `Canceled` (waived fee) withdrawal links and counts, and a reversal unlinks and is audited as `System`. A repost is not linked. An old reversed withdrawal (with no link) is refused through the port.
- Visibility: `contract:read` cannot see partner contracts, and the reverse. A `withdrawal:update`-only member gets exactly the linkable key set. The harvest position's `partner_contracts` is `null` without `partner_contract:read`. Through an assistant connection, the withdrawal has no partner-contract data and the harvest position has no section (Delta 2, D2-1).
- The isolation tests `partner_contract_writes_never_create_a_title` and `partner_contracts_change_no_company_figure`.
- Attachments: the existing contract-attachment suite unchanged, plus the same suite against partner contracts; `withdrawal_id` must be linked.
- Export and purge counts with a second company.
- S3: an XML is stored and served as `attachment` with `nosniff` and CSP sandbox; an XML is refused on company contracts; nothing parses it.

QA [Security] reviews Decisions 4, 5 and 7.

## Open questions

- **Q-A (user): answered (a)** on 2026-11-07; the PO records it in `shareholder-contracts.md`.
- **AC-25 wording (PO):** this ADR also shows the number to `withdrawal:update` (Decision 3). The "sócio's statement" is settled by the PO (@ f9bd475e): the withdrawal page, the withdrawals list and the ticket page, all served by `GET /withdrawals`.
- **DBA questions (a) to (c):** answered by the DBA review; folded into Delta 1.
- **Accountant (AC-18):** not blocking; no note flow changes.

## Design alignment (2026-11-07, `build/design-partner-contracts` @ e4e007e4) and PO answers (`build/po-shareholder-contracts` @ f9bd475e)

**Names the Designer proposed.** Each one is adopted or renamed. The decisions above and the API sketch already use the final names. The Designer aligns in one delta.

| Proposed | Ruling |
|---|---|
| `GET /partner-contracts` with its filters (`status`, `seller_id`, `buyer_id`, `harvest_id`, `product_id`, `number`, `page`, `per_page`) | adopted |
| list facets for former sócios | **renamed:** a separate read, `GET /partner-contracts/sellers` (`partner_id`, `name`, `is_shareholder`) |
| `next-number`, `seller-balance`, `linkable?withdrawal_id=` | adopted; `linkable` also takes `ticket_id` |
| link `PUT /withdrawals/{id}/partner-contract` with `{ partner_contract_id, version }`, and `DELETE` | adopted; `DELETE` takes `?version=` |
| `partner_contract`, `partner_contract_linkable` on the withdrawal | adopted (Decision 3 defines `partner_contract_linkable`) |
| `seller_id`, `seller_name`, `buyer_id`, `buyer_name`, `seller_is_shareholder`, flat | adopted, replacing this ADR's first nested `seller`/`buyer` |
| `delivery_from`, `delivery_until` | adopted, the same names as `Contract` |
| `delivered`, `to_deliver`, `loads[]`, `version`, `number`, `quantity`, `price_per_sack`, `notes` | adopted; `over_delivered` and `label` are added |
| attachments' `load_id` | **renamed `withdrawal_id`** |
| attachment path `…/attachments/{file_id}` | adopted; the id is the attachment's id |
| harvest position `partner_contracts` per product with `contracts[]` and `totals` | adopted, inline on `GET /finance/reports/harvest-position`, not a separate call |

**Design Q2 (the balance for `partner_contract:create` alone): no.** The PO's rule is confirmed in Decision 5: the figures need `stock_balance:read`, or the owner, and are `null` otherwise.

**PO answers folded in:**
- (3) No unlink on a closed contract: Decision 3.
- (4) A closed contract takes and loses notes: Decision 6.
- (5) AC-25 means the withdrawal page, the withdrawals list and the ticket page: Decision 3.
- (6) No harvest-position export is added. AC-29 applies when one exists.

## Delta 1 (2026-11-07): design ab6b5e42, DBA review, PO wording

Inputs: the Designer's alignment `build/design-partner-contracts` @ ab6b5e42 (two questions, both accepted); the DBA review of 9ca8111a, approved with adjustments (0 high, 2 medium, 4 low; `inbox/reports/dba-adr0019-9ca8111a.md`); the PO wording rule, spec @ 639f16fc. The API sketch only gains fields; no route or field is removed or renamed.

**D1-1. `partner_contract:update` sees the link on the withdrawal.** The `partner_contract` field (Decision 3) is filled for the owner, `partner_contract:read`, `partner_contract:update` or `withdrawal:update`.
- Why: a `partner_contract:update` member can already link, unlink and use the linkable read, which shows the current link. Hiding it on the withdrawal would only break the screen's link action.
- The Decision 8 table follows: `partner_contract:update` also grants the `partner_contract` field on withdrawals.
- The `GET /withdrawals?partner_contract_id=` filter stays owner or `partner_contract:read` only. `:update` alone does not list a contract's loads.

**D1-2. The attachment keeps its ticket code after an unlink.** Each attachment in `PartnerContract.attachments` gains two **read-time** fields. There is no new column and no migration change:
- `withdrawal_ticket_scale_code: string | null`. It is resolved from the named withdrawal's `ticket_id` through `TicketDirectory`, whether or not the withdrawal is still linked. A withdrawal row is never deleted outside the company purge, and its `ticket_id` never changes, so the code stays available. It is `null` when `withdrawal_id` is `null`, or when the withdrawal has no ticket (a manual withdrawal).
- `withdrawal_linked: bool | null`. It is true while that withdrawal is still linked to **this** contract, and `null` when `withdrawal_id` is `null`.
- Screen texts (the Designer's; the PO owns the wording):
  - linked: "Carga: ticket {código}";
  - not linked, with a code: "Carga: ticket {código} (desligada do contrato)";
  - not linked, without a code: the Designer's fallback, "Carga: retirada desligada do contrato".
- Visibility: the same as the attachment, owner or `partner_contract:read`. The ticket code is already on the contract's `loads`. A reversal unlinks (Decision 3), so an unlinked withdrawal named here may be a reversed load. The screen does not need to tell the two apart.
- Cost: one batched `TicketDirectory` call per contract read, which `loads` already makes. The withdrawals named by attachments are added to the same batch.
- Rejected: storing the code on the attachment. It would duplicate the ticket's data and need a backfill rule.

**D1-3. Wording (PO @ 639f16fc).** User-visible text, API messages included, says **ligar / desligar / ligada** for a load (never "vincular") and **encerrar / encerrado** for a contract (never "fechar" / "fechado"). The decisions and the error table above already use the new texts:
- `partner_contract_has_loads`: "Este contrato tem cargas ligadas. Encerre o contrato em vez de remover." (AC-7);
- `partner_contract_closed`: "O contrato está encerrado." (AC-10);
- `withdrawal_reversed`: "Esta carga foi estornada e não pode ser ligada." (AC-13);
- `invalid` on an attachment's `withdrawal_id`: "Esta carga não está ligada a este contrato." (AC-15).
- Codes, routes and fields keep `close`/`closed`/`link`; only the texts change. The status value stays `"closed"`.

**D1-4. One lock order (DBA M1).** Every write that touches both a withdrawal and a partner contract takes **the withdrawal first** (`FOR UPDATE`), **then the contract(s) in ascending id**, each by its version bump (`UPDATE … SET version = version + 1 … RETURNING`).
- **Link, unlink, replace.** A replace A→B bumps both A and B, in ascending id, whatever the direction. After the locks, the use case **re-reads** the contract(s) and runs the checks (open, not removed, seller, product) on the locked rows.
- **Reversal (`ApplyMovementUseCase`, step 5).** Today it reads the withdrawal with `by_movement` and no row lock. S1b changes that read to `FOR UPDATE` and reads `partner_contract_id` from the locked row, then bumps that contract. It is the same order as a link, so the two cannot deadlock.
- **Contract-only writes** (update, close, reopen, remove, attachment writes) lock only the contract. `remove` locks the contract **then** counts its links, so a link that committed first is seen (422), and a link that waits for the lock sees `removed_at` on its re-read (404).
- **Deadlock fallback.** A `40P01` answers 409 `conflict`, the same retry the screens already handle.
- **Tests (S1b):** link × close, link × remove, link × reversal, and two replaces A→B and B→A running at once. Each ends in a consistent state or in a 409, never in a hang or a 500.

**D1-5. Number reuse (DBA M2): option (i).** Company contracts behave this way (`contracts.md`, "Contract number"; index `contracts_number_key … WHERE deleted_at IS NULL`). A removed contract keeps its number, and the suggestion counts removed ones, so the **system never suggests it again**. A **typed** number may repeat a removed contract's number. The partial `UNIQUE … WHERE removed_at IS NULL` stays, and the entity table and Decision 2 now say this. Rejected (ii), a total `UNIQUE`: it would make the two aggregates behave differently.

**D1-6. Composite foreign keys (DBA a).** Adopted:
- `UNIQUE (id, company_id)` on `finance.partner_contracts`, and on `finance.withdrawals` if it is not there yet;
- `finance.withdrawals (partner_contract_id, company_id)` → `finance.partner_contracts (id, company_id)`;
- `finance.partner_contract_attachments (partner_contract_id, company_id)` → `finance.partner_contracts (id, company_id)`, and `(withdrawal_id, company_id)` → `finance.withdrawals (id, company_id)`.
- "Producer = seller" and "linked to this contract" stay checks in the use case. The database guards only the company.

**D1-7. Purge (DBA b): confirmed.** In `company_data_repository.rs`, `partner_contract_attachments` go before `withdrawals`, and `partner_contracts` right after `withdrawals`. Both tables are counted in `CompanyFinanceCounts` and in the second-company test.

**D1-8. Lows, accepted as the DBA wrote them:**
- **L1.** The version bump on every link and unlink serializes link writes per contract. Accepted: it is a few loads a day per contract, and it is what keeps `delivered` consistent with close and remove.
- **L2.** Setting an attachment's `withdrawal_id` checks the link without locking the withdrawal. A racing unlink can leave the attachment naming a load that is no longer linked. That is the same end state as a later unlink, which Decision 6 keeps as history. Documented, no lock.
- **L3. Migration P1** runs in one transaction, with no `CONCURRENTLY` (the new tables are empty, and `finance.withdrawals` gets only nullable columns). The foreign key and the all-or-none `CHECK` on `withdrawals` are added `NOT VALID`, then `VALIDATE`d; on an all-`NULL` column that proof is vacuous. The down migration is guarded: it refuses while any partner contract or link exists. **DevOps/DBA to measure the production `finance.withdrawals` row count** before deploy, to size the `VALIDATE` scan.
- **L4. Migration P2 (slice 3)** drops and re-adds the attachments' `kind`/`content_type` `CHECK` under a new name, `NOT VALID` then `VALIDATE`. It also adds `CHECK (kind <> 'xml' OR size_bytes <= 1048576)`, so the 1 MB XML ceiling holds in the database too.
- The indexes stay as proposed. A partial index on `partner_contract_attachments.withdrawal_id` is added only if a query needs it.

**QA [Security] findings:** folded into Delta 2.

## Delta 2 (2026-11-07): QA [Security] review and PO AC-36, AC-37

Inputs: the QA [Security] design review of 9ca8111a, changes required (0 critical, 0 high, 3 medium, 6 low, 4 info; ADR text only; `inbox/reports/qasec-adr0019-9ca8111a.md`); the PO spec @ 4b200e96 (AC-36, AC-37). The API sketch gains one route; nothing is renamed or removed. QA [Security] re-reviews D2-1, D2-2, D2-3, D2-4 and D2-5.

**D2-1. The assistant exclusion is in the API (QA M1, AC-34).** The MCP passes HTTP through and has no serializers of its own, and `finance_harvest_position` is an assistant read. So `finance` decides, from `Caller::assistant_connection_id().is_some()` (`shared_kernel/docs/caller-and-actor.md`). For an assistant connection, whatever the member's permissions:
- withdrawals (get, list, link answers): `partner_contract` and `partner_contract_linkable` are `null`;
- `GET /withdrawals?partner_contract_id=` answers 403;
- the harvest position: `partner_contracts` is `null`;
- every partner-contract route is unreachable, because it is `closed` (D2-4).
- Tests: harvest position, withdrawal get and list, and the filter, each called through an assistant connection by an owner, to show that the owner's rights do not open it.

**D2-2. Audit values are protected (QA M2).** Under `crates/audit` "Protected values":
- `finance.partner_contract.*` and `finance.partner_contract_attachment.*`: `read_permission = partner_contract:read`. `personal_fields` are `/notes`, `/price_per_sack`, `/quantity`, and `/original_name` once it applies.
- `finance.withdrawal.partner_contract_link`: it carries the contract's id **and number** in `before` and `after`, with `read_permission = partner_contract:read` and those paths in `personal_fields`. A `withdrawal:update` member who reads the audit without `partner_contract:read` sees that the link changed, but not to which contract.
- **The assistant.** The audit reads are `full_read` for the assistant. Through an assistant connection, the protected values of records whose `read_permission` starts with `partner_contract:` are always hidden, whatever the member's permissions. The audit's protected-values filter already receives the `Caller`. This is a small change in `audit` (shared file, S1a), with one test.

**D2-3. XML is download-only in the browser (QA M3, slice 3).** The server headers of Decision 7 do not reach a same-origin `blob:` URL. So the frontend opens an XML attachment **only** through `saveBlob` (an anchor with `download`). It never uses `window.open`, the media viewer, `useBlobUrl` or an iframe for it. A frontend test pins it. This is part of slice 3's QA [Security] gate.
- The 1 MB XML ceiling is enforced **while streaming**: the upload stops at 1 MB + 1 byte and answers the existing too-large error. It does not wait for the whole body (QA info). The database `CHECK` from Delta 1 L4 is the backstop.

**D2-4. Assistant operations classified (QA L1).** Every new operationId is added to `backend/assistant-operations.txt` as `closed`, with `-` as label. The delete kind follows the existing pattern: `soft` for the contract's remove (as `finance_contract_remove`), `physical` for an attachment's remove (as `finance_contract_attachment_remove`), and `-` for the link `DELETE`, which only clears a column. That covers the partner-contract routes (list, get, register, update, close, reopen, remove, next-number, sellers, eligible-sellers, seller-balance, linkable, the attachment routes) and the withdrawal link `PUT` and `DELETE`. The fail-closed gate test must pass.

**D2-5. Company scoping (QA L2).** Every id from the request is looked up **in the caller's company**. An id of another company answers 404 `not_found`, the same as an id that does not exist:
- `linkable?withdrawal_id=` and `?ticket_id=`: the ticket goes through `TicketDirectory` with the company. A ticket that has no withdrawal in the company is also 404;
- the link's `partner_contract_id` and the withdrawal;
- an attachment's `withdrawal_id`: 404 when it is not a withdrawal of the company, and 422 "Esta carga não está ligada a este contrato." when it is one but not linked to this contract;
- the `seller-balance` and `eligible-sellers` parameters.
- Tests for each, with a second company. The composite foreign keys of Delta 1 D1-6 are the database backstop.

**D2-6. Eligible sellers (PO AC-36 @ 4b200e96; QA L3).** The user's L-2 rule hides the sócios' names in the settings. AC-36 widens it on purpose: a member who registers partner contracts needs to pick the seller.
- `GET /partner-contracts/eligible-sellers` → `{ data: [{ partner_id, name }] }`, ordered by name.
- **Who:** the owner or `partner_contract:create`. An assistant connection cannot call it (D2-4).
- **Rows:** the **current** sócios in `finance.settings_shareholders` whose partner still exists. A purged partner, whose name is `null`, is left out. Removed sócios are never listed.
- **Only** `partner_id` and `name`. No CPF/CNPJ, share, settings fields, or former sócios. A test pins the exact key set.
- **`partner_contract_seller_not_shareholder` reveals nothing more.** `register` checks the seller against the **same rule** as this read (a current sócio whose partner exists), after the permission check (403 first) and after the body's shape checks. So the error only answers "is this id in the list you may already read". Its message has no name and no id. The update route never changes the seller, so it cannot be used as a probe.
- `GET /partner-contracts/sellers` (Decision 3 sketch) is unchanged: every seller of a contract not removed, former sócios included, for the owner or `partner_contract:read`.

**D2-7. `seller-balance` decides before reading (QA L4).** The route checks the route permission, then decides visibility (the owner, or `stock_balance:read`). Without visibility, it answers `{ data: null }` **before** any `StockDirectory` call or lookup of `seller_id`, `product_id`, `harvest_id` and `exclude_id`. It checks only that they are syntactically valid UUIDs. So the shape, status and error are the same whatever the ids name.

**D2-8. Link error order is normative (QA L5).** The checks table of Decision 3 is the order: `not_found`, then `partner_contract_seller_mismatch`, then product, closed and reversed. A clerk who names someone else's contract learns only that it is not the load's seller's. A test pins the order with a contract that fails several checks.

**D2-9. `:update` reads what it writes (QA L6).** As with `contract:update` today, the answers of `PATCH`, `close`, `reopen`, and the attachment writes return the full `PartnerContract` to a caller with `partner_contract:update` alone. That includes price, notes and attachments. So `partner_contract:update` implies reading the contracts it writes, but not the list or get routes. The permissions screen's help says so (frontend catalogue). Rejected: trimmed write answers, which would differ from `contract:*`.

**D2-10. A sócio's erasure keeps the notes (PO AC-37; QA info).** Attachments are not removed when a sócio is erased (`PartnerPurged` stays unconsumed, Decision 9). They are the company's records of a sale, as signed copies are. They leave by removal or by the company purge. The contract shows the seller's name as `null`.

**Purge trade-off (QA [Security] re-review @ 8d212651, info 1).** Purging the sócio or the buyer (`PartnerPurged`) anonymizes the `personal_fields` of the audit records that name them as subjects. Under D2-2 those include `price_per_sack`, `quantity` and, on link records, the contract number. So after that purge, the audit no longer shows those values for that contract. History is traded for privacy, as for every other personal field. The contract row itself keeps them.

**QA [Security] info, accepted with no change:** the linkable read shows the load's own producer name; `fee_status` and quantities are shown to `:read` holders; `open_to_deliver` is shown with `stock_balance:read` + `:create`.


## Note 1 (2026-11-08): S1a code review L1 and L2 (`build/be-partner-contracts` @ 388a94c3, report `lupa-cr-be-partner-contracts-388a94c3.md`)

**L1. `seller_id` on `update`: the code stands, and this ADR changes.** `seller_id` is not a field of the `PATCH /partner-contracts/{id}` body. The body keeps `deny_unknown_fields`, as the other bodies do (ADR 0004, ADR 0012), so a body with `seller_id` answers 400 `bad_request`, like any other unknown field. The `update` row of Decision 1 now reads "The seller is never changed: `seller_id` is not in the body". The rule is the same: the seller cannot change. No special case for one unknown field. The frontend's edit form does not send `seller_id`. One test sends `seller_id` and gets 400 with the contract unchanged.

**L2. Writes that record a member: members only, as built.** `register`, `close` and `remove` record the member who acted (`created_by`, `closed_by`, `removed_by`), as contract attachments and harvest closing do. So they need a user: `require_user()` after the permission check, and an integration key answers 403. This is intended, not a gap. `update` and `reopen` record no member, so a key holding `partner_contract:update` may call them (the audit names the key). Reads (`get`, `list`, `next_number`, `seller_balance`, the sellers lists) keep accepting a key that holds the permission. An assistant connection stays excluded (D2-1, D2-4). Test: an integration key holding `partner_contract:create` gets 403 on `register` and nothing is stored.

## Erratum 1 (2026-11-08): link and unlink check the current link, not the withdrawal's `version` (frontend code review M1, `build/fe-partner-contracts` @ 676a3dcb, report `lupa-cr-fe-partner-contracts-676a3dcb.md`)

**Problem.** Decision 3 makes the link `PUT` and the unlink `DELETE` take the withdrawal's `version`. No withdrawal answer exposes it: `WithdrawalData` has no `version`, `PATCH /withdrawals/{id}` takes none, and Decision 4's `linkable.withdrawal` key set has none. The frontend could only send 0, so every link would answer 409.

**Options.**
- (a) Expose `version` on every withdrawal answer and on `linkable.withdrawal`, and send it. Rejected. It adds a field to a shared schema only for this. The version also moves on changes that have nothing to do with the link (fee, status, reversal), so a member gets a 409 for a change that does not touch what they decided. And each screen that links (withdrawal page, list, ticket page, contract page) must carry a fresh version.
- (b) **Chosen.** Compare-and-set on the link itself. The client sends the link it saw. The frontend already has it: `withdrawal.partner_contract` and `linkable.withdrawal.partner_contract`, or the contract it is on when it unlinks from the contract page.

**Contract (replaces the `version` lines of Decision 3 and of the API sketch):**
```
PUT    /withdrawals/{id}/partner-contract   { partner_contract_id, current_partner_contract_id: uuid | null }   200 Withdrawal
DELETE /withdrawals/{id}/partner-contract?partner_contract_id=<the link being removed>                       200 Withdrawal
```
- Under the withdrawal's `FOR UPDATE` lock (D1-4 lock order unchanged), the usecase reads the stored link, then decides:
  - **`PUT`:**
    - stored = `partner_contract_id`: 200, no change, no audit. This is the replay and the "already done by someone else" case.
    - stored = `current_partner_contract_id` (`null` = not linked): it runs the checks of Decision 3, links or replaces, and bumps the contract version(s) as before.
    - otherwise: 409 `conflict`. The client refetches and shows the new link.
  - **`DELETE`:**
    - stored is empty: 200, no audit (idempotent, as before).
    - stored = `partner_contract_id`: unlinks (the closed-contract 422 still applies).
    - otherwise: 409 `conflict`.
- `current_partner_contract_id` is required in the body (`deny_unknown_fields`; a missing field is 400). `partner_contract_id` is required on `DELETE` (missing → 400).
- The withdrawal's `version` is still bumped on a link change, as an internal counter. It is not exposed and no route takes it.
- The `System` unlink on reversal is unchanged.
- **Why this is enough.** Every check that matters (the contract is open, the seller, the product, not reversed) is read under the locks at write time, whatever the client saw. The only thing the client can be stale about is the link it is replacing, and the compare-and-set covers that. A fee change or a ticket edit made at the same time no longer blocks the link.

**Owners.**
- **Elo (backend S1b):**
  - Build the routes with this body and query, and remove `version` from both.
  - OpenAPI: `LinkPartnerContractBody { partner_contract_id, current_partner_contract_id }`, plus the `DELETE` query param.
  - Tests:
    - link from `null`;
    - replace A→B with current A;
    - stale current → 409 with nothing changed;
    - `PUT` replay (already B) → 200 with no audit;
    - unlink with the right id;
    - unlink with the wrong id → 409;
    - unlink when empty → 200;
    - missing field → 400.
- **Plaina (frontend):**
  - Drop every `version ?? 0`.
  - Ligar sends `current_partner_contract_id: null`. Trocar sends the shown link. Desligar sends the shown link (on the contract page, the page's contract id).
  - On 409: refetch, then show the stale state.
  - Remove the extra `useLinkable` call in the link row that existed only to get the version.
  - `linkable.withdrawal.seller_name`/`product_name` are not in Decision 4. Use the contract's `seller_name`/`product_name`, which `linkable.contracts[]` and the contract already carry, and do not type them on the withdrawal.

## Note 2 (2026-11-08): the unlink `DELETE` is `soft` in `assistant-operations.txt` (changes D2-4; QA [Security] I1 on `build/be-partner-contracts` @ 18d8a493)

**Question.** D2-4 said `-` for the link `DELETE`, "which only clears a column". The fail-closed gate (`app` `assistant_operations.rs`, `every_removal_names_how_it_removes`) requires a delete kind on **every** `DELETE` (ADR 0004 Decision 1: "filled for every `DELETE`…"). So `finance_withdrawal_partner_contract_unlink` cannot carry `-`, and S1b put `soft`.

**Ruling: `soft` is correct. D2-4's `-` was wrong for a `DELETE`.**
- ADR 0004 has two kinds:
  - `soft`: the record stays and is not destroyed;
  - `physical`: the row is gone, and the preview says "Este registro não poderá ser recuperado.".
- The unlink deletes no row. The withdrawal stays, the attachment keeps its ticket (D1-2), the audit records the old link, and a new link restores it. So it is not `physical`, and `soft` is the only kind that fits.
- The line stays `finance_withdrawal_partner_contract_unlink closed soft -`. For a `closed` operation the delete kind has no runtime effect, so there is no code change and no new test: the gate test already pins it.
- **If the operation is ever opened to the assistant** (a later ADR, because D2-1 keeps partner contracts out of the assistant), the generic soft preview "fica registrado, mas não volta para as telas" would be untrue. Like ADR 0004's step-back rule, it would then get a fixed note instead, for example "Desfaz a ligação da carga com o contrato; a carga continua.".
- D2-4 is amended for that one operation. The link `PUT` stays `-`, and the other kinds in D2-4 are unchanged.

## Note 3 (2026-11-08): optimistic version checks replace D1-4's `FOR UPDATE` (S1b, `build/be-partner-contracts` @ 8f5d8270; QA [Security] SEC-L2, report `elo-s1b-part2-8f5d8270.md`)

**Question.** D1-4 has every write that touches a withdrawal and a partner contract lock the withdrawal first with `FOR UPDATE`, then the contract(s). The reversal also reads the withdrawal `FOR UPDATE`. S1b instead makes every write a compare-and-set on `version`. Is that equivalent?

**Facts checked at 8f5d8270:**
- **Withdrawal:** `UPDATE finance.withdrawals … SET version = version + 1 WHERE id AND company_id AND version = $read`, then `expect_one`. Zero rows is a conflict (409).
- **Contract:** `write_partner_contract` uses `… version = version + 1 WHERE id AND company_id AND version = $read AND removed_at IS NULL`. Zero rows is a conflict. Link, unlink, replace and the reversal bump every touched contract.
- **Remove:** the contract `UPDATE` re-checks for linked loads in the same transaction (`partner_contracts_loads` → 422 `partner_contract_has_loads`).
- **One write order, used by every writer** (link, unlink, replace and the reversal go through the same `unit_of_work.commit`):
  1. contracts, in ascending id (`touched.sort_by_key`);
  2. then the withdrawal.

  Contract-only writes touch only the contract. So there is one global order and no cycle. The order is the reverse of D1-4's, which does not matter: what matters is that there is only one.
- **Why it holds under READ COMMITTED.** A conditional `UPDATE` that meets a row changed by an uncommitted writer waits for it, then re-checks `version` on the new row and matches nothing. So the loser of any race gets a 409, never a lost update.
  - The DB tests `two_replaces_a_to_b_and_b_to_a_never_hang_or_split_the_state` and `a_link_racing_a_close_or_a_remove_ends_consistent` exercise this.
- **Reversal.** It runs in an outbox subscriber. A conflict is an `Err`, and `outbox-dispatcher.md` then retries with backoff, up to 10 attempts, and the inbox keeps the retry harmless. Each case ends in the state Decision 3 requires:
  - **The reversal loses to a link:** it is retried, reads the new link and unlinks.
  - **The link loses:** it answers 409, and the screen's retry meets the reversal (`is_reversed` → `withdrawal_reversed`).
  - **Already undone:** a reversal of an already-undone withdrawal still bumps the version (18d8a493). So a link that read the withdrawal earlier fails.

**Ruling: accepted. Optimistic concurrency replaces D1-4's row locks for link, unlink, replace and the reversal.**
- **D1-4 is amended as follows:**
  - "`FOR UPDATE`, withdrawal first" becomes "every writer compare-and-sets `version` on each row it changes, all in one order: contracts in ascending id, then the withdrawal";
  - the reversal's read needs no `FOR UPDATE`;
  - the rest stands: the re-check after the writes (remove's linked loads), `40P01` → 409 as a fallback, and the four race tests.
- **Why it is accepted:**
  - It gives the same guarantee: a race ends consistent or in a 409, never in a split state or a hang.
  - It holds fewer locks, and for a shorter time.
  - The screens already handle 409 (Erratum 1).
  - The cost is a few more 409s under contention, which D1-8 L1 already accepted for a few loads a day per contract.
- **Kept invariant (binding on later writers).** Any new code that changes a withdrawal's link or a partner contract's figures must:
  - go through the same `unit_of_work` order;
  - bump `version` with a compare-and-set.

  A path that writes without the version check reopens the race. The code review checks this.

**Conditions (S1b, before the QA Backend gate closes):**
1. **A DB test of link × reversal**, the one D1-4 asked for and S1b has not written. It runs the link and `ApplyMovementUseCase` on the same withdrawal at once. Either the link ends refused or unlinked, or one side gets a conflict. The failed reversal then succeeds when run again and leaves the withdrawal unlinked, with its contract's version bumped. Owner: Elo; QA Backend (Nível) confirms it.
2. **QA Backend confirms the reversal's conflict is retried:** the subscriber returns `Err` on 409, `attempts` increments, and the next run unlinks.

## Note 4 (2026-11-08): S1c deviations (`build/be-partner-contracts-s1c` @ 1f4da172, report `elo-s1c-1f4da172.md`)

Each deviation that Elo declared is ruled on below. The facts were checked at 1f4da172.

**S1c-1. Attachment write answers are `{ data: attachment }`, not the full `PartnerContract` (D2-9). Accepted; D2-9 is corrected.**
- D2-9's premise was wrong for attachments. Contract attachments today answer `ContractAttachmentBody`, `{ data: attachment }`, not the contract (`infra/http/contract_attachment.rs`, 200/201). So "as with `contract:update` today" means the attachment shape.
- The answer is narrower. A caller with only `partner_contract:update` gets the attachment, with no price, notes or other attachments. D2-9's "`:update` reads what it writes" therefore still holds: the caller reads the attachment they wrote.
- D2-9 now reads: "the answers of `PATCH`, `close` and `reopen` return the full `PartnerContract`. The attachment writes (upload, `PATCH withdrawal_id`) return `{ data: attachment }` and remove returns 204, as contract attachments do."
- The frontend (Plaina) follows OpenAPI 1f4da172.

**S1c-2. `uploaded_by` / `removed_by` are `{ user_id, name }`. Accepted.**
- This is the existing `AttachmentMemberData` of contract attachments. The ADR never fixed `{ id, name }`; that shape was only Plaina's local type.
- The frontend conforms to the OpenAPI.
- `name` is `null` for a purged or unknown member.

**S1c-3. The load is set only with `PATCH … { withdrawal_id }`; the upload takes only the file. Accepted.**
- Decision 6 said "at upload or later". "Later" is enough, and it keeps the multipart body identical to contract attachments.
- The rule for `PATCH` is unchanged: it must be a withdrawal linked to this contract, else 422 `invalid` on `withdrawal_id`, and `null` clears it.
- Decision 6's "at upload" is withdrawn.

**S1c-4. Shared pipeline functions instead of one generic use case over an `AttachmentParent` port. Accepted, with a limit.**
- Decision 6's goal was "do not fork the storage rules". The code meets it:
  - `sniff`, `Meter`, `store_upload`, `Unsaved` (now generic over `SavedProbe`), `LIMIT`/`limit_reached`, `system_name`, `attachment_state` and `delete_objects` live once, in `contract_attachment`;
  - the repository's `add` does the limit check under the lock and the dedup (`LimitReached`, `Existing`, `ContractGone`);
  - the contract-attachment tests pass unchanged, which was the refactor's gate.
- What remains duplicated is the ~90-line orchestration in each `send` use case. It is accepted at two parents.
  - Superseded by ADR 0034 D4 (S1-K): the third parent extracts the `AttachmentParent` use case.
- **Limit (binding):** a **third** attachment parent extracts the `AttachmentParent` use case instead of a third copy. A change to a storage rule goes into the shared functions, never into one `send`.

**S1c-5. `PATCH withdrawal_id` is audited as `finance.partner_contract_attachment.update`. Accepted, and added to Decision 9.**
- Decision 9's audit table gains `finance.partner_contract_attachment.update`. Its fields are the attachment, with `withdrawal_id` before and after. The `read_permission` is `partner_contract:read`, and the subjects are the seller and the buyer, as `.create`/`.remove`.
- `integration.md`'s audit section and the frontend's `audit-labels.ts` (label "Alteração de anexo do contrato de sócio", Plaina) follow.

**S1c-6. `finance_partner_contract_attachment_remove` is `closed soft`. Accepted while closed. If it is ever opened, it becomes `write physical`.**
- The remove sets `removed_at` on the row and **deletes the stored objects** (`delete_objects`). The file cannot be recovered, which is why `finance_contract_attachment_remove` is `write physical` (ADR 0004 Q-A).
- The gate allows `physical` only on `write`, and D2-1 keeps partner contracts out of the assistant (`closed`). So `soft` is the only kind the gate accepts for a closed `DELETE`, and it has no runtime effect.
- This is different from the unlink (Note 2), where `soft` is also true. Here it is a placeholder.
- A later ADR that opens the operation must classify it `write physical`, with the "Este registro não poderá ser recuperado." preview.

**S1c-7. The company export of partner-contract attachments (Decision 9) is not done. Not waived: S1c is not complete without it.**
- Decision 9 requires:
  - `anexos_dos_contratos_de_socios.csv`, with the columns of `anexos_dos_contratos.csv` plus `withdrawal_id`;
  - the files, stored at `financeiro/contratos-de-socios/<file_name>`.
- Without them, the export silently lacks the sócio's notes. The export is the company's full copy of its data (and the export test with a second company must cover the new entries).
- **Owner:** Elo, as an S1c delta on the same branch. It also updates `contents-and-format.md` (owned by `data_export`, through the Maestro if that is a shared file). The gates may review 1f4da172 now. **Integration waits for the export delta**, and its own CR/QA checks are on that delta only.

## Note 5 (2026-11-08): partner-contract attachments keep no original name (S1c sync, `build/be-partner-contracts-sync` @ 939ca67b, merge 7756770b; QA [Security] I1, report `lince-sec-be-partner-contracts-sync-939ca67b.md`)

**The deviation.** Since int-1107, ADR 0016 Decision 14 applies to signed copies: they keep a sanitised `original_name`, which is a personal field and an export column ("Nome original"). Decision 6 ("whichever lands second carries it"), Decision 9 and D2-2 said partner-contract attachments would get it too. The S1c sync does not do this. The multipart handler drops the client's file name (`discarded_name`, `infra/http/partner_contract_attachment.rs`), `finance.partner_contract_attachments` has no `original_name` column, and the export sets `original_name: None`. The facts were checked at 40fabcc0.

**Ruling: accepted. Partner-contract attachments keep no original name.**
- **Why.** A file name chosen on a phone or PC often contains a person's name, a CPF or a free-text label. Not storing it means less personal data: there is nothing to audit, export, clear on removal or purge. QA [Security] rates this the safer choice.
- **Nothing is lost.** Users identify a partner contract's note by the contract, its position, the load (`withdrawal_id`) and the upload metadata. ADR 0016 Decision 14 already uses the system's standard name for downloads, so the original name was never what the user saw on a download.
- **Corrections:**
  - Decision 6's "That includes ADR 0016 Decision 14's `original_name` when S1 lands; whichever lands second carries it" is **withdrawn**.
  - Decision 9's personal fields, and D2-2's, are `/notes`, `/price_per_sack` and `/quantity` for `finance.partner_contract.*`. The attachment events (`finance.partner_contract_attachment.*`) have no `/original_name`.

**What the export shows instead (Decision 9 corrected):**
- `financeiro/anexos_dos_contratos_de_socios.csv` has **no** "Nome original" column, not an empty one. Its columns are those of `anexos_dos_contratos.csv` **without** "Nome original" and **with** "Id da carga" (`withdrawal_id`). In order: Id, Id do contrato, Tipo do contrato, Número do contrato, Id da carga, Caminho no arquivo, Tipo, Formato, Tamanho em bytes, SHA-256, Enviado por, Enviado em, Removido por, Removido em.
- The files are at `financeiro/contratos-de-socios/contrato-socio-<número>-<n>.<ext>`:
  - `<n>` is the attachment's position in its contract, and removed attachments count too;
  - `<ext>` comes from the sniffed type;
  - if two contracts' paths collide when lowercased, each one gets `-<full contract id>` added before the extension (939ca67b).
- "Caminho no arquivo" links each CSV row to its file. A removed attachment has an empty path and no file.
- **Follow-up (owner Elo, through the Maestro for `data_export`):** `backend/crates/data_export/docs/contents-and-format.md` (40fabcc0) says "the columns of `anexos_dos_contratos.csv` plus the load id". It must also say "without the original name".

**If the original name is ever added**, it needs a new ADR delta and the same handling as signed copies:
- a nullable column (old rows stay `NULL`; there is no backfill, because the names were never stored);
- `/original_name` in `personal_fields`;
- a "Nome original" export column;
- `original_name = NULL` when the attachment is removed;
- coverage by the company purge.
