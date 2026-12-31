# Vistoria de hoje

**Route:** `/tarefas/vistoria` · **Layout:** App · **Phone-first** (6.22) · **Users:** who does the round: the farm hand or manager, the weigher, the owner walking the property · **Permission to open:** owner or `observation:create`. To see which sectors are done and which are left, the person also needs `observation:read`, which the owner gives with it (Q125, 14.1)

Rules: `backend/crates/tasks/docs/observations.md` (Falta visitar, The sector's score), `backend/crates/tasks/docs/daily-report.md` (On screen), `backend/crates/tasks/docs/areas-and-sectors.md`, tasks-and-routines **AC-14**, **AC-15**, **AC-16**. Patterns: `design-system.md` 6.6, 6.9 (inspection), 6.22, 5.1 (`Tabs` for views of one page).

## Purpose

Walk the property sector by sector, recording what is seen, without losing track of what is left. The screen answers "where do I still have to go?" and puts the next step under the thumb: the button that records an observation in that sector.

A sector is **falta visitar** on a day when it is due by its own frequency and has had no observation (of anyone, on an inspection, a task, or a routine) in the window (`observations.md`). Visiting a sector is recording at least one observation in it; the round does not have a "visited" button.

## Layout

Phone (360 px):

```
+--------------------------------+
| (=)  Fazenda Santa Luzia   (JD)|
|--------------------------------|
| Vistoria de hoje               |
| Faltam 3 setores · 5 visitados |
| Sábado, 17/10/2026             |
| Ver o relatório do dia         |  link (observation:read)
|                                |
| [ Faltam (3) ] [ Todos (8)  ]  |  Tabs
|                                |
| Barracão                       |  h2
| +----------------------------+ |
| | Galinheiro  [Falta visitar]| |
| | João, Pedro · todo dia     | |
| | Última visita 14/10/2026   | |
| | > O que olhar              | |
| | [ Registrar observação ]   | |
| +----------------------------+ |
| | Oficina     [Falta visitar]| |
| | Pedro · a cada 7 dias      | |
| | Nunca visitado             | |
| | [ Registrar observação ]   | |
| +----------------------------+ |
| Silo                           |
| ...                            |
+--------------------------------+
```

The "Todos" tab lists every sector, grouped by área, each with its state:

```
| Oficina          [Visitado hoje]|
| 2 observações · Nota 3,5 de 5   |
| [ Registrar outra observação ]  |
|                                 |
| Sede / Garagem   [Não precisa hoje]
| Ana · a cada 7 dias             |
| [ Registrar observação ]        |
```

Desktop: the same column, `max-w-2xl`, centered; the screen is made for the phone and does not become a table. The manager's view of the same day is `daily-report.md`.

## Components

`PageHeader` (title, the summary as the count, the date as the description), `Tabs` (two panels of one page, URL `ver`), `StatusBadge`, `Collapsible` ("O que olhar"), `Button`, `TextLink`, `EmptyState`, `Alert`, `ErrorAlert`, `CardsSkeleton`, `ForbiddenState`. The sector's card is the page's own (`surface`, 16 px): `WorkItemCard` (6.22) has the title as a link, and here the title is text.

## The data

| What | Call |
|---|---|
| The sectors (name, área, caretakers, what to look at, frequency) | `GET /sectors?per_page=100` (`tasks_sector_list`), page after page until the last one, grouped by área on the screen |
| The state of today | `GET /daily-reports/{hoje}` (`tasks_daily_report_get`, needs `observation:read`): `areas[].sectors[]` with `score` and the observations of the day, and `not_visited[]` with each sector's last observation date |

The screen decides each sector's state from those two:

| State | Is | Badge | Second line |
|---|---|---|---|
| Falta visitar | in `not_visited` | `warning`, `Footprints`, "Falta visitar" | "Última visita {dd/mm/aaaa}" or "Nunca visitado" |
| Visitado hoje | in the day's `areas` | `success`, `CheckCircle2`, "Visitado hoje" | "{n} observações · Nota {x} de 5" ("1 observação"); the score is the report's, shown as "3,5" |
| Não precisa hoje | in neither (its frequency has not come) | `outline`, `CalendarCheck`, "Não precisa hoje" | none |

The badge is a word with an icon. The row's other lines: the caretakers' names and the frequency ("João, Pedro · todo dia", "Pedro · a cada 7 dias"; "Sem responsável · …" when none), and the collapsible "O que olhar" when the sector has that text (closed; opens the text, up to 2,000 characters, in a paragraph).

## The two views (`Tabs`)

| Tab | Shows | URL |
|---|---|---|
| Faltam ({n}) | the sectors falta visitar, grouped by área, the default while n > 0 | `ver=faltam` |
| Todos ({m}) | every sector, grouped by área, in the area's and the sector's name order; the default when n is 0 | `ver=todos` |

The URL has `ver` only when the person chose the view that is not the default.

When nothing is missing an `Alert` (success) sits above the list of both tabs: "Todos os setores que pedem visita hoje já foram visitados." Visiting a sector from the "Faltam" tab makes it leave that tab when the person comes back (the data is read again on return), and a polite status says "Galinheiro visitado. Faltam 2 setores." It names the sector only when the new reading has it as visited today: who gave up, or recorded for another day, hears only "Faltam 3 setores."

## The button

Every row has one full-width `outline` button of the standard height: **"Registrar observação"**, or **"Registrar outra observação"** on a sector already visited today. It goes to `/tarefas/observacoes/nova?setor={id}` (`observation-form.md`), with the `ver` of the URL, and the person returns to `/tarefas/vistoria?setor={id}`, in the same view, when he saves or cancels. With photos or videos he goes to the observation's page, which sends them and has the link "Voltar para a vistoria" to the same sector and view (`observation.md`). There is no other control on the row: the sector's page, the history, and the editing are for the manager (`areas-and-sectors.md`, `daily-report.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open; return from the form; window focus | reads the sectors and today's report again | the two calls above |
| Registrar observação | opens the form on the sector | none |
| Ver o relatório do dia (`observation:read`) | goes to `/tarefas/relatorio` (today) | none |

## Without `observation:read` (a fallback; Q125, 14.1)

Decided: the owner gives the people who do the round both `observation:create` and `observation:read`, in the member's permissions (no backend change). A person who still holds only `observation:create` gets this fallback: the report cannot be read, so the screen cannot know the states. It shows a single list of every sector (the "Todos" view, no tabs, no badges), the header line "Setores: {m}", and an `Alert` (info) "Você não vê o que já foi registrado hoje. Registre em cada setor por onde passar." The button is the same, and the link to the report is hidden. The same shows when the API answers 403 to the report.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title and date; 3 skeleton cards |
| The day turns with the page open | by itself, as on Hoje (`today.md`), with signal or without: the new date and the skeleton cards; yesterday's states never show under today's date |
| Loading, again | cards at `opacity-60`, `aria-busy` |
| No sector in the company | `Empty` with icon `Footprints`, title "Nenhum setor cadastrado", text "A vistoria passa por cada setor da companhia. Cadastre os setores para começar.", button "Cadastrar setor" (with `sector:create`); without it, "A vistoria passa por cada setor da companhia. Peça a um dono para cadastrar os setores." and no button |
| Nothing missing | the `Alert` above and the tab "Todos" |
| Report could not be read | `Alert` (destructive) "Não foi possível ver o que já foi visitado hoje." with "Tentar de novo"; the list of sectors (all, no badges) stays usable. The same without signal, until the connection is back |
| Report could not be read again | the states of the last reading of the day stay, under an `Alert` with the API's message and "Tentar de novo"; the status announces no count |
| Error loading the sectors | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Offline | the shell's banner; the form needs the signal (online only) |
| No permission | `ForbiddenState` (no `observation:create`) |
| Success | the toast of the form, "Observação registrada.", seen on return |

The summary under the title: "Faltam 3 setores · 5 visitados" ("Falta 1 setor · 7 visitados"; "Nenhum setor falta · 8 visitados"; "Faltam 2 setores · nenhum visitado").

## Responsive

360 px is the design: cards full width, 16 px padding, `gap-3`; the tabs fill the width (two buttons of 44 px). The page has no sticky bar. From 768 px the column is `max-w-2xl` and the tabs have their own width.

## Accessibility

- `h1`, `h2` per área, a list of cards; the tabs have `role="tablist"` and the arrow keys, and each panel is named by its tab. The count is in the tab's name ("Faltam, 3").
- The state is the badge's word; "Última visita 14/10/2026" is text.
- The "O que olhar" disclosure is a button with `aria-expanded`.
- The button names the sector: "Registrar observação em Galinheiro" (the visible words start the name).
- On return from the form, once the data was read again, focus goes one time to the title of the sector's card. When it left the tab, focus goes to the next sector shown in the list (the first one after the last), and to the `h1` when the tab has none. A polite status announces the update. It happens on each return by the form's buttons or by "Voltar para a vistoria"; the browser's own Back shows the page as it was left.

## Acceptance criteria covered

**AC-14** (the form opens on the sector; date today, author the caller), **AC-15** (the score of a visited sector is shown), **AC-16** (falta visitar by each sector's frequency; a removed sector never shows).

## Open points

- Reading the day's state needs `observation:read`; the owner gives it with `observation:create` to who does the round (decided, Q125, 14.1).
- A one-tap "Tudo certo" for a sector with nothing to report is not designed (an observation needs a text and a situation): decided for now, to be revisited after a week if the round feels slow (Q126, 14.1).
- The report's `areas[].sectors[]` items must carry the sector's id so the screen can match them; confirmed with `openapi.json`.
