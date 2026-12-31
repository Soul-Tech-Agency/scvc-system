# Fechar e reabrir o mês

**Route:** none of its own: two `Dialog`s opened from `/funcionarios/{id}/ponto` (`employee-time-sheet.md`) · **Layout:** App · **Users:** the manager (gestor) and the owner · **Permission:** closing, owner or `time_punch:update`; reopening, only the owner · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/staff/docs/time-clock.md` (TimeSheetClosing, The monthly sheet: Closing, Usecases: `close`, `reopen`, Routes, Errors, Audit). Features: `docs/product/features/time-clock.md` (AC-12, AC-15), `docs/product/features/expected-hours.md` (AC-11). Patterns: `design-system.md` 6.4, 6.5, 7.5, 9.

## Purpose

Close a month once the employee has signed the printed sheet, so the paper and the system never disagree; and reopen it, with a reason, when something has to change after the signature. Both are rare and weigh on a labor record, so each states its consequence before the button.

## Fechar o mês

```
+--------------------------------------------------+
| Fechar o mês de outubro de 2026             [x]  |
| Feche depois que José da Silva assinar a folha   |
| impressa.                                        |
|                                                  |
| Data da assinatura                               |
| [ 03/11/2026 ] [cal]                             |
| O dia em que ele assinou a folha impressa.       |
|                                                  |
| (i) Depois de fechado, não dá para incluir,      |
|     alterar nem desconsiderar marcações de       |
|     outubro. Para ajustar, o dono precisa        |
|     reabrir o mês.                               |
|                                                  |
|                  [ Voltar ] [ Fechar mês ]       |
+--------------------------------------------------+
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Data da assinatura | `DateInput` (7.5) | `dd/mm/aaaa` | yes | today; autofocus | "Informe a data da assinatura." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." · from the API: `invalid` on `signed_on` ("A data da assinatura deve ser depois do fim do mês e não pode ser no futuro.") | `signed_on` (`yyyy-MM-dd`) |

**The days of the month** (user, 2026-12-29), read from the sheet and checked again by the server:

| The month has | The dialog |
|---|---|
| an Entrada without Saída | no form: `Alert` (`warning`) "Falta marcação nestes dias. Corrija o ponto e feche o mês de novo:" ("neste dia" for one) with the dates, and only "Voltar"; the dialog's description says where to fix it: "O mês só fecha com todas as entradas e saídas marcadas. Toque em “Voltar” e, nas ações do dia (três pontos), em “Ver as marcações”." |
| a pair over 12 hours that crosses midnight | one required `Textarea` for each, "Motivo da jornada de 20/10/2026", with its times and "mais de 12 horas, passando da meia-noite. Se faltou uma marcação, volte e corrija o ponto."; empty: "Informe o motivo da jornada." |
| any other pair over 12 hours | one required `Checkbox`, "Conferi a jornada com mais de 12 horas em: 13/10/2026."; unchecked: "Confira essas jornadas e marque para fechar o mês." |
| a role the employee picked, not checked | no form (user, 2026-12-30): the same `Alert` as a missing Saída, "Falta conferir a Entrada ou Saída escolhida nestes dias. Confira e feche o mês de novo:" ("neste dia" for one), with the dates, and only "Voltar"; the dialog's description says where to check: "O mês só fecha depois de conferir as escolhas do funcionário. Toque em “Voltar” e em “Ver o dia”, na lista de dias para conferir." Only with `roles_to_check_refuse` false in the sheet, a server from before the rule: one required `Checkbox` with the count, "2 marcações têm Entrada ou Saída escolhida pelo funcionário sem conferir. Fechar o mês assim mesmo."; unchecked: "Confira as escolhas ou marque para fechar assim mesmo." |

**Days without a punch and without an absence** (`expected-hours.md` AC-11), only when the sheet has expected hours: an `Alert` (`info`) above "Data da assinatura", "Sem marcação e sem ausência registrada: 13/10. A folha fecha assim.", with up to 8 dates and then "e mais {n}". It holds nothing.

The screen does not check the lower bound itself: the API's message is the one the person reads.

