# Descontos da balança

**Route:** `/balanca/codigos/descontos` · **Layout:** App · **Users:** the owner or manager and the office clerk who want to know which discounts the scale applies; read-only for everyone · **Permission to open:** owner or `discount_alias:read` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/linking.md` (DiscountAlias, Usecases: DiscountAlias get / list, Linking scale codes to the system, rule 6). Routes: the module's Routes section and its `utoipa` annotations (`backend/crates/weighing/src/infra/http/discount_alias.rs`). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.2, 6.6, 7.10, 8. The page follows `participant-aliases.md` without the link.

## Purpose

The scale applies discounts to a ticket (moisture, impurity, shrinkage, damaged grains, and any other it uses) and sends each with its code and name. A discount kind is not a fixed list: a new one appears here the first time a ticket brings it, with no change to the system.

Discount codes have nothing to link to. They exist so that every kind the scale uses is known and can be totaled by kind later. So this page is a plain, read-only list: the answer to "which discounts does each scale use?". The ticket correction uses the same codes to let the clerk choose a discount (`ticket-correction.md`).

## Layout

```
+------------------------------------------------------------------------------+
| Descontos da balança                                                         |
| 4 descontos                                                                  |
| Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui    |
| sozinhos, quando chegam no primeiro ticket que os usa.                       |
|                                                                              |
| Participantes | Produtos | Descontos                                         |
|                                                                              |
| [ (lupa) Buscar pelo nome ou código na balança (x) ] [ Balança: Todas v ]    |
| +--------------------------------------------------------------------------+ |
| | Desconto                 Código       Balança                            | |
| |--------------------------------------------------------------------------| |
| | Umidade                  1            Balança da matriz                  | |
| | Impureza                 2            Balança da matriz                  | |
| | Quebra técnica           3            Balança da matriz                  | |
| | Grãos avariados          4            Balança da matriz                  | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): the search, and "Balança" below it when shown; each discount is a list item: the name on the first line, "código 1 · Balança da matriz" below in `text-muted-foreground`. No actions button.

## Components

`PageHeader` (no actions), `SectionNav`, `FilterBar` (`SearchInput`, `Select`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

No default filter. The order is the API's (newest code first: `created_at DESC, id DESC`), 20 per page.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome ou código na balança"; hidden label "Buscar descontos"; matches part of the name or of the scale's code (`external_id`), without accents, capitals, or punctuation (Q70) | free text, 300 ms debounce | `busca` | `search` |
| Balança | "Balança: Todas" | Todas as balanças; the company's scales by name. **Shown only when the member may read scales and the company has two or more** | `balanca` (the id) | `scale_id` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Desconto | the name as the scale last sent it; "Código 1" in `text-muted-foreground` when the scale sent the code without a name (7.10) | left | `name` |
| Código | the scale's code for it | left, `tabular-nums` | `external_id` |
| Balança | the scale's name | left | `scale_name` |

No row actions and no links: the first column is plain text because there is nothing to open. The page does not offer to change a name, a code, or the scale, and does not link to tickets (the ticket list has no filter by discount).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; search; filter; page | changes the URL, then the query | `GET /discount-aliases?page=&per_page=&search=&scale_id=` (`weighing_discount_alias_list`) → `{ data: DiscountAliasData[], meta }`; an item is `id`, `scale_id`, `scale_name`, `external_id`, `name`, `created_at`. There is no update: discount codes only get created by the scale |
| Limpar filtros | clears `busca` and `balanca` | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no discount yet | `Empty` with icon `Percent`, title "Nenhum desconto ainda", text "Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa." |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum desconto corresponde à busca ou à balança escolhida. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |

## Responsive

360 px as above. From 768 px the table shows its three columns.

## Accessibility

- Table `caption` "Códigos de descontos da balança"; the `SectionNav` is a `nav` with an `aria-label`; the result count is announced politely after a filter changes.

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: `list` filters `scale_id` and a search by name; discount codes are created only by the scale, with no link to make; there is no update, remove, or purge.

## Open points

- Nothing here is assumed any more: the route, the parameters (`scale_id`, `search`), and the fields are the module's own (Q24 is in 14.1). The module is in `backend/openapi.json`. The search matches the code too (Q70, answered in 14.1).
- Whether this page is worth building before a report totals discounts by kind: the correction form needs the codes anyway (as a picker), but the list itself answers only a question that no one has asked yet. It is small, so it is specified; `frontend-dev` can build it last. It could also be dropped without touching any other screen.
