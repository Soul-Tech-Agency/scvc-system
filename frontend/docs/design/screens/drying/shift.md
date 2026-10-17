# Uma ficha de turno (as leituras, as médias e os dados do turno)

**Route:** `/secagem/turnos/{id}` · **Layout:** App · **Users:** the dryer's operator on the **phone** (adds the next reading, checks the last ones), the owner or manager (reads the sheet like the paper one), the office clerk (fixes a reading typed wrong) · **Permission to open:** owner or `drying_shift:read`; "Adicionar leitura" needs `drying_shift:create`, changing the shift or one of its readings needs `drying_shift:update`, removing the shift needs `drying_shift:delete` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Shifts, Shift, Reading, Usecases, Routes, Errors). Feature: `docs/product/features/drying-cost.md` (slice 2: AC-12 to AC-19). Contract: `GET /drying-shifts/{id}`, `PATCH /drying-shifts/{id}`, `DELETE /drying-shifts/{id}`, `DELETE /drying-shifts/{id}/readings/{reading_id}` (`drying_shift_get`, `_update`, `_remove`, `drying_reading_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (Detail), 6.4, 6.5, 6.9, 6.13, 7.2, 7.4, 8, 9.

## Purpose

The shift's sheet, as on paper: **the 25 fixed rows of the shift, every 30 minutes, in time order** (07:00 to 19:00, or 19:00 to 07:00 of the next day), each with its reading or, when there is none, the words "Sem leitura" and a button "Adicionar"; with the names this dryer gives to its three temperatures, the averages of the umidade de entrada and de saída, and the points removed; and who ran the shift. The operator comes back to it after every reading to see the last ones and to add the next, and the owner sees at a glance which half hours have no reading (decided by the user, as the paper sheet's preprinted rows do).

On the phone the one thing to do is **Adicionar leitura**. A reading typed wrong is changed or removed by a member with `drying_shift:update`, and the change is audited (AC-18).

A shift is dated the day it starts. The night shift of 15/03 runs from 19:00 of 15/03 to 07:00 of 16/03, so its readings after midnight belong to the same sheet and show the next date under their time.

## Layout

Phone (360 px):

```
+--------------------------------+
| Turnos / Dia de 15/03/2026     |
|                                |
| Secador 1 · Dia                |
| 15/03/2026  [Em andamento]     |
| [ Adicionar leitura          ] |
| [ Mais ações v ]               |
|                                |
| Dados do turno                 |
|  Horário      07:00 às 19:00   |
|  Operador     Carlos           |
|  Ajudante     José             |
|  Grão         Soja             |
|  Observações  —                |
|                                |
| Médias do turno                |
|  Umidade de entrada   18,2%    |
|  Umidade de saída     13,4%    |
|  Pontos retirados     4,8      |
|                                |
| Leituras (2)                   |
| 1 horário sem leitura.         |
| +----------------------------+ |
| | 07:00               [..]   | |
| | Silo 3                     | |
| | Umidade 18,5% → 13,5%      | |
| | Temperatura 1  Temperatura 2  Temperatura 3 | |
| | 85,0 °C        42,0 °C        38,0 °C       | |
| +----------------------------+ |
| | 07:30 · Sem leitura        | |
| |            [ Adicionar ]   | |
| +----------------------------+ |
| | 08:00               [..]   | |
| | ...                        | |
| +----------------------------+ |
| Próximos horários: 08:30 às    |
| 19:00.                         |
+--------------------------------+
```

A row without a reading is compact (one line and its button, at least 56 px); the slots after the present moment are not drawn as rows on a shift in progress: one muted line closes the list, "Próximos horários: 08:30 às 19:00.", and the rows appear as their time arrives. A shift that has ended (a sheet typed later) draws all 25.

Desktop (`max-w-5xl`):

