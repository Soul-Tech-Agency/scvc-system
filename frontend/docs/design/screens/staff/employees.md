# Funcionários

**Route:** `/funcionarios` · **Layout:** App · **Users:** the owner and the manager (gestor); the office clerk · **Permission to open:** owner or `employee:read` · **Company kinds:** farm and grain merchant · Desktop first (a phone works: list rows)

Rules: `backend/crates/staff/CLAUDE.md` (permissions), `backend/crates/staff/docs/employees.md` (Employee, Current employee, Terminating, Usecases, Routes, Errors). Feature: `docs/product/features/employees.md` (AC-2, AC-8, AC-9, AC-12). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9, 8, 9.

## Purpose

Know who works in the company: each person's kind (Registrado or Diarista), function, since when, whether he is still there, and whether he has access to the system on his phone. It is the home of the area. The registered team is small (3 people at the cerealista, 3 at the farm), but diaristas can outnumber them in the harvest, so the list has two filters, the kind and the situation, and opens on "Ativos". There is still no search: the API has none.

A **diarista** is a person like the others in every field (`employees.md`, Diaristas): the same record, the start date shown as "Início" and the end as "Fim". He stays Ativo on the days he does not come; he is terminated only when he will not come back.

Pay is not here: salaries are seen only by who can see the finance (`employee-payments.md`).

## Layout

```
+------------------------------------------------------------------------------+
| Funcionários                                  [ + Cadastrar funcionário ]    |
| 3 funcionários                                                               |
|                                                                              |
| [ Situação: Ativos v ]  [ Tipo: Todos v ]                                    |
| +--------------------------------------------------------------------------+ |
| | Nome              Tipo        Função               Desde       Situação   Acesso  [..]| |
| |--------------------------------------------------------------------------| |
| | José da Silva     Registrado  Operador de secador  01/03/2024  [Ativo]    Celular [..]| |
| | Maria Souza       Registrado  Balanceira           10/08/2022  [Ativo]    Sem acesso [..]| |
| | Antônio Lima      Diarista    Colheita             05/05/2026  [Ativo]    Sem acesso [..]| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): the primary button under the title, full width; the filter inline; each employee is a list item: the name as the link on the first line, the function and "Admitido em 01/03/2024" ("Início em 05/05/2026" for a diarista) below in `text-muted-foreground`, the kind badge, the situation badge, and the access line at the end, the actions button at the top right.

A chip row appears when the list is opened for one person (`parceiro` in the URL, from "Ver funcionário" in the payments): "Só este funcionário (remover filtro)" (6.2), with the situation "Todos" so a former employee shows.

## Components

`PageHeader`, `FilterBar` (`Select`, chip, "Limpar filtros"), `DataTable` with `mobileRow`, `Badge` (6.9, staff), `Phone`, `DropdownMenu`, `ConfirmDialog` (`simple`), `EmployeeTerminateDialog` (`employee-terminate-dialog.md`), `EmployeeAccessDialog` (`employee-access-dialog.md`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Situação | "Situação: Ativos" | Ativos (default), Desligados, Todos | `situacao` (`active`, `terminated`, `all`; the API's values) | `status` |
| Tipo | "Tipo: Todos" | Todos os tipos; Registrado (`registered`); Diarista (`day_laborer`) | `tipo` (the API's value) | `kind` |
| (chip) Um funcionário | "Só este funcionário" | none | `parceiro` (the partner's id) | `partner_id` |

20 per page by default, the pager only past 100 (`per_page=100`, "small list", 6.1). The order is the API's: admission newest first (`admitted_on DESC, id DESC`). A change of filter goes back to page 1.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name as a link to `/funcionarios/{id}`; "Pessoa removida" in `text-muted-foreground` when `partner_name` is `null` (the partner was purged) | left | `partner_name` |
| Tipo | `Badge` `outline` neutral: **Registrado** (`BadgeCheck`) or **Diarista** (`Sun`) | left | `kind` |
| Função | the function; "—" when it was cleared by a purge | left | `job_title` |
| Desde | `DateTime` (date only): the admission of a registered employee, the start of a diarista (the column says "Desde" because one header serves both; the detail and the forms say "Admissão" and "Início") | right, `tabular-nums` | `admitted_on` |
| Situação | **Ativo** (`success`, `CheckCircle2`) or **Desligado em 30/09/2026** (`secondary`, `CircleSlash`), the same words for a diarista. While `terminated_on` is today or later the status is Ativo, and the cell adds under it "Último dia: 30/09/2026" ("Fim: 30/09/2026" for a diarista) in `text-muted-foreground` | left | `status`, `terminated_on` |
| Acesso | by `user_id` and `user_is_member`: no account → "Sem acesso" in `text-muted-foreground`; account and member → `Smartphone` icon and `Phone` ("(14) 99999-9999"); account but no longer a member → "Conta fora da companhia" with `TriangleAlert` in `text-warning` | left | `user_id`, `user_phone`, `user_is_member` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações de {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Ver | always | goes to `/funcionarios/{id}` |
| Editar | owner or `employee:update` | goes to `/funcionarios/{id}/editar` |
| Ver ponto | owner or `time_punch:read` | goes to `/funcionarios/{id}/ponto` |
| Dar acesso | owner or `employee:update`, `time_punch:update`, and `member:create`; the employee has no account, or his account is no longer a member | opens `EmployeeAccessDialog` |
| Ver pagamentos | owner or `employee_payment:read` | goes to `/financeiro/pagamentos-a-funcionarios?funcionario={partner_id}&periodo=todos` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=employee&registro={id}` |
| Desligar | owner or `employee:update`; the employee has no `terminated_on` | opens `EmployeeTerminateDialog` |
| Remover | owner or `employee:delete`; separated by a `Separator`, `text-destructive` | the confirmation below |

