# Fretes

**Route:** `/financeiro/fretes` · **Layout:** App · **Users:** the office clerk (registers the freight of each trip), the owner or manager (what freight costs); read-only for anyone with only `freight:read` · **Permission to open:** owner or `freight:read`; the actions need `freight:create`, `freight:update`, `freight:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/freights.md` (Freight, Value objects: FreightTerms and FreightMethod, Freight usecases), `backend/crates/finance/docs/routes-and-permissions.md` (Routes). Contract: `src/infra/http/freight.rs` (`finance_freight_*`). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.9 (finance), 7.1, 7.4, 8.

## Purpose

The freight of a trip: who carried the load, who pays for it (CIF: the seller pays; FOB: the buyer pays), and, when the **company** pays, how it is charged (por km, por tonelada, por hora, or a fixed amount) and the conta a pagar to the carrier that it makes. When the company does not pay, the freight is only recorded, with the value the carrier informed, if there is one.

A grain merchant ties a freight to the ticket of the trip; a farm, which has no scale, registers it with no ticket. The list shows every freight with its ticket, its terms, who pays, and the value.

## Layout

```
+------------------------------------------------------------------------------------------+
| Fretes                                                          [ + Registrar frete ]    |
| 9 fretes                                                                                 |
| O frete de cada viagem: quem transportou, quem paga e quanto. Quando a companhia paga, o|
| frete gera a conta a pagar à transportadora.                                             |
|                                                                                          |
| [ Período: Últimos 30 dias v ] [ Transportadora: Todas v ] [ Quem paga: Todos v ]        |
|                                                                        Limpar filtros    |
| +--------------------------------------------------------------------------------------+ |
| | Frete                    Ticket        Condição  Quem paga          Valor  Vencimento [..] | |
| |--------------------------------------------------------------------------------------| |
| | Transp. Alfa             Ticket 48213  [CIF]     A companhia paga   R$ 5.400,00  20/11/2026 [..] | |
| | Registrado em 14/10/2026                                                             | |
| | Transp. Beta             Ticket 48230  [FOB]     O outro lado paga  informado: R$ 3.200,00  — [..] | |
| | Registrado em 11/10/2026                                                             | |
| +--------------------------------------------------------------------------------------+ |
| 1–9 de 9                                                                                 |
+------------------------------------------------------------------------------------------+
```

The first column has two lines: the carrier's name as the link to the freight's form, and below it "Registrado em {data}" in `text-muted-foreground` (the freight has no date of its own, Q41). "Valor" is the value the company pays; when the company does not pay, it is the value the carrier informed, in `text-muted-foreground` with the word "informado:", or "—" when none. "Vencimento" is the date of the conta a pagar, or "—" when the company does not pay. "Ticket" is a link to the ticket page (a grain merchant with `ticket:read`), or "—".

Phone (360 px): the period and "Quem paga" inline; the carrier filter inside a "Filtros" sheet. Each freight is a list item: the carrier as the link and the CIF or FOB badge at the top, the ticket and the date below, "A companhia paga" and the value, and the due date last.

## Components

