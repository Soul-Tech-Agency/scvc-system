# Cadastrar ou editar setor

**Route:** `/tarefas/setores/novo` (new; `?area={id}` presets the área) and `/tarefas/setores/{id}` (edit) · **Layout:** App · **Desktop-first** · **Users:** the owner or manager, the office clerk · **Permission to open:** new, owner or `sector:create`; edit, owner or `sector:update`; a member with neither can read the setor on the same page in read-only mode

Rules: `backend/crates/tasks/docs/areas-and-sectors.md` (Sector, Usecases, Errors), tasks-and-routines **AC-13**. Patterns: `design-system.md` 6.3 (a form of 5 questions is one page), 6.12, 6.5, 8, 9.

## Purpose

Say where the round goes: a setor belongs to an área, has up to three people who look after it, what to look at, and how often it is visited. The caretakers are the default responsibles of the task that a grave finding in the setor opens. The frequency decides when the setor shows as "Falta visitar" in the round and in the report.

## Layout

```
+------------------------------------------------------------------+
| Áreas e setores / Novo setor                                     |
| Novo setor                                                       |
|                                                                  |
| Nome                                                             |
| [ Galinheiro                                       ]             |
| Área                                                             |
| [ Barracão                                       v ]             |
| Responsáveis pelo setor (opcional)                               |
| [ João Silva, Pedro Lima                         v ]             |
| Até 3 pessoas. Elas recebem por padrão a tarefa que uma          |
| observação grave abrir.                                          |
| O que olhar (opcional)                                           |
| [                                                          ]     |
| De quantos em quantos dias é vistoriado                          |
| [ 1 ] dia(s)    1 = todo dia                                     |
|                                                                  |
|                                  [ Cancelar ] [ Cadastrar setor ] |
+------------------------------------------------------------------+
```

`max-w-2xl`, one column. Phone: every field full width at 44 px; `FormActions` is the sticky bar with "Cancelar" and the primary button; the number field is narrow (`max-w-32`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Input`, `AreaSelect`, `MemberCombobox` (multiple, `max` 3), `Textarea`, `Input` (number), `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, up to 200 characters, autofocus (new) | yes | empty | "Informe o nome do setor." · "Use até 200 caracteres." · from the API, 409 `sector_name_in_use`: "Já existe um setor com este nome." (under the field, focused) | `name` |
| Área | `AreaSelect` | yes | the `area` of the link, else empty (a single área is preselected) | "Escolha uma área ativa." | `area_id` |
| Responsáveis pelo setor (opcional) | `ResponsibleCombobox` (`employee-responsibles.md`, slice 2), `max` 3, chips with the marks | no | empty | "Escolha no máximo 3 responsáveis pelo setor." · "Escolha um membro ou um funcionário atual da companhia." (AC-3) | `caretakers` (`[{ kind, id }]`) |
| O que olhar (opcional) | `Textarea`, 3 rows, no limit shown (10.000 at most); helper "O que conferir quando passar por aqui. Aparece na vistoria." | no | empty | "Use até 10.000 caracteres." | `what_to_look_at` |
| De quantos em quantos dias é vistoriado | `Input` with `inputMode="numeric"`, a whole number from 1 to 365, suffix "dia(s)"; helper "1 = todo dia. Se passar esse tempo sem nenhuma observação, o setor aparece em 'Falta visitar'." | yes | 1 | "Informe de quantos em quantos dias o setor é vistoriado." (empty, 0, above 365, or not whole) | `frequency_days` |

- **Edit, changing the área** shows a helper under the field: "As observações deste setor passam a aparecer na nova área." (the module says so).
- **Edit, an área that was removed** keeps its name followed by "(removida)" as the current value; saving without changing it is fine.
- **A caretaker who left** shows as a chip with his mark ("Pedro (não é mais membro)", "Pedro Lima (desligado)", "Funcionário removido"); he can be removed and not added again.
- **No áreas:** the field is replaced by the `Alert` and the button "Cadastrar áreas" of `task-form.md`, and the form cannot be saved.
- **The caretakers' picker** reads `GET /tasks/people` (members and current employees), which any member can read (ADR 0021 Delta 2, D-1), so the person who sets up sectors needs no `member:read`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar setor (Enter) | on 201: toast "Setor cadastrado.", back to `/tarefas/areas` | `POST /sectors` (`tasks_sector_register`) with `name`, `area_id`, `caretakers`, `what_to_look_at`, `frequency_days` |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas." | `PATCH /sectors/{id}` (`tasks_sector_update`) |
| Remover setor (edit; in the `PageHeader` menu, owner or `sector:delete`) | the `simple` confirmation of `areas-and-sectors.md`; on success back to the list | `DELETE /sectors/{id}` |
| Cancelar | back to the list; with changes asks "Descartar as alterações?" (6.3) | none |

Errors: 422 `invalid` goes to its field; 409 `sector_name_in_use` under "Nome"; 404 `not_found` (the área or a caretaker no longer exists) in an `Alert` at the top with the API's message and "Atualizar listas"; 409 `conflict` an `Alert` with the API's message and "Atualizar"; 403 an `Alert` with the API's message; a network failure the toast of section 9.

## Read-only mode (6.3)

Without `sector:update` the page shows the fields as `LabeledValue`s, the `Alert` (info) "Você pode ver estes dados, mas não pode alterá-los.", and one `outline` button "Voltar".

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton blocks |
| Submitting | "Cadastrando…" / "Salvando…" with `Spinner`; the form disabled |
| Not found | `Not found` (6.7), "Voltar para Áreas e setores" |
| Removed setor | the page opens with an `Alert` (info) "Este setor foi removido." and is read-only |
| No permission | read-only mode for readers; `ForbiddenState` is never needed (everyone reads) |

## Accessibility

Labels above the controls; the helpers are tied by `aria-describedby`; the chips are a list with remove buttons named "Remover {nome} dos responsáveis"; the number field has its unit as text beside it ("dia(s)") and the rule "1 = todo dia" as a visible helper.

## Acceptance criteria covered

**AC-13**: the repeated name (409), 4 caretakers (422, "Escolha no máximo 3 responsáveis pelo setor."), a frequency of 0 (422).

## Open points

- The default frequency is 1 ("todo dia"), the most common case of the sheet; the module defines no default (decided, Q130, 14.1).
