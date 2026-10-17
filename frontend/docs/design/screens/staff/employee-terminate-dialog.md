# Desligar um funcionário

**Route:** none of its own: a `Dialog` opened from `/funcionarios/{id}` and from the row menu of `/funcionarios` ("Desligar") · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission:** owner or `employee:update`; the second step needs owner or both `member:read` and `member:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/staff/docs/employees.md` (Terminating, Errors), `backend/crates/party/docs/companies-and-members.md` (Member remove, `last_owner`). Feature: `docs/product/features/employees.md` (AC-9; AC-10 is slice 2). Patterns: `design-system.md` 6.4 (two steps in one dialog), 6.5, 7.5, 9.

## Purpose

Record that the employee left: his last day of work. He keeps all his records (punches, sheets), leaves the default list ("Ativos"), and from the day after he cannot punch. In slice 1 the termination does not touch his access, so the dialog then asks the question the manager would otherwise forget: **remove his access to the company?**

Two steps in one dialog, allowed by 6.4 because the second follows the first and both are short. The first step **saves**; the second is a separate, optional decision that comes after.

## Flow

```mermaid
flowchart TD
    A["Desligar"] --> B["Passo 1: último dia de trabalho"]
    B -->|"Desligar"| C["POST /employees/{id}/terminate"]
    C -->|"422 invalid terminated_on"| B
    C -->|"200"| D{"Tem conta ligada, ainda é membro, não é dono, e quem desliga pode remover membros?"}
    D -->|"não"| E["fecha; toast: Funcionário desligado."]
    D -->|"sim"| F["Passo 2: Remover o acesso de José à companhia?"]
    F -->|"Manter o acesso"| E
    F -->|"Remover o acesso"| G["DELETE /members/{member_id}"]
    G -->|"200"| H["fecha; toast: Funcionário desligado. Acesso removido."]
    G -->|"erro"| F
```

## Layout

Step 1:

```
+--------------------------------------------------+
| Desligar José da Silva                      [x]  |
| Ele continua ativo até o último dia de trabalho. |
| O ponto e os pagamentos dele ficam guardados.    |
|                                                  |
| Último dia de trabalho                           |
| [ 16/10/2026 ] [cal]                             |
| Admitido em 01/03/2024.                          |
|                                                  |
|                  [ Cancelar ] [ Desligar ]       |
+--------------------------------------------------+
```

Step 2 (after the termination was saved):

```
+--------------------------------------------------+
| Remover o acesso de José à companhia?       [x]  |
| José foi desligado em 16/10/2026.                |
| Sem o acesso, ele deixa de abrir o sistema. A    |
| conta dele continua existindo.                   |
|                                                  |
| (!) Ele ainda trabalha até 31/10/2026. Sem o     |
|     acesso, ele não registra o ponto nem vê o    |
|     que é dele.            (only when the date   |
|                             is today or later)   |
|                                                  |
|        [ Manter o acesso ] [ Remover o acesso ]  |
+--------------------------------------------------+
```

`sm:max-w-lg`. Phone: full width with 16 px margins; the footer stacks with the confirm on top. The step-2 confirm is `destructive` (it ends an access).

The title of step 2 is the exact question of the spec: "Remover o acesso de {nome} à companhia?". The hidden status on the change of step says "Passo 2 de 2" (6.4; it becomes "Etapa" with the conversion task, Q113).

## Components

`Dialog` (`EmployeeTerminateDialog`, in `features/staff/components`), `Field`, `DateInput`, `Alert`, `Button`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Último dia de trabalho | `DateInput` (7.5) | `dd/mm/aaaa` | yes | today (or the current `terminated_on` when it is being changed); autofocus | "Informe o último dia de trabalho." · "Data inválida. Use dd/mm/aaaa." · from the API: `invalid` on `terminated_on` ("O desligamento não pode ser antes da admissão nem da última marcação de ponto.") | `terminated_on` (`yyyy-MM-dd`) |

The helper under the field is "Admitido em 01/03/2024." ("Início em 05/05/2026." for a diarista), the lower bound the person can see. The date may be in the future: the person can be terminated ahead of time.

