# Uma observação

**Route:** `/tarefas/observacoes/{id}` · **Layout:** App · **Desktop-first** (it reads well on a phone: the link from a task or a run opens it) · **Users:** the manager (reads the finding, sees the photos and videos, edits), the author (adds files), the responsible of the task or run it belongs to · **Permission to open:** owner, `observation:read`, its author, whoever can read the task it is recorded on, or a responsible of its run. Anything else answers 403

Rules: `backend/crates/tasks/docs/observations.md` (Observation, A finding opens a task, Usecases: get), `backend/crates/tasks/docs/attachments.md`, tasks-and-routines **AC-14**, **AC-17**, **AC-22**, **AC-23**. Patterns: `design-system.md` 3.5 (Detail), 6.9 (inspection), 6.5, 8, 9; `attachments.md`.

## Purpose

Read one observation in full: where it was, how serious, what was seen, who recorded it and when, the task it opened, and its photos and videos. From here the author adds files that did not go, and the manager edits the observation or removes a file.

## Layout

```
+------------------------------------------------------------------------------+
| Observações / Observação de 17/10/2026                                       |
| Observação de 17/10/2026                              [ Editar ] [⋯]         |
| [Média] Barracão · Oficina · telhado                                         |
|                                                                              |
| Data              17/10/2026                Registrada por   Ana Souza        |
| Feita em          Vistoria                  Registrada em    17/10/2026 às 08:32 |
|                                                                              |
| O que foi visto                                                              |
| Goteira sobre os sacos de adubo, perto da porta lateral.                     |
|                                                                              |
| Tarefa aberta                                                                |
| nº 12 · Fixar a escada · [A fazer] · João Silva · prazo 18/10/2026 · Ver tarefa |
|                                                                              |
| Fotos e vídeos (3)                                                           |
| [ img ]    [ img ]    [ ▶ ]                                                  |
| Ana        Ana        Ana · 12,4 MB                                          |
| 08:32 [⋯]  08:33 [⋯]  08:35 [⋯]                                              |
| (ImageOff) Foto removida por Pedro em 17/10/2026.                            |
| Fotos: 2 de 10 · Vídeos: 1 de 3                                              |
| [ Escolher arquivos ]                                                        |
| Fotos até 10 MB. Vídeos até 60 MB, cerca de 30 segundos.                     |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. The `h1` is "Observação de {data}" and so is the `<title>` ("Observação de 17/10/2026 · SCVC Sistemas"); the text is in the body, so no free text goes into the title of the browser tab. On a phone the data is a stacked `dl`, the gallery a 3-column grid, and the actions are in the menu, beside the title.

The menu `⋯` ("Mais ações"): Editar (also as the visible `outline` button on desktop), Ver no relatório do dia (owner or `observation:read`, and only when the observation has a sector, because the report shows sectors; `/tarefas/relatorio?dia={date}`), Ver histórico (owner or `change_record:read`; `/auditoria/alteracoes?entidade=observation&registro={id}`). There is no removal: observations are never deleted.

## What the page shows

| Label | Content | API field |
|---|---|---|
| Badge row | the situation (6.9), then "{área} · {setor} · {ponto}" as text (the parts that exist) | `situation`, `sector`, `point` |
| Data | the observation's date | `date` |
| Registrada por | the author's name, with "(não é mais membro)" when it applies | `author` |
| Registrada em | date and time of `created_at` ("17/10/2026 às 08:32") | `created_at` |
| Feita em | "Vistoria", "Tarefa nº 7" (a link for who can read it), or "Rotina {título}, {dd/mm/aaaa}" (a link to the run for who can read it) | `record_of` |
| O que foi visto | the text, line breaks kept | `text` |
| Tarefa aberta | present when `opened_task` is not null: "nº 12 · {título}", the task's status badge and situation (as they are now), the responsibles, the deadline, and the link "Ver tarefa" (for who can read that task; plain text for the others). The line "Mudar a situação desta observação não muda a tarefa." sits under it for who can edit | `opened_task` |
| Fotos e vídeos | `ObservationFiles` (`attachments.md`): the saved ones, the removed ones, and the choice of more | `attachments` |

A grave observation with no `opened_task` (an observation that was Leve and became Grave later) shows an `Alert` (warning) "Esta observação é grave e ainda não abriu uma tarefa." with the button "Abrir tarefa" for who may edit (it goes to the edit page's task section).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | reads the observation with its attachments | `GET /observations/{id}` (`tasks_observation_get`) |
| Editar (owner or `observation:update`) | goes to `/tarefas/observacoes/{id}/editar`, with the `setor` and the `ver` of the address, so that "Voltar para a vistoria" is still there after the edit | none |
| Add photos and videos (the author, an owner, or `observation:update`) | the choice under the gallery; each file goes as soon as it is chosen (`attachments.md`) | `POST /observations/{id}/attachments` per file |
| Open / remove a file | the viewer and the removal of `attachments.md` | `GET .../attachments/{attachment_id}`, `DELETE ...` |
| Voltar para a vistoria (`observation:create`, only for who came from the round: the address has `setor`) | an `outline` button under "Fotos e vídeos", to `/tarefas/vistoria` with the `setor` and the `ver` of the address; while files are being sent it asks before leaving (`attachments.md`) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton lines for the data |
| Coming from the form with photos | the page opens at "Fotos e vídeos" and sends them (`attachments.md`, Sending) |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo"; when only a new reading fails, the page stays as it was |
| 403 | `ForbiddenState` (the API answers 403 for an observation the person cannot read) |
| 404 | `Not found`: "Registro não encontrado" with "Voltar para Observações" (or for the task / run it came from) |
| No files | "Nenhuma foto ou vídeo." and, for who may, the choice |
| Offline | the shell's banner |

## Accessibility

One `h1`; `h2` for "Tarefa aberta" and "Fotos e vídeos". The situation is a word with an icon. The gallery follows `attachments.md`. The breadcrumb's parent is "Observações" for who can read the list and the task or run it came from otherwise.

## Acceptance criteria covered

**AC-14** (the saved observation), **AC-17** (the observation shows the task it opened: "Tarefa aberta nº N · A fazer", as it changes), **AC-22**, **AC-23** (photos and videos; the removed ones as lines).

## Open points

- Decided (Q128, 14.1): editing needs `observation:update`, also for the author.
