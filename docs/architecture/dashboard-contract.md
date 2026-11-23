# Home dashboard contract (#27)

What `inventory`, `finance`, `weighing`, `party`, a new `dashboard` module, `app`, and the frontend promise each other for the home dashboard, so the designer, two backend developers, and the frontend can work in parallel. Read against main `12f49275` (`backend/openapi.json` and the code).

The rules stay where they are: the feature spec [home-dashboard.md](../product/features/home-dashboard.md) (AC-1 to AC-45, decisions Q1 to Q20), [negative-grain-balance.md](../product/features/negative-grain-balance.md) AC-12, the stock card's screen spec [dashboard.md](../../frontend/docs/design/screens/home/dashboard.md), and the module docs ([inventory](../../backend/crates/inventory/CLAUDE.md), [finance](../../backend/crates/finance/CLAUDE.md), [weighing](../../backend/crates/weighing/CLAUDE.md), [party](../../backend/crates/party/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md)). Every convention of [slice-0-contract.md](slice-0-contract.md), [wave-1-contract.md](wave-1-contract.md), and [wave-2-contract.md](wave-2-contract.md) holds (SQL from constants, runtime `FromRow` queries with `#[sqlx::test]` tests, `persistent(false)`, `company_id` in every query, schema names unique across the workspace).

Every change here is **additive**: new routes, new tables in a new schema, a new event type, a new partial index, a filter that accepts more values than before. No column, value, or response shape that exists today changes, so nothing needs the user's approval under "Changing what is already in production" (`backend/CLAUDE.md`).

## 1. Decisions

