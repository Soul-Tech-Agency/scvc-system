# Quem recebe o relatório

**Route:** `/tarefas/relatorio/destinatarios` · **Layout:** App · **Desktop-first** · **Users:** the owner (decides who gets the day's report by message) · **Permission to open:** owner only (it has no permission of its own); everyone else sees `ForbiddenState`, and the button in `daily-report.md` is not drawn

Rules: `backend/crates/tasks/docs/daily-report.md` (Who receives the message, The message), tasks-and-routines **AC-29**. Patterns: `design-system.md` 3.5 (Settings), 6.3, 8, 9.

## Purpose

Choose who gets the inspection report every evening. At 18:00 (Brasília time) each person chosen receives, by WhatsApp and by e-mail, a plain text with the day's summary. The owner is usually Marco Antonio, or the team.

The page is one list with a checkbox per member and one button. A recipient must be an owner or hold `observation:read`, because the message carries the observations; the page shows who can and who cannot, so the owner never meets the error.

## Layout

```
+------------------------------------------------------------------+
| Relatório do dia / Quem recebe                                   |
| Quem recebe o relatório                                          |
| Todo dia às 18:00, horário de Brasília, o relatório da vistoria  |
| vai por WhatsApp e por e-mail, só com texto, para as pessoas     |
| marcadas abaixo.                                                 |
|                                                                  |
| Destinatários                                                    |
| [x] Marco Antonio    Dono                                        |
| [x] Ana Souza        Pode ver as observações                     |
| [ ] Pedro Lima       Pode ver as observações                     |
| [ ] João Silva       Sem permissão para ver as observações       |
|                      (checkbox disabled)                         |
| 2 de 10 pessoas escolhidas                                       |
|                                                                  |
| O que a mensagem leva                                            |
|  - quem fez a vistoria;                                          |
|  - cada área, os setores visitados e a nota de cada um;          |
|  - os achados graves e médios, com a tarefa que abriram;         |
|  - os setores que faltam visitar;                                |
|  - quantas rotinas não foram feitas e quantas tarefas estão      |
|    atrasadas.                                                    |
| Fotos e vídeos não vão na mensagem. Em um dia sem vistoria, ela  |
| diz "Nenhuma vistoria registrada hoje."                          |
|                                                                  |
|                                  [ Cancelar ] [ Salvar destinatários ] |
+------------------------------------------------------------------+
```

`max-w-2xl`. Phone: each member is a 56 px row with the checkbox at the left (the whole row is the target); the bar is the standard sticky `FormActions`.

## Components

`PageHeader` with `Breadcrumb`, `FieldSet` with `FieldLegend` "Destinatários", `Checkbox` rows, `FormActions`, `Alert`, `Skeleton`, `Spinner`, `ForbiddenState`.

## The list

| Part | Content | Source |
|---|---|---|
| Each row | a `Checkbox` named by the person's name; below, in `text-muted-foreground`, "Dono" for an owner, "Pode ver as observações" for a restricted member who holds `observation:read`, or "Sem permissão para ver as observações" for one who does not (the last is disabled and unchecked) | `GET /members` (`party_member_list`): `name`, `role`, `permissions` |
| Order | owners first, then the others by name | on the screen |
| Counter | "{n} de 10 pessoas escolhidas"; a polite status when it changes | on the screen |
| At 10 chosen | the unchecked rows are disabled with "Limite de 10 destinatários." | rule of the module |
| An id saved that is not among the members (the person left) | one line above the list, `Alert` (warning), `role="status"`: "{n} pessoa(s) que saiu(ram) da companhia continua(m) na lista e não recebe(m) nada. Ao salvar, saem da lista." | `recipient_ids` not found in the members |
| A saved recipient who lost `observation:read` | stays checked and enabled with the line "Perdeu a permissão para ver as observações. Não recebe o relatório." until the owner unchecks him | `permissions` |

The owner always has `member:read`, so the list is always readable here.

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Destinatários | a group of `Checkbox`es, 0 to 10 | no (an empty list sends nothing; the page says so) | the saved ones | "Escolha no máximo 10 destinatários." (the limit is prevented by the disabled rows) · from the API, `invalid_recipient`: "Escolha membros que podem ver as observações." | `recipient_ids` |

With nobody chosen, a line under the list reads "Sem destinatários, o relatório não é enviado." (an `Alert` `info`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | reads the saved list and the members | `GET /daily-report-settings` (`tasks_report_settings_get`) and `GET /members?per_page=100` |
| Salvar destinatários | replaces the list; on 200 a toast "Destinatários salvos." and the page stays | `PATCH /daily-report-settings` (`tasks_report_settings_update`) with `{ recipient_ids }` |
| Cancelar | back to `/tarefas/relatorio`; with changes asks "Descartar as alterações?" (6.3) | none |

Errors: 422 `invalid_recipient` (a member who cannot see the observations; it should not happen because the page disables them, but permissions change) in an `Alert` (destructive) above the list with the API's message and "Atualizar" (reads the members again); 422 `invalid` on `recipient_ids` (above 10) the same; 403 `forbidden` a `ForbiddenState`; 409 `conflict` a toast; a network failure the toast of section 9.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real header and description; 4 skeleton rows |
| Only one member | the list has one row; the owner can still choose himself |
| Saving | "Salvando…" with `Spinner`; the list disabled |
| Error loading | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Success | toast "Destinatários salvos." |
| No permission | `ForbiddenState` |

## Accessibility

A `fieldset` with the legend "Destinatários"; the reason a row is disabled is text tied to its checkbox with `aria-describedby`, not only a tooltip; the counter is a polite status; the whole row is a target of 44 px on phones. The list of what the message carries is a real list.

## Acceptance criteria covered

**AC-29** (the owner chooses the recipients; one without `observation:read` is not offered, and the API's `invalid_recipient` is the safety net; a recipient who left the company gets nothing, and the page says so). The message itself (its text, the 18:00 job, the day without a vistoria) has no screen.

## Open points

- The response of `GET /daily-report-settings` is documented as `{ recipient_ids }`: a person who left cannot be named, so the page counts them (above). If the API later returns names, the line names them.
