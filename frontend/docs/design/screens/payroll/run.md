# Folha de uma competência (detalhe, totais e versões)

**Route:** `/folha/{id}` (`?aba=funcionarios|rubricas|versoes`, `?funcionario={id}` opens that employee's sheet) · **Layout:** App · **Users:** the owner, the manager with Folha · **Permission to open:** owner or `payroll:read`; "Corrigir" and "Estornar" need `payroll:create` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-6, AC-7, AC-8, AC-9, AC-22, AC-24, AC-39. Frame: `overview.md`. Entry: `run-entry.md`, `run-import.md`. Patterns: 3.5 (Detail), 6.4, 6.5 (estorno), 6.6, 6.9, 6.18, 7.1, 8, 9.

## Purpose

Show one run exactly as the accountant reported it and what the system derives from it: the header with the accountant's PDF, the employees with their rubric lines and bases, **the totals derived from the lines next to the totals the accountant informed** (a difference is a warning, never a block, AC-8), and the history of versions (append-only: a correction is a new version, the old ones stay readable, AC-9). The page is read-only; recording and correcting go through `run-entry.md`.

## Layout

```
< Folhas
Folha de 10/2026  [Mensal] [Importada] [Versão 2 · Atual]        [ Corrigir (nova versão) ] [ ⋯ ]
Registrada em 04/11/2026 por Ana

PDF do contador
[ PDF ] folha-outubro.pdf  (212 KB)   [ Abrir ] [ Baixar PDF ]         <- RunDocuments, or the empty line

(!) Os totais calculados não batem com os do contador.                  <- Alert warning, only when it applies
    Líquido: calculado R$ 13.197,21 · contador R$ 13.185,21 · diferença R$ 12,00.

Totais                          Calculado      Contador       Diferença
Proventos                       R$ 15.149,70   R$ 15.149,70   R$ 0,00       [Confere]
Descontos                       R$  1.952,49   R$  1.952,49   R$ 0,00       [Confere]
Líquido                         R$ 13.197,21   R$ 13.197,21   R$ 0,00       [Confere]
Bases do contador   Base INSS R$ 15.149,70 · Base FGTS R$ 15.149,70 · FGTS R$ 1.211,94 · Base IRRF R$ 12.040,00

[Funcionários]  Rubricas  Versões
+----------------------------------------------------------------------------------------------+
| Funcionário      Cargo          Centro de custo   Proventos     Descontos    Líquido    FGTS |
| Ana Souza        Tratorista     Máquina: Trator 1 R$ 3.100,00   R$ 340,00    R$ 2.760,00 R$ 296,66 |
| ...                                                                                          |
| Total (5)                                         R$ 15.149,70  R$ 1.952,49  R$ 13.197,21 R$ 1.211,94 |
+----------------------------------------------------------------------------------------------+
```

Phone (360 px): the header lines stack; the button "Corrigir (nova versão)" is full width under the title, the `⋯` menu next to the title. The totals block becomes three `dl` groups (name, then "Calculado", "Contador", "Diferença" as rows). The employees tab is a list of blocks (name; cargo and centro de custo muted; líquido; FGTS) and each opens the employee sheet as a full-screen `Sheet`.

## Header

Title `h1` "Folha de {mm/aaaa}" with the badges `RunTypeBadge`, `SourceBadge` and `VersionBadge` ("Versão 2 · Atual", or "Versão 1 · Substituída" when an older version is open, plus Estornada when reversed). Under it, `text-muted-foreground`: "Registrada em {data} por {nome}" (the member who recorded this version; audit-sourced). A reversed run shows an `Alert` (info) at the top: "Esta folha foi estornada em {data}. Ela não entra mais nos relatórios; o registro continua aqui."

An **older version** shows an `Alert` (info) "Você está vendo a versão {n}, que foi substituída pela versão {m}. Os relatórios usam a versão {m}." with the button "Ver versão atual".

## The accountant's PDF (`RunDocuments`)

One slot "PDF do contador" using the document-attachments component (`overview.md` 4). With a file: icon `FileText`, name, size (`FileSize`, 7.11), "Abrir" (opens the viewer, 6.18) and "Baixar PDF". Without: `text-muted-foreground` "Nenhum PDF do contador anexado." and, with `payroll:create`, the button "Anexar PDF" (single `FileInput`, PDF, up to the limit of document-attachments). Adding or replacing the PDF **does not create a new version** of the run (it is a document of the run, not a payroll fact; the attachments feature keeps its own history, AC-6, AC-39). Without `payroll:read` the block is not drawn.

## Totals: derived vs the accountant's (AC-8)

A table (`dl` on phones), rows Proventos, Descontos, Líquido; columns **Calculado** (the API's derived sum of the lines by nature: proventos minus nothing, descontos, líquido = proventos − descontos; informativa rubrics are excluded), **Contador** (what was informed when the run was recorded), **Diferença** (calculado − contador, signed with "−" in `text-destructive` when negative as 7.1), and a `TotalsBadge` per row. Rules:

- Differences compare to the cent; any difference above zero is "Não confere" (the API decides; Q-PF3 asks the Architect whether a rounding tolerance of R$ 0,01 applies).
- When the accountant's totals were not informed: the column "Contador" shows "—" and each row "Sem totais do contador"; a line explains "Informe os totais do contador ao corrigir a folha para conferir." (with `payroll:create`).
- The warning `Alert` (`warning`, `role="status"`) is above the table, once, names the rows that differ and the difference in reais. It never blocks anything and never offers to "fix" a figure.
- **Bases do contador** under the table: Base INSS, Base FGTS, Valor FGTS (sum of the per-employee values: "296,66 + 312,58 + …"), Base IRRF; each is the sum of what the accountant reported per employee (AC-7). They are **reported**, not recalculated. The estimated charges built on them are in `charges.md` ("Ver encargos" link).

## Tab "Funcionários"

A `Table` of all the run's employees (no pagination: a company has dozens; the table scrolls inside its container from the vertical limit of the page), sorted by name. Columns:

| Column | Content | API |
|---|---|---|
| Funcionário | the name (link to the employee page with `employee:read`, otherwise text); "Funcionário removido" if the partner no longer exists | `employee_name` |
| Cargo | position as the accountant reported | `position` |
| Centro de custo | `CostCenterPicker` value as text ("Máquina: Trator 1", "Administrativo") | `cost_center` |
| Salário base | money | `base_salary` |
| Horas/mês | decimal "220,00 h" | `hours_per_month` |
| Proventos · Descontos · Líquido | derived per employee | `earnings`, `deductions`, `net` |
| Base INSS · Base FGTS · FGTS · Base IRRF | as reported; shown from 1280 px; below that only FGTS stays in the row and the rest is in the employee sheet | `inss_base`, `fgts_base`, `fgts_value`, `irrf_base` |

A last row "Total ({n})" sums the columns it can; the sum of FGTS is the sum of the per-employee values. A row opens the **employee sheet** (`Sheet`, side right from 1024 px, a full-screen bottom sheet below), URL `?funcionario={id}`:

```
Ana Souza                                  [x]
Tratorista · Máquina: Trator 1 · 220,00 h
Salário base R$ 3.100,00

Rubricas
Cód.  Descrição               Ref.      Natureza     Valor
8781  Dias normais            30 d      Provento     R$ 3.100,00
150   Horas extras 50%        12,5 h    Provento     R$   168,75
998   INSS                    —         Desconto     R$   340,00

Proventos R$ 3.268,75 · Descontos R$ 340,00 · Líquido R$ 2.928,75
Base INSS R$ 3.268,75 · Base FGTS R$ 3.268,75 · FGTS R$ 296,66 · Base IRRF R$ 2.928,75
```

Lines are in the order recorded; an informativa line shows "Informativa" and is excluded from the sums. The sheet has a "Fechar" button, focus returns to the row. From it, with `payroll:read`, "Ver conciliação deste mês" (→ `reconciliation.md`) and "Ver custo do funcionário" (→ `relatorios.md` 2).

## Tab "Rubricas"

The run summed by rubric (to check against the PDF's page of events): Código, Descrição, Natureza, "Funcionários" (count with the rubric), Referência total (when the unit is comparable, otherwise "—"), Valor total; rows grouped by nature (Proventos, Descontos, Informativas) with a subtotal row each. Read-only.

## Tab "Versões" (AC-9)

```
Versão  Registrada em        Por    Origem      Totais            Situação
v2      04/11/2026 15:10     Ana    Importada   [Não confere]     [Atual]            [ Ver ]
v1      03/11/2026 09:00     Ana    Manual      [Confere]         [Substituída]      [ Ver ]  [ Comparar com a atual ]
```

A small `Table`, newest first, with a reason line when the member gave one ("Motivo: contador corrigiu o IRRF" in `text-muted-foreground`; the field exists in `run-entry.md`). "Ver" opens that version in this same screen (`/folha/{version_run_id}`); "Comparar com a atual" opens a `Dialog` "Mudanças da versão 1 para a 2": per employee and per rubric, a list of what was added, removed, or changed in amount ("Ana Souza · 150 Horas extras 50%: R$ 150,00 → R$ 168,75"), `Money` right-aligned, with the totals before and after at the top. Reversals appear as rows "Estorno" in the same table.

## Row and page actions

| Action | Visible when | What it does | Call |
|---|---|---|---|
| Corrigir (nova versão) | `payroll:create`, latest version, not reversed | `/folha/nova?corrigir={id}` (the entry form loads this version's data) | none |
| Estornar folha | `payroll:create`, latest version, not reversed; menu `⋯`, `text-destructive` | the confirmation below | `POST /payroll/runs/{id}/reverse` (`payroll_run_reverse`) |
| Ver encargos, Ver conciliação (the second not drawn until its page exists) | `payroll:read` | links with `competencia` | none |
| Ver histórico de alterações | audit readers | `/auditoria` filtered by the record | none |

**Estornar folha (estorno, 6.5):** `ConfirmDialog` `simple`; title "Estornar a folha de 10/2026?"; body "A versão atual deixa de entrar nos relatórios, nas provisões e no custo. O registro e as versões anteriores continuam na tela. Para registrar a folha certa depois, crie uma nova folha."; buttons "Voltar" and "Estornar" (`destructive`); toast "Folha de 10/2026 estornada." Question for the Architect (Q-PF10): when a reversed run had consumed a provision, does the estorno return the balance? Default: yes (derived, nothing to undo by hand). Errors: 409 `conflict` → `Alert` in the dialog with the API's message.

## States and texts

| State | What the user sees |
|---|---|
| Loading | header skeleton, totals skeleton, 6 skeleton rows |
| Error | `Alert` destructive "Não foi possível carregar a folha." + "Tentar de novo" |
| Not found | the `Not found` state (6.7), button "Voltar para folhas" |
| No permission | `ForbiddenState` (a link shared with a member without Folha shows nothing of the run) |
| Read-only | no "Corrigir", "Estornar", "Anexar PDF" |
| Totals warning | the `Alert` above |
| Employee with no lines | the sheet says "Nenhuma rubrica lançada para este funcionário." |

## Responsive and accessibility

- The page is `h1` > `h2` blocks (PDF, Totais, then the tabs); the tabs (`Tabs`, views of one page, `aba` in the URL) are keyboard-operable with arrows; the totals table has a `caption` "Totais calculados e do contador"; the employees table `caption` "Funcionários da folha de {mm/aaaa}".
- Differences are written ("diferença de R$ 12,00") and use the minus sign "−"; the row badge text repeats the state.
- The employee sheet is modal, focus goes to its title, Esc and "Fechar" return focus to the row; its title names the employee.
- The accountant's PDF opens in the viewer of 6.18; an unavailable file shows "Não foi possível abrir o PDF. Tente de novo."

## Acceptance criteria covered

AC-6 (header, PDF), AC-7 (employees, rubric lines, bases), AC-8 (totals vs the accountant's, warning not block), AC-9 (versions, reversal, the latest used by reports), AC-22/AC-30 (only with Folha), AC-24 (history link), AC-25 (the fixture: 15.149,70 / 1.952,49 / 13.197,21 / FGTS 1.211,94 are what this page shows for the farm's 10/2026 run), AC-39 (the PDF follows the permission).

## API needs

`GET /payroll/runs/{id}` → header (`competence`, `run_type`, `source`, `version_number`, `is_latest`, `status`, `reversed_at`, `recorded_by`, `recorded_at`, `reason`, `accountant_totals { earnings, deductions, net }|null`, derived `totals`, `bases { inss, fgts, fgts_value, irrf }`, `document_id`), `GET /payroll/runs/{id}/employees` (with lines), `GET /payroll/runs/{id}/versions`, `GET /payroll/runs/{id}/diff?against={versionId}`, `POST /payroll/runs/{id}/reverse`. Every sum derived by the API (never stored), per-employee FGTS as the sum of the reported per-employee values.

## Open points

- Q-PF3 (Architect): tolerance in the totals comparison (R$ 0,00 by default here).
- Q-PF10 (Architect): reversal and provision consumption.
