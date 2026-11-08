# Patterns: the filter bar (section 6.26)

The one layout for the filters of every list. It replaces the "everything inline" bar of 6.2 (search, then every select side by side) with: **search + 2 or 3 main filters visible, the rest behind "Mais filtros"**, the active hidden ones shown as removable chips. It only changes how filters are presented: no filter is removed and none changes what it does, its URL parameter, or its API parameter. The period, month, search, and chip rules of 6.2 still hold; the screen-by-screen choice of what is visible is in `filters-rollout.md`.

Why (user request of 2026-10-30): some lists show 8 or 9 controls at once and the clerk cannot tell which matter; other lists show one filter as wide as the whole screen. The second problem is a code cause, not taste: `AsyncCombobox` (behind `PartnerCombobox`, `ProductCombobox`, `OptionCombobox`, `MemberCombobox`, `FieldCombobox`) is `w-full`, so a filter combobox without `md:w-56` takes a full row of the wrapping bar (contracts, commissions, titles, applications, the commercial lists, withholdings...). `PeriodFilter` and `MonthRangeFilter` add `max-md:w-full` on the pages that use them alone.

## 6.26 Layout

```
Desktop (>= 768 px)
[ (lupa) Buscar por número…  ] [Situação: Abertos v] [Via assinada: Todos v] [Safra: Todas v] [ (sliders) Mais filtros (2) ] Limpar filtros
Filtros aplicados: [Produto: Soja (remover filtro) x] [Corretor: Nome (remover filtro) x]

Phone (< 768 px)
[ (lupa) Buscar…                        x ]
[Situação: Abertos v] [Via assinada: Todos v]        <- only the controls the spec marks "phone inline"
[ (sliders) Filtros (3) ]   Limpar filtros
Filtros aplicados: chips, wrapping
```

- **Order in the row:** search, main filters (in the order the spec lists), `Mais filtros`, `Limpar filtros`. The chip row is under the bar, only when a hidden filter is active.
- **How many are visible.** Up to 3 main filters beside the search. A screen with 4 filters or fewer shows them all and has no "Mais filtros". With 5 or more: 3 main + the rest in "Mais filtros". "Mais filtros" never holds a single filter: if only one would be left, it stays visible (so a screen shows at most 4). The search is not counted. The period is a filter and counts.
- **Which are main:** the ones the person touches in most visits and the ones other screens link to (the home counter, the month summary, "Ver histórico"). The spec of each screen in `filters-rollout.md` names them; a new list picks the same way.
- **Widths follow the content, never the row.** From 768 px no filter, alone or not, is wider than: select/status `w-auto` (min `9rem`, max `16rem`), period/month `w-auto`, combobox and harvest select `w-56`, search `w-72` (`lg:w-80`). Nothing in the bar is `w-full` from 768 px; below it every control is `w-full` in a column (touch target 44 px). A list with a single filter and no search shows that one filter at its natural width. The width is set by `FilterField` (below), not by each screen.
- **Spacing:** `gap-2` in the row, `gap-2` for the chips, `mb-4` under the bar. Between 768 and 1023 px the row wraps; the order is kept.

## "Mais filtros" on desktop

