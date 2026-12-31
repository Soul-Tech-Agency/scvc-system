# Tickets

**Route:** `/balanca/tickets` · **Layout:** App · **Users:** the scale operator (phone or tablet: checks the tickets and where each one stands in the stock), the office clerk (finds a ticket, sees what is missing, corrects, relaunches), the owner or manager (follows the weighing); read-only for anyone with only `ticket:read` · **Permission to open:** owner or `ticket:read` · **Company kind:** grain merchant only (a farm gets the "not available" state, 6.7)

Rules: `backend/crates/weighing/docs/scales-and-import.md` (Import), `backend/crates/weighing/docs/tickets.md` (Ticket, Ticket usecases: get / list), `backend/crates/weighing/docs/stock.md` (Stock, Alerts), `backend/crates/weighing/docs/linking.md` (Linking scale codes to the system). Routes: the module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/ticket.rs`) and its Routes section. Features: `docs/product/features/ticket-correction.md` (the "Corrigido" mark and filter), `docs/product/features/third-party-weighing.md` (the avulsa mark and filter), `docs/product/features/stock-final-weight.md` (the "Final" weight), `docs/product/features/negative-producer-balance.md` (the "Saldo negativo" mark and filter). Patterns: `design-system.md` 6.1, 6.2 (period, with the optional preset "Todo o período"), 6.6, 6.9 (ticket situations and marks), 6.12, 7.2, 7.4, 7.10 (a name the scale left blank), 8.

## Purpose

The home of the Balança group. Every truck the scale finishes weighing arrives here by itself, sent by the automation next to the scale; nobody types a ticket in. The list answers three questions, in this order:

1. "Did my ticket arrive, and is it in the stock?" (the scale operator, on a phone, outdoors)
2. "Which tickets are stuck, and why?" (the clerk: waiting for a link, or refused by the stock)
3. "How much did we weigh, for whom?" (the owner)

**"Não lançar" (#150).** Badges, filter options, and the attention strip change as in `ticket-do-not-post.md`, section 6.

**Manual tickets (#132, S1).** The list also shows the tickets a person typed (number `M-{n}`, mark "Manual" in place of the scale's name), has the filter "Origem", the search by the document number, and the button "Novo ticket manual" for who may create one: all in `ticket-manual.md`, section 1, which wins over the text below for a manual ticket.

**Refused loads (2026-12-30).** With `rejected` + `months_closed` of `GET /scale-reviews/summary` above 0, the header has the `outline` button "Recusados pelo estoque ({n})", {n} being the sum, and the list filtered by that situation says above the table "Para ver por que o estoque recusou cada carga, abra as cargas recusadas.", with a link: both lead to `refused-loads.md`.

A scale ticket is not created or edited here. Its data is what the scale sent; a mistake is fixed by a correction with a reason (`ticket-correction.md`). What the screen adds is the ticket's situation in the stock, a strip for the possible duplicates, and the quickest way into each one.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Tickets                                                                                              |
| 87 tickets                                                                                           |
| Cada pesagem que a balança termina chega aqui sozinha. O ticket entra no estoque quando o produto    |
| e o produtor estão vinculados ao cadastro do sistema.                                                |
|                                                                                                      |
| (!) Tickets que precisam de você                                                                     |
|     3 tickets podem ser duplicados. Confira antes de lançar.       [Ver tickets]                      |
|                                                                                                      |
| [ (lupa) Buscar por código, placa ou nome (x) ] [ Últimos 7 dias v ] [ Situação: Todas v ]  |
| [ Sentido: Todos v ] [ Balança: Todas v ] [ Produto: Todos v ] [ Parceiro: Todos v ]                 |
| [ Pesagem avulsa: Todas v ] [ Correção: Todos v ]   Limpar filtros                                   |
| +--------------------------------------------------------------------------------------------------+ |
| | Ticket       Quando            Produto   Produtor        Placa     Líquido    Final   Situação [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | 48213        14/10/2026 09:12  Soja      João da Silva   ABC1D23  18.000 kg 17.460 kg [No estoque] | |
| | [Entrada]                                                                    [Corrigido]          | |
| | Balança da matriz                                                                                 | |
| | 48212        14/10/2026 08:41  Milho     Magno           DEF2G34  27.400 kg 27.400 kg [Aguardando vínculo] | |
| | [Saída]                                                                                           | |
| | 48210        13/10/2026 17:05  —         Transp. Alfa     GHI3H45  12.000 kg 12.000 kg [Fora do estoque] [Avulsa] | |
| +--------------------------------------------------------------------------------------------------+ |
| Final: o peso que vai para o estoque (o líquido menos os descontos).                                 |
| 1–20 de 87        Linhas por página [20 v]               < Anterior 1 2 3 4 5 Próxima >              |
+------------------------------------------------------------------------------------------------------+
```

