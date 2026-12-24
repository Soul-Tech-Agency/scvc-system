# Turnos de secagem

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/turnos` · **Layout:** App · **Users:** the dryer's operator on the **phone**, outdoors, during the shift (opens the app to add the next reading); the owner or manager (follows the drying and finds problems); the office clerk typing a paper sheet · **Permission to open:** owner or `drying_shift:read`; "Abrir turno" and "Adicionar leitura" need `drying_shift:create`, removing needs `drying_shift:delete` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Shifts, Shift, Reading, Usecases: shift, Routes, Errors). Feature: `docs/product/features/drying-cost.md` (slice 2: D10, D11, AC-12 to AC-19). Contract: `/drying-shifts` (`drying_shift_list`, `_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9, 7.2, 7.4, 8, 9.

## Purpose

The home of the drying log. A shift is the paper sheet the operator fills for twelve hours: **Dia** (07:00 to 19:00) and **Noite** (19:00 to 07:00 of the next day), one per dryer, every 30 minutes with the umidade de entrada and de saída, three temperatures, and the silo. Now it is filled on the phone, during the shift, and the owners see it.

Two jobs, in this order:

1. **The operator:** "Which shift am I in, and where do I add the reading?" The shift in progress is the first thing on the page, with one big button.
2. **The owner or clerk:** "How did the drying go?" The list shows each shift with its number of readings, the average moisture in and out, and the points removed, and opens the sheet.

The list is for everyone; the team found their previous tool confusing, so the page has one primary action at a time and no surprise.

## Flow of the log

```mermaid
flowchart TD
    A["Operador abre o app no celular"] --> B["/secagem/turnos"]
    B -->|"há turno em andamento"| C["Adicionar leitura (botão do aviso)"]
    B -->|"não há"| D["Abrir turno"]
    D -->|"secador, turno e data já sugeridos"| E["/secagem/turnos/{id}"]
    E -->|"Adicionar leitura"| F["Leitura: hora sugerida, valores, silo"]
    C --> F
    F -->|"Salvar leitura"| E
    F -->|"Salvar e adicionar outra (ficha em papel)"| F
    E -->|"Editar leitura / Remover leitura (drying_shift:update)"| G["Corrige a ficha"]
    G --> E
    B -->|"dono / escritório"| H["Lista: médias e pontos retirados por turno"]
    H --> E
```

## Layout

Phone (360 px) first. A shift is in progress:

```
+--------------------------------+
| Turnos de secagem              |
| 14 turnos                      |
|                                |
| (i) Turno em andamento         |
|     Secador 1 · Dia            |
|     15/03/2026, 07:00 às 19:00 |
|     3 leituras                 |
|     [ Adicionar leitura      ] |
|                                |
| [ Abrir turno ]  (outline)     |
| [ Período: Últimos 7 dias v ]  |
| [ Filtros (1) ]                |
| +----------------------------+ |
| | 15/03/2026 · Dia       [..] | |
| | Secador 1 · Carlos         | |
| | Soja · 3 leituras          | |
| | Entrada 18,2% → saída 13,4%| |
| | 4,8 pontos retirados       | |
| | [Em andamento]             | |
| +----------------------------+ |
+--------------------------------+
```

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Turnos de secagem                                                              [ + Abrir turno ]     |
| 14 turnos                                                                                            |
| A ficha de cada turno de secagem: as leituras de meia em meia hora, quem operou e quanto de umidade  |
| saiu do grão.                                                                                        |
|                                                                                                      |
| (i) Turno em andamento                                                                               |
|     Secador 1 · Dia, 15/03/2026, 07:00 às 19:00 · 3 leituras                  [ Adicionar leitura ]  |
|                                                                                                      |
| [ Período: Últimos 7 dias v ] [ Secador: Todos v ] [ Turno: Todos v ]                                |
| [ Operador: Todos v ] [ Grão: Todos v ]                                            Limpar filtros    |
| +--------------------------------------------------------------------------------------------------+ |
| | Turno             Secador    Operador       Grão    Leituras   Umidade média   Pontos retirados [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | 15/03/2026        Secador 1  Carlos         Soja           3   18,2% → 13,4%            4,8   [..]| |
| | Dia [Em andamento]           Ajudante: José                                                      | |
| | 14/03/2026        Secador 1  Carlos         Soja          25   18,0% → 13,5%            4,5   [..]| |
| | Noite                                                                                            | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–14 de 14                                                                                           |
+------------------------------------------------------------------------------------------------------+
```

The first column carries the shift's date as the link to `/secagem/turnos/{id}`, and under it the period badge (Dia `Sun`, Noite `Moon`, `outline` neutral) and, when it applies, the badge "Em andamento" (`success`, `CircleDot`). Under "Operador", the helper's name in `text-muted-foreground` ("Ajudante: José") when there is one.

On a phone the primary button is the strip's "Adicionar leitura" when a shift is in progress, and "Abrir turno" (then `default`) when none is. At most one `default` button is drawn: when the strip is shown, "Abrir turno" is `outline`.

## The shift in progress (the strip)

An `Alert` (`info`, `role="status"`) between the header and the filters, title "Turno em andamento", one block per shift whose window contains the present moment (`starts_at` to `ends_at`, Brasília time): the dryer and the period, the date with the window ("15/03/2026, 07:00 às 19:00"), the number of readings so far, and the button **Adicionar leitura** (`default`, full width at 44 px on phones; named "Adicionar leitura ao turno do Secador 1") that goes to `/secagem/turnos/{id}/leituras/nova`. Several dryers can have a shift each: one block per shift.

- It is drawn for a member with `drying_shift:create`; for a member who only reads, the blocks have no button and the title is the same.
- It is read with its own call, whatever the filters say: `GET /drying-shifts?from={ontem}&to={hoje}&per_page=20` (a night shift that started yesterday is still in progress after midnight), keeping the shifts whose window contains now. A failed read draws no strip; the list works.
- It does not say how late the next reading is, and it never alerts: the module has no reminder (temperature alerts are out of scope).
- With no shift in progress and `drying_shift:create`, the strip is not drawn and the header's "Abrir turno" is the page's `default` button.

## Components

`PageHeader`, `Alert` (the strip), `FilterBar` (`PeriodFilter`, `Select`, `ProductCombobox` limited to the Grãos, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9: the period, "Em andamento"), `Quantity`, `DateTime` (date only), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the last 7 days, the newest shift first (the API's order: `date` descending, the night before the day, then the dryer's name), 20 per page. "Últimos 7 dias" is the default because the log is read by the day and an empty "Hoje" at six in the morning, before the shift opens, looks broken.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Últimos 7 dias" (accessible name "Período: Últimos 7 dias", 6.2) | the presets of 6.2 plus "Todo o período"; default Últimos 7 dias; on the shift's date | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included) |
| Secador | "Secador: Todos". **Shown only when the company has two or more dryers** and the member may read them | Todos os secadores; the dryers by name | `secador` (the id) | `dryer_id` |
| Turno | "Turno: Todos" | Todos; Dia (`day`); Noite (`night`) | `turno` (the API's value) | `period` |
| Operador | "Operador: Todos" | Todos os operadores; the members by name (`GET /member-names`, which any member can read) | `operador` (the user id) | `operator_user_id` |
| Grão | "Grão: Todos" | `ProductCombobox` over the Grãos (`category=grain`), first option "Todos os grãos" | `grao` (the id) | `product_id` |

A change goes back to page 1. "Limpar filtros" puts the period back to Últimos 7 dias and clears the rest. On phones the period stays inline and the other four go in the "Filtros" sheet (with "Aplicar" and "Limpar"). A link from the dryers' list sends `secador` and `periodo=todos`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Turno | `date` as the link to `/secagem/turnos/{id}`; below it the period badge and, if it applies, "Em andamento" | left | `date`, `period`, `starts_at`, `ends_at` |
| Secador | the dryer's name; "Secador removido" in `text-muted-foreground` when the name came `null` | left | `dryer_name` |
| Operador | the member's name; below it "Ajudante: {nome}" when there is one; "Pessoa removida" in `text-muted-foreground` when the name came `null` | left | `operator_name`, `helper_name` |
| Grão | the product's name; "—" when none | left | `product_name` |
| Leituras | the count | right, `tabular-nums` | `reading_count` |
| Umidade média | "18,2% → 13,4%" (entrada → saída); "—" with the hidden text "sem leituras" when none | right, `tabular-nums` | `avg_moisture_in`, `avg_moisture_out` |
| Pontos retirados | one decimal, "4,8" (the header says "pontos" and has `title` "pontos de umidade retirados"); "—" when none | right, `tabular-nums` | `points_removed` |
| (Ações) | `MoreHorizontal` menu | right | — |

The moisture and the points arrive as decimal strings without trailing zeros ("18.2"); the screen shows them with a comma and one decimal.

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Abrir a ficha | always | goes to `/secagem/turnos/{id}` |
| Adicionar leitura | owner or `drying_shift:create` | goes to `/secagem/turnos/{id}/leituras/nova` (also for a past shift: a sheet typed later) |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=shift&registro={id}` |
| Remover turno | owner or `drying_shift:delete`; after a `Separator`, `text-destructive` | the confirmation of `shift.md` |

The menu button is named "Ações do turno {período} de {data}, {secador}".

## Actions

| Action | What it does | Call |
|---|---|---|
| Abrir turno (`drying_shift:create`) | goes to `/secagem/turnos/novo` | none |
| Adicionar leitura (the strip) | goes to the reading form of that shift | none |
| Open the list; filter; page | changes the URL, then the query | `GET /drying-shifts?page=&per_page=&dryer_id=&from=&to=&period=&operator_user_id=&product_id=` (`drying_shift_list`) → `{ data: [{ id, dryer_id, dryer_name, date, period, starts_at, ends_at, operator_user_id, operator_name, helper_name, product_id, product_name, readings_count, avg_moisture_in, avg_moisture_out, points_removed }], meta }` |
| Limpar filtros | see Filters | same list call |

A list does not poll: it reads again when the window regains focus and after a reading is saved.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone); the strip appears when its read answers, above the table, and the table does not move once it is drawn (the table waits for it) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, none yet | `Empty` with icon `ClipboardList`, title "Nenhum turno aberto ainda", text "Abra um turno no começo de cada turno de secagem e registre as leituras de meia em meia hora. A ficha fica aqui, para todos verem.", button "Abrir turno" (only with `drying_shift:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum turno corresponde aos filtros escolhidos. Confira o período e o secador, ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | toasts of the actions above |

## Responsive

360 px as above, and this is the screen's main width. The strip's button is `h-11` full width; list items grow with their content and are at least 56 px; every target is 44 px. The pager is shown only past 20 shifts (6.1).

## Accessibility

- Table `caption` "Lista de turnos de secagem"; the first column is the link; "Dia" and "Noite" are words in badges with an icon (`Sun`, `Moon`), "Em andamento" a word with an icon.
- The strip is a `role="status"` region; its button's accessible name carries the dryer ("Adicionar leitura ao turno do Secador 1"). The strip's text is not repeated in live regions when the page reads again.
- Moisture and points are real text with their units ("%", "pontos").
- The result count is announced politely after a filter changes; focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-12** (the shift in progress and how to open another), **AC-15** (a shift already opened: the form says so, `shift-form.md`), **AC-17** (the list filters by date, dryer, period, operator, and product, and shows the averages and the points removed), **AC-19** (the list works on a 360 px phone), **AC-20** (`drying_shift:read`, `:create`, `:delete`).

## Open points

- The operator's permissions are, at least, `drying_shift:read` and `drying_shift:create`, and `dryer:read` (to choose the dryer and the silo); `product:read` (for the grain) is optional; the operators' names need no permission (`GET /member-names`). The forms say what is missing when a picker is not readable.
- The count of readings and the averages come with each shift of the list (`backend/crates/drying/docs/drying-log.md`, Routes); their field names are confirmed when the backend is built.
- The strip counts the shifts whose window contains now, not the shifts "of the user": two operators on two dryers each see both. This avoids guessing who runs which dryer.
