# Horário previsto e ausências de um funcionário

**Route:** none of its own: two `Dialog`s opened from "Mais ações" of `/funcionarios/{id}` and of `/funcionarios/{id}/ponto` (`employee-time-sheet.md`), where a day's menu registers an absence too · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission:** owner or `time_punch:update`; "Horário previsto" also needs `time_punch:read`, because it lists the schedules already registered · **Company kinds:** farm and grain merchant · **Employees:** only a Registrado; a Diarista and a PJ have neither item

Rules: `backend/crates/staff/docs/expected-hours.md`. Feature: `docs/product/features/expected-hours.md` (#170). Patterns: `design-system.md` 6.5, 7.5, 9.

## Purpose

Say how many hours are expected on each weekday from a date on, and register the days the employee doesn't come. Neither changes a payment, and neither asks why somebody was away.

## Horário previsto (`WorkScheduleDialog`)

```
+------------------------------------------------------------+
| Horário previsto de José da Silva                      [x] |
| Horas que se espera em cada dia. Sem horário de entrada.   |
| Vale a partir de [ 01/11/2026 ] [cal]                      |
| Começa a valer em 01/11/2026.                              |
| Horas por dia                                              |
| Digite 8 para 8h00, ou 730 para 7h30.                      |
| Segunda [ 8h00 ] Terça  [ 8h00 ] Quarta [ 8h00 ]           |
| Quinta  [ 8h00 ] Sexta  [ 8h00 ] Sábado [ 4h00 ]           |
| Domingo [ 0h00 ] Na semana: 44h00                          |
| Copiar segunda até sexta                                   |
| Os dias antes dessa data ficam como estão.                 |
| Horários já cadastrados                                    |
| Desde 01/10/2026 · 44h00 por semana   [Corrigir] [Remover] |
|                                    [ Cancelar ] [ Salvar ] |
+------------------------------------------------------------+
```

| Label | Component | Default | Messages | API |
|---|---|---|---|---|
| Vale a partir de | `DateInput` | the 1st day of the current month | "Informe a data." | `starts_on`, in the path |
| Segunda … Domingo | a text field with the number keyboard; reads `8`, `800`, `8h`, `8:00` and writes `8h00` when left | the hours of the latest schedule, else empty | "Informe as horas (use 0h00 para o dia sem trabalho)." · "Use horas e minutos, como 7h30." · "Informe de 0h00 a 24h00 em cada dia." | `minutes`, 7 whole numbers from Monday to Sunday |

- The hours are one `FieldSet`: one per line on a phone, 3 columns from 640 px.
- **Copiar segunda até sexta** copies Monday to Terça … Sexta; with no hours in Monday, its message and the focus.
- **Under the date**, in a polite region, the lines that apply: "Já existe um horário desde {data}. Salvar substitui esse." · "O horário desde {data} continua cadastrado. Para tirar, use Remover." (after "Corrigir", with another date) · "Começa a valer em {data}." (a future date) · "Meses antes dessa data não mostram previsto." (no schedule yet).
- **Every day in 0h00:** "Com tudo em 0h00, o previsto deixa de aparecer a partir dessa data."
- **Corrigir** puts that schedule in the fields, with the focus on Segunda.
- **The schedules are read when the dialog opens, and again only with "Atualizar"**: not on coming back to the window, nor after an error or another removal. So the version that goes with a change is always the one the person had in front of them: "Salvar" sends the `updated_at` of the schedule of the **typed date** (`null` when that day had none), never the one of "Corrigir", and "Remover" sends the one of its line. The text goes back as it came.
- **Changed by somebody else (409 `conflict`):** the API's message with "Atualizar". Until it is pressed nothing changes on the screen, and saving again is refused again. It reads the schedules, goes back to the first step, and puts in the fields what the other person saved for that date, as "Corrigir" does. When the other person removed it, the fields are as on opening, and a `warning` with the focus says so before anything is typed again: "O horário desde 01/10/2026 foi removido por outra pessoa." What was typed is gone.
- **Remover** is the second step of the same dialog (a dialog never opens another): "Remover o horário desde {data}?", with "Os dias voltam a usar o horário anterior." or, without an earlier one that expects hours, "Os dias ficam sem previsto."; "Voltar", with the focus, and "Remover". What was typed is there again after it, except when it was for the removed date.

| Action | Call | After |
|---|---|---|
| Open | `GET /employees/{id}/work-schedules` (`staff_work_schedule_list`) | the fields |
| Salvar | `PUT /employees/{id}/work-schedules/{starts_on}` `{ minutes, updated_at }` (`staff_work_schedule_set`) | the toast "Horário salvo." and the dialog closes |
| Remover | `DELETE /employees/{id}/work-schedules/{starts_on}?updated_at=` (`staff_work_schedule_remove`) | the toast "Horário removido." and the first step again; 404: the toast "Esse horário já tinha sido removido." |

## Registrar ausência (`AbsenceDialog`)

| Label | Component | Default | Messages | API |
|---|---|---|---|---|
| Tipo | `RadioField`: Férias, Folga, Falta justificada, Falta | none | "Escolha o tipo." | `kind`: `vacation`, `day_off`, `justified_absence`, `absence` |
| Primeiro dia | `DateInput` | today; from the month's sheet, the day of the row, or the 1st of a month that is over | "Informe o primeiro dia." | `starts_on` |
| Último dia | `DateInput` | follows the first day until it is changed | "Informe o último dia." · "O último dia não pode ser antes do primeiro." | `ends_on` |

Title "Registrar ausência de {nome}", description "O tipo e os dias aparecem na folha do ponto, e o funcionário também vê." Under the dates, in a polite region, "{n} dias.", and, for a "Falta" or a "Falta justificada", "Dia com previsto 0h00, como domingo ou feriado, não conta como falta." Above the buttons, and read with "Registrar", the `Alert` `info`: "Não informe o motivo aqui, e guarde atestados fora do sistema." **There is no field for a reason, a note, or a file** (LGPD: health data stays out of the system).

"Registrar" calls `POST /employees/{id}/absences` (`staff_absence_register`): the toast "Ausência registrada." and the dialog closes. An absence is removed on the month's sheet, where its days are.

## States

| State | What the user sees |
|---|---|
| Schedules loading | skeletons in place of the fields; "Salvar" disabled |
| Schedules not read | "Não foi possível ver os horários." with "Tentar de novo"; "Salvar" disabled |
| Saving | "Salvando…", "Removendo…", "Registrando…"; the fields disabled; Esc and `X` do nothing |
| 422 `month_closed`, `only_registered`, `absence_overlaps`; 409 `conflict`; network failure | `Alert` destructive inside the dialog with the message and the focus; what was typed stays |
| 409 `conflict` of a schedule | the same `Alert`, with "Atualizar" |
| "Atualizar" reading | "Atualizando…" on the button; the fields, "Salvar", "Remover" and "Voltar" disabled, so nothing typed meanwhile is lost |
| "Atualizar" without an answer | the error's toast; the refusal, with the focus, and what was typed stay |
| 422 `invalid` on `kind`, `starts_on`, `ends_on` (absence) | the message under the field, with the focus |
| `absence_overlaps` right after an answer that was lost | the API's message and "Pode ser a que você acabou de registrar: confira no ponto do mês." |

## Accessibility

- The focus starts on the first field, also when the schedules arrive after the dialog, and goes back to "Mais ações" on closing.
- "Corrigir" and "Remover" carry the date in their names ("Remover o horário desde 01/10/2026").
- On a phone every field and button is at least 44 px high, and the two dates stack.

## Open points

- The texts that the drawing didn't have, to approve: the example under "Horas por dia", "Use horas e minutos, como 7h30.", "Informe o último dia.", the line after "Corrigir" with another date, the description of "Registrar ausência", and the sentence after a lost answer.