Call: `POST /employees/{id}/time-sheets/{yyyy-mm}/close` `{ signed_on, confirm_long_days, confirm_roles_to_check, long_nights }` (`staff_time_sheet_close`) → 200/201 with the closing. Pending "Fechando…"; toast "Mês fechado."; the page reads the sheet again and its block turns into "mês fechado".

| State | What the user sees |
|---|---|
| 422 `invalid` on `signed_on` | `FieldError` under the date with the API's message; focus on it |
| 422 `month_not_ended` | `Alert` destructive in the dialog with the API's message, "O mês ainda não terminou." (the button is not offered for the current month, so this is the net for a month that changed under the person) |
| 422 `month_incomplete`, `long_nights_unconfirmed`, `long_days_unconfirmed`, `roles_to_check_unconfirmed` (the punches changed since the page was read), 409 `conflict` (a punch, a schedule, or an absence changed while it closed) | `Alert` destructive with the API's message; the page reads the sheet again and the dialog shows the days above, keeping the warning, the date, and the reasons already typed |
| 409 `month_already_closed` | `Alert` destructive with the API's message, "Este mês já foi fechado."; the page reads the sheet again and the dialog's button becomes "Fechar" |
| 403 / 404 | `Alert` destructive with the API's message |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; the date stays |

## Reabrir o mês

```
+--------------------------------------------------+
| Reabrir o mês de outubro de 2026?           [x]  |
| Fechado em 03/11/2026; a folha foi assinada em   |
| 03/11/2026.                                      |
|                                                  |
| Motivo                                           |
| [ O funcionário pediu para corrigir a saída  ]   |
| 38/200                                           |
|                                                  |
| (i) O mês volta a aceitar ajustes. Depois,       |
|     imprima a folha de novo, colha a nova        |
|     assinatura e feche o mês outra vez.          |
|                                                  |
|                  [ Voltar ] [ Reabrir mês ]      |
+--------------------------------------------------+
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Motivo | `Textarea`, 3 rows, no counter | none | yes | empty; autofocus | "Informe o motivo da reabertura." · "Use no máximo 10.000 caracteres." | `reason` |

Call: `POST /employees/{id}/time-sheets/{yyyy-mm}/reopen` `{ reason }` (`staff_time_sheet_reopen`) → 200. The button is `default` (it is not a removal); pending "Reabrindo…"; toast "Mês reaberto."; the page reads the sheet again and its block turns into "aberta". The reason is a personal field in the audit and is shown only there.

| State | What the user sees |
|---|---|
| 422 `invalid` on `reason` | `FieldError` with the API's message under "Motivo" |
| 404 `not_found` (nothing to reopen: someone reopened first) | info toast "Esse mês já tinha sido reaberto." and the page reads the sheet again |
| 403 | `Alert` destructive with the API's message |
| Network failure | `Alert` destructive as above; the reason stays |

## Components

`Dialog` (`CloseTimeSheetDialog`, `ReopenTimeSheetDialog`, in `features/staff/components`), `Field`, `FieldDescription`, `FieldError`, `DateInput`, `Textarea`, `Alert`, `Button`, `Spinner`.

## Responsive

`sm:max-w-lg`; below 640 px the dialogs are full width at the bottom, with rounded top corners and the footer stacks with the confirm on top. The date and the reason are 44 px and 3 rows high.

## Accessibility

- `role="dialog"` named by the title; focus on the first field; back to the opening button on close (to the month block's heading when that button is gone).
- The consequence line is a visible `Alert` (`info`, `role="status"`), tied to the form by `aria-describedby`; the counter updates politely, at most once per second.
- The month in the title is spelled out ("outubro de 2026"), never "10/2026" alone.

## Acceptance criteria covered

| AC | Where |
|---|---|
| time-clock AC-12 (close with the date; punches of the month can't be added, changed, or disregarded; reopening needs a reason; the current month is `month_not_ended`; closing twice is `month_already_closed`) | the two dialogs and their states |
| AC-15 (closing and reopening are audited; the reason is a personal field) | the calls; the reason is never shown outside the audit and this dialog |

## Open points

- The reopened month's earlier closing is in the audit and not on this screen. If the manager needs to see "fechado em, reaberto em, por quê" in the page, a small history list would be added to `employee-time-sheet.md`.
