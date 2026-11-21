# Frontend API gaps: contract deltas

Answers to the API gaps the Product Designer found while writing the screen specs (`frontend/docs/design/design-system.md` section 12 and `frontend/docs/design/screens/`, branch `agent/design1`): Q19, Q23, Q24, Q27, Q28, Q40–Q47, Q50, Q51. Read against the code and `backend/openapi.json` of the wave 2 trial integration (`agent/w10`, `2b7aafcf`).

Each item is classified:

- **(a) contract decision:** decided here; the delta is ready for `backend-dev`.
- **(b) user decision:** a business or personal-data (LGPD) question; the options and a recommendation are in section 3. Nothing is implemented until the user answers.

Every convention of [slice-0-contract.md](slice-0-contract.md), [wave-1-contract.md](wave-1-contract.md), and [wave-2-contract.md](wave-2-contract.md) holds. All deltas are **additive**: a new optional query parameter, a new response field, or a nullable column. No field is renamed or removed, no stored value changes, and no response the frontend gets today changes shape, so none needs the user's approval under "Changing what is already in production" (`backend/CLAUDE.md`).

## 1. Summary

| Q | Gap | Class | Module(s) |
|---|---|---|---|
| Q19 | names by ids | (a) `ids` filter; (b) whether it returns removed records | party, inventory |
| Q23 | "own stock only" filter | (a) | inventory |
| Q24 | reversed state per movement | (a) | inventory |
| Q27 | actor's name in the audit | (b) | audit, app (party, auth) |
| Q28 | request record by `request_id` | (a) | audit |
| Q40 | enums typed as free text | (a) | finance, weighing, inventory, app |
| Q41 | `status=open` on titles; `partial` installment status | (a), contract fix only | finance (no code change) |
| Q42 | title data in settlements | (a) | finance |
| Q43 | category of a baixa's transaction | (a) | finance |
| Q44 | find an operation's title | (a) | finance |
| Q45 | running balance per transaction | none now | — |
| Q46 | a sale's `source` | (a) | finance |
| Q47 | why a purchase was canceled | (a) the code; (b) its text | finance |
| Q50 | freight period filter column | (a) contract fix; (b) trip date | finance |
| Q51 | finance settings (API side) | none | — |
| — | `board_price_missing` text missing from the contract | contract fix only | — |

## 2. Contract deltas

### 2.1 Shared rule: the `ids` filter (Q19, Q42)

A list route with an `ids` filter takes `ids` as a comma-separated list of UUIDs (`?ids=a,b,c`), at most 100 (the maximum `per_page`); more is 422 `invalid` with field `ids`, and a value that isn't a UUID is 422 `invalid` too. With `ids`, the list returns only those records (of the active company; an id of another company or that doesn't exist is simply absent, never an error), in the route's usual order, still paginated (the frontend sends `per_page` ≥ the number of ids). It combines with the other filters by AND. Implemented as `id = ANY($n::UUID[])` on the existing `company_id` indexes; no new index. Removed records: see question U1; until answered, `ids` returns what the list returns (not removed).

The comma-separated form is new in this API. It is chosen over a repeated parameter (`?ids=a&ids=b`) because the query extractor (`ApiQuery`, over `serde_urlencoded`) doesn't read repeated keys into a `Vec`; the parsing goes in one helper in `shared_kernel` (owner: kernel owner) used by every route, so the limit and the error are the same everywhere.

### 2.2 party

| Route | Delta |
|---|---|
| `GET /partners` | new filter `ids` (2.1) (Q19) |

Permissions unchanged: `partner:read` or owner. Module doc: add `ids` to the list filters of Partner.

### 2.3 inventory