`PageHeader`, `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Money`, `DateTime`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the last 30 days, newest first (the API's order: latest registered first, `created_at DESC, id DESC`), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2 plus "Todo o período"; default Últimos 30 dias; on the registration date (Q41) | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`), taken on the registration in Brasília time |
| Transportadora | "Transportadora: Todas" | `PartnerCombobox`, first option "Todas as transportadoras" | `transportadora` (the id) | `carrier_id` |
| Quem paga | "Quem paga: Todos" | Todos; A companhia paga (`true`); O outro lado paga (`false`) | `paga` | `company_pays` |
| (chip) Um ticket | "Só deste ticket: {código}" with an `X` (`aria-hidden`); one `secondary` button named "Só deste ticket: 48213 (remover filtro)" (6.2; the code as built names it by the text alone, a code gap); when opened from a ticket | none | `ticket` (the id) | `ticket_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears them and the chip and puts the period back to Últimos 30 dias. A page opened with `ticket` has no period.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Frete | the carrier's name as a link to `/financeiro/fretes/{id}` ("Transportadora removida" when `carrier_name` is `null`); below it "Registrado em {data}" | left | `carrier_name`, `created_at` |
| Ticket | "Ticket {código}" as a link to `/balanca/tickets/{ticket_id}` (with `ticket:read`); "—" without a ticket | left | `ticket_id`, `ticket_scale_code` |
| Condição | the badge CIF or FOB (6.9) | left | `terms` (`cif`, `fob`) |
| Quem paga | "A companhia paga" or "O outro lado paga" | left | `company_pays` |
| Valor | `Money`: `payment.value` when the company pays; the informed value, muted, with "informado:" when it does not; "—" when none | right, `tabular-nums` | `payment.value`, `informed_value` |
| Vencimento | the date of the conta; "—" when the company does not pay | right, `tabular-nums` | `payment.due_on` (and `title_next_due_on`) |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações do frete de {transportadora}".

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `freight:update`) | always | goes to `/financeiro/fretes/{id}` |
| Ver ticket | owner or `ticket:read`, and the freight has one | goes to `/balanca/tickets/{id}` |
| Ver conta a pagar | owner or `title:read`, and the company pays (`title_id` is not `null`) | goes to `/financeiro/contas-a-pagar/{title_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=freight&registro={id}` |
| Remover | owner or `freight:delete`; separated by a `Separator`, `text-destructive`. Disabled with "A conta a pagar já tem baixa." when it has one | the confirmation below |

**Remover confirmation (`simple`):** title "Remover o frete de {transportadora}?"; text "Ele sai da lista de fretes e a conta a pagar dele fica no histórico como Estornada. Só é possível enquanto a conta não tem baixa. Esta ação não pode ser desfeita." (a freight the company does not pay: "Ele sai da lista de fretes. Esta ação não pode ser desfeita."); buttons "Cancelar" and "Remover". Success: toast "Frete removido." and the list reloads. If the API refuses with `title_has_settlements`, its message shows in an `Alert` inside the dialog with the line "Estorne a baixa da conta a pagar do frete e tente de novo." and the link "Ver a conta a pagar".

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar frete (`freight:create`) | goes to `/financeiro/fretes/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /freights?page=&per_page=&ticket_id=&carrier_id=&company_pays=&from=&to=` (`finance_freight_list`) |
| Remover | the confirmation above | `DELETE /freights/{id}` (`finance_freight_remove`; 422 `title_has_settlements`) |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `Truck`, title "Nenhum frete neste período", text "Registre o frete de cada viagem: quem transportou, quem paga e quanto. Quando a companhia paga, o frete gera a conta a pagar à transportadora.", buttons "Mudar o período" and (only with `freight:create`) "Registrar frete" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum frete corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros."; the other filters keep working |
| Removing | the dialog's confirm button "Removendo…" |
| Success | the toast "Frete removido." |

## Responsive

360 px as above; the primary button goes under the title, full width. From 768 px the table shows its columns; between 768 and 1023 px "Ticket" goes under the carrier's name and "Vencimento" under "Valor".

## Accessibility

- Table `caption` "Lista de fretes"; the first column is the link; CIF and FOB are words in badges with their meaning in `title`/`abbr`; "—" has the hidden text "não informado" or "não se aplica".
- The result count is announced politely after a filter changes. Focus after a removal goes to the page heading.

## Acceptance criteria covered

None (no feature spec). Derived from `Freight`: `list` filters by `ticket_id`, `carrier_id`, `company_pays`, and a period; a freight the company pays has a payment with a value and a due date and makes a conta a pagar; a freight is removed only while that conta has no baixa.

## Open points

- The freight's date (Q41) is open in `design-system.md`, 14.2: the API filters by the registration date and the freight has no date of its own. The embedded names, the ticket, and the conta (Q34) are answered by the API as built.
- Freight in the margin of a contract is out of scope (the feature leaves it out).