- Trigger: `Button` `outline`, icon `SlidersHorizontal` (`aria-hidden`), text "Mais filtros", and when there are active hidden filters a `Badge` `secondary` with the count. Accessible name: "Mais filtros" + the count with an `sr-only` " filtros ativos" ("Mais filtros 2 filtros ativos"); the visible text is the start of the name (WCAG 2.5.3). `aria-haspopup="dialog"`, `aria-expanded`.
- Panel: `Popover` (`align="start"`), `w-[min(36rem,calc(100vw-2rem))]`, `max-h-(--radix-popover-content-available-height)` with its own scroll, title "Mais filtros" (an `h2`, the popover's `aria-labelledby`), a grid `grid-cols-1 sm:grid-cols-2 gap-3` of the controls (each fills its cell), and a "Fechar" `ghost` button at the end. Dependent filters (Área then Setor) sit side by side and keep their rules.
- **A change applies at once** (the URL and the list change as with an inline filter), with no "Aplicar". The list stays visible behind and shows its normal "busy" state. Pickers inside the panel (partner, product) open their own popover on top; Esc closes the inner one first, then the panel.
- Focus: opening focuses the first control; Esc, "Fechar", and a click outside close it and return focus to the trigger. A period control inside the panel keeps its own popover.
- The panel is not remembered: a page opens with it closed. A hidden filter that comes active from the URL is visible in the chip row and in the count, so nothing active is ever out of sight.

## On phones

- The search is always visible. Controls marked **phone inline** in the screen's spec stay inline (at most 2; the contracts list keeps "Situação" and "Via assinada"). Every other filter, main or not, goes into the `Sheet` (side `bottom`) of 6.2 with its draft, "Aplicar" and "Limpar" in the footer, opened by an `outline` button: **"Filtros (n)"** when nothing is inline, **"Mais filtros (n)"** when something is. `n` counts the active filters inside the sheet.
- **Inside the sheet no field applies on its own**, the period included: every change stays in the draft until "Aplicar", and "Limpar" or closing the sheet without "Aplicar" leaves the list as it was. Only the **phone inline** controls (outside the sheet) apply at once. A screen that wants a filter to be instant on phones marks it **phone inline** in its spec; it never applies it from inside the sheet. (The "applies at once" rule above is the desktop panel's.)
- A list with 2 filters or fewer and nothing hidden keeps them inline, stacked, as today. The sheet's title is "Filtros", with the same focus return as 6.2. The sheet is grouped: "Principais" (the desktop's visible ones that are not inline) then "Outros" (the desktop's "Mais filtros"), each an `h3`, so the sheet has the same shape as the desktop.

## Active chips

- Every active filter that is **not visible in the bar** is a chip under it: a `secondary` `sm` `Button` with the text "{filtro}: {valor}" and an `X` (`aria-hidden`), in a `ul` named "Filtros aplicados" (`li` per chip). The button's name is "{texto} (remover filtro)" ("Safra: 2025/26 (remover filtro)"), as the chips of 6.2.
- Visible filters do not repeat as chips: their trigger already says the value ("Situação: Abertos").
- Removing a chip takes the filter off, goes back to page 1, and moves focus to the next chip, or the previous one, or the "Mais filtros" button when none is left (this differs from the chips of 6.2 that came from a link, where focus goes to the heading: there the chip was the whole filter, here the bar is still on screen). The result count announcement of the list (`role="status"`) says the new total.
- The values that arrive from a link with no control of their own (6.2 chips: ticket, contract, movement, talhão, origem) are the same component and the same row, placed **first** (they are the whole scope of the list), then the chips of hidden filters. A chip with no `value` shows only its text ("Só deste movimento"), and its name is "{texto} (remover filtro)". If the bar has no filter button at that width (for example a list with no "Mais filtros" on desktop), focus goes to the heading, as in 6.2; if it has one (the "Filtros" button of the phone sheet included), focus goes to that button.

## "Limpar filtros"

One button for the whole bar, `ghost`, last in the row, only when the search or any filter is different from the screen's default. It clears the search, the main filters, and the hidden ones, going back to the defaults the spec names (the contracts list goes back to "Abertos"). Focus goes to the search box. This is the 6.2 button, unchanged; the sheet's "Limpar" does the same and closes the sheet.

## Safra padrão (the platform's default harvest)

The member may choose a default safra next to the company (`app-shell.md` 3.3). Every list with a safra filter starts with it, through `useHarvestFilter` (`lib/harvest-filter.ts`); no screen reads the stored choice by itself.

- The URL parameter `safra` keeps three states: absent (the default: the platform's safra, or the screen's own default when the platform's is "Todas"), `todas` (all safras, chosen on that screen), or a safra id (or `sem-safra` on the stock screens). An explicit value in the URL always wins.
- Choosing the default safra on a screen leaves `safra` out of the URL; choosing "Todas" writes `safra=todas` only when the default is a safra. A change on a screen never changes the default.
- The default counts as an active filter, because it narrows the list: a hidden Safra shows its chip and counts in "Mais filtros"/"Filtros (n)", and the filtered empty state is shown when the list is empty. "Limpar filtros" (the bar and the empty state, on every screen, through one shared helper, `clearWithHarvest`) clears the other filters and goes to "Todas" (`safra=todas`); afterwards the bar shows no clear button, and `safra=todas` is not counted. Removing the Safra chip does the same for that filter alone. Exception: Aplicações and Colheitas show the safra as a main select that is always visible, with the screen's own default (the safra in progress or the platform's), so their "Limpar" goes back to that default as in 6.2.
- Known limit: the menu and the stored default read the first 100 safras (`per_page: 100`), newest first (`starts_on` descending). A stored safra beyond that is treated as removed and shown as "Todas" (the stored value is kept).
- Changing the default updates the open list at once (also from another tab) and goes back to page 1 when the list follows the default.
- A list opened from a record link (contrato, ticket, movimento, origem) ignores the default. Links that mean "everything of this product" (Ver saldos, Ver movimentos of a product or an input balance, the unsigned contracts card) carry `safra=todas`.
- Screens that need one safra (Posição da safra, Comparativo de safras) start with the default when it is in the list; with "Todas" they keep their own choice (the newest, or the one in progress). Farming lists (Aplicações, Colheitas) start with the default, else the safra in progress. The home card "Contratos: compra e venda" shows only the default safra.

## The component

Evolve `components/shared/filter-bar.tsx` (the `FilterBar` of 6.2, which also owns the sheet, the draft, and `useInsideFilterSheet`). Backwards compatible: a screen that passes no `renderMore` and no `chips` keeps working as today until it is migrated.

| Prop | Meaning |
|---|---|
| `search` | The search node (as today). A period control is no longer put in this slot (`tickets`, `shifts`, `observations` do): it is a main filter. |
| `renderFilters(values, change)` | **Main** filters (as today, now meaning "visible in the bar"). |
| `renderMore?(values, change)` | The filters of "Mais filtros". Absent: there is no button. |
| `moreActiveCount` | How many of those are active (the badge). |
| `chips?` | `{ key, label, value?, onRemove }[]` for the link values and the active hidden filters (`value` omitted for link chips such as "Só deste movimento"); the screen builds them from the values it already reads (including the "not found" texts of Q99/Q106). |
| `values`, `onChange`, `isFiltered`, `onClear` | As today. |
| `filterCount`, `activeCount`, `sheetFrom` | Kept while screens migrate; the new rule (sheet from 3 on phones when anything is hidden) is built in, so `sheetFrom` is dropped at the end. |

New small shared parts in `components/shared/`:

- **`FilterField`**: wraps one control and gives it the width of its kind (`kind="select" | "combobox" | "period" | "switch"`) and, on phones, the placement (`phone="inline"`; the default is the sheet). The width lives here once, so no screen repeats `md:w-56` and none forgets it.
- **`FilterChips`**: the chip row above.
- `AsyncCombobox`/`OptionCombobox` with `variant="filter"` stop defaulting to `w-full` from 768 px (they take the width of `FilterField`); `PeriodFilter` and `MonthRangeFilter` drop `max-md:w-full` from the pages and are `w-full` only below 768 px. The standalone bars of `cost`, `category-report`, `employee-payments-summary`, `harvest-position` become a `FilterBar` with only `renderFilters` (one or two controls, natural width).
- `tasks-filters.tsx`'s local `MoreFilters` (a `Collapsible`) is removed in favour of `renderMore`.

Everything is built from existing shadcn parts (`Popover`, `Sheet`, `Button`, `Badge`, `Select`, `Command` via the pickers). No new dependency.

## Rules of behavior that the code must keep

Two rules that lived only in code comments (removed in the filters integration, review `cr-int-filters-a`, "Recheck 7639db2") and are now written here.

### The name on a chip (`chipNameOf`)

A chip, and a closed picker control, never show the **raw id** of a record. The text comes from the lookup of the record and follows four cases, in this order:

| Case | The chip says |
|---|---|
| The lookup is still running | "…" (the value part of "{filtro}: …") |
| The lookup finished and found the record | its name |
| The lookup finished and found nothing (removed record, old link, another company's id) | "não encontrado" ("Parceiro: Parceiro não encontrado" as in 6.2 and `contracts.md`; the screen's own wording of Q99/Q106 wins when it has one) |
| The member may not read that kind of record, so no lookup is made | the neutral word "selecionado" ("Produto: selecionado"); the filter still applies and the chip is still removable |

The accessible name follows the visible text: "{texto} (remover filtro)". An id in the URL that the member cannot resolve is never printed, not even while loading.

### A document filter that applies only when complete (the invoices' CPF/CNPJ)

Applies to any filter whose value is a document typed in the bar (today `screens/fiscal/invoices.md`, "CPF ou CNPJ"):

- **Three states of the typed text:** empty (applies as "no filter"), a **whole** CPF (11 characters) or CNPJ (14), and **incomplete** (anything else that is not empty). Incomplete text never goes to the URL or to the API.
- **Incomplete in the bar** (desktop, inline): the field shows its error text "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." (`aria-invalid`, linked by `aria-describedby`), the list keeps the applied document.
- **"Aplicar" in the phone sheet with an incomplete field does not close the sheet.** It stays open, the other drafted filters stay as they are, focus goes to the document field, and the field says why with the same text (an error under the field, `role="alert"` on the first refusal; repeated clicks do not stack messages and each refused click moves focus to the field again). Nothing is applied until the field is empty or whole.
- **Closing the sheet without "Aplicar"** (Esc, "Fechar", swipe, outside click) **drops the draft**, including the incomplete text, and **keeps the document that was already applied**: the next time the sheet opens, the field shows the applied document, or empty when none was applied.
- "Limpar" in the sheet and "Limpar filtros" clear the draft and the applied document alike.

Tests (`frontend-qa`): the four chip cases, with the member who cannot read the record; "Aplicar" with 5 digits does not close the sheet and shows the text; closing with 5 digits typed and reopening shows the applied document.

## Accessibility

- The bar is a `div role="group"` with `aria-label="Filtros da lista"`; the search keeps its own `role="search"`.
- Names, contrast, and touch target: from the tokens; the trigger is 44 px on phones, 40 px from 768 px.
- Keyboard: Tab order is the visual order (search, main filters, "Mais filtros", "Limpar filtros", the chips). Enter/Space opens the panel; Esc closes the innermost layer; nothing traps focus in the non-modal panel; the sheet is modal and returns focus to its button.
- The count of the list is announced (`role="status"`, polite) after a filter changes, like today; opening the panel is not announced as a result.
- Reflow: at 320 px (400 % zoom) the bar is one column, the panel is full width, no horizontal scroll. Reduced motion: no slide on the sheet and no fade on the panel (the shadcn animation classes are already under `motion-safe`/the tokens of 2.4; the test checks it).
- Color is never the only signal: an active hidden filter has the count in text and a chip with words.

## Tests for the migration (`frontend-qa`)

Per migrated screen: the visible set is the spec's; every moved filter is still reachable and still sends the same API parameter; a hidden active filter shows its chip and the badge; removing the chip clears the URL parameter; "Limpar filtros" restores the default; axe on the closed and the open panel; at 360 px the sheet opens, applies, and returns focus; no control is wider than its kind from 768 px (the stretched-filter regression).