| Route / DTO | Delta | Q |
|---|---|---|
| `GET /products`, `GET /harvests` | new filter `ids` (2.1) | Q19 |
| `GET /movements`, `GET /stock-balances` | new filter `own_stock` (bool). `own_stock=true` keeps only the company's own stock (`owner_id IS NULL`), with the same meaning `owner_id` has on each route (for movements, a movement with a line in the own stock). `own_stock=true` together with `owner_id` is 422 `invalid` with field `own_stock`. `own_stock=false` or absent: no filter. | Q23 |
| `MovementData` | new field `reversed_by: Uuid \| null`: the id of the `Reversal` whose origin is this movement (`origin = 'reversal' AND origin_id = movement.id`, unique), `null` when not reversed. Filled in `get` and `list` by a `LEFT JOIN` on the movements table, served by the existing unique index `movements_reversal_key (origin_id) WHERE origin = 'reversal'`; no migration. | Q24 |
| `MovementData.origin`, query `origin` | `ToSchema` enum (2.8) | Q40 |
| `ProductData.category`, `.unit`, `HarvestData.crop`, and their bodies and filters | `ToSchema` enums where the module doc defines a closed set (2.8); `subcategory` stays `string`, since its values depend on the category (catalog: design Q20, not decided here) | Q40 |

Module doc: add the filters and `reversed_by` to the movement and balance lists.

### 2.4 audit

| Route | Delta | Q |
|---|---|---|
| `GET /request-records` | new filter `request_id` (UUID). New index on `audit.request_records (request_id)` in a new `audit` migration; the table is partitioned by month, so the index is created on the parent (it cascades to the partitions), following "Changing what is already in production" in `backend/CLAUDE.md` if `audit` is in production by then. The frontend also sends `from`/`to` around the change record's `occurred_at`, so partitions are pruned. | Q28 |
| `ChangeRecordData`, `RequestRecordData` | actor's name: **waits for U2** | Q27 |

Module doc: add `request_id` to the request record list filters and the index to the tables section.

### 2.5 finance

| Route / DTO | Delta | Q |
|---|---|---|
| `GET /titles` | new filter `ids` (2.1) | Q42 |
| `GET /titles` | new filter `origin_id` (UUID). With `origin` it finds an operation's title (`(origin, origin_id)` is unique among titles not removed, and has an index); alone, it matches any origin. | Q44 |
| `SettlementData` | new field `direction` (`in` for a receivable's baixa, `out` for a payable's), the direction of the transaction it created, so the list can sign the total without reading the title. Title description and partner come through `GET /titles?ids=` under `title:read`, so a member without `title:read` doesn't read them through settlements. | Q42 |
| `TransactionData.category_id`, `GET /transactions?category_id` | for `origin = settlement`, `category_id` is the settled title's category (join `settlements` → `titles`), as the category report already counts it; the `category_id` filter matches those transactions too. A transfer's stays `null`. Storage doesn't change (the `CHECK` that only `manual` stores `category_id` stays). | Q43 |
| `SaleData` | new read-only fields `source` (`exit` / `transfer`, `ToSchema` enum) and `occurred_at` (date-time), already stored. A `pending` sale with `source = transfer` is one waiting for a lousa in effect at `occurred_at`. The module doc's "Neither is in the API" (tables section) is updated in the same change; no rule changes. | Q46 |
| `PurchaseData` | new field `rejection_code: string \| null`: the `code` of the `PurchaseRejected` that canceled (or reverted) the purchase (`insufficient_stock`, `invalid_quantity`, `product_not_found`, `owner_not_found`, `harvest_not_found`, ...), `null` otherwise. New nullable column `finance.purchases.rejection_code`, written by the `PurchaseRejected` subscriber in the same transaction; additive migration (or the wave 2 first migration, if it is still unreleased, as decision c of wave 2 did). Purchases canceled before it keep `null`. The text the screen shows is U4. | Q47 |
| every enum-valued field and filter | `ToSchema` enums (2.8) | Q40 |
| `GET /titles?status`, installment `status`, `GET /freights?from&to` | no change: documented (2.6, 2.7) | Q41, Q50 |

Module doc: add the filters and fields above to Title, Settlement, Transaction, Sale, and Purchase.

