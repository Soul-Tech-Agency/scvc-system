# weighing: linking scale codes to the system

## Linking scale codes to the system

Each scale identifies participants, products, and discounts by its own code (`external_id`) and sends a name that can change and can be duplicated. The same person can have two registrations in the scale, such as "Magno" with code 15 and "Magno Antonio" with code 87.

1. When a ticket is registered, each participant is looked up among its scale's participant aliases by `(partner_type, external_id)`, the product among its scale's product aliases by `external_id`, and each discount among its scale's discount aliases by `external_id`. If there is none, a new alias is created. If it exists and the ticket brings a different name, the alias takes the new name; a ticket without a name leaves it as it is. This must be safe under concurrent requests: unique index plus `INSERT ... ON CONFLICT`, then read the alias.
2. Each registration in a scale is one alias. Two registrations of the same person ("Magno" and "Magno Antonio") are two aliases: the user links both to the same partner, and from then on their tickets come together when filtering by that partner. Products work the same way: two scale codes for the same product ("MILHO" and "MILHO EM GRAO") are two product aliases, both linked to the same `inventory` product.
3. Aliases belong to one scale, because each scale has its own registries: code 15 in one scale and code 15 in another are different aliases. The same person in two scales means two aliases, both linked to the same partner.
4. Participant aliases are also per partner type, because a scale's codes can repeat between its registries (code 15 can be a customer and also a different driver). If the same person appears under two types, both aliases are linked to the same partner.
5. Linking or unlinking takes effect immediately in every search and filter, for past and future tickets (for the stock, see `docs/stock.md`). Linking never changes a ticket: it keeps the names as they came (only a correction changes a ticket; see `docs/corrections.md`).
6. Discount aliases have nothing to link to. They exist so that every discount kind the scale uses is known to the system, and so that discounts can be totaled by kind.
7. `normalized_name` exists only for searching, so that "magno antonio" finds "MAGNO ANTÔNIO": lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed. An alias list's search also matches the code (`external_id`), normalized the same way, so a code the scale sent without a name is found by typing it ("prd087" finds "PRD-087").
8. A manual ticket (#132) has no scale codes: its product and participants are chosen from the company's registries and stored as aliases of the company's hidden manual scale, created already linked and without a name (ADR 0049; see `docs/manual-tickets.md`). The alias routes never list or reach them (`find_scale_alias`). Its discounts are five fixed kinds, stored as discount aliases of that scale with the moisture and impurity marks already set (Discounts in `docs/manual-tickets.md`).
9. `weighing` stores only the `partner_id` and the `product_id`, and never reads `party`'s or `inventory`'s tables. It checks them through its ports (see `docs/integration.md`); the frontend gets names and lists from `party`'s and `inventory`'s APIs.

## Entities

### ParticipantAlias

A participant as registered in one scale's software, identified by that scale's code for one partner type.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| partner_type | `PartnerType` (shared_kernel) | |
| external_id | `String` | the participant's code in the scale; unique together with `scale_id` and `partner_type` |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| partner_id | `Option<Uuid>` | the `party` partner this alias is linked to; `None` while unlinked |
| own_stock | `bool` | only for a `Producer` alias: linked to the company itself, for tickets of the company's own grain (e.g., its sales); never together with `partner_id` |
| created_at | `DateTime<Utc>` | set in `new` |

### ProductAlias

A product as registered in one scale's software, identified by that scale's code. It is linked to a product of the `inventory` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| external_id | `String` | the product's code in the scale; unique within the scale |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| product_id | `Option<Uuid>` | the `inventory` product this alias is linked to; `None` while unlinked |
| no_stock | `bool` | the code means a product that is bought but never goes to the stock (e.g. firewood, "Lenha"); `false` when it arrives; a user marks it. Never together with `product_id` (`no_stock_with_product`) |
| created_at | `DateTime<Utc>` | set in `new` |

### DiscountAlias

A discount kind as registered in one scale's software (moisture, impurity, shrinkage, damaged grains, and any other the scale uses), identified by that scale's code. Discount kinds are not a fixed list: a new kind appears in the system the first time the scale sends it, with no code change.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| external_id | `String` | the discount's code in the scale; unique within the scale |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| moisture | `bool` | the code means moisture (umidade); `false` when it arrives; a user marks it. Marking or unmarking it counts only for the tickets received afterwards (user, 2026-12-16): a ticket keeps the mark its code had when the ticket arrived (`created_at`), also after a correction. Only when the person asks does it reach the ones already received (Received tickets, below). `drying` counts a ticket with a moisture discount above 0 kg as grain that went through the dryer (see `crates/drying/docs/drying-cost.md`); `finance`'s service contracts (#84, not built) bill drying per moisture point from the `measured_value` of the ticket's marked discount (S11; #84 Q-2, decided 2026-11-25: several codes of a scale may stay marked, and a ticket with two marked discounts carrying a value, or a moisture above 100, or below 0 (#84 Q-7.1), is flagged and not billed on the drying line until fixed; see Moisture in `crates/finance/docs/service-contracts.md`) |
| impurity | `bool` | the code means impurity (impureza); `false` when it arrives; a user marks it, never together with `moisture` (`discount_mark_conflict`). Marking changes no ticket, old or new, and only a ticket sent to the stock afterwards reads it: its weight is the residue of the load, which `inventory` posts to the product of its "Resíduo da limpeza" setting; switched off for now (Residue in `docs/stock.md`) |
| created_at | `DateTime<Utc>` | set in `new` |

**Received tickets (user, 2026-12-16: "Isto muda a secagem e a taxa de {n} tickets já lançados").** Marking or unmarking a code as moisture may also reach the tickets already received, for a code marked late or by mistake:

- The person first sees the count: the company's inbound tickets, not removed and not `third_party`, whose reading changes (a marked discount above 0 kg, which `drying` reads, or the measured values of the marked ones, which `finance` reads), and how many of them would get two moistures, which `finance` doesn't bill.
- The write carries both numbers (`received_tickets` and `received_with_two_moistures`; one without the other is `invalid`). When either isn't the number any more, nothing is written and the answer is 409 `received_tickets_changed` with the new ones: another code marked meanwhile may leave the same tickets with two moistures. The company's codes are marked one at a time (an advisory lock), and the code stays locked from the count to the write, so neither another mark nor a ticket arrives in between.
- The assistant's preview reads the two numbers itself, says both sentences and sends what it showed (`mcp/CLAUDE.md`).
- What the mark was before is forgotten: every ticket received until then, whatever its month, reads the code's mark. The audit record keeps who, when, and both numbers. A later change without them again counts only for the next tickets.
- **A closed month** doesn't hold its tickets back: the mark moves no weight, stock, or money, and a ticket of that month left out would never be billed for its drying. The drying report of the month is worked out when it is read, so it changes.
- An issued service statement keeps the moisture and the points it was billed with (`crates/finance/docs/service-contracts.md`).

## Usecases

### ParticipantAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `participant_alias:read` | `list` filters: `scale_id`, `partner_type`, linked or unlinked (`own_stock` counts as linked), `partner_id`, and a search by name or code |
| update | owner or `participant_alias:update` | links the alias to a partner (sets `partner_id`; the partner must exist in the company, checked with `PartnerDirectory`), or a `Producer` alias to the company's own stock (sets `own_stock`), or unlinks it; nothing else changes |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### ProductAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `product_alias:read` | `list` filters: `scale_id`, linked or unlinked, `product_id`, and a search by name or code |
| update | owner or `product_alias:update` | links the alias to an `inventory` product (sets `product_id`) or unlinks it (sets `None`), or marks or unmarks it as `no_stock`; never both in one call (`invalid`); nothing else changes. Marking an alias that is linked, or linking a marked one, is refused (`no_stock_with_product`). Marking moves the code's tickets in `AwaitingLinks` (not removed) to `Skipped`, in the same transaction as the mark, keeping their weights and without alerts; tickets in any other status (`Posted` included) stay as they are, and unmarking leaves the `Skipped` tickets as they are (a correction or `repost` checks one again). The audit's `after` carries `tickets_skipped`, the number swept. `save` locks the alias row (`FOR UPDATE`) and answers `conflict` (409) when a concurrent change linked a code being marked, or marked a code being linked; `register` and correction read the alias `FOR SHARE` in their own transaction, so a ticket never arrives `AwaitingLinks` for a code whose mark is committing. Marking or unmarking again with the same value changes nothing and records no audit. Tickets of a marked code arrive `Skipped` and stay out of `find_inbound_totals` (they have no linked product). The product link is checked as before The product is checked with `ProductCatalog`: it must exist in the company (`NotFound`) and be measured in kilograms (`DomainError::Rule` with code `product_not_in_kilograms`), because tickets weigh in kilograms |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### DiscountAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `discount_alias:read` | `list` filters: `scale_id`, `moisture`, `impurity`, and a search by name or code |
| update | owner or `discount_alias:update` | marks or unmarks the code as moisture (`moisture`) or as impurity (`impurity`), never both; nothing else changes; a change of the moisture mark keeps, in the same transaction, when it happened and what the mark was, for the tickets already received; with `received_tickets` and `received_with_two_moistures` it reaches them too (a person, never an integration key); several codes of one scale may carry each mark |
| received tickets | owner or `discount_alias:update`, never an integration key | how many tickets already received a moisture mark would change, and how many of them would get two moistures |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

## Routes

- `PATCH /participant-aliases/{id}` takes `{ partner_id }` (a partner), `{ own_stock: true }` (a producer to the company's own stock), or `{ partner_id: null, own_stock: false }` (unlink); a field left out keeps its side of the link. `PATCH /product-aliases/{id}` takes `{ product_id }`, `{ product_id: null }`, or `{ no_stock: true }` / `{ no_stock: false }` (not together with `product_id`), and a product alias carries `no_stock`; its list takes `no_stock` as a filter, and `linked` counts a marked code as linked. `PATCH /discount-aliases/{id}` takes `moisture` and `impurity` (`true` or `false`; a field left out keeps its mark), and a discount alias carries both; with `received_tickets` and `received_with_two_moistures`, the numbers `GET /discount-aliases/{id}/received-tickets?moisture=` gave (`{ tickets, with_two_moistures }`), the moisture mark, changed or not, reaches the tickets already received.
- Scales are listed by `name, id`; aliases newest first (`created_at DESC, id DESC`), the participants' with the producers before the other roles, because only a producer's code holds tickets, with `linked` (`own_stock` counts as linked) and a `search` by part of the name or of the code (`external_id`), without accents, capitals, or punctuation (see Linking).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `own_stock_not_producer` | 422 | Só um produtor pode ser vinculado ao estoque da companhia. | participant alias `update` to the own stock on an alias that isn't a `Producer` |
| `no_stock_with_product` | 422 | Desmarque "não vai ao estoque" antes de vincular a um produto. / Desvincule o produto antes de marcar como não vai ao estoque. | product alias `update` linking a marked code, or marking a linked one |
| `discount_mark_conflict` | 422 | Um desconto não pode ser umidade e impureza ao mesmo tempo. | discount alias `update` that would leave both marks on |
| `received_tickets_changed` | 409 | Os tickets mudaram enquanto você conferia: agora isto muda a secagem e a taxa de {n} tickets já lançados. ({m} deles ficam com duas umidades e deixam de ser cobrados.) Confirme de novo. / … agora nenhum ticket já lançado muda. Confira de novo. | discount alias `update` with a `received_tickets` or a `received_with_two_moistures` that isn't the number any more; nothing is written |
| `invalid` | 422 | Informe quantos tickets já lançados mudam e quantos deles ficam com duas umidades. | discount alias `update` with only one of the two numbers; `field` is the missing one |
| `product_not_in_kilograms` | 422 | Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos. | product alias `update` to a product not measured in kilograms |

## Tables

| Table | Description |
|---|---|
| `weighing.participant_aliases` | participants as registered in each scale; unique `(scale_id, partner_type, external_id)` |
| `weighing.product_aliases` | products as registered in each scale; unique `(scale_id, external_id)`; `no_stock BOOLEAN NOT NULL DEFAULT false`, added later (additive), with a `CHECK` that a marked code has no `product_id` |
| `weighing.discount_aliases` | discount kinds as registered in each scale; unique `(scale_id, external_id)`; `moisture BOOLEAN NOT NULL DEFAULT false`, added later (additive: every existing code starts unmarked); `impurity BOOLEAN NOT NULL DEFAULT false`, the same way, with a `CHECK` that a code never has both marks |
| `weighing.discount_moisture_changes` | when a code was marked or unmarked as moisture (`changed_at`) and what the mark was (`moisture_before`); primary key `(alias_id, changed_at)`; deleted with its code. Empty until a code changes: a ticket reads `moisture_before` of the first change after it arrived, and the code's mark when there is none, so no ticket was rewritten when the rule came. Reaching the received tickets deletes the code's rows |