```
+----------------------------------------------------------------------------------------------+
| Turnos / Dia de 15/03/2026                                                                   |
|                                                                                              |
| Secador 1 · Dia, 15/03/2026  [Em andamento]                [ Adicionar leitura ] [ Mais ações ]|
|                                                                                              |
| Dados do turno                                              Médias do turno                  |
|   Horário     07:00 às 19:00                                  Umidade de entrada   18,2%     |
|   Operador    Carlos                                          Umidade de saída     13,4%     |
|   Ajudante    José                                            Pontos retirados     4,8       |
|   Grão        Soja                                                                           |
|   Observações —                                                                              |
|                                                                                              |
| Leituras (2)                                                                                 |
| 1 horário sem leitura.                                                                       |
| +------------------------------------------------------------------------------------------+ |
| | Hora   Umidade de entrada  Umidade de saída  Entrada do ar  Massa    Saída    Silo      [..]| |
| |------------------------------------------------------------------------------------------| |
| | 07:00        18,5%             13,5%          85,0 °C       42,0 °C  38,0 °C  Silo 3    [..]| |
| | 07:30   Sem leitura                                                        [ Adicionar ] | |
| | 08:00        17,9%             13,2%          85,5 °C       42,5 °C  38,0 °C  Silo 3    [..]| |
| | 08:30   Ainda não chegou                                                                  | |
| | ...                                                                                       | |
| |------------------------------------------------------------------------------------------| |
| | Média        18,2%             13,4%                                    Pontos retirados: 4,8 | |
| +------------------------------------------------------------------------------------------+ |
+----------------------------------------------------------------------------------------------+
```