The first column carries three lines: the ticket's code as the link, the direction badge, and the scale's name in `text-muted-foreground`. "Situação" carries the situation badge and, beside it (wrapping), the marks "Corrigido", "Avulsa", and "Saldo negativo".

Phone (360 px): the search and the period inline; the other filters inside a "Filtros" sheet. Each ticket is a list item:

```
+--------------------------------+
| 48213  [Entrada]            [..]|
| Soja · João da Silva            |
| 14/10/2026 09:12 · ABC1D23      |
| Final 17.460 kg                 |
| Líquido 18.000 kg               |
| [No estoque] [Corrigido]        |
+--------------------------------+
```

The code is the link (44 px high target), the actions button is at the top right, the situation badges are at the bottom where the eye lands last and longest. "Final" comes first and is `font-medium` because it is the weight the stock receives; the "Líquido" line is shown only when it differs from the final weight (the ticket has discounts), so a ticket without discounts has one weight line. The scale's name appears as a last line in `text-muted-foreground` only when the company has more than one scale.

## What the scale did to a ticket (deleted, changed, redone)

The list shows, beside the situation, the marks "Excluído na balança" (with its state), "Alteração para revisar", "Mantido no sistema", "Motivo pendente", and "Substitui {código}" or "Substituído por {código}"; it has the filter "Na balança"; the driver's name sits under the plate; the row menu has "Informar motivo da exclusão". All specified in `ticket-scale-status.md`, section 6. A ticket "Excluído na balança" stays in the list. The queue of what waits for a decision is `scale-review.md`.

## Components

