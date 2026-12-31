# Patterns: the filter bar (section 6.26)

The one layout for the filters of every list. It replaces the "everything inline" bar of 6.2 (search, then every select side by side) with: **search + 2 or 3 main filters visible, the rest behind "Mais filtros"**, the active hidden ones shown as removable chips. It only changes how filters are presented: no filter is removed and none changes what it does, its URL parameter, or its API parameter. The period, month, search, and chip rules of 6.2 still hold; the screen-by-screen choice of what is visible is in `filters-rollout.md`.

Why (user request of 2026-10-30): some lists show 8 or 9 controls at once and the clerk cannot tell which matter; other lists show one filter as wide as the whole screen. The second problem is a code cause, not taste: `AsyncCombobox` (behind `PartnerCombobox`, `ProductCombobox`, `OptionCombobox`, `MemberCombobox`, `FieldCombobox`) is `w-full`, so a filter combobox without `md:w-56` takes a full row of the wrapping bar (contracts, commissions, titles, applications, the commercial lists, withholdings...). `PeriodFilter` and `MonthRangeFilter` add `max-md:w-full` on the pages that use them alone.

## 6.26 Layout

```
Desktop (>= 768 px)
[ (lupa) Buscar por número…  ] [Situação: Abertos v] [Via assinada: Todos v] [Safra: Todas v] [ (sliders) Mais filtros (2) ]
Filtros aplicados: [Produto: Soja (remover filtro) x] [Corretor: Nome (remover filtro) x]  Limpar filtros

Phone (< 768 px): see 6.26a "Phones"
[ (lupa) Buscar…               ] [ (sliders) Filtros (3) ]
[Situação: Abertos v] [Via assinada: Todos v] →       <- only the controls the spec marks "phone inline"
[chips…] Limpar filtros →
```

- **Order:** line 1 is search, main filters (in the order the spec lists), `Mais filtros`. Line 2 (only when the list is filtered) is the chips, then `Limpar filtros` (6.26a).
- **How many are visible.** Up to 3 main filters beside the search. A screen with 4 filters or fewer shows them all and has no "Mais filtros". With 5 or more: 3 main + the rest in "Mais filtros". "Mais filtros" never holds a single filter: if only one would be left, it stays visible (so a screen shows at most 4). The search is not counted. The period is a filter and counts.
- **Which are main:** the ones the person touches in most visits and the ones other screens link to (the home counter, the month summary, "Ver histórico"). The spec of each screen in `filters-rollout.md` names them; a new list picks the same way.
- **Widths follow the content, never the row.** From 768 px no filter, alone or not, is wider than its kind allows; the exact widths, the height budget, and the phone layout are in **6.26a** below (they replace the first widths of this section: combobox `w-56` and search `w-72`/`lg:w-80` made the row wrap at 1280 px). Nothing in the bar is `w-full` from 768 px. A list with a single filter and no search shows that one filter at its natural width. The width is set by `FilterField` (below), not by each screen.
- **Spacing:** `gap-2` in the row, `gap-2` for the chips, `mb-4` under the filter area. The wrapping rules are in 6.26a.

## 6.26a Density: how much of the screen the filters may take (2026-11-04)

User request of 2026-11-04: "os filtros visualmente estão feios, preenchendo a tela inteira do usuário". The screenshots and measures behind these rules are in the report `inbox/reports/design-filters-layout.md`. The version before 6.26 stacked every picker as a full-width row (contracts: 6 rows, 324 px of filters before the first contract at 1440 × 900); 6.26 fixed that, and this section fixes what was still loose: the row wrapping at 1280 px, triggers wider than their text, "Limpar filtros" alone on a line, three different trigger looks in one row, and a phone bar that takes half the screen.

### The two lines

The filter area is at most **two lines** on desktop and tablet in the default state, and has a fixed anatomy:

```
Line 1, controls:  [ (lupa) Buscar…   ] [Situação: Abertos v] [Via assinada: Todos v] [Safra: Todas v] [(sliders) Mais filtros 2]
Line 2, applied:   [Produto: Soja x] [Parceiro: Cooperativa Agrop… x]  Limpar filtros
```

