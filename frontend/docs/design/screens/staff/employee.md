# Um funcionário

**Route:** `/funcionarios/{id}` · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission to open:** owner or `employee:read`; the actions need `employee:update` (edit, terminate, link or unlink an account; linking or unlinking also needs `time_punch:update`), `employee:delete` (remove), `member:create` (give access), `member:read` (the link to the permissions), `time_punch:update` (the expected hours, with `time_punch:read`, and the absences) · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/staff/docs/employees.md` (Employee, Current employee, Terminating, Usecases, Routes, Errors, Audit), `backend/crates/party/docs/companies-and-members.md` (Member register, remove), `backend/crates/party/docs/users.md` (Unconfirmed users). Feature: `docs/product/features/employees.md` (AC-5, AC-6, AC-9, AC-11, AC-12, AC-14). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9, 8, 9.

## Purpose

Show one employee's employment and his access, and be the place where the manager does the three things that happen to him: gives him access to the system on his phone, changes his data, and terminates him when he leaves. It follows the Detail template (3.5): sections of `LabeledValue`s, and actions for what the record allows.

His pay is not here. A manager with `employee_payment:read` has the link "Ver pagamentos"; nobody else sees a salary or a hint of one.

## Layout

```
+------------------------------------------------------------------------------+
| Funcionários / José da Silva                                                 |
|                                                                              |
| José da Silva  [Registrado] [Ativo]   [ Ver ponto ] [ Editar ] [Mais ações v]|
| Operador de secador · admitido em 01/03/2024                                 |
|                                                                              |
| Trabalho                                                                     |
|   Tipo            Registrado                                                 |
|   Função          Operador de secador                                        |
|   Admissão        01/03/2024                                                 |
|   Desligamento    —                                                          |
|   Observações     Turno da noite na safra.                                   |
|                                                                              |
| A pessoa                                                                     |
|   Nome            José da Silva                                              |
|   CPF             123.456.789-09                                             |
|   Celular         (14) 99999-9999                                            |
|   Ver o cadastro do parceiro · Ver as contas para pagamento                  |
|                                                                              |
| Acesso ao sistema                                                            |
|   Acesso pelo celular (14) 99999-9999                                        |
|   Ele abre o sistema no celular e vê só o que é dele.                        |
|   Ver as permissões     [ Trocar a conta ]  [ Desfazer o vínculo ]           |
|                                                                              |
| Ver o histórico deste funcionário                                            |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. Phone (360 px): the sections stack; the primary action of the status (below) is full width at 44 px; the other header buttons go into "Mais ações".

**Header.** Title: the person's name ("Pessoa removida" in `text-muted-foreground` when the partner was purged). Badges: the kind (`outline` neutral: **Registrado** or **Diarista**) and the situation (6.9: **Ativo**, or **Desligado em 30/09/2026**). Under the title, "{função} · admitido em {data}" ("{função} · início em {data}" for a diarista). Buttons: "Ver ponto" (`outline`, owner or `time_punch:read`), "Editar" (`outline`, owner or `employee:update`), "Mais ações" (`DropdownMenu`): "Horário previsto" (owner, or `time_punch:update` and `time_punch:read`; only a Registrado), "Registrar ausência" (owner or `time_punch:update`; only a Registrado), "Desligar" (owner or `employee:update`, only while there is no `terminated_on`), "Desfazer o desligamento" (the same permission, only with a `terminated_on`), "Ver pagamentos" (owner or `employee_payment:read`; goes to `/financeiro/pagamentos-a-funcionarios?funcionario={partner_id}&periodo=todos`), "Ver histórico" (owner or `change_record:read`), a `Separator`, "Remover funcionário" (owner or `employee:delete`, `text-destructive`).

**The situation line.** While `terminated_on` is today or later the status is Ativo, and an `Alert` (`info`, `role="status"`) under the header says "Último dia de trabalho: 30/09/2026. A partir do dia seguinte ele aparece como Desligado." A terminated employee has no alert.

## Sections

### Trabalho

