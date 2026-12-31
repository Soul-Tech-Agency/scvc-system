# ADR 0002: Links between companies and the cross-company balance read

**Status:** accepted (2026-10-27, user; Q-1 (a)); slice 1 built, slice 2 server built, its screen not built · **Author:** Software Architect · **Backlog:** #61 (slice 1 the link, slice 2 the balance); #50 reuses the link later · **Behavior spec:** [farm-balance-at-grain-merchant](../product/features/farm-balance-at-grain-merchant.md) (Product Owner; its AC-1 to AC-15 are referenced below) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-27 (#61 Q1 to Q5, all option (a))

Rules this proposal keeps: [boundaries and ports](../../backend/docs/events-and-queries.md), [authorization](../../backend/docs/authorization.md), [http](../../backend/docs/http.md), [gateways and audit](../../backend/docs/gateways-and-audit.md), [production data](../../backend/docs/production-data.md), [party, company links](../../backend/crates/party/docs/company-links.md), [inventory, transfer between companies](../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-between-companies).

## Context

A farm (`Farm`) stores its grain at a cerealista (`GrainMerchant`), where the farm is a partner and its grain is that partner's stock balance. The user decided (2026-10-27) that the owner of the cerealista, who is also a member of the farm, links the farm company to its partner record in the cerealista, and that a member of both companies then reads, from the farm, that partner's balance. Today the only read outside the active company is `inventory`'s transfer between companies, which checks membership in the other company through `MembershipDirectory` and then reads its own tables with the other company's id.

Facts that shape the design:

- `party` owns companies (with their `document` and `kind`), members, and partners (with their `document`): every check the link needs at creation is in `party`'s own tables.
- `inventory` owns harvests, products, and balances, of both companies: the slice 2 read is all `inventory` data, except the link and the membership.
- The farm's harvest position has no route: the screen composes existing reads (see The farm's harvest position in `crates/finance/docs/harvest-position.md`).
- A module never depends on another module; `app` wires ports to queries.

## Decision drivers

1. Company isolation: nothing of the cerealista crosses but the linked partner's own balance quantity (AC-14), inbound tickets, and exits (the last two by the amendment of 2026-12-31), never a buyer, a price, a plate, or a driver, and only to a user who is a member of both with the permission (AC-10).
2. Reuse the transfer's pattern (membership check in the usecase through a port, then the module's own tables with the other company's id), so there is one way to read across companies.
3. No new event, no copy of data across companies, no cache: reads stop at once when a link or a membership goes away (AC-6).
4. Additive storage only.

## Decision 1: where the link lives

| Option | For | Against |
|---|---|---|
| **A. `party`** | Owns both companies, their documents and kinds, the members, and the partner: the create usecase checks everything in its own tables, in one transaction, with foreign keys. Purges (partner, company) are `party`'s own usecases, so deleting links needs no event. | `party` grows one small table. |
| B. `inventory` | Next to the balance it serves. | Needs ports to `party` for documents, kinds, members, and partners, and an event for every purge; and #50 reads `weighing`, not `inventory`. |
| C. A new module | — | A module for one table and three usecases. |

**Decision: A.** `party` holds `CompanyLink` and exposes one public query for the modules that read through it.

## Decision 2: the link (slice 1)

### Entity `CompanyLink` (`party`)

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| farm_company_id | `Uuid` | a company of kind `Farm`, not removed |
| grain_merchant_company_id | `Uuid` | the active company at creation, of kind `GrainMerchant` |
| partner_id | `Uuid` | a partner of the cerealista, not removed, whose `document` equals the farm company's `document` |
| created_by | `Uuid` | the user who created it |
| created_at | `DateTime<Utc>` | set in `new` |

No `version` (it never changes) and no `deleted_at`: `remove` deletes the row; the audit keeps its history.

### Usecases