On a desktop the slots after now are drawn too, as blank rows in `text-muted-foreground` with "Ainda não chegou" and no button, like the paper sheet's blank rows (on a phone they collapse into one line, see above). The temperature columns carry the names this dryer gives them (here "Entrada do ar", "Massa", "Saída"; "Temperatura 1", "Temperatura 2", "Temperatura 3" by default). Below 768 px the averages are the "Médias do turno" block and the table is the list of items above; from 768 px the averages are also the `tfoot` row "Média", which is the paper sheet's last line, and the block "Médias do turno" sits beside the data. Both read the same three numbers from the API.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Button`, `DropdownMenu`, `LabeledValue` (`dl`), `Table` (not `DataTable`: no paging, with a `tfoot`), `Dialog` (the shift's data), `ConfirmDialog` (`simple`), `OperatorSelect`, `ProductCombobox` (Grãos), `Input`, `Textarea`, `Alert`, `Empty`, `Skeleton`, `Spinner`, `RequirePermission`.

## Content

**Header.** Title "{secador} · {período}" with the date under it, the badge "Em andamento" (`success`, `CircleDot`) while now is inside the window, and nothing otherwise (a shift is never "closed": a paper sheet can be typed later). The actions:

| Action | Visible when | What it does |
|---|---|---|
| Adicionar leitura (`default`) | owner or `drying_shift:create` | goes to `/secagem/turnos/{id}/leituras/nova`. On a phone it is the first button under the title, full width at 44 px |
| Mais ações (`MoreHorizontal`, named "Mais ações do turno") | any of the below | Editar dados do turno (owner or `drying_shift:update`; opens the dialog below) · Ver histórico (owner or `change_record:read`, `/auditoria/alteracoes?entidade=shift&registro={id}`) · after a `Separator`, Remover turno (owner or `drying_shift:delete`; the confirmation below) |

**Dados do turno** (a `dl`):

| Label | Content | API field |
|---|---|---|
| Horário | "07:00 às 19:00" (the window; for the night, "19:00 às 07:00 do dia seguinte") | `starts_at`, `ends_at` |
| Operador | the member's name; "Pessoa removida" in `text-muted-foreground` when `null` | `operator_name` |
| Ajudante | the typed name, "—" when none | `helper_name` |
| Grão | the product's name, "—" when none | `product_name` |
| Observações | the text, "—" when none | `notes` |

**Médias do turno:** "Umidade de entrada", "Umidade de saída" (the averages of the readings that have them, one decimal), and "Pontos retirados" (their difference). Each is "—" with the hidden text "sem leituras" while the shift has none. They are the API's (`avg_moisture_in`, `avg_moisture_out`, `points_removed`), never computed on the screen.

**Leituras.**

| Column | Content | Alignment | API field |
|---|---|---|---|
| Hora | the slot's or the reading's `HH:mm`, as the link "Editar a leitura das 07:30" to `/secagem/turnos/{id}/leituras/{reading_id}` for a member with `drying_shift:update` (plain text otherwise); in a night shift, a reading after midnight shows under the time the date in muted text ("16/03") | left, `tabular-nums` | `read_at` |
| Umidade de entrada | "18,5%", "—" with the hidden text "não medida" when empty | right, `tabular-nums` | `moisture_in` |
| Umidade de saída | "13,5%" | right, `tabular-nums` | `moisture_out` |
| {Name of temperature 1, 2, 3} | "85,0 °C" (one decimal, the minus sign "−" if it is negative) | right, `tabular-nums` | `temperatures[0..2]`, with the headers from `temperature_names` |
| Silo | the silo's name, "—" when none; "Silo removido" in `text-muted-foreground` when the name came `null` | left | `silo_name` |
| (Ações) | `MoreHorizontal` menu named "Ações da leitura das 07:30" | right | — |

**The 25 rows.** The sheet is drawn from the shift's window, not from the readings alone: the 25 slots (07:00, 07:30 … 19:00, or 19:00 … 23:30 and 00:00 … 07:00 of the next date, `reading-form.md`, "The slots of a shift") in time order, each slot taking the reading whose time is exactly that instant (the readings come from the API in time order; the slots are computed on the screen from `starts_at`):

| Row | What it shows |
|---|---|
| A slot with a reading | the reading, as in the columns above |
| A slot without a reading, already arrived (its time is now or past) | the time, the words "Sem leitura" in `text-muted-foreground` across the value columns (one cell, no "—" per column), and in the last column the button **Adicionar** (`outline` `sm`; owner or `drying_shift:create`; named "Adicionar leitura das 07:30") that goes to `/secagem/turnos/{id}/leituras/nova?hora=07:30`, which opens the form with that slot chosen. A member who cannot create sees the words and no button |
| A slot not yet arrived (a shift in progress) | on a desktop, the time and "Ainda não chegou" in `text-muted-foreground`, no button; on a phone, not a row: one line closes the list, "Próximos horários: 08:30 às 19:00." |

The section's heading is "Leituras ({n})", the number of readings, and under it, when at least one arrived slot has none, the plain line "{n} horário sem leitura." / "{n} horários sem leitura." (the facts; the page does not alert or call anything late). Averages and points removed stay the API's: an empty slot counts for nothing.

A reading **saved off the half-hour grid** (the option "Outro horário" of the reading form, **pending the user's answer**: see Open points) is an extra row with its exact time ("07:48"), placed in time order between the slots, with no button; it counts in the averages like any other and does not fill a slot. A value is shown with a comma and exactly one decimal ("85,0 °C"), though the API sends it without trailing zeros ("85"). Row actions: **Editar leitura** (owner or `drying_shift:update`), **Remover leitura** (owner or `drying_shift:update`; after a `Separator`, `text-destructive`).

On a phone each reading is an item (as in the layout): the time as the link and the actions button at the top; the silo; "Umidade 18,5% → 13,5%" (entrada → saída; a missing one is "—"); and the three temperatures as three labelled values side by side (the dryer's names above the values, wrapping, never truncated). A slot without a reading is a compact item: the time and "Sem leitura" on the first line and the button "Adicionar" full width at 44 px below it.

**Returning from the reading form.** After a reading is saved, the page opens with the new row in view, its time takes focus (`tabindex="-1"`), and a polite status says "Leitura das 08:00 salva." There is no animation and no highlight by color.

## Dialog: Editar dados do turno

Title "Editar o turno {período} de {data}", description "O secador, a data e o turno não mudam. Se estiverem errados, remova o turno e abra outro."; four fields (6.4's limit); `sm:max-w-lg`; the footer follows 6.4.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Operador | `OperatorSelect` (a `Select` over `GET /member-names?per_page=100`, which any member can read) | yes | the current operator | "Escolha o operador." | `operator_user_id` |
| Ajudante (opcional) | `Input`, text, max 200 characters | no | the current text | "Use no máximo 200 caracteres." | `helper_name` (`null` clears) |
| Grão (opcional) | `ProductCombobox` over the Grãos, with a clear button | no | the current grain | "Escolha um grão." | `product_id` (`null` clears) |
| Observações (opcional) | `Textarea`, 2 rows, up to 200 characters | no | the current text | "Use no máximo 200 caracteres." | `notes` (`null` clears) |

Save sends only the fields that changed: `PATCH /drying-shifts/{id}` (`drying_shift_update`); an unknown field is a 400 `bad_request`. On 200: the dialog closes, toast "Alterações salvas.", the page reads again. A 409 `conflict` (the shift or one of its readings changed at the same time) is an `Alert` in the dialog with the API's message and "Atualizar".

## Confirmations

**Remover turno (`simple`):** title "Remover o turno {período} de {data} no {secador}?"; text "O turno e as {n} leituras dele saem da lista. Esta ação não pode ser desfeita." ("…e a leitura dele…" for one; "O turno sai da lista." for none); buttons "Cancelar" and "Remover". Success: toast "Turno removido." and back to `/secagem/turnos`. A 404 `not_found` also goes back to the list.

**Remover leitura (`simple`):** title "Remover a leitura das {HH:mm}?"; text "Ela sai da ficha e das médias do turno. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Leitura removida." and the page reads again. A 409 `conflict` is a toast with the API's message and the page reads again.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the shift with its readings | `GET /drying-shifts/{id}` (`drying_shift_get`) → the shift with `dryer_name`, `temperature_names`, `operator_name`, `product_name`, `starts_at`, `ends_at`, the averages, and `readings: [{ id, read_at, moisture_in, moisture_out, temperatures, silo_id, silo_name }]` in time order; a 404 `not_found` is the not-found state |
| Adicionar leitura, Editar leitura | go to the reading form | none |
| Editar dados do turno | the dialog above | `PATCH /drying-shifts/{id}` |
| Remover turno, Remover leitura | the confirmations above | `DELETE /drying-shifts/{id}` (`drying_shift_remove`), `DELETE /drying-shifts/{id}/readings/{reading_id}` (`drying_reading_remove`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title at once; skeletons shaped like the data block, the averages, and 4 rows |
| Loading, again | content at `opacity-60`, `aria-busy` |
| No reading yet | the "Leituras" section draws the rows of the slots that have arrived, each "Sem leitura" with its "Adicionar" (the first slot's button is the way in), under the line "Nenhuma leitura ainda. Registre a primeira no horário que chegou." in place of the count of empty slots; there is no `Empty` block, because the rows are the invitation. The averages are "—" |
| Not found | the not-found state (6.7), "Voltar para turnos" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 409 `conflict` | as said in each dialog; elsewhere a toast with the API's message and the page reads again |
| Read-only (no `drying_shift:update`) | no edit links and no "Editar dados do turno" or "Editar leitura"; the sheet is read in full |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | toasts of the actions above |

## Responsive

360 px as above, and this is the screen's main width: every action is 44 px; the readings are items that grow with their content; the sheet is never wider than the screen. From 768 px the readings are a table; between 768 and 1023 px it may scroll inside its own container with a visible scrollbar and a sticky first column (the exception of 6.1 for reports), but the columns of a three-temperature sheet fit from 1024 px. The page is `max-w-5xl`.

## Accessibility

- `h1` is the title; the sections are `h2` ("Dados do turno", "Médias do turno", "Leituras"). The table has a hidden `caption` "Leituras do turno {período} de {data} no {secador}", `th scope="col"` (the temperature headers are the dryer's names), and the `tfoot` "Média".
- Units are in the text ("%", "°C", "pontos"); a missing value is "—" with the hidden text "não medida", never an empty cell.
- The reading items on a phone are a list (`ul`), each with its time as a heading-level label so a screen reader jumps from one to the next.
- A reading after midnight reads "01:30, 16/03".
- A row without a reading is a real row: its time cell, "Sem leitura" as text across the value columns (one cell with `colspan`, so a screen reader reads the time and the words once), and the button "Adicionar leitura das 07:30". A slot not yet arrived reads "08:30, ainda não chegou". The count line ("1 horário sem leitura.") is plain text tied to the table by `aria-describedby`.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-12** and **AC-14** (the window of the shift, the night shift ending on the next date), **AC-17** (the view follows the paper sheet: the 25 rows in time order, each with its reading or "Sem leitura", the temperature names of its dryer, the averages of umidade de entrada and de saída, and the points removed; **AC-17 in the wording the user decided, which the product-owner updates from "one row per reading"**), **AC-18** (a member with `drying_shift:update` changes or removes a reading and changes the shift's data), **AC-19** (360 px), **AC-20** (`drying_shift:read`, `:create`, `:update`, `:delete`).

## Open points

- The sheet shows a reading's silo by name; a silo removed later keeps its name on old readings (the module keeps it), so "Silo removido" appears only if the name is gone.
- **Decided by the user:** the sheet draws the 25 rows, the empty ones "Sem leitura" with "Adicionar". Two refinements of this spec, not of the decision: on a phone the slots not yet arrived are one closing line, not rows; and the count line states facts only.
- **Pending the user's answer:** the option "Outro horário" of the reading form (a reading off the half-hour grid). If it is refused, the extra rows of off-grid readings never exist and the sheet is always the 25 slots; nothing else on this page changes.
- The module records a reading when the operator types it and has no schedule to compare with: the page never says a reading is late or calls anyone.
- The slots are computed on the screen from the shift's window (`starts_at`, 25 steps of 30 minutes); a reading is placed in a slot when its time equals that instant to the minute.