| Label | Content | API field |
|---|---|---|
| Tipo | "Registrado" or "Diarista". For a diarista, a line under it: "Se ele for registrado (CLT), use Mudar tipo, em Mais ações." "Mudar tipo" (`employee:update` and `employee:create`, a record without a last day) opens `EmployeeChangeKindDialog`: the new type, "A partir de", and the salary fields the new type needs with the proportional first month; saving goes to the new record. Who has a salary starts on day 1 of the next month, and the types with a salary only show to who can set salaries. | `kind` |
| Função | the function; "—" when cleared | `job_title` |
| Admissão (a diarista: **Início**) | `DateTime` (date only) | `admitted_on` |
| Desligamento (a diarista: **Fim**) | the date, or "—" | `terminated_on` |
| Ponto do dia | "Aparece mesmo sem marcação" or "Aparece só quando bate o ponto"; with nothing chosen, what the kind means: "Conforme o tipo: aparece mesmo sem marcação" (a PJ or a diarista: "Conforme o tipo: aparece só quando bate o ponto") | `expected_to_punch`; `null` follows the kind |
| Setor (not a diarista) | the cost center's name, "—", or "Setor removido" | `cost_center_id`, named by `GET /payroll/cost-centers` |
| Observações | the text, or "—" | `notes` |

A diarista stays Ativo between the days he works: the page says so in a line under the header, for a diarista who is Ativo: "Diarista: continua ativo nos dias em que não vem. Desligue só quando ele não voltar." (`text-muted-foreground`).

### A pessoa

Name, CPF (`Document`), and Celular (`Phone`). The name and the CPF come with the employee (`partner_name`, `partner_document`). The celular is the partner's, read with `GET /partners/{partner_id}` and shown only to a member with `partner:read` (otherwise "—" with the hidden text "não informado"). The links "Ver o cadastro do parceiro" (`/parceiros/{partner_id}`, `partner:read`) and "Ver as contas para pagamento" (`/parceiros/{partner_id}/contas-para-pagamento`, owner or `partner_payment_account:read`; it is where his PIX for the pay is kept) are drawn only for who may open them. Name and celular are changed in the partner's page, not here; the page says so in the edit form.

### Acesso ao sistema

For a member who may give the access (owner, or `employee:read`, `employee:update`, `time_punch:update`, and `member:create`), and an employee who still works and whose person wasn't erased, the section follows the invitation to the time clock, in [time-clock-invite.md](time-clock-invite.md): it replaces the first row below and the "Acesso pelo celular" line of the second. Everyone else sees the table as it is.

| The employee | What the section shows |
|---|---|
| No account linked (`user_id` is `null`) | "Sem acesso. Este funcionário não usa o sistema." and the `default` button "Dar acesso" (owner or `employee:update`, `time_punch:update`, and `member:create`). A line under it: "Para dar acesso, a pessoa se cadastra primeiro no celular dela." For a diarista, a second line: "Sem acesso, ele não bate o ponto no sistema: os dias dele ficam nas diárias pagas." and, for a member with `employee_payment:read`, the link "Ver as diárias" (goes to `/financeiro/pagamentos-a-funcionarios?funcionario={partner_id}&tipo=daily_wage&periodo=todos`) |
| Account linked and still a member | "Acesso pelo celular (14) 99999-9999" and the line "Ele abre o sistema no celular e vê só o que é dele." Links: "Ver as permissões" (goes to `/membros/{member_id}`, needs `member:read`; the member is found in `GET /members` by `user_id`), buttons `outline` "Trocar a conta" (owner, or `employee:update`, `time_punch:update`, and `member:create`) and "Desfazer o vínculo" (owner, or `employee:update` and `time_punch:update`) |
| Account linked, no longer a member (`user_is_member` is `false`) | `Alert` `warning`: "A conta ligada a este funcionário não é mais membro da companhia, então ele não entra." and the button "Dar acesso de novo" (the same dialog, with the celular of the linked account) |
| Terminated (`status` `terminated`), with account and still a member (an owner, added back, or rehired) | the first row, plus the line "Ele foi desligado e ainda tem acesso à companhia."; for an owner (`user_is_owner`), the same paragraph goes on: "Ele é dono da companhia."; for who was rehired (`user_rehired`, and no owner), the line is "Ele foi admitido de novo e continua com o acesso." instead (user, 2026-12-24). No button: the manager removes him in Membros ("Ver as permissões"), and an owner is never removed by the system |

**Desfazer o vínculo** (`simple` `ConfirmDialog`): title "Desfazer o vínculo de {nome} com a conta?"; text "A conta continua sendo membro da companhia. Para tirar o acesso dele, remova-o em Membros."; buttons "Cancelar" and "Desfazer o vínculo". Success: toast "Vínculo desfeito." It calls `PATCH /employees/{id}` with `user_id: null` and the `version`.