- **Line 1** holds the search, the main filters, and "Mais filtros". Nothing else.
- **Line 2 ("applied")** exists only when the list is filtered (`isFiltered`): the chips (link chips first, then hidden filters), then **"Limpar filtros" at the end of this line**. "Limpar filtros" moves out of line 1: on line 1 it was the item that wrapped alone. When only a visible filter changed (no chip), line 2 holds just "Limpar filtros".
- The `ul` "Filtros aplicados" keeps its name; "Limpar filtros" sits after the `ul`, as its neighbor in a row that does not wrap (from 768 px: outer `flex items-start gap-2`; `ul` `min-w-0 flex flex-wrap gap-2`; the button `shrink-0`, `size="sm"`, 32 px like the chips, 44 px on phones). Only the chips wrap, so **"Limpar filtros" is never alone on a line**: with short chips it follows the last chip; when the chips wrap, it stays at the end of their first line. The Tab order stays: search, main filters, "Mais filtros", chips, "Limpar filtros" (the chips before the clear button; update the order in "Accessibility" below accordingly).

### Height budget (closed panel, measured from the top of line 1 to the bottom of the filter area)

| Width | Default (nothing filtered) | Filtered | Never more than |
|---|---|---|---|
| ≥ 1280 px | 1 line: **40 px** | 2 lines: **80 px** (40 + 8 + 32) | 80 px, with chips truncated, not wrapped onto a 3rd line, up to 4 chips with one of them long; a 2nd long chip or a 5th+ chip may wrap once (120 px) |
| 1024–1279 px | 1 line (40 px) when it fits, else 2 control lines (88 px): contracts needs 850 px and has about 800 px at 1100 with the sidebar open | up to 128 px (one chip line) | 168 px with up to 4 chips (two chip lines); a 5th+ chip may add a line |
| 768–1023 px | up to 2 control lines (88 px) | up to 128 px (one chip line) | 168 px with up to 4 chips (two chip lines); a 5th+ chip may add a line |
| < 768 px (phone) | **44 px** (1 line) or 96 px when the screen has "phone inline" controls | + 1 line of chips (52 px) | **148 px** |

`frontend-qa` checks these with `boundingBox()` of `role="group"` "Filtros da lista" on contracts, tickets, tasks, purchases, and audit at 1920 × 1080, 1440 × 900, 1280 × 720, 768 × 1024, and 360 × 800 (light and dark: the layout is the same, so dark is a visual check only). On a screen with a scope note (contracts, "Parceiro"), the filtered case also checks the note: it is outside the group, and the distance from the top of the group to the top of the next content is within the table of "The scope note of an applied filter".

### Widths (from 768 px), set only by `FilterField`

| Kind | Width | Notes |
|---|---|---|
| search | `md:w-60 xl:w-72` (240 / 288 px) | was `w-72`/`lg:w-80`; the placeholder is short ("Buscar por número", "Buscar por código, placa ou nome") and the hint under it is not used in the bar |
| select (`FilterSelect`) | `w-auto`, `min-w-36` (9 rem), `max-w-64` (16 rem) | unchanged |
| combobox (partner, product, member, option, field) **and harvest select** | `w-auto`, `min-w-36`, `max-w-64`, the name truncated with `title` | was a fixed `w-56`: "Safra: Todas" took 224 px with 100 px of empty border. The list that opens keeps `min-w-72` (its own width), so long names are readable in the list |
| period / month | `w-auto` | unchanged |
| "Mais filtros" | `w-auto` | unchanged |
| chip | `max-w-72` (288 px) at every width, and never wider than its row, one line, `truncate`, the full text in the accessible name (already "{texto} (remover filtro)") and in `title` | was `whitespace-normal` with `wrap-anywhere`: a long partner made a two-line chip; then `max-w-48` (phones `max-w-56`), which cut the value at the end of the text ("Só deste contrato: 0…", 2026-12-31) |

With these widths the default state of every screen in `filters-rollout.md` fits one line at 1280 px with the sidebar open (976 px of content): contracts is 240 + 154 + 166 + 144 + 114 + 4 × 8 = 850 px. A long chip, three ordinary ones and "Limpar filtros" also fit one line there: 288 + about 420 + 3 × 8 + 8 + about 125 = 865 px.

### Wrapping (768–1279 px)

- Line 1 wraps (`flex-wrap`). **"Mais filtros" may be alone on the second control line**, at the start of the line and at natural width (never `w-full`, never pushed right). Decided on 2026-11-06, replacing the rule that glued it to the last main filter: the bar takes the filters through `renderFilters`, so it cannot reach the last one, and gluing never saves a line (the two would go down together and the height is the same or larger). The height budget above is the check.
- Line 2: only the chips wrap (see "The two lines"). **An applied filter is never hidden:** no "+n" chip and no sideways scroll from 768 px, because the chip is the only sign of a hidden filter and a mouse user has no way to see what is off-screen. On phones the line scrolls sideways (below).

