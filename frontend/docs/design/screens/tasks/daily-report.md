# Relatório do dia

**Route:** `/tarefas/relatorio` (the day is `?dia=yyyy-MM-dd`; today in Brasília time when absent) · **Layout:** App · **Desktop-first** (the manager reads it on a computer or on a phone; it works at 360 px) · **Users:** the owner or manager (the state of the property without walking it), the office clerk · **Permission to open:** owner or `observation:read`; the button "Quem recebe" is for owners only

Rules: `backend/crates/tasks/docs/daily-report.md` (On screen), `backend/crates/tasks/docs/observations.md` (The sector's score, Falta visitar), `backend/crates/tasks/docs/routines.md` (RoutineRun: shown as), tasks-and-routines **AC-15**, **AC-16**, **AC-18**, **AC-22**, **AC-27**. Patterns: `design-system.md` 6.1 (tables), 6.6, 6.9 (inspection), 7.4, 8; `attachments.md` (the previews).

## Purpose

The inspection sheet's report, computed: for a day, each área's visited sectors with their score and what was seen, the tasks the findings opened, the sectors that were not visited, and the routines that were not done. It replaces the report assembled by hand and the folder of photos: each observation shows its photos under it.

The same content, as text, is sent every day at 18:00 to the people an owner chose (`recipients.md`); this page is the full version, with photos.

## Layout

```
+------------------------------------------------------------------------------+
| Relatório do dia                                  [ Quem recebe ]  (owner)   |
| Sábado, 17/10/2026                                                           |
| [<] [ 17/10/2026 ] [cal] [>]   Hoje                                          |
|                                                                              |
| Vistoria feita por Ana Souza e Pedro Lima.                                   |
| 5 setores visitados · 3 faltam visitar · 1 rotina não feita                  |
|                                                                              |
| Setores visitados                                                            |
| Barracão                                                                     |
|  Oficina                                                  [Nota 3,5 de 5]    |
|   Sem ponto                                                                  |
|    [Leve] Capim no pátio.                       Ana Souza · 08:10    Abrir   |
|   telhado                                                                    |
|    [Média] Goteira sobre os sacos de adubo.     Ana Souza · 08:32    Abrir   |
|    [img] [img] [ ▶ ]      Abriu a tarefa nº 12 · A fazer                     |
|  Galinheiro                                               [Nota 5,0 de 5]    |
|    [OK] Tudo em ordem.                          Pedro Lima · 09:05   Abrir   |
|                                                                              |
| Falta visitar (3)                                                            |
| +------------------------------------------------------------------------+   |
| | Setor          Área       Última visita                                |   |
| | Oficina 2      Barracão   14/10/2026                                   |   |
| | Silo 3         Silo       Nunca visitado                               |   |
| +------------------------------------------------------------------------+   |
|                                                                              |
| Rotinas                                                                      |
| Não feitas (1)                                                               |
|  Tratar as galinhas · João Silva                                             |
| Feitas com itens sem marcar (1)                                              |
|  Limpar a moega: Vassoura, Balde                                             |
+------------------------------------------------------------------------------+
```

`max-w-4xl`. Heading levels: `h1` the page, `h2` the three sections, `h3` an área, `h4` a sector; the groups by point are labelled lists, not headings.

Phone (360 px): the date control full width above (the two arrows 44 px); the sector blocks stack: the sector name and its score on one line, then the observations, each as a block (badge and text, author and time under, the previews under that); "Falta visitar" becomes rows (the sector as the heading, "Barracão · última visita 14/10/2026" below).

## Components

`PageHeader` (title, the date in words as the description, the action), `DateNavigator` (a `DateInput` with "Dia anterior", "Próximo dia", and the `link` button "Hoje"), `StatusBadge` (the situation, the score), `AttachmentGallery` in its compact form (previews of 72 px, no uploader line, no menu: removing is on `observation.md`), `Table`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## What it shows

| Block | Content | API field of `GET /daily-reports/{date}` |
|---|---|---|
| Header line | "Vistoria feita por {nomes}." (the authors of the day's observations that have a sector; "{nome} (não é mais membro)" when it applies) or, with none, "Ninguém registrou vistoria neste dia." | `inspected_by` |
| Counts | "{n} setores visitados · {m} faltam visitar · {k} rotinas não feitas" (each part in the singular for 1; a part at 0 reads "nenhum setor falta" / "nenhuma rotina não feita") | derived from the three blocks below |
| Setores visitados | each área (by name, `h3`), each of its sectors that has observations that day (by name, `h4`) with the score badge "Nota 3,5 de 5" (the number with one decimal and a comma, "5,0" for a perfect day; neutral `outline`, `Star` icon), and the sector's observations grouped by **point**: first the ones without a point (the group is not titled), then each point (a bold label with the point's text) | `areas[].sectors[]`, `score`, `observations` |
| An observation | the situation badge, the text (full, line breaks kept), "{autor} · {hh:mm}", the `link` button "Abrir" (to `/tarefas/observacoes/{id}`; named "Abrir a observação das 08:32"), a chip "Na tarefa nº 7" or "Na rotina Tratar as galinhas" when it was not recorded on the inspection, the line "Abriu a tarefa nº 12 · A fazer" (a link for who can read the task), and the previews of its photos and videos | `situation`, `text`, `author`, `time`, `record_of`, `opened_task`, `attachments` |
| Falta visitar | a table: Setor, Área, Última visita ("14/10/2026", or "Nunca visitado" in `text-muted-foreground`); a count in the heading | `not_visited[]` |
| Rotinas | "Não feitas": each run's title and its responsibles; "Feitas com itens sem marcar": the title and the unchecked items, separated by commas | `routines` |

A sector appears under its **current** área (the module says so), even if the observation was recorded when it was in another.

The score has no color: the module defines no band (decided, Q127, 14.1). It is a number and a word, and the order of the sectors is the area's and the sector's name, not the score.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open; change the day | changes `dia` in the URL, then the query | `GET /daily-reports/{date}` (`tasks_daily_report_get`); a date after today is refused by the control (its maximum is today) and by the API ("A data não pode ser no futuro.") |
| Dia anterior, Próximo dia, Hoje | move `dia` by one day; "Próximo dia" and "Hoje" are disabled on today | none |
| Quem recebe (owner) | goes to `/tarefas/relatorio/destinatarios` | none |
| Abrir (a row), a thumbnail | the observation's page; the viewer of `attachments.md` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and date control; skeleton blocks (2 sectors with 2 observations, a table of 3 rows) |
| Loading, again | the blocks at `opacity-60`, `aria-busy` |
| A day with no observation | under "Setores visitados", an `Alert` (info) "Nenhuma vistoria registrada neste dia."; "Falta visitar" and "Rotinas" still show |
| Nothing missing | under "Falta visitar" the line "Nenhum setor ficou sem visita." |
| No routine problem | under "Rotinas" the line "Nenhuma rotina ficou pendente." |
| A sector with a visited score but only OK or Feito | the score reads "Nota 5,0 de 5" |
| A removed sector with observations on that day | it shows (its observations are real); a removed sector never appears in "Falta visitar" |
| A photo that did not load | its tile says "Não foi possível carregar" with "Tentar de novo" (`attachments.md`) |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` (no `observation:read`) |
| Future date in the URL | the page opens on today and a toast says nothing; the control's maximum is today |

## Responsive

From 1024 px the page is one column `max-w-4xl`; the observations keep author and time at the right of the text. Below 768 px the blocks as above. The previews load only when they scroll into view (`attachments.md`), so a day with 30 photos costs 30 small images at most.

## Accessibility

- Sections are `h2`; the area `h3`; the sector `h4` with the score as text in the same heading's description ("Oficina, nota 3,5 de 5"). The score and the situation are words with icons.
- The points are `ul` labelled by the point's text; each observation is an `li`.
- "Falta visitar" is a real `table` with a hidden `caption` ("Setores que não foram visitados em 17/10/2026").
- The date control has the label "Dia do relatório"; the arrows are named "Dia anterior" and "Próximo dia"; the new day is announced politely ("Relatório de 16/10/2026").
- Thumbnails are buttons named "Abrir foto 2 de 3"; the observation's text, shown beside them, is their text alternative.

## Acceptance criteria covered

**AC-18** (each área's visited sectors with score and observations by point, the task each finding opened, falta visitar with the last visit, who recorded that day; 403 without `observation:read`), **AC-15** (the score), **AC-16** (falta visitar), **AC-22** (the previews and the viewer), **AC-27** (a run not done shows as "Não feita"; one concluded later shows "Feita em 18/10/2026 (atrasada)").

## Open points

- Decided (Q127, 14.1): the score has no color band.
- The report's `routines` block lists "runs not done"; for a run concluded late, the screen shows "Feita em {data} (atrasada)" from the run's own fields if the API sends them with it, otherwise "Não feita". To confirm with `openapi.json`.
- The items of `inspected_by`, `areas`, and `not_visited` must carry ids (sector, observation, task) so the screen can link; confirmed with `openapi.json`.