### 2.6 Q41: title status filter and installment status (contract fix, no code change)

The module doc is canonical and the code follows it; only `wave-2-contract.md` was silent, and the two "open"s read alike:

- `InstallmentData.status` is `open` (nothing settled), `partial`, or `settled`; `overdue` is a separate boolean (not settled and `due_on` before today, Brasília). So "Parcial" is a status and "Vencida" is a flag that can be on an `open` or `partial` installment.
- `GET /titles?status=` is about the title: `open` = the title has an installment not fully settled (`next_due_on IS NOT NULL`), so it **includes** partially settled and overdue titles (design option a); `overdue` = an installment not fully settled is past due (`next_due_on < today`); `settled` = all settled.

`wave-2-contract.md` section 6 now says this.

### 2.7 Q50: freight period (contract fix)

`GET /freights?from&to` filters `created_at` (when the freight was recorded), date-times with offset, `[from, to)`, as the code does (`freight_repository.rs`) and as the index `(company_id, created_at DESC, id DESC)` serves. The module doc only says "a period"; `wave-2-contract.md` now names the column. A trip date is a new field: question U3.

### 2.8 Q40: enums in `openapi.json`

Every field and query parameter whose values are a closed set in its module doc is declared as a `ToSchema` enum (`#[derive(ToSchema)]` with `#[serde(rename_all = "snake_case")]`, values exactly the stored ones), as `MovementKind` already is. The JSON on the wire doesn't change.

