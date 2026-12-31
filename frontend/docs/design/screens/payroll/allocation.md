# Rateio por centro de custo

**Route:** `/folha/rateio` (`?competencia=yyyy-mm`, `?visao=padrao|mes`, `?funcionario={id}` opens the editor) · **Layout:** App · **Users:** the owner, the manager with Folha · **Permission to open:** owner or `payroll:read`; editing and confirming need `payroll:update` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

**Built (FOL F14), smaller than the design below:** one list for the month chosen (`competencia`, default the current one; `revisar=true` shows only who has no sector and no division, or a default with a removed sector), a `Dialog` instead of the `Sheet`, "Só {mês}" always and "Todos os meses a partir de {mês}" only from the current month on (the API refuses an earlier default). Changing needs `payroll:create` and `payroll:read`, as the API does, not `payroll:update`. A month whose run is recorded keeps its own division: a new default doesn't change it. Two people on the same division: the second to save sees "Este rateio mudou depois que você abriu. Abra de novo, confira e salve." (409 `allocation_changed`) and nothing is overwritten. Not built: the search, the view Padrão, the bulk confirmation, "Completar com Administrativo" and "Voltar ao padrão". The screens say "Setor" for a cost center.

Feature: `payroll.md` AC-17, AC-18, AC-19, AC-37; phase 2 (work logs, machine hours) not built. Frame: `overview.md`. Patterns: 6.3, 6.4, 6.9, 6.12, 6.16, 7.3, 8, 9.

## Purpose

Say where each employee's cost goes: **talhão, máquina, silo or administrativo**, as a percentage split that must add up to 100% (AC-18). There is a **default split per employee** and a **monthly override**. The allocation feeds the existing cost reports (cost per talhão, per machine; AC-19) and `relatorios.md` (cost per cost center).

A new employee's cost goes by his registered area and, with none, to "Administrativo" (AC-37); either way the split is marked **"Rateio pendente de revisão"** until a member with Folha confirms it. The marker is derived (a split not yet confirmed), shows as a warning in the reports, and **does not block** anything.

## Layout

```
Rateio                                    Competência < 10/2026 >      Ver: [Do mês] Padrão
(!) 2 funcionários com rateio pendente de revisão.  [ Ver só os pendentes ]

[ (lupa) Buscar funcionário ] [ Situação: Todos v ]                 [ Confirmar selecionados (2) ]
[ ] Funcionário    Rateio de 10/2026                                        Origem         Situação
[ ] Ana Souza      Máquina Trator 1 60% · Talhão 12 40%                     Padrão          
[ ] Pedro Alves    Administrativo 100%                                      Padrão          [Rateio pendente de revisão]  [ Revisar ]
[ ] José Lima      Talhão 12 50% · Silo 3 30% · Administrativo 20%          Alterado no mês  
Total de funcionários: 5 · pendentes: 2
```

A view switch (`Tabs` with a URL parameter `visao`, two views of one page): **Do mês** (default; what applies to the competência chosen, default or overridden) and **Padrão** (the default split per employee, independent of the month). Phone: blocks (name, the split as a list, badges, "Revisar" / "Editar" as 44 px outline button).

## Components

`PageHeader`, `CompetenceSelect`, `Tabs`, `FilterBar` (search + 1 filter), `Table` with checkboxes, `Alert` (strip), `Sheet` (editor; `Dialog` is too small for the lines), `AllocationBadge`, `CostCenterPicker`, `PercentInput`, `Progress` (decoration), `Button`, `ConfirmDialog`, `Empty`.

## The list

| Column | Content | API |
|---|---|---|
| Funcionário | name; terminated employee muted | `employee_name` |
| Rateio de {mm/aaaa} (view Do mês) / Rateio padrão (view Padrão) | the lines as text "Centro de custo percentual" separated by " · ", up to 3, then "e mais {n}"; the full list in the editor | `lines[]` |
| Origem | "Padrão" · "Alterado no mês" (override) · "Padrão do cadastro" (default derived from the registered area, AC-37) | `origin` |
| Situação | `AllocationBadge` "Rateio pendente de revisão" or nothing | `pending_review` |
| (Ações) | "Revisar" (pending), "Editar" | — |

| Filter | Options | URL | API |
|---|---|---|---|
| Situação | Todos (default), Pendentes de revisão, Com alteração no mês | `situacao` | `status` |
| Buscar | employee name | `busca` | `search` |

The strip (`Alert` `warning`, `role="status"`, 6.16) lists the pending count, once, with "Ver só os pendentes"; it also appears at the top of `relatorios.md` 3 as the warning "inclui rateio pendente de revisão" for every viewer of the report (AC-37), as a plain sentence without names.

## The editor (`Sheet`, side right; full screen on phones)

```
Rateio de Ana Souza
Tratorista · cadastro: Máquinas

Vale para:  (•) Todos os meses a partir de [10/2026]      ( ) Só 10/2026
Linhas
  Centro de custo                           Percentual
  [Máquina v] [Trator 1 v]                  [ 60,00 %]   [x]
  [Talhão v]  [Talhão 12 v]                 [ 40,00 %]   [x]
  [ + Adicionar linha ]
Soma  100,00%  [barra cheia]   OK
[ Completar com Administrativo ]
                                   [ Cancelar ] [ Salvar rateio ]  (and "Salvar e confirmar")
```