**A diarista** is terminated the same way and with the same effects on his access, but only when he will not come back: he stays Ativo on the days he does not work. For him the description of step 1 adds the sentence "Diarista fica ativo nos dias em que não vem. Desligue só quando ele não voltar." and the label of the date stays "Último dia de trabalho" (his "Fim"). A diarista who is now registered (CLT) is terminated here on the day before the registration and then registered again as Registrado (`employee-form.md`); the line "Vai ser registrado (CLT)? Desligue na véspera do registro e cadastre-o de novo como Registrado." is the helper under the date for a diarista.

## Actions

| Action | What it does | Call |
|---|---|---|
| Desligar (step 1 submit; Enter) | sends the date. On 200 the termination is saved: the dialog goes to step 2 when it applies, or closes with the toast "Funcionário desligado." The page reads the employee again | `POST /employees/{id}/terminate` `{ terminated_on }` (`staff_employee_terminate`) → 200 with the employee (`user_id`, `user_is_member`) |
| Manter o acesso (step 2) | closes; toast "Funcionário desligado." The access stays; the page's section "Acesso ao sistema" offers "Remover o acesso" later | none |
| Remover o acesso (step 2) | removes the membership; toast "Funcionário desligado. Acesso removido." | `DELETE /members/{member_id}` (`party_member_remove`); the member id comes from `GET /members?per_page=100`, found by the employee's `user_id` |
| Cancelar, `X`, Esc (step 1) | closes, with no question | none |
| `X` or Esc (step 2) | closes as "Manter o acesso": the termination was already saved, and the toast says so | none |

**When step 2 applies** (all must hold): the answer has a `user_id`; `user_is_member` is true; the viewer is an owner or holds `member:read` and `member:delete`; and the linked member is not an owner (the list of members says). If the linked member is an owner, the toast adds "{nome} é dono da companhia e continua com o acesso."; if the viewer cannot remove members, the step is not shown and the page keeps the "Remover o acesso" button for whoever can.

**Changing a termination.** Opening "Desligar" on an employee that already has a `terminated_on` is not offered (the menu shows "Desfazer o desligamento", `employee.md`); to change the date, the manager undoes it and terminates again.

## States and texts

| State | What the user sees |
|---|---|
| Step 1, ready | as in the layout |
| Submitting | the button "Desligando…" with `Spinner`; the field disabled |
| 422 `invalid` on `terminated_on` | `FieldError` under the date with the API's message; focus on it |
| 409 `conflict` (the employee changed) | `Alert` destructive with the API's message and "Atualizar" |
| 404 `not_found` | the dialog closes and the page shows its not-found state |
| Step 2, ready | as in the layout, with the warning when the date is today or later |
| Removing the access | the button "Removendo…" with `Spinner`; both buttons disabled |
| Step 2 refusals | 403 or 422 `last_owner`: `Alert` destructive inside the dialog with the API's message; the dialog stays on step 2 and its only buttons are "Manter o acesso" and "Tentar de novo" |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; step 1 keeps the date; after step 1 succeeded, the dialog stays on step 2 with the alert |
| Success | the toasts above |

## Responsive

As in the layout. The date field is `h-11` and its calendar opens as a `Popover` that fits 360 px.

## Accessibility

- `role="dialog"`; the title changes with the step; focus goes to the date on step 1 and to "Manter o acesso" on step 2 (the safe choice, as `AlertDialog` does for "Cancelar"); back to the opening button on close.
- The warning of step 2 is an `Alert` read with the title; the destructive button has the words "Remover o acesso".
- A hidden polite status announces "Funcionário desligado em 16/10/2026." when step 1 saves.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-9 (terminate with the date; `invalid` on `terminated_on` before the admission or the last punch; slice 1: the screen then asks "Remover o acesso de José à companhia?" and removes the member when confirmed) | the two steps |
| AC-2a (a diarista is terminated only when he will not come back; once registered, terminated on the day before) | the diarista's description and helper |
| AC-10 (slice 2: the access is removed by itself) | not here: when slice 2 exists, step 2 and the page's "Remover o acesso" button go away |

## Open points

- In slice 1, a termination dated in the future followed by "Remover o acesso" cuts the access before the last day; the warning says so, and "Manter o acesso" is the default focus.
- The employee's open Entrada on the day of termination: nothing is checked by the screen (the API's `terminated_on` rule is the only one).