| Module | Fields (response, body, and filter alike) |
|---|---|
| finance | `AccountData.kind` (and bodies), `CategoryData.kind` (and body, filter), `TitleData.kind` (and body, filter), `TitleData.origin` (and filter), `InstallmentData.status`, the title list filter `status` (`open` / `overdue` / `settled`), `TransactionData.direction` (and body, filter), `TransactionData.origin`, `PurchaseData.status`, `SaleData.status`, `WithdrawalData.status` (`CommercialStatus`, and their filters), `InputPurchaseData.status` (and filter), `FreightData.terms` (and bodies), `FreightPaymentData.method` (and body), `SettlementData.direction` and `SaleData.source` (new) |
| weighing | `TicketData.direction`, `RegisterTicketBody.direction`, filter `direction` (`TicketStockKind`'s values are not these: a separate `TicketDirection` `inbound` / `outbound`), `TicketData.stock_status` (and filter), `partner_type` in `TicketParticipantData`, `ParticipantBody`, `ParticipantAliasData`, and the filters (reuse the existing `PartnerType` schema) |
| inventory | 2.3 |

- **Query parameters keep today's parsing.** A filter is read as text and validated by the module (today `stored_enum!` answers 422 `invalid` with a pt-BR message, e.g. "Situação inválida: use open, overdue ou settled."); only its OpenAPI schema becomes the enum (`#[param(value_type = ...)]` or `schema(...)`). Switching the extractor to the enum type would turn that 422 into a 400 from the deserializer, a behavior change the frontend doesn't need.
- `RequestRecordData.method` stays `string` (an HTTP method as recorded); `ChangeRecordData.action` and `entity` stay `string` (open sets, new values come with every feature).
- Owner of `openapi.json`: the `app` developer regenerates it after the modules change; a test (or the existing check) fails when the file is stale.

### 2.9 No change

- **Q45 (running balance per transaction):** the designer recommends it later, with reconciliation; no contract now. It is a feature for the backlog (`product-owner`), not a gap.
- **Q51 (finance settings, API side):** `GET /finance/settings` (any member) and `PATCH /finance/settings` (owner only) already serve the screen; route and menu are frontend decisions. Showing the menu only to the owner needs the owner flag of design Q1/Q10, which is a slice 0 gap of its own.
- **`board_price_missing`:** the code is in `wave-2-contract.md`'s rule codes but its text was missing from question 2's table; the module doc gives it ("Não há lousa de {produto} em vigor nesse momento."). Added to the contract.

### 2.10 Who does what

| Module | Owner of the change | Deltas |
|---|---|---|
| shared_kernel | kernel owner | `ids` list parser (2.1) |
| party | `backend-dev` | `GET /partners?ids` |
| inventory | `backend-dev` | `GET /products?ids`, `GET /harvests?ids`, `own_stock` on movements and balances, `MovementData.reversed_by`, enums |
| audit | `backend-dev` | `GET /request-records?request_id` + index migration |
| finance | `backend-dev` | `GET /titles?ids&origin_id`, `SettlementData.direction`, transaction category for baixas, `SaleData.source`/`occurred_at`, `PurchaseData.rejection_code` + column, enums |
| weighing | `backend-dev` | enums |
| app | `backend-dev` (app owner) | regenerate `openapi.json` after the above |

The modules don't share files (except the kernel helper, which goes first), so party, inventory, audit, finance, and weighing can go in parallel; `app` last. Each goes through `backend-qa`.

## 3. Questions for the user

**U1 (Q19). Should `?ids=` return removed partners, products, and harvests?** History screens (movements, balances, tickets, operations) show records that may have been removed since; without them the cell says "Não encontrado".
- (a) Yes, all three, with `deleted_at` set, so the screen shows the name and "(excluído)". A removed partner's name (personal data) stays readable by whoever has `partner:read`, until the partner is purged (then the record is gone).
- (b) Only products and harvests (no personal data); a removed partner shows "Parceiro excluído".
- (c) None: "Não encontrado".

Recommendation: **(a)**. A removal is soft precisely so history keeps making sense; the data is kept anyway, and the purge (LGPD erasure) still removes it.

**U2 (Q27). Actor's name in the audit screens.** Today the records carry only `actor_id`; names come from `GET /members` (needs `member:read`) and `GET /integration-keys`, and former members aren't listed.
- (a) `audit` stores `actor_name` at record time (as it was then), anonymized on `UserPurged`. New personal data in every record, kept forever (records are never deleted).
- (b) The API resolves the name when reading: `actor_name` filled from `party` (users who are or were members of the company) and `auth` (integration keys, including revoked ones), the current name; `null` for a purged user or `System`. No new stored personal data; anyone with `change_record:read` / `request_record:read` sees the names of the actors, even without `member:read`.
- (c) No change: the screen shows the name when it can read it, else "Membro"/"Ex-membro" + short id.

Recommendation: **(b)**. Who did what is the point of the audit, and reading the audit is already a sensitive permission; (b) adds no stored personal data and respects the purge. It needs a port in `audit` (a name directory, `app` adapter over `party` and `auth`) and `party` keeping former members' names findable.

**U3 (Q50). Should a freight have a trip date?** The list filters by when it was recorded (`created_at`). A freight with a ticket happens at the ticket's date; one without a ticket may be recorded days later.
- (a) No: filter by when it was recorded (today's behavior).
- (b) Yes: a `trip_on` date, defaulting to the ticket's `second_weighing_at` date (Brasília) or today, editable; the filter moves to it (date mode, both inclusive). A new field and a new rule in the finance doc.

Recommendation: **(a)** for v1; (b) if users file freights late in practice.

**U4 (Q47). Texts for why a purchase was canceled.** With `rejection_code` in the API, the screen needs a pt-BR text per code. Proposed (joins question 2 of `wave-2-contract.md`):

| Code | Proposed text |
|---|---|
| `insufficient_stock` | A compra foi cancelada: o produtor não tinha esse grão no estoque quando ela foi registrada. |
| `invalid_quantity` | A compra foi cancelada: a quantidade é inválida. |
| `product_not_found` | A compra foi cancelada: o produto não existe mais no estoque. |
| `owner_not_found` | A compra foi cancelada: o produtor não está mais cadastrado. |
| `harvest_not_found` | A compra foi cancelada: a safra não existe mais. |
| any other | A compra foi cancelada pelo estoque. |

Recommendation: approve as written, or rewrite.