| Label | Control | Required | Default | Messages | API |
|---|---|---|---|---|---|
| Vale para | `RadioGroup`: "Todos os meses a partir de {mm/aaaa}" (the new **default**, effective-dated: Q-PF14) · "Só {mm/aaaa}" (the **monthly override**). In the view Padrão only the first exists | yes | "Só {mês}" in the view Do mês; the first in Padrão | — | `scope` (`default_from`, `month`), `valid_from` / `competence` |
| Centro de custo | `CostCenterPicker`: Talhão · Máquina · Silo · Administrativo, then the record (Administrativo has none) | yes | the employee's current lines | "Escolha o centro de custo." · "Este centro de custo já está nas linhas." | `cost_center_kind`, `cost_center_id` |
| Percentual | `PercentInput` (7.3), 2 decimals, > 0 | yes | empty | "Informe o percentual." · "Informe um valor de 0,01 a 100." | `percent` |

- **Sum:** the live line "Soma {x}%" (`aria-live` polite, announced on blur), with a `Progress` bar (decoration) and a word: "OK" at exactly 100,00, "Faltam {y}%" below, "Passou {y}%" above. The save buttons are **disabled until the sum is 100,00%** and a visible line under them says why ("A soma precisa ser 100%. Faltam 40,00%."); the API's 422 `allocation_sum` is the same message (AC-18, tested).
- "Completar com Administrativo" adds (or raises) the Administrativo line with the remaining percentage; it appears only while the sum is below 100.
- "Salvar rateio" saves; the split stays **pending** if it was pending. "Salvar e confirmar" (shown on a pending split) saves and confirms in one go: toast "Rateio salvo e confirmado." A plain confirm, without editing, is "Confirmar rateio" in the list or the sheet header (toast "Rateio confirmado."). Confirming needs `payroll:update`; **a member with only `payroll:read` sees the marker but no buttons**.
- Changing the **default** for "a partir de {mês}" does not alter months before it (AC-3's logic for rates; Q-PF14 asks the owner whether the default may also change past months — recommended: no). The editor says it: "Os meses anteriores a {mm/aaaa} continuam como estão."
- A **monthly override** line in the sheet header: "Alterado só em 10/2026" with "Voltar ao padrão" (removes the override with `ConfirmDialog` `simple`: "Voltar ao padrão em 10/2026?" / "O rateio do mês volta a seguir o padrão do funcionário." / "Voltar" and "Voltar ao padrão").
- Recording a **new employee** (a new partner of type employee, or the first run line of an employee) creates the default split from his registered area, or "Administrativo 100%", marked pending (AC-37). The screen only shows and confirms; the creation is the API's.
- Cost center pickers: Talhão (`FieldCombobox` or planting, as the farming cost reports use), Máquina (a machine picker; **there is no machine registry in the system yet**, see API needs), Silo (`SiloSelect`), Administrativo (none). A removed/inactive record already in a split stays visible as "{nome} (removido)" and cannot be added again.

## Actions and calls

| Action | Call |
|---|---|
| List | `GET /payroll/allocations?competence=yyyy-mm&view=month\|default&status=&search=` → `{ rows: [{ employee_id, employee_name, origin, pending_review, lines: [{ kind, cost_center_id, cost_center_name, percent }] }], meta: { pending_count } }` |
| Save | `PUT /payroll/allocations/{employee_id}` with `{ scope, valid_from\|competence, lines[] }` and `version` (`payroll_allocation_set`); 422 `allocation_sum` (sum ≠ 100,00), 422 `invalid` per line |
| Confirm | `POST /payroll/allocations/{employee_id}/confirm` with `{ scope, valid_from\|competence }` (`payroll_allocation_confirm`), also in bulk (`employee_ids[]`) |
| Back to default | `DELETE /payroll/allocations/{employee_id}/months/{competence}` — soft, audited |

## States and texts

| State | What the user sees |
|---|---|
| Loading | header, strip skeleton, 6 rows |
| Empty (no employee in the run) | `Empty` icon `Split`, "Nenhum funcionário para ratear", "O rateio é feito para os funcionários da folha. Registre a folha do mês." + "Registrar folha" |
| Empty, filtered "pendentes" | `Empty` icon `CheckCircle2`, "Nada pendente", "Todos os rateios foram revisados." + "Ver todos" |
| Error | `Alert` destructive + "Tentar de novo" |
| No permission | `ForbiddenState` |
| Read-only | marker visible; no checkboxes, "Revisar", "Editar" |
| 409 `conflict` | the `Alert` of 9 inside the sheet with "Atualizar" |
| Saving | "Salvando…" |

## Accessibility

Table `caption` "Rateio dos funcionários em {mm/aaaa}"; the split text in the cell is a list for screen readers ("Máquina Trator 1, 60 por cento; Talhão 12, 40 por cento"); the pending marker is text with an icon; the sheet is modal with the employee in its title, focus goes to the first line and returns to the row; the sum is both a bar (decoration, `aria-hidden`) and words; the disabled save button has `aria-describedby` pointing to the reason.

## Acceptance criteria covered

AC-18 (default split per employee, monthly override, 100%), AC-19 (it feeds the cost reports, `relatorios.md` 3), AC-37 (default from the registered area or administrative, "rateio pendente de revisão" until confirmed, a warning in the reports, never a block), AC-3 logic for the effective date of the default, AC-24 (every save and confirmation is audited).

## API needs

The endpoints above; the cost-center kinds and the **machine** entity (not in the system today: Q-PF5), the employee's registered area (staff `area`/sector), the derived `pending_review`, effective-dated default splits, `allocation_sum` error, a bulk confirm. Phase 2 (work logs and machine hours) is "designed for" by keeping `origin` open ("Padrão", "Alterado no mês", later "Apontamentos").

## Open points

- **Q-PF14** (owner): the default split changed from a month on, or also in the past (recommended: only from that month on).
- **Q-PF5** (Architect/PO): the machine as a cost center, and which cost reports receive the "Mão de obra (folha)" line.