| # | Decision | Why |
|---|---|---|
| D1 | **No cross-module `GET /dashboard` for the numbers.** Each source is one summary route of its own module: `GET /tickets/summary` (`weighing`), `GET /titles/summary` (`finance`), `GET /stock-balances/summary` (`inventory`); account balances stay on `GET /accounts`. | AC-43 and the boundary rules: the permission and the company kind are checked by the module that owns the data, a source the member can't see answers 403 (or 404) without touching the others (AC-6, AC-7), and `app` keeps no business logic. A composite read would need three ports, one permission check per part, and partial-failure handling on the server. |
| D2 | **The member's own membership is `GET /me/membership`** in `party`, with the active company (`X-Company-Id`). It returns the role, the **effective** permissions, and the company's kind. | Q8 (party, The member's own membership). `party` already holds the memberships, the permission catalog, and each permission's company kinds (board question 36). It also answers design Q1/Q10 for the whole frontend (menus and buttons). |
| D3 | **The frontend gates every card, menu, and request by permission only, never by company kind.** The effective permissions exclude those that don't apply to the company's kind, so a `Farm` never holds `ticket:read`, not even its owner. | AC-3, AC-4 hold with one rule. If the rules review B3.14 (scale as a module per company, PENDENTE) is decided for (a), only `party`'s "effective" computation changes (kind → enabled modules); the frontend and this contract don't. |
| D4 | **A new module `dashboard`** keeps the saved layouts (each member's per company, and the company default), as Q20 decided. It stores only the layout: no metric value ever goes through it. | Q20; AC-41 (a missing input's value never reaches the browser) holds because values come only from the summaries the member may read. |
| D5 | **The built-in default layout lives in the frontend**, not in the backend. When neither the member nor the company has a saved layout, `GET /dashboard` says so (`source: none`) and the frontend renders its built-in layout. | It is a screen artifact designed by `ux-ui-designer`; changing it never needs a migration or a release of the API. Slice A (fixed dashboard) then needs no `dashboard` module at all. |
| D6 | **Formulas and charts are computed in the browser** over the summaries, with exact decimals (AC-42). The backend stores a formula as a parsed expression tree (section 6.3), never as text to evaluate. | AC-43; the backend never parses or evaluates user formulas, and a stored formula is unambiguous for any later frontend version. |
| D7 | **No server-side cache in v1.** Each summary is one or two indexed queries (section 7); the responses carry `Cache-Control: no-store`. | Data is per company and per permission; a 5-minute refresh per open tab (Q9) is cheap with the indexes below. Revisit only with measurements. |

## 2. Routes

| Route | Module | Who can | Kinds | Slice |
|---|---|---|---|---|
| `GET /me/membership` | party | any logged-in member of the active company; integration keys: 403 | both | A |
| `GET /tickets/summary` | weighing | owner or `ticket:read` (keys too) | `GrainMerchant` (404 for a `Farm`, by `app`'s gate) | A |
| `GET /titles/summary` | finance | owner or `title:read` (keys too) | both | A |
| `GET /accounts` (exists) | finance | owner or `account:read` | both | A |
| `GET /stock-balances/summary` | inventory | owner or `stock_balance:read` (keys too) | both | A |
| `GET /dashboard` | dashboard | any member (user); keys: 403 | both | B |
| `PUT /dashboard` | dashboard | any member (user); keys: 403 | both | B |
| `DELETE /dashboard` | dashboard | any member (user); keys: 403 | both | B |
| `GET /dashboard/default` | dashboard | owner only | both | B |
| `PUT /dashboard/default` | dashboard | owner only (Q19) | both | B |
| `DELETE /dashboard/default` | dashboard | owner only | both | B |

- The summaries are `GET /<resource>/summary`. axum 0.8's router gives the static segment priority over `/{id}`, so `/tickets/summary` never reaches the `get` handler. Another method on `/tickets/summary` answers 405, as any known route.
- `/dashboard` acts on the logged-in user's layout in the active company, like `/company` and `/me` act on singletons: no id in the path. `PUT` (whole-document replace with a version) is this module's exception to the standard routes; the module's `CLAUDE.md` says so.
- Every route answers the standard error bodies. A summary changes nothing, records no `ActionPerformed` (AC-44), and is recorded by the request audit like any `GET`.
- Each summary response carries `date` (today in Brasília, `America/Sao_Paulo`) and `as_of` (the server time of the read, date-time with offset). The frontend shows "Atualizado às HH:MM" from the oldest `as_of` on screen (AC-26) and never computes "today" itself.

## 3. `GET /me/membership` (party, slice A)

```json
{
  "data": {
    "company_id": "0193…",
    "company_name": "Cerealista Boa Safra",
    "company_kind": "grain_merchant",
    "role": "restricted",
    "permissions": ["stock_balance:read", "ticket:read", "title:read"]
  }
}
```

- Usecase `GetOwnMembershipUseCase` (`usecases/member/get_own.rs`), `handle(&Actor)`: refuses an integration key or `System` with `UseCaseError::Forbidden("user")` (Q8: keys don't use it); reads the caller's own membership and the active company from `party`'s own repositories, filtered by `actor.company_id()` and `actor.user_id()`. No `member:read` needed: it reveals only what the caller already holds.
- `permissions` is the **effective** set, sorted: for a `restricted` member, the stored permissions that are in the catalog and whose module serves the company's kind; for an `owner`, every catalog permission whose module serves the company's kind. Invariant (tested): for every permission `p` of the catalog, `p ∈ permissions` exactly when a request of this member that requires `p` passes both `actor.require(p)` and `app`'s company-kind gate. Reuse the filter `find_membership` applies on load, so the two never drift.
- `company_kind` and `role` reuse the existing `CompanyKind` and `MemberRole` schemas. New schema `OwnMembershipData`.
- Without `X-Company-Id`, or for a company the user isn't a member of, the middleware answers as for any company route (400 / 403).
- No migration, no event, no change to `party`'s router signature (it already receives the catalog and the kinds).
- Frontend: read once per active company (query key includes `company_id`), refetched with the dashboard's refresh and after any 403. A 403 on a summary means the permissions changed: refetch `GET /me/membership` and drop the cards of that source (AC-6).

## 4. Summaries (slice A)

Quantities are integers in the API's units: stock in **grams**, scale weights in **whole kg** (as `TicketData`), money in **cents**. Conversion to sacas (60 kg, one decimal) and tons (one decimal) is display only (Q4).

### 4.1 `GET /stock-balances/summary` (inventory)

```json
{
  "data": {
    "date": "2026-11-23",
    "as_of": "2026-11-23T14:05:12-03:00",
    "products": [
      { "product_id": "0193…", "product_name": "Soja", "total": 147000000, "own": 114000000, "partners": 33000000, "partners_owing": -12000000 }
    ]
  }
}
```

- `SummarizeStockUseCase` (`usecases/stock_balance/summary.rs`), `actor.require("stock_balance:read")`. No query parameters.
- One row per **`Grain` product not removed**, ordered by `product_name, product_id`. `total`, `own` (`owner_id` `NULL`), `partners` (every other owner) are net sums of the balances, so a negative balance lowers them; `partners_owing` is the sum of the partners' balances below 0 (0 or less). All harvests and sem safra together; balances of removed harvests excluded (none can exist: `HAS_STOCK` blocks removing a harvest with stock).
- **Products whose balances are all zero, or that have no balance, are returned with zeros.** The frontend hides them in lists and charts (AC-20, board question 21) and shows 0 on a card over that one product; a product **absent** from the response was removed (or isn't grain), which is how the card knows to show "Este dado não existe mais." (Q17). The inventory doc's `summary` line ("Products with all balances zero ... don't appear") is aligned in the same change: the visible behavior of AC-20 doesn't change, only where the zero rows are filtered. `product_name` is the company's product name, not personal data.
- Not paginated: one row per grain product of the company (tens, at most a few hundred). It is a summary, not an entity `list`; the module doc names it as the exception.
- SQL: the sketch of [negative-grain-balance-db.md](negative-grain-balance-db.md) section 5.4, driven from `products` so zero products appear:

```sql
SELECT p.id AS product_id, p.name AS product_name,
       coalesce(sum(b.quantity), 0)::BIGINT                                                    AS total,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NULL), 0)::BIGINT                  AS own,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL), 0)::BIGINT              AS partners,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0)::BIGINT AS partners_owing
FROM inventory.products p
LEFT JOIN inventory.stock_balances b ON b.company_id = p.company_id AND b.product_id = p.id
WHERE p.company_id = $1 AND p.category = 'grain' AND p.deleted_at IS NULL
GROUP BY p.id, p.name
ORDER BY p.name, p.id
```

- Rules review: B3.12 (grain sem safra, PENDENTE) proposes a "Grão sem safra" figure here. If decided, it is a new field per product (additive); nothing in this shape blocks it. Not built now.

### 4.2 `GET /tickets/summary` (weighing)

```json
{
  "data": {
    "date": "2026-11-23",
    "as_of": "2026-11-23T14:05:12-03:00",
    "inbound":  { "count": 31, "net_weight_kg": 912340 },
    "outbound": { "count": 9,  "net_weight_kg": 270100 },
    "third_party": { "count": 2 },
    "by_product": [
      { "product_id": "0193…", "product_name": "Soja",
        "inbound": { "count": 20, "net_weight_kg": 600000 }, "outbound": { "count": 9, "net_weight_kg": 270100 } },
      { "product_id": null, "product_name": null,
        "inbound": { "count": 1, "net_weight_kg": 28000 }, "outbound": { "count": 0, "net_weight_kg": 0 } }
    ],
    "needs_attention": { "awaiting_links": 3, "rejected": 1 }
  }
}
```

- `SummarizeTicketsUseCase` (`usecases/ticket/summary.rs`), `actor.require("ticket:read")`. No query parameters.
- **Today** is `[start of today in Brasília, start of tomorrow in Brasília)` converted to UTC, on `second_weighing_at` (AC-11, AC-13). Removed tickets never count.
- `inbound` / `outbound`: tickets with `third_party = false`, count and sum of `net_weight_kg` (net, not final weight: Q3). `third_party`: the pesagens avulsas of today, count only, out of the weights and out of `inbound`/`outbound` and `by_product` (AC-9, "counted apart"). The screen's "Tickets hoje" is `inbound.count + outbound.count`; whether it also adds the avulsas is the designer's label choice, the data supports both.
- `by_product`: the same non-avulsa tickets grouped by the `inventory` product **currently** linked to the ticket's product alias; a ticket without a product, or whose alias is unlinked, falls in the row with `product_id: null` ("Sem produto vinculado", Q3). Only products with a ticket today appear; a card over a product absent here shows 0. `product_name` comes from the existing `ProductCatalog` port (`inventory::find_products`, products not removed); a linked product removed since gives `product_name: null` with its `product_id` (shown as "Produto excluído"). Ordered by `product_name` (nulls last), then `product_id`.
- `needs_attention`: every ticket not removed with `stock_status` `awaiting_links` or `rejected`, of **any** day (Q5). The link of AC-10 goes to `GET /tickets?stock_status=awaiting_links,rejected` (section 4.5).
- Totals only: no participant, plate, or document (Q10).
- Rules review: B1.1 (discounts into the producer's balance, PENDENTE) doesn't change this card (the feature spec: "o card é da balança, não do estoque"). B3.10 (alert for rejected tickets) doesn't change this read. B3.14: see D3; with (a), `app`'s gate for `weighing` would follow the company's enabled modules instead of its kind, and this route is unchanged.

```sql
-- today's tickets (index tickets (company_id, second_weighing_at DESC, id DESC))
SELECT t.direction, t.third_party, pa.product_id,
       count(*)::BIGINT AS count, coalesce(sum(<net weight as TicketData computes it>), 0)::BIGINT AS net_weight_kg
FROM weighing.tickets t
LEFT JOIN weighing.ticket_products tp ON tp.company_id = t.company_id AND tp.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.company_id = tp.company_id AND pa.id = tp.alias_id
WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND t.second_weighing_at >= $2 AND t.second_weighing_at < $3
GROUP BY t.direction, t.third_party, pa.product_id;

-- needs attention (partial indexes, section 7)
SELECT s.stock_status, count(*)::BIGINT
FROM weighing.ticket_stock s
JOIN weighing.tickets t ON t.company_id = s.company_id AND t.id = s.ticket_id
WHERE s.company_id = $1 AND (s.stock_status = 'awaiting_links' OR s.stock_status = 'rejected')
  AND t.deleted_at IS NULL
GROUP BY s.stock_status;
```

### 4.3 `GET /titles/summary` (finance)

```json
{
  "data": {
    "date": "2026-11-23",
    "as_of": "2026-11-23T14:05:12-03:00",
    "payable":    { "overdue": { "count": 4, "amount": 1834000 }, "due_today": { "count": 1, "amount": 250000 }, "next_7_days": { "count": 6, "amount": 4120000 } },
    "receivable": { "overdue": { "count": 2, "amount": 990000 },  "due_today": { "count": 0, "amount": 0 },      "next_7_days": { "count": 3, "amount": 1500000 } }
  }
}
```

- `SummarizeTitlesUseCase` (`usecases/title/summary.rs`), `actor.require("title:read")`. No query parameters.
- Over the installments not fully settled (`settled < amount`) of titles not removed: `overdue` `due_on < today`; `due_today` `due_on = today`; `next_7_days` `today < due_on <= today + 7`. `count` is the number of installments; `amount` the sum of `amount - settled`, in cents (AC-14, AC-18). Today in Brasília.
- Totals only: no partner, no description (Q10).

```sql
SELECT t.kind,
  count(*) FILTER (WHERE i.due_on <  $2)::BIGINT, coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on <  $2), 0)::BIGINT,
  count(*) FILTER (WHERE i.due_on =  $2)::BIGINT, coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on =  $2), 0)::BIGINT,
  count(*) FILTER (WHERE i.due_on >  $2)::BIGINT, coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on >  $2), 0)::BIGINT
FROM finance.titles t
JOIN finance.installments i ON i.company_id = t.company_id AND i.title_id = t.id
WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND t.next_due_on IS NOT NULL AND t.next_due_on <= $3          -- $3 = today + 7
  AND i.settled < i.amount AND i.due_on <= $3
GROUP BY t.kind;
```

  Every installment counted has `due_on >= next_due_on` of its title, so the filter on `next_due_on` loses nothing and uses the existing index `(company_id, next_due_on, id)`.

### 4.4 Accounts (finance, existing)

AC-15's metrics come from `GET /accounts?per_page=100` (`account:read`), which already returns each account's computed `balance`; the total is the sum in the browser over that one page. A company with more than 100 accounts would need a second page; accepted for v1 (the finance doc already routes this metric through `list`). An account absent from the list was removed: "Este dado não existe mais." (Q17).

### 4.5 Delta for the links (AC-10, AC-25)

| Route | Delta |
|---|---|
| `GET /tickets` | `stock_status` accepts a comma-separated list of values (`awaiting_links,rejected`), combined by OR, at most the 7 values of `TicketStockStatus`; a single value works as today. An unknown value is 422 `invalid`, field `stock_status`, as today. OpenAPI: `stock_status` stays the `TicketStockStatus` enum with `style: form, explode: false` (array). |

Every other link of AC-25 exists: `GET /titles?kind=&status=overdue`, `due_from`/`due_to`; `GET /tickets?from=&to=&direction=&product_id=`; `GET /stock-balances?product_id=&negative=true`; `GET /accounts/{id}`. The frontend hides links to screens not built yet (AC-25).

## 5. Permission and kind matrix

| Source | Metrics | Permission | `Farm` | `GrainMerchant` | Route |
|---|---|---|---|---|---|
| Balança hoje | counts, weights, per product, needs attention | `ticket:read` | never (not in the effective permissions; the route answers 404) | yes | `GET /tickets/summary` |
| Financeiro, títulos | overdue, due today, next 7 days | `title:read` | yes | yes | `GET /titles/summary` |
| Financeiro, contas | each balance, total | `account:read` | yes | yes | `GET /accounts` |
| Estoque | total, own, partners, owing, per grain product | `stock_balance:read` | yes | yes | `GET /stock-balances/summary` |

- The frontend requests a source **only** when `GET /me/membership` lists its permission (AC-3: data never requested). No source at all: the empty state of AC-5, and no "Editar painel".
- Answers per source: 200 → render; 403 → the permissions changed: drop the source's cards and refetch the membership (AC-6); 404 on `/tickets/summary` → treat as 403 (kind); any other error → the card's error state with "Tentar de novo" (AC-6). Each source is its own query, so one slow or failing source never blocks the others (AC-7).
- Integration keys call the summaries with the same permissions (AC-45, Q11); they never call `/me/membership` or `/dashboard`.

## 6. The `dashboard` module (slice B)

### 6.1 Module

- New crate `crates/dashboard`, schema `dashboard`, `COMPANY_KINDS = [Farm, GrainMerchant]`, `PERMISSIONS = []` (no permission: every member owns their layout; the company default is owner-only through `actor.require_owner()`).
- Every usecase receives `&Actor` and first refuses a caller that is not a user (`UseCaseError::Forbidden("user")`): dashboards are for people only (AC-45).
- No ports. Not in `data_export` (Q20: a screen preference, not company data).
- Its `CLAUDE.md` is written from `docs/CLAUDE-module-template.md` with this section and AC-28 to AC-36; the row is added to the Company kinds table of `backend/CLAUDE.md`.

### 6.2 Tables

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE dashboard.member_layouts (
  company_id UUID        NOT NULL,
  user_id    UUID        NOT NULL,
  id         UUID        NOT NULL UNIQUE,
  layout     JSONB       NOT NULL,
  version    INTEGER     NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, user_id)
);
CREATE INDEX member_layouts_user_idx ON dashboard.member_layouts (user_id);

CREATE TABLE dashboard.company_layouts (
  company_id UUID        PRIMARY KEY,
  id         UUID        NOT NULL UNIQUE,
  layout     JSONB       NOT NULL,
  version    INTEGER     NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE dashboard.inbox ( /* the kernel's standard inbox table */ );
```

- Two tables, not one with a nullable `user_id` (Table design: few nullable columns). No foreign keys to other modules. A layout row is a preference, so `reset` and the subscribers delete it (`DELETE`), never soft-delete.
- `id` exists for the audit's `entity_id`.

### 6.3 Layout document (stored JSON, version 1)

```json
{
  "schema_version": 1,
  "cards": [
    { "id": "0193…", "type": "number", "title": "Milho no armazém",
      "x": 0, "y": 0, "w": 3, "h": 2,
      "metrics": [ { "metric": "stock.total", "product_id": "0193…" } ] },
    { "id": "0193…", "type": "bar", "title": null,
      "x": 3, "y": 0, "w": 6, "h": 4,
      "metrics": [ { "metric": "scale.inbound.net_weight", "per": "product" },
                   { "metric": "scale.outbound.net_weight", "per": "product" } ] },
    { "id": "0193…", "type": "formula", "title": "Compromisso estimado",
      "x": 9, "y": 0, "w": 3, "h": 2, "metrics": [],
      "formula": {
        "format": "brl", "decimals": 2,
        "expression": { "op": "mul",
          "left":  { "metric": { "metric": "stock.total", "product_id": "0193…" } },
          "right": { "const": "2.5" } } } }
  ]
}
```

| Element | Shape | Backend validation (422 `invalid`, field `layout`, message "Painel inválido: {onde}.") |
|---|---|---|
| `schema_version` | integer | `1` (a later version adds values; the code reads every older one) |
| `cards` | array | at most 40; `id` a UUID, unique in the layout |
| `type` | `number` / `list` / `bar` / `pie` / `formula` (Q14, Q15) | one of these |
| `title` | string or `null` | trimmed; empty becomes `null`; at most 60 characters (AC-30) |
| `x`, `y`, `w`, `h` | integers on a 12-column grid | `0 <= x`, `1 <= w <= 12`, `x + w <= 12`, `0 <= y <= 500`, `1 <= h <= 24`; overlap is not checked (the grid library places cards) |
| `metrics` | array of metric references | at most 20; `formula` cards have `[]` |
| metric reference | `{ "metric": key, "product_id"?: uuid, "account_id"?: uuid, "per"?: "product" \| "account" }` | `key` matches `^[a-z0-9_]+(\.[a-z0-9_]+){1,4}$`; ids are UUIDs; `per` one of the two. **Keys are not checked against a catalog** and ids are not checked for existence (section 6.4) |
| `formula` | `{ "format", "decimals", "expression" }`, only on `formula` cards | `format` one of `number`, `brl`, `sacas`, `kg`, `t`, `percent` (Q15); `decimals` 0 to 2 |
| expression | `{ "const": "2.5" }` / `{ "metric": <metric reference without per> }` / `{ "op": "add" \| "sub" \| "mul" \| "div", "left": expr, "right": expr }` | at most 50 nodes and depth 10; `const` matches `^-?\d{1,15}(\.\d{1,6})?$` (a decimal string with a dot: the editor turns "2,5" into `"2.5"`; never a JSON number, so no floating point) |

- The editor parses what the user types (AC-37, AC-39: "Fórmula inválida: {onde}" is the editor's, before saving) into this tree and prints the tree back for editing; parentheses are implicit in the tree.
- Request body at most 64 KiB (a `DefaultBodyLimit` on the module's router).
- **Stored JSON rule** (`backend/CLAUDE.md`): the layout is read back by every later version, so fields and values are only added; a new shape is a new `schema_version` that the code reads alongside the old.

### 6.4 Metric keys (owned by the frontend, listed here)

The backend stores keys and never interprets them, so a new metric needs no backend release; the frontend's metric registry (labels, units, permission, which summary field) is the source of truth, and a key it doesn't know (or whose product or account is absent from the summary) shows "Este dado não existe mais." with "Remover card" (Q17). A key is never renamed or reused for another meaning.

| Key | Params | Value (summary field) | Unit shown | Permission |
|---|---|---|---|---|
| `scale.inbound.count`, `scale.outbound.count` | `product_id` or `per: product`, optional | `inbound.count`, `outbound.count` (or per product) | tickets | `ticket:read` |
| `scale.inbound.net_weight`, `scale.outbound.net_weight` | same | `net_weight_kg` | t (kg in the formula editor if the designer prefers; Q15: the unit shown is the unit used) | `ticket:read` |
| `scale.third_party.count` | — | `third_party.count` | tickets | `ticket:read` |
| `scale.needs_attention.count` | — | `awaiting_links + rejected` | tickets | `ticket:read` |
| `finance.{payable,receivable}.{overdue,due_today,next_7_days}.{count,amount}` | — | `titles/summary` | parcelas / R$ | `title:read` |
| `finance.accounts.balance_total` | — | sum of `GET /accounts` balances | R$ | `account:read` |
| `finance.account.balance` | `account_id` or `per: account` | the account's `balance` | R$ | `account:read` |
| `stock.total`, `stock.own`, `stock.partners`, `stock.partners_owing` | `product_id` or `per: product` | `stock-balances/summary` | sacas | `stock_balance:read` |

A formula card whose expression references a metric the member can't read (permission lost, or `scale.*` in a `Farm`) is not computed and shows "Você não tem mais acesso a um dos dados desta fórmula." (AC-41, Q16): the browser never requested that source, so the value can't leak.

### 6.5 Routes and usecases

| Route | Usecase | Behavior |
|---|---|---|
| `GET /dashboard` | `GetDashboardUseCase` | The member's layout if saved (`source: "member"`), else the company default (`source: "company"`), else `source: "none"` with `layout: null` (the frontend's built-in, D5). |
| `PUT /dashboard` | `SaveDashboardUseCase` | Body `{ "layout": …, "version": n \| null }`. `version: null` = the member has no saved copy yet (they edited from the company default or the built-in): insert; if a row already exists, 409. `version: n` = update `WHERE version = n`, `version + 1`; 0 rows = 409. Answers 200 with the saved `DashboardData`. |
| `DELETE /dashboard` | `ResetDashboardUseCase` | "Restaurar padrão" (AC-32): deletes the member's row (none: 200, nothing recorded). Answers 200 with what `GET /dashboard` now returns. |
| `GET /dashboard/default` | `GetCompanyDashboardUseCase` | Owner only. The company default, or `source: "none"`. |
| `PUT /dashboard/default` | `SaveCompanyDashboardUseCase` | Owner only (Q19). Same version rule as `PUT /dashboard`. Members without their own layout see it on their next load (AC-33). |
| `DELETE /dashboard/default` | `ResetCompanyDashboardUseCase` | Owner only. Back to the built-in. |

```json
{ "data": { "source": "member", "layout": { "schema_version": 1, "cards": [] }, "version": 3, "updated_at": "2026-11-23T14:05:12-03:00" } }
```

- `DashboardData`: `source` (`member` / `company` / `none`), `layout` (or `null`), `version` (or `null`), `updated_at` (or `null`). `version` is the version of the row the layout came from; the frontend sends `null` on its first save when `source` isn't `member`.
- **409** (AC-34): `UseCaseError::Conflict { code: "dashboard_changed", message: "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual." }`. For the company default the same code and text. Nothing is written.
- **Audit** (AC-36): `dashboard.layout.save` (before: the previous layout or none; after: the new one), `dashboard.layout.reset` (before only), `dashboard.company_layout.save`, `dashboard.company_layout.reset`; `entity` `layout` / `company_layout`, `entity_id` the row's `id`; member layouts carry the user in `subject_ids` (so `audit` anonymizes them on `UserPurged`); no `personal_fields` (AC-36: metric ids, constants, titles typed by the user).

### 6.6 Deletion (AC-35)

| Event | Subscriber | Effect | Audit |
|---|---|---|---|
| `MemberRemoved` (**new**, section 6.7) | `dashboard.MemberRemoved` | `DELETE FROM dashboard.member_layouts WHERE company_id = $1 AND user_id = $2 AND updated_at <= $occurred_at` | `dashboard.member_removed`, counts only |
| `UserPurged` (exists) | `dashboard.UserPurged` | delete every member layout of the user | `dashboard.user_purged`, counts only |
| `CompanyPurged` (exists) | `dashboard.CompanyPurged` | delete the company's member layouts and default | `dashboard.company_purged`, counts only |

- Idempotent through the inbox. The `updated_at <= occurred_at` guard keeps a layout saved after a re-admission when an old `MemberRemoved` arrives late (events don't arrive in order).

### 6.7 New event `MemberRemoved` (shared_kernel, party)

```rust
pub struct MemberRemoved { pub company_id: Uuid, pub user_id: Uuid }
```

- Published by `party` in the same transaction as member `remove` (by an owner, by `member:delete`, or the member leaving), member `purge`, and user `remove` (`DELETE /me`), once per membership it removes. A purge publishes it only when the membership it purges is still active; purging an already removed membership publishes nothing, since its `remove` already published it, in that `remove`'s transaction (decided 2026-11-23, AC-35: the layout goes with the membership being ended; the earlier remove already published it, and a user re-admitted since keeps their layout). Subscribers are idempotent.
- No personal data; not sensitive. Added to the kernel catalog with the round-trip and exact-JSON tests (payloads are frozen once published). Today only `dashboard` subscribes; the event waits in the outbox until `dashboard` is deployed, which ships in the same release.

## 7. Performance and indexes

| Read | Served by | New |
|---|---|---|
| stock summary | `products (company_id, …)` + unique `stock_balances_key (company_id, product_id, owner_id, harvest_id)` | — |
| today's tickets | `tickets (company_id, second_weighing_at DESC, id DESC)`; joins by primary key | — |
| needs attention, `awaiting_links` | existing partial `ticket_stock_awaiting_idx (company_id, ticket_id) WHERE stock_status = 'awaiting_links'` | — |
| needs attention, `rejected` | **new** partial `ticket_stock_rejected_idx (company_id, ticket_id) WHERE stock_status = 'rejected'` | yes: its own `weighing` migration, `-- no-transaction`, the single statement `CREATE INDEX CONCURRENTLY …` (Migrations in `backend/CLAUDE.md`); down file `DROP INDEX CONCURRENTLY IF EXISTS`. Rejected tickets are few, so it stays tiny |
| titles summary | `titles (company_id, next_due_on, id)`; installments by primary key | — |
| dashboard | primary keys; `member_layouts_user_idx` for `UserPurged` | in the new schema |

- The needs-attention count filters with an explicit `OR` (`s.stock_status = 'awaiting_links' OR s.stock_status = 'rejected'`), never `IN (...)`: Postgres rewrites `IN` as `= ANY(array)`, which the two single-value partial indexes can't serve (a sequential scan of `ticket_stock`), while the `OR` lets the planner combine both with a `BitmapOr`. `GET /tickets?stock_status=` with two or more values uses `= ANY` and is accepted as is for now.
- Budget: each summary under 100 ms at p95 on a company with 200k tickets, 50k titles, and 20k balances; `backend-qa` checks the plans with `EXPLAIN` on seeded data.
- `Cache-Control: no-store` on the four reads and on `/dashboard` (company and permission dependent).
- Frontend: TanStack Query, one query per source, keys `[company_id, source]`; `refetchInterval` 5 minutes only while the tab is visible, plus "Atualizar" (Q9); on a company switch, the cache of the previous company is dropped before the new one renders (AC-24: no number of the previous company, not even while loading).
- Audit volume: every summary call is a `RequestHandled` (AC-44). With the 5-minute refresh, an open tab of an owner makes about 4 requests per refresh, about 400 request records per open tab per 8-hour day. Accepted by the spec; noted for B4.17 (audit retention, PENDENTE).

## 8. Company isolation

- Every summary and every `dashboard` statement filters by `actor.company_id()`; the `dashboard` member statements also by `actor.user_id()`. No route takes a company or user id.
- `/me/membership` reads only the caller's own membership in the active company.
- Tests (`#[sqlx::test]`): two companies with data; each summary returns only the active company's; a member's layout is invisible to another member and to the same user in another company; `PUT /dashboard/default` by a restricted member is 403; an integration key gets 403 on `/dashboard*` and `/me/membership` and 200 on a summary it holds the permission for; a `Farm` gets 404 on `/tickets/summary` and never sees `ticket:read` in `/me/membership`.

## 9. Slices and ownership

Slice A unblocks the fixed dashboard (feature slice A) and the whole frontend's permission gating; slice B (customizing) starts after A is merged. Feature slices C (charts) and D (formulas) need **no backend work**: B stores every card type and the formula tree from the start.

| Slice | Owner | Files | Content |
|---|---|---|---|
| **A1** | Backend Dev 1 | `crates/inventory/**`, `crates/weighing/**` (code, migrations, their `CLAUDE.md`) | 4.1 stock summary; 4.2 tickets summary + `ticket_stock_rejected_idx` migration; 4.5 `stock_status` list; design gap Q26 totals route (see [design-api-gaps.md](design-api-gaps.md)) |
| **A2** | Backend Dev 2 | `crates/finance/**`, `crates/party/**` (code and `CLAUDE.md`), then `backend/openapi.json` | 3 `/me/membership`; 4.3 titles summary; design gap Q42 `GET /titles?ids`; regenerates `openapi.json` last, after A1 is merged into its branch |
| **B1** | Backend Dev 1 | `crates/shared_kernel/**` (event + catalog, first, small), new `crates/dashboard/**`, `backend/Cargo.toml` (members), `Cargo.lock`, the Company kinds table in `backend/CLAUDE.md` | 6.7 event; 6.1 to 6.6 module, with subscribers and fakes |
| **B2** | Backend Dev 2 | `crates/party/**`, `backend/app/**`, `backend/openapi.json` | publish `MemberRemoved` on member `remove` and `purge`; `app`: run `dashboard::migrate`, mount its router behind the kind gate, register its subscribers, merge its `ApiDoc`, regenerate `openapi.json` |

- A1 and A2 share no file; neither changes `app` (the summaries mount in the existing routers; `/me/membership` uses `party`'s existing catalog and kinds). B2 starts its `party` part at once and its `app` part as soon as B1's kernel commit and `dashboard` skeleton (`lib.rs` signatures with `todo!()`) are pushed.
- Every slice through `backend-qa`, and the Code Reviewer in parallel. QA [Security] on A2 (`/me/membership`: authorization) and on B as a whole (stored user input, company isolation). Database Architect on the `dashboard` tables and the new weighing index.
- Doc updates in the same change: inventory `summary` line (zero products, 4.1) and the route; weighing and finance `summary` routes and the `stock_status` list; party: `/me/membership` under The member's own membership and Routes, `MemberRemoved` under member `remove`/`purge`; kernel event catalog; the new `dashboard/CLAUDE.md`.

## 10. Open items (not decided here)

- **B3.14** (scale as a module per company, PENDENTE): would change `app`'s gate and `party`'s effective permissions (D3), not this contract's routes or shapes.
- **B3.12** (grain sem safra figure, PENDENTE): an additive field in 4.1 if decided.
- **B1.1** (final weight into stock, PENDENTE): no effect on 4.2 (the card stays on net weight, Q3).
- **Q-N4** (design, where "Produtores devendo" sits in a list card): screen only, no API effect.
- Free-text card titles go into audit records kept forever (AC-36 treats them as not personal). Noted for QA [Security]; no change proposed.