### Phones (< 768 px)

Replaces the phone drawing of 6.26 Layout (the rules of the sheet itself, draft, "Aplicar", "Limpar", groups, do not change):

```
Line 1: [ (lupa) Buscar…              ] [(sliders) Filtros 3]     <- one row: search flex-1, button w-auto
Line 2: [Situação: Abertos v] [Via assinada: Todos v] →            <- only "phone inline" controls; one row, scrolls sideways
Line 3: [Produto: Soja x] [Parceiro: Coop… x]  Limpar filtros →     <- applied line; one row, scrolls sideways
```

- **Line 1 is one row**: the search takes the free width (`flex-1 min-w-0`), the "Filtros (n)"/"Mais filtros (n)" button sits at its right at natural width (44 px tall). On a screen with no search the button is alone, at natural width, not `w-full`.
- **Phone inline controls** (at most 2, as before) are one row, `flex gap-2 overflow-x-auto` with each control at natural width (`w-auto`, 44 px tall), not one full-width row each. The row has `role="group"` from the bar, no extra name. When the two fit (most screens at 360 px do not), nothing scrolls.
- **The applied line** is one row that scrolls sideways (`flex flex-nowrap gap-2 overflow-x-auto`, `scroll-padding-inline: 1rem`), chips truncated at `max-w-72`, 44 px tall, "Limpar filtros" last. Removing a chip keeps the focus rule of "Active chips" (the focused chip scrolls into view).
- Nothing in the closed bar is taller than 44 px; the closed bar never exceeds 148 px.
- Reflow (320 px, 400 % zoom): the side scrolling is inside the component, not the page (`horizontalOverflow` stays 0); every control stays reachable by Tab.

### One trigger look

Every control in line 1 looks the same, so the row reads as one bar:

- A pill (approved by the user, 2026-12-24): height `h-10` from 768 px (`h-11` below), `rounded-full`, `bg-card`, `shadow-sm`, 16 px at the sides, text `text-sm font-medium` (10 px and `font-normal` from 768 to 1439 px, so the bar keeps its one line at 1280 px), visible text "{Rótulo}: {valor}", and a chevron (`size-4`, `text-muted-foreground`) at the end. `FilterBar` draws it with the class `filter-pills`, so a filter has no look of its own. In "Mais filtros" and in the phone sheet the same controls look like form fields. The search keeps the `border-input` edge, rounded.
- The period keeps its value-only text ("Últimos 7 dias"; the label stays `sr-only`, as in 6.2).
- "Mais filtros" stays a `Button outline` with its icon (it is a command, not a value).
- Once the list is filtered, a filter with a value has the `accent` background, `primary` text, and a 1.5 px `primary` outline: never color alone, and the words always say the value. A filter whose value is the screen's default passes `active={false}`.

### The scope note of an applied filter (ruling D1, 2026-11-14)