| Usecase | Who can | Rules |
|---|---|---|
| `register` | a user (`caller.require_user()`) who is owner of the active company (`actor.require_owner()`) | the active company is the cerealista; checks, in this order: the user is a member (any role, not removed) of `farm_company_id`, else `Forbidden` (also for a farm id that doesn't exist, so the answer never tells whether a company exists); the kinds (`invalid_company_kind`); the partner exists in the active company and isn't removed (`NotFound("partner")`); the documents (`link_partner_not_company`); the pair is new (`company_link_exists`, also from the unique index under a race) |
| `list` | any member of the active company | the links where the active company is either side, ordered `created_at DESC, id DESC`, standard pagination |
| `remove` | a user who is owner of the active company, which must be one of the link's sides (`NotFound` otherwise) | deletes the row |

An integration key is never owner and `System` fails `require_user`, so both get 403 (AC-3).

**Audit in both companies (AC-1, AC-6):** each write records two `ActionPerformed`, `party.company_link.create` / `.remove`: the one `ActionPerformed::new(actor, ..)` builds, and a copy with `company_id` set to the other side (the field is public; no kernel change). `subject_ids`: `[partner_id]` on the cerealista's record only; the farm's record carries no partner. No personal field (ids only).

**Purges (AC-7):** the partner `purge`, and the company purge of either side, delete that partner's or company's links in the same transaction (`party` usecases; the table's foreign keys are `ON DELETE CASCADE` as a safety net). A partner removed (`remove`) keeps the link; reads report it (Decision 3).

### Table (new, additive)

`party.company_links`: `id UUID PK`, `farm_company_id UUID NOT NULL REFERENCES party.companies ON DELETE CASCADE`, `grain_merchant_company_id UUID NOT NULL REFERENCES party.companies ON DELETE CASCADE`, `partner_id UUID NOT NULL REFERENCES party.partners ON DELETE CASCADE`, `created_by UUID NOT NULL`, `created_at TIMESTAMPTZ NOT NULL`; `UNIQUE (farm_company_id, grain_merchant_company_id)`; index on `grain_merchant_company_id`; `CHECK (farm_company_id <> grain_merchant_company_id)`.

### API (slice 1)

`POST /company-links` (active company: the cerealista) → 201

```json
{ "farm_company_id": "0192…", "partner_id": "0192…" }
```

`GET /company-links?page=1&per_page=20` → 200 `{ "data": [CompanyLink], "meta": { "page", "per_page", "total" } }`

`DELETE /company-links/{id}` → 200 `{ "data": CompanyLink }`

`CompanyLink`, as the active company sees it:

```json
{
  "id": "0192…",
  "farm": { "id": "0192…", "name": "Fazenda Boa Vista" },
  "grain_merchant": { "id": "0192…", "name": "Cerealista Central" },
  "partner": { "id": "0192…", "name": "Fazenda Boa Vista" },
  "partner_removed": false,
  "created_at": "2026-10-27T13:00:00Z"
}
```

`partner` is `null` when the active company is the farm (AC-8: only the cerealista's name crosses); `partner_removed` is the state of the farm's own record and is shown on both sides.

| Code | Status | Message |
|---|---|---|
| `forbidden` | 403 | as today |
| `invalid_company_kind` | 422 | O vínculo liga uma fazenda a uma cerealista. |
| `link_partner_not_company` | 422 | O cadastro escolhido na cerealista não tem o documento da fazenda. |
| `company_link_exists` | 409 | Esta fazenda já está vinculada a esta cerealista. |
| `not_found` | 404 | the partner, or a link not of the active company |

The screen picks the farm from the user's own companies of kind `Farm` (what `/me` already answers) and the partner from `GET /partners` of the cerealista.

### Public query

`find_company_links_of_farm(farm_company_id) -> Vec<CompanyLinkSummary>`: `link_id`, `grain_merchant_company_id`, `grain_merchant_name`, `partner_id`, `partner_removed`; only links whose two companies aren't removed. Used by `inventory` (slice 2) and, later, `weighing` (#50), through their own ports.

## Decision 3: the balance read across companies (slice 2)

| Option | For | Against |
|---|---|---|
| **A. An `inventory` route, active company the farm** | Harvests, products, and balances of both companies are `inventory`'s own tables, so it repeats the transfer's pattern exactly: membership through `MembershipDirectory`, then its own tables with the cerealista's id. Only one new port (`CompanyLinkDirectory`). | The farm's position screen composes a third read. |
| B. A `finance` route (the harvest position) | The block sits on that screen. | `finance` would need the link, the membership, the cerealista's harvests, and the partner's balances through four ports, to forward data it doesn't own. |
| C. A copy of the balance pushed to the farm by events | Fast reads. | Data of the cerealista stored in the farm, stale after a link or membership ends, and an event stream for one number. |

**Decision: A.** `finance` changes only its doc: the farm's harvest position composes this read too.

### Usecase `inventory` `balances at grain merchants` (read only)

Active company: the farm. Who: owner or `stock_balance:read` in the farm (Q-1 (a), user, 2026-10-27), and a user (see the amendment of 2026-11-27 below). Request: `harvest_id`, a harvest of the farm (`NotFound("harvest")` otherwise).

1. `CompanyLinkDirectory.links_of_farm(actor.company_id())` (`app`: `party::find_company_links_of_farm`). No link: `lines: []`.
2. Per link, the line's `status`, the first that applies:
   - `forbidden`: `MembershipDirectory.allows(grain_merchant_company_id, user_id, "stock_balance:read")` is false (owner passes). Nothing else is read for that line.
   - `partner_removed`: the link's partner is removed (nothing read).
   - `no_matching_harvest`: no harvest of the cerealista, not removed, of the farm harvest's crop, whose dates overlap it, and of the same season when both have one.
   - `ok`.
3. For `ok`: the sum, per matching harvest, of the partner's balances in the cerealista (`company_id` = the cerealista, `owner_id` = the link's `partner_id`, never one from the request) of the cerealista's `Grain` products of that crop, read from `inventory`'s own tables after the check in 2.

Nothing is written in either company and no `ActionPerformed` is recorded (a read). The line carries only the cerealista's id and name (from the link), its matching harvests' names and dates, and quantities: no product, movement, ticket, price, value, or other partner (AC-14).

### API (slice 2)

`GET /stock-balances/at-grain-merchants?harvest_id={farm's harvest}` → 200

```json
{
  "data": {
    "lines": [
      {
        "link_id": "0192…",
        "grain_merchant": { "id": "0192…", "name": "Cerealista Central" },
        "status": "ok",
        "harvests": [ { "name": "Soja 25/26", "starts_on": "2025-09-01", "ends_on": "2026-08-31", "quantity": 3000000000 } ],
        "quantity": 3000000000
      },
      { "link_id": "0192…", "grain_merchant": { "id": "0192…", "name": "Armazém D" },
        "status": "forbidden", "harvests": [], "quantity": null }
    ],
    "quantity": 3000000000
  }
}
```

Quantities in grams, as every balance; the screen shows sacas of 60 kg, rounded on screen only (AC-15). `quantity` is `null` unless `status` is `ok` (`no_matching_harvest` answers 0); the top `quantity` sums the `ok` lines. The screen's texts per status: `forbidden` AC-10, `no_matching_harvest` AC-13, `partner_removed` AC-7; `lines: []` shows AC-11's text to the farm's owner only (the screen knows the member's role).

### Ports

| Module | Port | Method | `app` implements it with |
|---|---|---|---|
| `inventory` | `CompanyLinkDirectory` (new) | `links_of_farm(farm_company_id) -> Vec<CompanyLinkSummary>` | `party::find_company_links_of_farm` |
| `inventory` | `MembershipDirectory` (exists) | `allows(company_id, user_id, permission)` | `party::find_membership` (unchanged) |

## Shared changes and sequencing

- `shared_kernel`: none (no new event, no new value object).
- `app` (one integration task, after `party` slice 1): the `CompanyLinkDirectory` adapter for `inventory`; mount nothing new (each module's router already is); regenerate `openapi.json`. Frontend integration: regenerate `src/lib/api/schema.ts`; a navigation entry for the links screen if the designer puts it in the menu.
- Sequencing: slice 1 is `party` only (backend) and then its screen; slice 2 is `inventory` + the `app` adapter, after slice 1 and #58 slice 2. Slice 2's backend can start in parallel with slice 1's frontend: its only dependency is the query's signature above.
- Data export: `party`'s `export_company` adds `vinculos_entre_companhias.csv` (id, farm id, cerealista id, the other company's name, partner id (empty on the farm's side), created at), in both companies' exports.

## Consequences

- One more read outside the active company in `inventory`; its doc's sentence "the only ones outside the active company" changes to name it.
- A user who leaves the cerealista, loses `stock_balance:read` there, or whose link is removed stops seeing the balance on the next read, with no event.
- #50 reuses `find_company_links_of_farm` through a `weighing` port, with the same membership pattern.

## Validation expectations

- `party`: unit tests for every `register` branch (AC-1 to AC-5), both audit records, `remove` from either side, purges deleting links, list shapes from each side (AC-8).
- `inventory`: tests with fakes that a line never reads balances before the membership check, that the owner id is always the link's, and that another partner's balance in the same harvest never counts (AC-14).
- `security-qa`: the cross-company read and the 403 on a non-existent farm id.

## Decisions accepted (user, 2026-10-27)

- **Q-1 Permission in the farm for the block:** (a) owner or `stock_balance:read` in the farm, the same as in the cerealista. Rejected: (b) `contract:read`; (c) membership only.
- The rest of this ADR, as written.
- **Amendment (provisional, Maestro, 2026-10-27, slice 1 security L-1 to L-3):** on the cerealista's side `partner` is `null` for a member without `partner:read`; the farm's audit copy carries no `partner_id` in `before`/`after`; `list`, `find_by_id` and the export leave out links to a soft-deleted company.
- **Amendment (proposed, waiting for the user, slice 2):** (1) the status `document_mismatch`, after `partner_removed`: the partner's document is compared with the farm's on every read and, when they differ, no harvest or balance is read and `quantity` is `null`; (2) each item of `harvests` also has `starts_on` and `ends_on`, because a matching harvest counts whole even when the dates overlap in part; (3) a balance below zero is shown and summed as negative; (4) the operation is `closed` to the assistant. The port gains `partner_is_the_farm(farm_company_id, link)`.
- **Amendment (slice 2, from the user's decision of 2026-11-27):** an integration key or `System` gets 403 `forbidden` on the whole read, instead of a `forbidden` line per link as first written in step 2 of Decision 3: that later decision denies the list of links to a key (`backend/crates/party/docs/company-links.md`), and this read would show the same links. The items of `harvests` carry no id: no screen needs it.
- **Amendment (2026-12-31, backlog #161 and the harvest record's tickets):** two more reads cross through the link, on the pattern of Decision 3 (the partner from the link, a user, membership in the cerealista on every read, closed to the assistant, nothing copied but the inbound ticket a person picks in a colheita: its code, day and weights become the farm's own record, and stay there when the link is removed). (1) `inventory` `GET /movements/at-grain-merchants`: the farm's own grain that left there, with `movement:read` in both companies, and the ticket's code with `ticket:read` there; a link with another document answers `document_mismatch`, as the balance does (spec [farm-grain-notice](../product/features/farm-grain-notice.md)). (2) `farming`'s list of the farm's inbound tickets there (user, 2026-12-29, FAZ-20; `backend/crates/farming/docs/harvest-records.md`), with `ticket:read` there: a link with another document answers `document_mismatch` too, with no ticket. The three screens (balance, exits, choice of a ticket) say the same sentence in that case (default, told to the user on 2026-12-31).
