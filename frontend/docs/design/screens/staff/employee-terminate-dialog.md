# Desligar um funcionário

**Route:** none of its own: a `Dialog` opened from `/funcionarios/{id}` and from the row menu of `/funcionarios` ("Desligar") · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission:** owner or `employee:update` (no `member:*` permission is needed) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/staff/docs/employees.md` (Terminating, Errors), `backend/crates/party/docs/companies-and-members.md` (`remove_employee_access`). Features: `docs/product/features/employees.md` (AC-9), `docs/product/features/terminated-employee-access.md` (AC-17, AC-18). Patterns: `design-system.md` 6.5, 7.5, 9.

## Purpose

Record that the employee left: his last day of work. He keeps all his records (punches, sheets), leaves the default list ("Ativos"), and from the day after he cannot punch. His access to the company ends by itself on that day (an owner's never does), so the dialog asks nothing about it: it only **says** what will happen, before the manager confirms.

One step. The screen never removes a member.

## What changes from slice 1 (#88 S2)

`features/staff/components/employee-terminate-dialog.tsx`:

- Gone: step 2 ("Remover o acesso de {nome} à companhia?", "Manter o acesso", "Remover o acesso", the "Ele ainda trabalha até…" warning, the toast "Funcionário desligado. Acesso removido."), and with it `useMembers`, `useRemoveMember`, and the `member:*` checks.
- Kept: `TwoStepDialog` fixed at `step={1}` (it announces nothing), the date field, its helpers, and the errors.
- New: the access line, the owner warning, and the owner toast's new text.

## Layout

```
+--------------------------------------------------+
| Desligar José da Silva                      [x]  |
| Ele continua ativo até o último dia de trabalho. |
| O ponto e os pagamentos dele ficam guardados.    |
|                                                  |
| Último dia de trabalho                           |
| [ 30/11/2026 ] [cal]                             |
| Admitido em 01/03/2024.                          |
| O acesso de José à companhia termina em          |
| 01/12/2026, no dia seguinte ao último dia de     |
| trabalho.                          (access line) |
|                                                  |
|                  [ Cancelar ] [ Desligar ]       |
+--------------------------------------------------+
```

Owner linked: no access line; a warning under the field instead.

```
| [ 30/11/2026 ] [cal]                             |
| Admitido em 01/03/2024.                          |
|                                                  |
| (!) Carla está entre os donos da companhia e     |
|     continua com o acesso depois do              |
|     desligamento. O sistema nunca remove o       |
|     acesso de um dono.                           |
```

`sm:max-w-lg`. Phone: full width at the bottom, with rounded top corners; the footer stacks with the confirm on top.

## Components

`TwoStepDialog` (`EmployeeTerminateDialog`), `FormField` (the access line in its `note`), `DateInput`, `Alert` `warning` with `TriangleAlert`, `ProblemAlert`, `Button`, `PendingButton`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Último dia de trabalho | `DateInput` (7.5) | `dd/mm/aaaa` | yes | today; autofocus | "Informe o último dia de trabalho." · "Data inválida. Use dd/mm/aaaa." · from the API: `invalid` on `terminated_on` ("O desligamento não pode ser antes da admissão nem da última marcação de ponto.") | `terminated_on` (`yyyy-MM-dd`) |

The helper under the field is "Admitido em 01/03/2024." ("Início em 05/05/2026." for a diarista). The date may be in the future.

**A diarista** is terminated the same way and with the same effects on his access. For him the description adds "Diarista fica ativo nos dias em que não vem. Desligue só quando ele não voltar.", and the helper continues "Vai ser registrado (CLT)? Desligue na véspera do registro e cadastre-o de novo como Registrado."

## The access line and the owner warning

`{nome}` is the first name. Today is Brasília's. Evaluate in this order; the first match wins:

| Case | What shows |
|---|---|
| No linked account (`user_id` is `null`), or the account is no longer a member (`user_is_member` is `false`) | nothing |
| The account is an owner (`user_is_owner`) | the warning (does not depend on the date): "{nome} está entre os donos da companhia e continua com o acesso depois do desligamento. O sistema nunca remove o acesso de um dono." **(AC-17 text; approve)** |
| The field is empty, incomplete, or not a date | nothing |
| The date is before `user_member_since` (he was added as a member after that last day, so the membership is kept) | "O acesso de {nome} à companhia continua, porque ele foi adicionado como membro depois dessa data. Para tirar o acesso, remova-o em Membros." **(new; approve)** |
| The date is before today (the effect day has come) | "O acesso de {nome} à companhia termina assim que você desligar." **(new; approve)** |
| The date is today or in the future | "O acesso de {nome} à companhia termina em {dd/mm/aaaa}, no dia seguinte ao último dia de trabalho." **(AC-18 text; approve)**; `{dd/mm/aaaa}` is the date plus one day |

The line is recomputed on every change of the date, with no request.

**Rehire.** The dialog shows nothing about it. "Desligar" is offered only for a record without `terminated_on`, and such a record cannot have a later record of the same person. A rehire registered after a future-dated termination was saved keeps the access (user, 2026-12-24) with nothing to confirm here.

## Actions

| Action | What it does | Call |
|---|---|---|
| Desligar (submit; Enter) | sends the date. On 200 the dialog closes, the page or list reads the employee again, and the toast is by the **answer**: `user_is_owner` → "Funcionário desligado. {nome} continua com o acesso, porque está entre os donos da companhia." **(AC-17 text; approve)**; otherwise "Funcionário desligado." | `POST /employees/{id}/terminate` `{ terminated_on }` (`staff_employee_terminate`) → 200 with the employee |
| Cancelar, `X`, Esc | closes, with no question | none |

The toast never says the access was removed: the removal happens after the answer.

**Changing a termination.** "Desligar" is not offered on an employee that already has a `terminated_on`; to change the date, the manager undoes it (`employee.md`) and terminates again.

## API fields

On the employee answer of `get`, `list` (the row menu opens this dialog), and `terminate`:

| Field | Type | Content |
|---|---|---|
| `user_id`, `user_is_member` | exist | |
| `user_is_owner` | `boolean \| null` | the linked account is an owner of this company; `null` without `user_id` |
| `user_member_since` | `date \| null` | Brasília date of the current membership's creation, the same value `remove_employee_access` compares with `terminated_on`; `null` when not a member |

Neither needs `member:read`. They add one flag and one date about an account already linked to an employee of this company: no name, contact, member id, or permission, and nothing about other members or companies.

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout; no loading of its own (the employee is already loaded) |
| Submitting | the button "Desligando…" with `Spinner`; the field disabled; Esc and `X` do nothing |
| 422 `invalid` on `terminated_on` | `FieldError` under the date with the API's message; focus on it (the access line stays) |
| 409 `conflict` (the employee changed) | `Alert` destructive with the API's message and "Atualizar" |
| 404 `not_found` | the dialog closes and the page shows its not-found state |
| 403 | the shell's permission handling (without `employee:update` the menu item is not drawn) |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; the date is kept |
| Success | the toasts above |

## Responsive

As in the layout. The date field is `h-11` and its calendar opens as a `Popover` that fits 360 px. The access line wraps; it is never truncated.

## Accessibility

- `role="dialog"`; focus goes to the date; on close it returns to the opening button.
- The access line is in the field's `note`, so it is part of the input's description. It is wrapped in a `span` with `aria-live="polite"` that is **always mounted** (empty when there is nothing to say), so a new date is announced.
- The owner warning is an `Alert` (icon and words, not color alone).

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-9 (terminate with the date; `invalid` on `terminated_on`) | the field and "Desligar" |
| AC-2a (a diarista is terminated only when he will not come back) | the diarista's description and helper |
| #88 AC-17 (owner warning and toast, whatever the manager's permissions) | "The access line and the owner warning", "Actions" |
| #88 AC-18, dialog part (the access line, recomputed; step 2 gone) | the same section and "What changes" |

## Open points

- The employee's open Entrada on the day of termination: nothing is checked by the screen (the API's `terminated_on` rule is the only one).
