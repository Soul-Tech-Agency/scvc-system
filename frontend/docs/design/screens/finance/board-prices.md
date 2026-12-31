# Lousa

**Route:** `/comercial/lousa` · **Layout:** App · **Users:** the grain buyer and the office clerk (post the price whenever it changes, several times a day), the owner or manager (what the company is paying now and what it paid); read-only for anyone with only `board_price:read` · **Permission to open:** owner or `board_price:read`; the actions need `board_price:create` and `board_price:delete`; choosing a product needs `product:read` · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/board-price-and-settings.md` (BoardPrice, BoardPrice and Settings usecases, Errors), `backend/crates/finance/CLAUDE.md` (Money, prices, and quantities, Routes), contract `src/infra/http/board_price.rs` (`finance_board_price_*`), `docs/product/features/contract-payment-modalities.md` (the lousa changes during the day; AC-5 to AC-7). Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.5, 6.12, 7.1, 7.4, 8.

## Purpose

The lousa is the price per saca the company posts for a grain. It changes during the day, sometimes more than once, so it is a **history**: each entry is a price from a moment on. A purchase priced by the lousa keeps the entry it used and a copy of its price, so a later entry never changes it. For that reason an entry is never edited: a new price is a new entry.

The page has two jobs, in this order: post a price fast ("Lançar lousa", the thing the clerk does every morning and every time the market moves), and see what is in effect now and what was posted before.

## Layout

```
+------------------------------------------------------------------------------+
| Lousa                                                  [ + Lançar lousa ]    |
| O preço por saca que a companhia paga pelo grão. Cada mudança é uma lousa    |
| nova, que vale a partir da hora dita. O que já foi comprado não muda.        |
|                                                                              |
| Em vigor agora                                                               |
| +--------------------------------------------------------------------------+ |
| | Produto         Preço por saca       Vale desde                    [..]  | |
| | Soja            R$ 121,50 / sc       10/03/2026 14:00     [ Atualizar ]  | |
| | Milho           R$ 58,00 / sc        10/03/2026 08:00     [ Atualizar ]  | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Histórico                                                                    |
| [ Produto: Todos v ] [ Período: Últimos 7 dias v ]            Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Vale desde          Produto   Preço por saca     Lançada em          [..] | |
| | 10/03/2026 14:00    Soja      R$ 121,50 / sc     10/03/2026 14:02    [..] | |
| | 10/03/2026 08:00    Soja      R$ 120,00 / sc     10/03/2026 07:58    [..] | |
| | 10/03/2026 08:00    Milho     R$ 58,00 / sc      10/03/2026 07:59    [..] | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 31      Linhas por página [20 v]               < Anterior 1 2 Próxima > |
+------------------------------------------------------------------------------+
```

"Em vigor agora" is a short table with one row per grain that has a lousa in effect now; it is not paginated. "Histórico" is the standard list (6.1).

Phone (360 px): "Em vigor agora" as list rows with the product, the price at the right, "desde 14:00" below (an entry that took effect on another day reads "desde 09/03/2026 08:00"), and "Atualizar" as an `outline` button at 44 px; "Lançar lousa" under the title, full width, the page's one primary button. The history rows: the product and the price on the first line, "Vale desde {data e hora}" and "Lançada em {data e hora}" below.

## Components

`PageHeader`, `FilterBar` (`ProductCombobox` for grain, `PeriodFilter`, "Limpar filtros"), `Table` ("Em vigor agora": no paging), `DataTable` with `mobileRow` and the pager ("Histórico"), `Money` (per saca), `DateTime`, `DropdownMenu`, `Dialog` (post a price), `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters (the history)