**The access ends by itself** (#88): the day after `terminated_on`. The page has no "Remover o acesso" button or confirmation. Once removed, the section shows the "no longer a member" row, with "Dar acesso de novo" (the only way back). Just after a termination with a past date, the answer may still say `user_is_member` while the removal is being processed; the next read shows the current state.

**#88 S2, what changes in `employee-page.tsx`:** remove the "Remover o acesso" button, its `ConfirmDialog`, `useRemoveMember`, and the `member:delete` check (also from the read-only test, so a person who could only remove members now sees the read-only `Alert`); add the owner sentence; change the undo's text.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the employee; the partner's celular and, for the member links, the members | `GET /employees/{id}` (`staff_employee_get`); `GET /partners/{partner_id}` (`partner:read`); `GET /members?per_page=100` (`member:read`, only when the employee has an account) |
| Editar | goes to `/funcionarios/{id}/editar` | none |
| Dar acesso; Trocar a conta; Dar acesso de novo | `EmployeeAccessDialog` | `employee-access-dialog.md` |
| Horário previsto; Registrar ausência | `WorkScheduleDialog`; `AbsenceDialog` | `expected-hours-dialogs.md` |
| Desligar | `EmployeeTerminateDialog` | `employee-terminate-dialog.md` |
| Desfazer o desligamento | `simple` `ConfirmDialog`: title "Desfazer o desligamento de {nome}?"; text "Ele volta a aparecer como Ativo.", and, only when the access was removed (`status` `terminated`, with `user_id`, `user_is_member` `false`), it goes on: "Desfazer o desligamento não devolve o acesso. Para {nome} voltar a usar o sistema, adicione-o de novo como membro." **(AC-18 text; approve;** `{nome}` is the first name). No account, still a member, or before the effect day: only the first sentence; buttons "Voltar" and "Desfazer o desligamento". Toast "Desligamento desfeito." | `PATCH /employees/{id}` `{ terminated_on: null, version }` (`staff_employee_update`). 409 `employee_exists` ("Esta pessoa já é funcionário ativo desta companhia.") and 422 `month_closed`: the API's message in an `Alert` inside the dialog |
| Remover funcionário | the confirmation of `employees.md`; success: toast "Funcionário removido." and back to `/funcionarios` | `DELETE /employees/{id}` |
| Ver ponto; Ver pagamentos; Ver histórico; the links | navigate | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; skeleton of the three sections |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para funcionários" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` without `employee:read`. A member who may read but change nothing (no `employee:update`, `employee:delete`, or `member:*` that applies) sees the page without the action buttons (hidden, section 8) and an `Alert` (`info`) at the top: "Você pode ver estes dados, mas não pode alterá-los." (6.3, read-only mode) |
| 409 `conflict` (the employee was changed at the same time) | a toast with the API's message, and the page reads the employee again |
| The partner was purged | the name "Pessoa removida"; the function and notes show "—"; the dates stay; the section "A pessoa" says "Os dados desta pessoa foram apagados." |

## Responsive

360 px as above. The `dl` rows stack (label over value). "Dar acesso" is full width at 44 px. The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` is the person's name (`<title>` "{nome} · Funcionários · {APP_NAME}"); the sections are `h2`; the pairs are `dl`.
- The access state is a sentence and an icon (`Smartphone`, `TriangleAlert`), never color alone. The buttons keep their words ("Dar acesso", "Trocar a conta") in their names.
- Focus returns to the button that opened a dialog; after "Desfazer o vínculo", to the section's `h2`.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-5 (the page shows "Acesso pelo celular (14) 99999-9999") | "Acesso ao sistema" |
| AC-6 (`not_a_member`, `employee_account_in_use`) | in the access dialog |
| AC-2a (a diarista: `Diarista`, `Ativo` between the days he works; the kind never changes; "Início" and "Fim") | the kind badge, the labels, and the lines under the header and the "Tipo" row |
| AC-9 (terminate; "Desligado em 30/09/2026") | the badge, the situation line, and the termination dialog |
| #88 AC-18 (page: no "Remover o acesso"; the undo's text) | "Acesso ao sistema" and "Actions" |
| #88 AC-19 (who still has access; the owner sentence) | "Acesso ao sistema" |
| AC-11 (a rehire is a new record: the old one stays) | the old record stays in the list under "Desligados"; the new one is registered in `employee-form.md` |
| AC-12 (remove only while there are no punches) | "Remover funcionário" and its `Alert` |
| AC-14 (a purged partner's name is absent) | "Pessoa removida" |

## Open points

- The member's id (to open its permissions) is found by `user_id` in `GET /members`, which needs `member:read`. Without it the link is not drawn; the page never guesses a member.
- The owner sentence reads `user_is_owner` from the employee answer (`employee-terminate-dialog.md`, API fields), so it needs no `member:read`.