Some filters need one sentence to say what they match (the contracts' "Parceiro": "Mostra os contratos em que {nome} é o comprador ou um dos outros compradores.", `screens/finance/contract-buyers.md`). That sentence is a **scope note**. It is page content, not part of the filter area, and it has its own place and its own allowance:

- **Where:** directly **under** the filter area, as its next sibling, **outside** `role="group"` "Filtros da lista" (`mt-2`, `text-sm text-muted-foreground`, one `p`). Never above the bar (the bar would move down when the filter is chosen, under the hand that chose it), never only in a chip's `title` (a description that is not visible is not a description), never inside the group.
- **When:** only while that filter is on. In the default state there is no note and no reserved space.
- **One note per screen.** If two filters with a note are on together, their sentences share the one `p`.
- **Allowance, on top of the filter budget above** (the note is not counted in the group's height; the two are checked together). The measure is from the top of line 1 (the group's top) to the **top of the next content** (totals, table), so it holds three parts: the filter budget of the width, the note with its 8 px gap, and the **16 px page gap** (`mb-4` under the filter area, "Spacing" above), which sits under the note when there is one. The 16 px is counted once and is the same gap every list has without a note (D1 addendum, 2026-11-14):

| Width | Note (8 px gap + lines of 20 px) | Top of line 1 to the top of the next content = filter budget + note + 16 |
|---|---|---|
| ≥ 1280 px | one line: **28 px** | 80 + 28 + 16 = **124 px** (up to 4 chips) |
| 768–1279 px | one line: **28 px**; **two lines: 48 px** when the sentence does not fit the line (a long name, or two sentences). Never three | one chip line: 128 + 28 + 16 = **172 px** with a one-line note, 128 + 48 + 16 = **192 px** with a two-line note. Ceiling (two chip lines and a two-line note): 168 + 48 + 16 = **232 px** |
| < 768 px | wraps, at most 3 lines: **68 px** | 148 + 68 + 16 = **232 px** |

- The 8 px gap is inside the note's figure and the 16 px page gap is its own term; neither is added twice. A test asserts the note's line count for its fixture (20 px at ≥ 1280; 20 or 40 px at 768–1279; up to 60 px below 768) and the total of the row that matches it.
- At ≥ 1280 px the note is one line for any name up to 60 characters; a longer name may wrap there too, and then the 48 px figure applies (124 becomes 144).
- The record's name inside the note follows `chipNameOf` (never a raw id; "…" while loading); it is not truncated, the sentence wraps.
- A screen may have such a note only when its spec names it. It is not a place for alerts, totals, or help text that does not depend on a filter (those stay under "What does not belong in the filter area").

### "Mais filtros" panel position

- `PopoverContent` gets `collisionPadding={16}` so the panel never touches the window edge (today, at 1280 and 1440 px, the 576 px panel ends exactly at the right edge of the window).
- The panel width stays `w-[min(36rem,calc(100vw-2rem))]`; it is never inline in the page.

### States

| State | Line 1 | Line 2 |
|---|---|---|
| Default (screen's defaults, no search) | controls with their default values; "Mais filtros" without badge | absent |
| Search typed or a visible filter changed | the trigger shows the value (optional `font-medium` on it) | only "Limpar filtros" |
| A hidden filter active | "Mais filtros" with the `Badge` count | its chip(s), then "Limpar filtros" |
| A link value (6.2 chips: ticket, contrato, movimento…) | unchanged | the link chip first, then the others, then "Limpar filtros" |
| Loading a record name | the trigger "{Rótulo}: …" | the chip "{Rótulo}: …" (see `chipNameOf`) |
| List busy after a change | unchanged (no spinner in the bar) | unchanged; the list shows its busy state |
| Empty result | unchanged; the list's empty state says "Nenhum … com estes filtros" with "Limpar filtros" (6.2) | unchanged |

### What does not belong in the filter area

The bar is directly above the data it filters; the only thing allowed between them besides the screen's own totals is the scope note of an applied filter (above). Alerts ("Vendas que precisam de você"), totals, and descriptions are page content: they go above the bar (alerts) or are the screen's own decision (totals, see the contracts question in the report). The page header description is not part of the filter budget.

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

One button for the whole bar, `ghost`, last in the applied line (6.26a), only when the search or any filter is different from the screen's default. It clears the search, the main filters, and the hidden ones, going back to the defaults the spec names (the contracts list goes back to "Abertos"). Focus goes to the search box. This is the 6.2 button, unchanged; the sheet's "Limpar" does the same and closes the sheet.

## Safra padrão (the platform's default harvest)

The member may choose a default safra next to the company (`app-shell.md` 3.3). Every list with a safra filter starts with it, through `useHarvestFilter` (`lib/harvest-filter.ts`); no screen reads the stored choice by itself.

- The URL parameter `safra` keeps three states: absent (the default: the platform's safra, or the screen's own default when the platform's is "Todas"), `todas` (all safras, chosen on that screen), or a safra id (or `sem-safra` on the stock screens). An explicit value in the URL always wins.
- Choosing the default safra on a screen leaves `safra` out of the URL; choosing "Todas" writes `safra=todas` only when the default is a safra. A change on a screen never changes the default.
- The default counts as an active filter, because it narrows the list: a hidden Safra shows its chip and counts in "Mais filtros"/"Filtros (n)", and the filtered empty state is shown when the list is empty. "Limpar filtros" (the bar and the empty state, on every screen, through one shared helper, `clearWithHarvest`) clears the other filters and goes to "Todas" (`safra=todas`); afterwards the bar shows no clear button, and `safra=todas` is not counted. Removing the Safra chip does the same for that filter alone. Exception: Aplicações and Colheitas show the safra as a main select that is always visible, with the screen's own default (the safra in progress or the platform's), so their "Limpar" goes back to that default as in 6.2.
- Known limit: the menu and the stored default read the first 100 safras (`per_page: 100`), newest first (`starts_on` descending). A stored safra beyond that is treated as removed and shown as "Todas" (the stored value is kept).
- Loading, error, and empty states of the menu, and why no option can be chosen before the list is loaded: `app-shell.md` 3.3 ("States of the Safra padrão menu"). A list never changes the stored default while it waits for `GET /harvests`.
- Changing the default updates the open list at once (also from another tab) and goes back to page 1 when the list follows the default.
- A list opened from a record link (contrato, ticket, movimento, origem) ignores the default. Links that mean "everything of this product" (Ver saldos, Ver movimentos of a product or an input balance, the unsigned contracts card) carry `safra=todas`.
- Screens that need one safra (Posição da safra, Comparativo de safras) start with the default when it is in the list; with "Todas" they keep their own choice (the newest, or the one in progress). Farming lists (Aplicações, Colheitas) start with the default, else the safra in progress. The home card "Contratos: compra e venda" shows only the default safra.

## Remembered filters

A list opens with the filters the person used last, on that device (user, 2026-12-24; item 3 of `docs/product/features/improvement-round-2026-12-24.md`). `FreshPage` does it for every page, so no screen restores or saves by itself. A new list only declares its params in `lib/remembered-screens.ts`; a test fails when a list with filters is missing there.

- **Per user, company, and screen,** in `localStorage` (`filtros:{user id}:{company id}:{path}`). Only ids, options, dates, and the page size are saved; each value must match its kind, so a name, a document, or a typed text is never written. "Sair" clears the saved filters of everyone in the browser.
- **Remembered:** filters, period, and page size. A relative period is saved as the choice ("Últimos 7 dias"), and "Personalizado" keeps its dates.
- **Not remembered:** the search, the page, a number, a document, the route of the audit, "Solicitado por" of the purchase requests (its value is a person's name), a link's scope ("Só deste contrato"), and the month or day picked on a consultation screen.
- **The address wins.** A link with any param of its own (only `aba` and `publicado` do not count) opens as it says and leaves what was saved alone until the person changes a filter; then the filters on the screen are saved. Back and forward show the address in the history, never the saved filters.
- **"Limpar filtros"** also forgets them, except the page size: the next visit starts with the screen's default, the Safra padrão included. Choosing "Todas" in Safra by hand is remembered.
- **A saved value that is no longer valid leaves silently:** the permission to read its record was lost, the API answers 404 for it, or the full list no longer has it. The other filters stay.
- **The note "Filtros da sua última visita."** (`RESTORED_FILTERS_TEXT`, approved by the user on 2026-12-24) shows only when the list opened with restored filters. From 768 px it sits on the applied line, after "Limpar filtros"; on a phone it has its own line below the chips. It goes away when a filter changes or is cleared. It is plain text, not a live region. Screens without a `FilterBar` (Comparação da safra, Provisões, Para revisar) remember without the note, because their choices are always on screen with their value.
- **Phones:** every active filter that lives in the sheet has a chip on the applied line (`phoneChips`, `lib/filter-chip-sources.ts`), because the sheet's button shows only a count.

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
- Keyboard: Tab order is the visual order (search, main filters, "Mais filtros", the chips, "Limpar filtros"; 6.26a). Enter/Space opens the panel; Esc closes the innermost layer; nothing traps focus in the non-modal panel; the sheet is modal and returns focus to its button.
- The count of the list is announced (`role="status"`, polite) after a filter changes, like today; opening the panel is not announced as a result.
- Reflow: at 320 px (400 % zoom) the bar is one column, the panel is full width, no horizontal scroll. Reduced motion: no slide on the sheet and no fade on the panel (the shadcn animation classes are already under `motion-safe`/the tokens of 2.4; the test checks it).
- Color is never the only signal: an active hidden filter has the count in text and a chip with words.

## Tests for the migration (`frontend-qa`)

Per migrated screen: the height budget and the one-line rule at 1280 px of 6.26a; the visible set is the spec's; every moved filter is still reachable and still sends the same API parameter; a hidden active filter shows its chip and the badge; removing the chip clears the URL parameter; "Limpar filtros" restores the default; axe on the closed and the open panel; at 360 px the sheet opens, applies, and returns focus; no control is wider than its kind from 768 px (the stretched-filter regression).