**Remover confirmation (`simple`):** title "Remover o funcionário {nome}?"; text "Ele sai da lista. Use Remover só para um cadastro feito por engano; quem saiu da companhia se desliga. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Funcionário removido." and the list reloads. If the API refuses with 422 `employee_has_records`, its message, "O funcionário já tem marcações de ponto. Use Desligar.", shows in an `Alert` inside the dialog, which stays open; the confirm button becomes "Desligar" (it opens the termination dialog) and the dismiss one "Fechar".

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar funcionário (`employee:create`) | goes to `/funcionarios/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /employees?page=&per_page=&status=&kind=&partner_id=` (`staff_employee_list`) → `{ data: [EmployeeData], meta }` |
| Remover | the confirmation above | `DELETE /employees/{id}` (`staff_employee_remove`); 404 `not_found` (already gone: the list is read again); 409 `conflict` (a toast) |
| Limpar filtros | puts the situation back on Ativos and drops the chip | same list call |

`EmployeeData` is `id`, `partner_id`, `partner_name`, `partner_document`, `kind`, `user_id`, `user_phone`, `user_is_member`, `user_is_owner`, `user_member_since` (both for the termination dialog, `employee-terminate-dialog.md`), `job_title`, `admitted_on`, `terminated_on`, `notes`, `status`, `version`, `created_at`, `deleted_at`. The list does not show the CPF: it is not needed to choose a row, and the detail has it.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter; 3 skeleton rows (3 list items on a phone): the team is small, so the skeleton is short |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no employee yet | `Empty` with icon `HardHat`, title "Nenhum funcionário cadastrado", text "Cadastre quem trabalha na companhia, registrado ou diarista. Com o celular dele ligado ao cadastro, ele registra o ponto e vê o que é dele pelo celular.", button "Cadastrar funcionário" (only with `employee:create`) |
| Empty, Ativos but there are Desligados | `Empty` with icon `UserX`, title "Nenhum funcionário ativo", text "Todos os funcionários desta companhia foram desligados.", button "Ver desligados" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum funcionário corresponde ao filtro escolhido.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Removing | the dialog's confirm button "Removendo…" |

## Responsive

360 px as above. From 768 px the table shows its columns; between 768 and 1023 px "Acesso" goes under the situation badge.

## Accessibility

- Table `caption` "Lista de funcionários"; the first column is the link; the situation and the access are words with icons, never color alone.
- The count is announced politely after the filter changes ("3 funcionários encontrados", "1 funcionário encontrado").
- After a removal, focus goes to the page heading.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-2 (José appears in "Funcionários" as `Ativo`) | the list and its default filter |
| AC-2a (a diarista appears as `Diarista`, `Ativo`, stays `Ativo` on the days he does not come, and the list filters by kind) | the column "Tipo", the filter "Tipo", the status words |
| AC-8 (without `employee:read` the list is closed; without `:update`, `:delete` the actions are hidden) | `ForbiddenState`; the menu follows the permissions |
| AC-9 (a terminated employee leaves the default filter, shows "Desligado em 30/09/2026") | the filter and the Situação column |
| AC-12 (removing a registered-by-mistake employee; `employee_has_records`) | the confirmation and its `Alert` |
| AC-14 (a purged partner's name is absent) | "Pessoa removida" |

## Open points

- The list has no search because the API has none (names live in `party`) and the team is small. If a company ever has dozens, the API needs a `search` through the partner.