The default view is the last 7 days, newest `effective_at` first (the API's order), 20 per page. The lousa moves daily, so a week shows the pattern without a wall of rows; "Todo o período" is enabled.

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Período | "Período: Últimos 7 dias" | the presets of 6.2 plus "Todo o período"; on `effective_at` | `periodo`, `de`, `ate` | `from`, `to`: **moments** (ISO 8601 with the offset, built as 6.2 says), both included |

"Em vigor agora" ignores the filters. A change in a filter goes back to page 1; "Limpar filtros" puts the period back to Últimos 7 dias.

## Columns

"Em vigor agora":

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name; a product the stock no longer finds (`product_name` is `null`) reads "Produto removido" | left | `product_name` |
| Preço por saca | `Money` with `per="sc"` | right, `tabular-nums` | `price_per_sack` |
| Vale desde | date and time | right, `tabular-nums` | `effective_at` |
| (Ações) | "Atualizar" (`outline`, `sm`; owner or `board_price:create`): opens the dialog with the product chosen and the focus on the price. Its accessible name is "Atualizar a lousa de {produto}" (the visible word is its start, WCAG 2.5.3) | right | — |

"Histórico":

| Column | Content | Alignment | API field |
|---|---|---|---|
| Vale desde | date and time | left, `tabular-nums` | `effective_at` |
| Produto | the name (as above) | left | `product_name` |
| Preço por saca | `Money` with `per="sc"` | right, `tabular-nums` | `price_per_sack` |
| Lançada em | date and time (when it was typed, which can differ from when it takes effect) | right, `tabular-nums` | `created_at` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions (history)

| Item | Visible when | What it does |
|---|---|---|
| Lançar outra lousa de {produto} | owner or `board_price:create` | opens the dialog with the product chosen |
| Ver compras de {produto} | owner or `purchase:read` | goes to `/comercial/compras?produto={id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=board_price&registro={id}` |
| Remover | owner or `board_price:delete`; separated by a `Separator`, `text-destructive` | the confirmation below |

There is no "Editar": under the header, the line "A lousa não se edita: um preço novo é uma lousa nova." says why. The menu button is named "Ações da lousa de {produto} de {data e hora}".

**Remover confirmation (`simple`):** title "Remover a lousa de {produto} de {data hora}?"; text "Ela sai do histórico, e a lousa anterior volta a valer a partir daquele momento. Só é possível se nenhuma compra ou venda usou este preço. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Lousa removida." and both tables reload. If the API refuses with `board_price_in_use`, its message shows in an `Alert` inside the dialog with the line "Uma compra ou venda já usou este preço. Para corrigir o preço de agora, lance uma lousa nova." (AC-7).

## Dialog: Lançar lousa

```
+--------------------------------------------------------------+
| Lançar lousa                                            [x]  |
| O preço novo vale a partir da hora abaixo.                   |
|                                                              |
| Produto                                                      |
| [ Soja                                                   v ] |
| Preço por saca                                               |
| [ R$ 121,50 ] por saca                                       |
| Agora vale R$ 120,00 desde as 08:00. A mudança é de +R$ 1,50.|
|                                                              |
| Vale a partir de                                             |
| [ 10/03/2026 ] [cal]   [ 14:00 ]                             |
|                                                              |
| As vendas sem preço feitas a partir do momento desta lousa   |
| passam a ter preço: as feitas a produtores e as de contrato  |
| pela lousa do dia. As outras não mudam.                      |
|                                                              |
|    [ Cancelar ] [ Lançar e adicionar outra ] [ Lançar lousa ] |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Produto | `ProductCombobox` limited to grain | yes | the product of the row that opened the dialog, else the filter's, else empty | "Escolha o produto." · from the API: `product_not_grain` | `product_id` |
| Preço por saca | `MoneyInput` with the addon "por saca" | yes | empty | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Vale a partir de | a `fieldset` whose legend is "Vale a partir de", with a `DateInput` (hidden label "Data") and a time `Input` (`00:00`, hidden label "Hora"), in Brasília time | yes | now | "Informe a data e a hora." · "A lousa não pode valer a partir de um horário que ainda não chegou." · from the API on a duplicate (`board_price_exists`, 409, no `field`): "Já existe uma lousa deste produto valendo a partir desse momento." and, under it, "Mude a hora." | `effective_at` (ISO 8601 with the Brasília offset; optional in the API, where it defaults to now, but the dialog always sends it; a moment in the future is a 422 `invalid` on this field) |

- **The line under the price** appears when a lousa of the chosen product is in effect (it needs `board_price:read`, which the page already needs): "Agora vale R$ 120,00 desde as 08:00. A mudança é de +R$ 1,50." The difference is `new price − price now` (Q100), in cents, integer math: a rise is written with "+" ("+R$ 1,50"), a fall with the minus sign ("−R$ 2,00"), and no change as "R$ 0,00". It is display only, and it waits for a typed price above zero (until then the line stops after "desde …"). When the entry took effect on another day, the moment is written with the date: "Agora vale R$ 120,00 desde 09/03/2026 às 08:00." ("desde as 08:00" only for today). Without a lousa in effect: "Ainda não há lousa deste produto."
- **A moment in the past** is allowed (the clerk forgot to post at 08:00). When the date and time are before now, an `Alert` (info) says "Este preço vale a partir de um horário que já passou. As compras e vendas já feitas continuam com o preço que usaram."
- **The last line** of the dialog is always shown, because posting a lousa can price sales that were waiting for one: to producers, and of a contract at the lousa do dia (`contract-by-value.md`; `stock-and-pricing.md`, Later).
- **"Lançar e adicionar outra"** posts, shows the toast, clears the product and the price, puts the date and time back to now, and puts the focus on "Produto": the morning routine of posting soy, corn, and wheat in a row.
- **Autofocus:** "Produto", or "Preço por saca" when the product came with the dialog. Enter submits.

## Actions

| Action | What it does | Call |
|---|---|---|
| Lançar lousa, Atualizar (`board_price:create`) | opens the dialog; on 201 it closes, toast "Lousa lançada.", both tables reload | `POST /board-prices` with `product_id`, `price_per_sack`, `effective_at` (`finance_board_price_register`) |
| Open the page | "Em vigor agora" and the history | `GET /board-prices?in_effect_at={now}&per_page=100` (for each product, only the entry in effect at that moment; `now` is the moment of each read, not the moment the page opened, so a refresh after a lousa took effect shows it) and `GET /board-prices?page=&per_page=&product_id=&from=&to=` (`finance_board_price_list`; latest `effective_at` first) |
| Remover | the confirmation above | `DELETE /board-prices/{id}` (`finance_board_price_remove`; 422 `board_price_in_use`; 409 `conflict` when a purchase or sale used it at the same time) |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; a skeleton of 3 rows for "Em vigor agora" and 8 for the history (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no lousa ever | `Empty` in place of both tables: icon `TrendingUp`, title "Nenhuma lousa lançada", text "A lousa é o preço por saca que a companhia paga pelo grão. Lance a lousa de cada grão para que as compras tomem o preço do dia.", button "Lançar lousa" (only with `board_price:create`) |
| Empty "Em vigor agora", history not empty | the section says "Nenhum grão tem lousa em vigor agora." with the button "Lançar lousa" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma lousa corresponde ao período e ao produto escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the product field is replaced by "Você não tem permissão para ver os produtos."; a required one keeps the dialog's button disabled, with an `Alert` info |
| 409 `board_price_exists` | under the time: the text above |
| 422 `product_not_grain` ("A lousa e os contratos são só para produtos da categoria Grão.") | under "Produto", with the focus on it (the picker lists grain only, so it only happens if the product's category changed) |
| 404 `not_found` (the product was removed) | `Alert` at the top of the dialog with the API's message; the picker is refreshed |
| 409 `conflict` (a priced sale changed at the same time) | toast with the API's message; the person tries again |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top of the dialog |
| Submitting | "Lançando…" with `Spinner`; the fields and the buttons disabled; the dialog does not close until the API answers |
| Network failure | `Alert` destructive in the dialog "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toast "Lousa lançada." |

## Responsive

360 px as above. The dialog's date and time stack; the price field has `inputMode="numeric"`; the footer stacks with "Lançar lousa" on top and "Lançar e adicionar outra" `secondary` in the middle. The product picker opens as a bottom sheet (6.12).

## Accessibility

- Two tables, each with a hidden `caption` ("Lousa em vigor agora", "Histórico da lousa"); the first column of "Histórico" is a date, not a link, because the entry has no page.
- Every price carries "R$" and "/ sc". The difference line is text, `role="status"`, and updates politely, at most once per second; "+" and "−" are written.
- After "Lançar e adicionar outra" focus lands on "Produto" and a polite status says "Lousa lançada. Formulário limpo."
- Focus after a removal goes to the "Histórico" heading.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-5 (a later entry does not change a purchase already priced) | the page's description and the removal text; `purchase.md` shows the entry each purchase used |
| AC-6 (no entry in effect is `board_price_missing`; an entry can not take effect in the future) | the validation of "Vale a partir de"; `board_price_missing` is shown in the purchase form (`purchase-form.md`) with a link that opens this dialog |
| AC-7 (an entry used by a purchase or sale is not removed: `board_price_in_use`; entries are never edited) | no "Editar" anywhere; the removal confirmation and its error |
| AC-4 (the lousa in effect at the moment of a fixation) | the history's "Vale desde" column is what `purchase-form.md` reads to offer the entries of a day |

Story: "As a clerk, I want to post the lousa whenever it changes during the day, so that each purchase takes the price of its moment."

## Open points

- The list also takes `in_effect_on` (a date: the entries in effect at some moment of it) for the purchase form (`purchase-form.md`); this page uses `in_effect_at`. Q36's lousa item is answered.
- A lousa per harvest is out of scope (the module says "not now"); one history per product is what the page shows.
- Which products have no lousa at all is not known to the page (it lists only those with an entry); a "product without lousa" hint would need the products list and is not designed.