`PageHeader` (no link to other areas), `FilterBar` (`SearchInput` for the code, plate, or name, `PeriodFilter` with "Todo o período" enabled, `Select`, `ProductCombobox`, `PartnerCombobox`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Alert` (warning, the attention strip), `DataTable` with `mobileRow` and the pager, `Badge` (direction, situation, marks; 6.9), `Quantity` (`base="kg"`, 7.2), `DateTime`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Dialog` (the relaunch, the avulsa, the link, see Row actions), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The attention strip

An `Alert` (`warning`, `role="status"`) between the header and the filters, with the title "Tickets que precisam de você" and one line, the possible duplicates (`ticket-do-not-post.md`, section 6). It counts tickets of the whole company, whatever the filters say, with a small list call that reads only `meta.total` (`possible_duplicate=true&per_page=1`, no period).

| Line | Shown when | Text | Buttons |
|---|---|---|---|
| Possible duplicates | the count is above 0 and the list is not already filtered to that situation | "{n} tickets podem ser duplicados. Confira antes de lançar." ("1 ticket pode ser duplicado. Confira antes de lançar.") | "Ver tickets" (sets `situacao=conferir_duplicado&periodo=todos`) |

The same count is also a notice of the bell, on every page (`app-shell.md` 3.3; 2026-12-29); the strip stays. When the count is 0 the strip is not drawn. The table waits for the count before it leaves the skeleton, so the page does not move under the finger once it appears.

The tickets waiting for a link and the ones refused by the stock left this strip (user, 2026-12-27): they are two notices of the bell, on every page (`scale-review-banner.md`), which open this list on that situation with every period.

## Leaving tickets sem safra (BAL-24, switched off)

Shown only with `WITHOUT_HARVEST_ACTIVE` (`features/weighing/lib/without-harvest.ts`, off together with the backend) and `ticket:update`. Every row gets a `Checkbox` "Marcar o ticket {código}" (first column; beside the code on phones), and the header one "Marcar todos os tickets desta página"; a removed ticket has none. Above the table, the region "Tickets marcados" has the count ("Marque os tickets que ficam sem safra." with none), "Deixar sem safra" and, when a marked ticket has the choice, "Desfazer “Sem safra”".

Both open a `ConfirmDialog`: "Deixar {n} tickets sem safra?", with "Quando for lançado, o grão entra ou sai do estoque sem safra. O ticket recusado ou desfeito só volta ao estoque quando você relançar." With a manual ticket among them and `MANUAL_APPROVAL_OFFERED` on, one more line: "Os tickets manuais voltam a esperar a aprovação de um responsável." The marked tickets already in the stock are not sent, and the dialog names them: "Ficam como estão, porque já foram para o estoque: {códigos}. Para mudar, desfaça o lançamento antes." With none left to change, "Nenhum dos tickets marcados pode mudar agora." and the button is disabled. After it, the toast "{n} tickets sem safra."; each refused ticket stays marked and is listed with its reason under "{n} tickets não mudaram:". The dialog keeps the tickets it opened with while the list reloads. When an error stops the batch halfway, the tickets not confirmed are in that same list, by their codes. The focus goes to the region.

The ticket carries the badge "Sem safra" (`outline`). The relaunch starts on "Sem safra" and keeps it unless another choice is picked.

## Filters

The default view is the last 7 days, newest second weighing first (the API's order), 20 per page. "Últimos 7 dias" is the default and not "Hoje" on purpose: the newest tickets are on top anyway, and an empty "Hoje" at seven in the morning, before the first truck, looks like a broken screen.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | `SearchInput`, label hidden "Buscar tickets", placeholder "Buscar por código, placa ou nome" | free text; Enter applies at once, otherwise 300 ms after the last key. The API matches part of the ticket code, of the scale's own ticket id, of a plate (by its letters and digits), or of a participant's or the product's name, as it came on the ticket or as its code is named now, without accents or capitals (Q25). Trimmed; at most 200 characters, no control characters | `busca` | `search` |
| Período | "Últimos 7 dias" (accessible name "Período: Últimos 7 dias", 6.2) | the presets of 6.2 plus "Todo o período"; default Últimos 7 dias; on `second_weighing_at`, both ends included | `periodo`, `de`, `ate` | `from`, `to` (ISO 8601 with offset, built as 6.2 says) |
| Situação | "Situação: Todas" | Todas; the seven situations of 6.9 in the same words (Fora do estoque, Aguardando vínculo, Aguardando o estoque, No estoque, Recusado pelo estoque, Desfazendo no estoque, Lançamento desfeito) | `situacao` (the API's value, `awaiting_links`) | `stock_status`; "Esperando aprovação" (`esperando_aprovacao`) and "Recusado na aprovação" (`aprovacao_recusada`) send `manual_approval` (`ticket-manual.md`) and are in the list only with `MANUAL_APPROVAL_OFFERED`; Recusado pelo estoque also sends `manual_approval=none` and `awaiting_month=false`: a ticket that waits for its closed month is in "Mês fechado" (`scale-review.md`), not here |
| Sentido | "Sentido: Todos" | Todos; Entrada (`inbound`); Saída (`outbound`) | `sentido` | `direction` |
| Balança | "Balança: Todas" | Todas as balanças; the company's scales by name. **Shown only when the member may read scales and the company has two or more** | `balanca` (the id) | `scale_id` |
| Produto | "Produto: Todos" | `ProductCombobox` (6.12), first option "Todos os produtos"; the tickets whose product code is linked to that stock product | `produto` (the id) | `product_id` |
| Parceiro | "Parceiro: Todos" | `PartnerCombobox`, first option "Todos os parceiros"; the tickets in which any participant is linked to that partner | `parceiro` (the id) | `partner_id` |
| Papel | "Papel: Qualquer" | appears only after a partner is chosen: Qualquer; Produtor (`producer`); Cliente (`customer`); Transportadora (`carrier`); Cerealista (`grain_merchant`); Motorista (`driver`); the types Corretor and Funcionário are not roles of a ticket (the scale tickets refuse them, employees AC-1). The API refuses `partner_type` without `partner_id` (422 `invalid`), so the control never sends it alone: clearing the partner clears the role | `papel` (the API's value) | `partner_type` |
| Pesagem avulsa | "Pesagem avulsa: Todas" | Todas; Só avulsas (`true`); Sem as avulsas (`false`) | `avulsa` | `third_party` |
| Correção | "Correção: Todos" | Todos; Só corrigidos (`true`); Sem correção (`false`) | `corrigido` | `corrected` |
| Desconto | "Desconto: Todos" | Todos; Um só ou nenhum, para conferir (`conferir`) | `desconto` | `single_discount_waiting` |
| Peso | "Peso: Todos" | Todos; Para conferir (`conferir`): the scale tickets of 60.000 kg gross or more nobody checked | `peso` | `weight_check_waiting` |
| Saldo negativo | "Saldo negativo: Todos" | Todos; Só com saldo negativo (`true`); Sem saldo negativo (`false`): the tickets with and without the mark "Saldo negativo" (Columns) | `negativo` | `negative_balance` |
| Removidos | "Removidos: Não mostrar" | Não mostrar; Só removidos (`true`). Under the situation, each row says "Removido por {nome} em {data}. Motivo: {motivo}" or, for the ones removed before the reason was asked, "Removido em {data}. Sem motivo registrado."; the code is not a link and the menu has only "Ver histórico" | `removidos` | `removed` |
| (chip) Um código de produto | "Só este produto da balança: {nome}" with an `X` | none; appears only when opened from the product codes list | `produto_balanca` (the id) | `product_alias_id` |
| (chip) Um participante | "Só este participante: {nome}" with an `X` | none; appears only when opened from the participants list | `participante` (the id) | `participant_alias_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears every filter and chip and puts the period back to Últimos 7 dias. The links from other screens (the attention strip, the bell, the code lists, the scale row) say their period: the strip, the bell, and the code lists send `periodo=todos`, so the whole history of that situation or code shows; the scale row sends only `balanca`, so the default period applies.

The search is the way to find "the truck with this plate", "ticket 48213", or "Magno's ticket", whether or not Magno's code is linked to a partner yet: it reads the names as they came on the tickets. The partner filter finds the tickets of a partner the system knows, including every code linked to him. The API also has an exact `scale_code` filter; the screen does not offer it, because the search covers it. A plate typed in the search stays in the list's own address (`busca`), as every list keeps its search (6.1; Q72); a plate is never put in a toast or a live message.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Ticket | the `scale_code` as a link to `/balanca/tickets/{id}`; below it the direction badge (Entrada, Saída); below that, the scale's name in `text-muted-foreground` | left | `scale_code`, `direction`, `scale_name` |
| Quando | `DateTime` of the second weighing ("14/10/2026 09:12") | right, `tabular-nums` | `second_weighing_at` |
| Produto | the product's name as it came on the ticket, or "Código 3" in `text-muted-foreground` when the scale sent the code without a name (7.10); "—" when the ticket has no product | left | `product.name`, `product.external_id` |
| Produtor | the `Producer` participant's name as it came, or "Código 15" when it has no name; below it, for an exit with a customer, "Cliente: {nome}" (or "Cliente: código 7") in `text-muted-foreground`; "Sem produtor" in `text-muted-foreground` when the ticket has none | left | `participants[]` with `partner_type` `producer` and `customer`: `name`, `external_id` |
| Placa | the tractor plate; "—" when none. Hidden below 1024 px | left, `tabular-nums` | `tractor_plate` |
| Líquido | `Quantity` in kg, the gross weight minus the tare, before the discounts. Hidden below 1024 px (between 768 and 1023 px it shares the "Final" cell, under the final weight, in `text-muted-foreground`) | right, `tabular-nums` | `net_weight_kg` |
| Final | `Quantity` in kg, `font-medium`: the weight the stock uses, the net weight minus the discounts (the header has the hidden text "peso que vai para o estoque", and a line under the table says it, below). For a ticket the stock took before the final-weight rule (`stock_weight_kg` is `null` and the situation is Aguardando o estoque, No estoque, or Desfazendo no estoque) and that has discounts, a second line in `text-xs text-muted-foreground` says "lançado pelo líquido" (its `title` is "Lançado pelo peso líquido (regra anterior).") | right, `tabular-nums` | `final_weight_kg`, `stock_weight_kg`, `stock_status` |
| Situação | the situation badge (6.9); beside it the marks "Corrigido", "Avulsa", and "Saldo negativo" when they apply, wrapping | left | `stock_status`, `corrected`, `third_party`, `stock_negative_balance` |
| (Ações) | `MoreHorizontal` menu | right | — |

**"Final" is marked as the weight the stock uses** (since "Stock by the final weight", `docs/product/features/stock-final-weight.md`, AC-14): the column is `font-medium`, and a line in `text-sm text-muted-foreground` right under the table, above the pager, says it in words: "Final: o peso que vai para o estoque (o líquido menos os descontos)." The line is plain text, not a tooltip, and it is shown whenever the table has rows. It replaces the old reading of "Líquido" as the weight the stock uses.

**"Saldo negativo"** (#72, AC-5; built on 2026-12-31) marks the ticket whose posting left a balance below zero, a partner's or the company's own: the `warning` badge with `TriangleAlert` of the balances page. It tells what the posting did, so it stays after somebody covers the balance, and goes when the posting is undone or the ticket is sent again. It has no number, so everyone who reads tickets sees it. The ticket's page doesn't repeat it: the notice there says how the balance is today (`inventory/negative-balance.md`, section 1).

The gross, tare, and net weights are whole kilograms (7.2, `base="kg"`), but **the final weight is a decimal string of up to 3 places** (`final_weight_kg`, like `stock_weight_kg`, `discount_weight_kg`, and a discount's `weight_kg`), because the discounts are exact to the gram: the "Final" cell writes it from the string with a comma and no trailing zeros ("33.442,5 kg"), never through a float and never rounded to a whole kilogram; comparing "Final" with "Líquido" (to show or hide the second line) is done on grams. The weights are shown without sacas in the list: the ticket's detail has the sacas of a grain ticket. The list's items carry `product.product_category`, `product_subcategory`, and `product_unit` like the detail (Q69), and the list does not use them: it stays in kilograms, as built. The names are the ones the scale sent with this ticket; linking never rewrites them (`weighing` Linking, rule 5). The plate is the API's normalized one: uppercase letters and digits only ("ABC1D23").

## Row actions

The first column is the way into the ticket; the menu has the quick actions, each shown only when the member may do it and the situation allows it. Each opens the same dialog or page as in the detail (`ticket.md`), so the behavior is written once.

| Item | Visible when | What it does |
|---|---|---|
| Ver ticket | always | goes to `/balanca/tickets/{id}` |
| Corrigir | owner or `ticket:update` | goes to `/balanca/tickets/{id}/corrigir` |
| Marcar como avulsa / Desmarcar pesagem avulsa | owner or `ticket:update` | opens the dialog of `third-party-dialog.md`. For a ticket in the stock (`requested`, `posted`, `reversal_requested`) the item is disabled and its second line says "Desfaça o lançamento antes." |
| Relançar no estoque | owner or `ticket:update`, and the situation is `rejected` or `reverted` | opens the relaunch dialog of `ticket.md` |
| Desfazer lançamento | owner or `ticket:update`, and the situation is `posted` | opens the confirmation of `ticket.md` |
| Ver movimento | owner or `movement:read`, and the situation is `posted` | goes to `/estoque/movimentos/{stock_movement_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=ticket&registro={id}` |
| Remover | owner or `ticket:delete`; separated by a `Separator`, `text-destructive` | the confirmation of `ticket.md`. For a ticket in the stock the item is disabled and its second line says "Desfaça o lançamento antes." |

The menu button is named "Ações do ticket {código}".

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /tickets?page=&per_page=&search=&from=&to=&stock_status=&direction=&scale_id=&product_id=&partner_id=&partner_type=&third_party=&corrected=&product_alias_id=&participant_alias_id=` (`weighing_ticket_list`) → `{ data: TicketData[], meta }`, newest second weighing first (`second_weighing_at DESC, id DESC`); removed tickets are not listed. An invalid page, filter value, or period is a 422 `invalid` with `field` (the screen builds valid values; the message goes to the list's `Alert` if it ever happens). `scale_code` exists but is not used (see Filters) |
| The attention strip | one count, read from `meta.total` | `GET /tickets?possible_duplicate=true&per_page=1` (`weighing_ticket_list`) |
| Limpar filtros | as above | same list call |
| Row actions | as in the table above | see `ticket.md`, `ticket-correction.md`, `third-party-dialog.md` |

After a row action succeeds, the list, the count of the strip, and the summary of the bell (`GET /scale-reviews/summary`) are fetched again.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone). The strip's place stays empty until the count arrives; the table stays in its skeleton until then too |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the company has no scale | `Empty` with icon `Scale`, title "Nenhum ticket ainda", text "Cadastre a balança e ligue a automação a ela. Os tickets chegam sozinhos depois de cada pesagem.", button "Cadastrar balança" (only with `scale:create`); without that permission, the text only. Known only when the member may read scales; otherwise the next row applies |
| Empty (the default filters) | `Empty` with icon `ReceiptText`, title "Nenhum ticket neste período", text "Os tickets chegam sozinhos, assim que a balança termina cada pesagem. Escolha um período maior para ver mais.", button "Mudar o período" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum ticket corresponde ao período, à busca e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Empty, "Aguardando vínculo" | the same as the filtered one, with the text "Nenhum ticket está aguardando vínculo. Tudo o que chegou já foi para o estoque ou foi recusado." (a good result, said as such) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Error in the strip's count | the strip is simply not drawn; the list works |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (or "os parceiros"); the other filters keep working |
| Success of a row action | the toast of that action (see `ticket.md`) and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows its columns; between 768 and 1023 px it keeps six: "Ticket" (code, direction, scale), "Quando" under the code, "Produto" with "Produtor" under it in one cell, "Final" with "Líquido" under it (the final weight on top in `font-medium`, the net weight below in `text-muted-foreground`, each with its word: "Final 17.460 kg", "Líquido 18.000 kg"), "Situação", and the menu. From 1024 px all columns show. The filter bar is two rows from 768 px, and the "Filtros" sheet below, with "Aplicar" and "Limpar" in its footer and the count of active filters on its button ("Filtros (2)"). The pager is the phone version ("Anterior / Página 3 de 7 / Próxima").

## Accessibility

- Table `caption` "Lista de tickets da balança"; the first column is the link, named by the code; the actions column header is the hidden text "Ações".
- The situation, the direction, and the marks are words in badges with icons, never color alone; the situation of a ticket is read in the row ("48213, Entrada, No estoque, Corrigido").
- The weights are right-aligned text with the unit ("18.000 kg", "33.442,5 kg"); a "—" has the hidden text "não informado". The header "Final" carries the hidden words "peso que vai para o estoque", so the column is named for what it is; the "lançado pelo líquido" line is text, and its `title` repeats it in full without being the only place it is said.
- The strip is a polite status with a heading; its button is a real button with text that says where it goes; the count line is a sentence, not a badge.
- The result count under the title is announced politely after a filter changes ("21 tickets encontrados"). The period popover, the comboboxes, and the chips behave as in `movements.md`; the chip has a button named "Remover o filtro: só este participante", and focus goes to the page heading after it is removed.
- Disabled menu items keep their reason as visible text inside the item.

## Acceptance criteria covered

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-3 (the list returns `corrected` and filters by it; the screen shows "Corrigido") | the "Corrigido" mark in "Situação" and the "Correção" filter |
| AC-21 of `docs/product/features/stock-final-weight.md` (a scale resend that changes a ticket gives it the "Corrigido" mark) | the same "Corrigido" mark and the same "Correção" filter: a scale correction is not told apart in the list; the ticket page says "Corrigido pela balança" |

From `docs/product/features/third-party-weighing.md`:

| AC | Where |
|---|---|
| AC-7 (the list filters by `third_party`) | the "Pesagem avulsa" filter and the "Avulsa" mark |

From `docs/product/features/stock-final-weight.md`:

| AC | Where |
|---|---|
| AC-14 (the tickets list marks "Final" as the weight the stock uses; weights with a fraction show it; a ticket sent before shows "Lançado pelo peso líquido (regra anterior).") | the `font-medium` "Final" column written with its decimals, the line under the table, and "lançado pelo líquido" (its `title` is the full sentence) |
| AC-1 (a ticket answers `final_weight_kg` and `stock_weight_kg` as decimal strings) | the list reads `final_weight_kg`, `stock_weight_kg`, and `stock_status` to write the weight and to know a ticket was sent before the rule |

From `docs/product/features/negative-producer-balance.md`:

| AC | Where |
|---|---|
| AC-5 (the tickets list marks the ticket "Saldo negativo") | the "Saldo negativo" mark and the "Saldo negativo" filter |

No feature spec for the rest (#6). Derived from `weighing`: `list` is ordered by `second_weighing_at DESC, id DESC`; filters `scale_id`, a period by `second_weighing_at`, `scale_code`, `direction`, `third_party`, `corrected`, `stock_status`, `product_alias_id`, `participant_alias_id`, `product_id`, `partner_id` (optionally with a partner type), and `search`; removed tickets are not listed; a pesagem avulsa is `Skipped` and never alerted.

## Open points

- Nothing on this screen is assumed any more: the list, the filters (`search`, `from`, `to`, `partner_type`), and the fields (`scale_name`, `product.name`, `participants[].name`, `corrected`, `third_party`) are the module's own (Q24 and Q25 are in 14.1). The module is in `backend/openapi.json`.
- A total of the weight of the filtered tickets is not in the API (Q26) and is not designed.
- Whether a plate typed in the search may stay in the address is Q72.
