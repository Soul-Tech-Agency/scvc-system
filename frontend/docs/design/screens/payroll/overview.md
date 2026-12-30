# Folha e encargos: visão geral (navegação, permissões, componentes, textos)

**Not a route.** The frame that the other specs in `screens/payroll/` rely on: the sidebar group, the routes, the permission states ("Folha" and without it), the shared components, the badges, the words, and the integration notes. Feature: `docs/product/features/payroll.md` (AC-1..AC-39, all questions answered) on `build/po-payroll` @ `ca33a723`; brief: `inbox/specs/user-payroll-spec-2026-11-05.md`. Architecture is designed in parallel (`build/arch-payroll`); this set designs against the spec and lists the API it needs in each file ("API needs") and, together, in the report `inbox/reports/design-payroll.md`. Patterns: `design-system.md` 3.5, 6.1, 6.2, 6.3, 6.5, 6.6, 6.7, 6.8, 6.9, 6.16, 6.17, 6.18, 6.20, 6.26/6.26a, 7.1, 7.3, 7.4, 7.5, 8, 9, 10. Model screens: `staff/employee-salary.md` (salary of feature #74), `finance/employee-payments.md`, `finance/category-report.md`.

Companies are always the **active company** (the switcher of the shell); every screen here is per company. The one exception is the side-by-side report (`relatorios.md`, "Fazenda × Cerealista"), which reads two companies.

**Reference month.** Every month in these screens is the **competência**, the month worked (`MM/yyyy`, same rule as `employee-salary.md`). The API sends `competence` as `yyyy-mm`; the frontend never derives it from a date.

## 1. The sidebar group "Folha"

In the menu since 2026-12-29 (user), after "Equipe" (`system/navigation.md`), both company kinds. **Built:** Folhas, Encargos, Provisões, Conciliação, Rateio and Configurações with `payroll:read`, and "Custo por setor" (`relatorios.md` 3) with `payroll:read` or `payroll_summary:read`. The other reports, and every link to them, wait for their pages. Rows (`kinds` both; each row has its own `requires`):

| Row | Route | Icon | Requires | Spec |
|---|---|---|---|---|
| Folhas | `/folha` (list), `/folha/{id}` (one run), `/folha/nova` (manual), `/folha/importar` | `FileSpreadsheet` | owner or `payroll:read` | `runs.md`, `run.md`, `run-entry.md`, `run-import.md` |
| Encargos | `/folha/encargos` | `Receipt` | owner or `payroll:read` | `charges.md` |
| Conciliação | `/folha/conciliacao` | `Scale` | owner or `payroll:read` | `reconciliation.md` |
| Provisões | `/folha/provisoes` | `PiggyBank` | owner or `payroll:read` | `provisions.md` |
| Rateio | `/folha/rateio` | `Split` | owner or `payroll:read` | `allocation.md` |
| Relatórios | `/folha/relatorios` (opens "Resumo mensal"; `SectionNav` with four tabs) | `ChartColumn` | see 2 | `relatorios.md` |
| Configurações | `/folha/configuracoes` (opens "Encargos do empregador"; `SectionNav`: "Encargos do empregador", "Rubricas") | `SlidersHorizontal` | owner or `payroll:read` (writes need more) | `charge-profile.md`, `rubrics.md` |

The `alsoActiveFor` of "Folhas" includes `/folha/nova`, `/folha/importar`, `/folha/{id}`. The group is drawn only when at least one of its rows is visible. A member **without** `payroll:read` who has `finance_report:read` sees the group with **one** row, "Custo por centro de custo" (`/folha/relatorios/centros-de-custo`, `relatorios.md` 3), and nothing else.

## 2. Permissions: "Folha" and without it

"Folha" is a **new resource**, `payroll`, separate from `employee_payment` (AC-33). Recommendation to the Architect, because the matrix of 6.10 already works this way: three actions.

| Action in the matrix | Column | What it opens |
|---|---|---|
| `payroll:read` | Ver | every screen of this folder, read-only; individual values, rubrics, bases, versions, provisions per employee, the accountant's PDF and the guides' files (AC-39) |
| `payroll:create` | Criar | record a run (manual or imported), a new version, a reversal; register a guide |
| `payroll:update` | Editar | the charge profile and its "confirmado" mark, the rubric catalog, the allocation (and its confirmation), "Ajustar conta ao líquido" |
| (none) | Remover | `payroll` has no Remover: nothing is deleted (AC-9, AC-36) |

The owner has all three. The resource label in 6.10 is **"Folha"**, hint line "Folha de pagamento: salários, rubricas, bases, férias e encargos de cada funcionário." (Architect confirms the action split, or that Folha is a single switch; if single, "Criar" and "Editar" collapse into it and the rules below read "with Folha".)

| Who | What the screens do |
|---|---|
| Owner, or `payroll:read` and the writes | everything |
| `payroll:read` only | everything is drawn **read-only**: no "Nova folha", "Importar", "Nova versão", "Estornar", "Registrar guia", "Nova vigência", "Nova rubrica", "Editar rateio", "Ajustar conta ao líquido" (hide, don't disable, 8) |
| `payroll:create` without `payroll:update` | the run actions; the config and allocation read-only |
| **No** `payroll:read` | the group shows at most "Custo por centro de custo" (needs `finance_report:read`). A deep link to any other route of the folder opens `ForbiddenState` (6.7), which says nothing about payroll. No page of this folder ever draws a name next to a salary for this member; the aggregated report shows no employee name, no individual figure, and no count that would isolate one (see `relatorios.md` 3 and Q-PF2) |
| `employee_payment:read` only | does not see anything here (known consequence, AC-33: the scheduled salary amount stays visible in `finance/employee-payments.md`) |
| A write permission revoked while a form is open | the API answers 403: toast "Você não tem permissão para esta ação." and the permissions refresh (9); the typed data stays in the open page |

Salary figures are never kept by the browser: **no draft** (6.20) is stored for any form of this folder, the URL carries no money, and the page title never carries a name or a value. Documents attached to the payroll's accounts and the run's PDF follow `payroll:read` (AC-39): the attachments block (below) is not drawn without it.

## 3. Routes

| Route | Screen |
|---|---|
| `/folha` | runs list |
| `/folha/{id}` | one run (`?aba=funcionarios\|rubricas\|versoes`) |
| `/folha/nova` | manual entry; `?corrigir={id}` opens it as the new version of that run |
| `/folha/importar` | import wizard |
| `/folha/encargos` | estimated vs actual (`?competencia=yyyy-mm`) |
| `/folha/conciliacao` | reconciliation with the salary payables (`?competencia=yyyy-mm`) |
| `/folha/provisoes` | provisions (`?competencia=yyyy-mm`) |
| `/folha/rateio` | allocation (`?competencia=yyyy-mm`) |
| `/folha/relatorios`, `/folha/relatorios/custo-por-funcionario`, `/folha/relatorios/centros-de-custo`, `/folha/relatorios/comparativo` | reports |
| `/folha/configuracoes`, `/folha/configuracoes/rubricas` | charge profile, rubric catalog |

All routes serve both company kinds. An id of another company is 404 (`Not found` state).

## 4. Shared components (`features/payroll`)

| Component | Does |
|---|---|
| `CompetenceSelect` | one month with "anterior" and "próximo" arrows (`MonthNav` of `staff/my-time.md`) over a `MonthInput` (7.5): the screens that look at one competência use it in the header, URL `competencia=yyyy-mm`, default the last competência that has a run |
| `RunTypeBadge`, `SourceBadge`, `VersionBadge`, `TotalsBadge`, `DivergenceBadge`, `ReconcileBadge`, `ProfileBadge`, `AllocationBadge` | the badges of section 5 |
| `FiguresRow` | a row of 3 to 5 labelled figures (`dl`, `tabular-nums`, `Money`) used for the totals; one `h2` per row, as the "page of blocks" of 6.25; wraps to a column at 360 px |
| `PayrollMoney` | `Money` (7.1) that shows "—" when the member has no `payroll:read` and the API sent `null`; never "R$ 0,00" for a hidden value |
| `CostCenterPicker` | picks a cost center: kind (`Talhão`, `Máquina`, `Silo`, `Administrativo`) then the record (`FieldCombobox`/planting for Talhão, a machine picker for Máquina, `SiloSelect` for Silo, nothing for Administrativo); one value `{kind, id}` (`allocation.md`, `run-entry.md`) |
| `ChargeBreakdown` | the table of the terceiros entities (entity, %) with the total (`charge-profile.md`) |
| `RunDocuments` | the accountant's PDF block of a run: wraps the **document-attachments** component being designed in parallel (`screens/attachments/`, `AttachmentsField`/gallery for documents; **name and props to be aligned at integration**), restricted to PDF, one file marked "PDF do contador", visible only with `payroll:read` |
| Existing, reused | `PageHeader`, `SectionNav`, `DataTable`, `FilterBar`/`FilterField`/`FilterChips` (6.26), `MonthRangeFilter`, `PartnerCombobox` (type `employee`), `MoneyInput`, `PercentInput`, `DecimalInput`, `MonthInput`, `FileInput` (6.17), `StepForm` (6.20), `ConfirmDialog`, `Dialog`, `Sheet`, `Alert`, `Empty`, `Skeleton`, `Badge`, `Tabs` (views of one page), Recharts through shadcn `ChartContainer` |

## 5. Badges (proposal to fold into 6.9)

All with an icon and a word; the color is never the only signal. Neutral `outline` is used where neither outcome is good or bad news.

| Badge | Variant | Icon | Used for |
|---|---|---|---|
| Mensal · Férias · 13º (1ª parcela) · 13º (2ª parcela) · Rescisão · Adiantamento | `outline` neutral | `Calendar` / `Palmtree` / `Gift` / `Gift` / `DoorOpen` / `HandCoins` | run type (`monthly`, `vacation`, `thirteenth_first`, `thirteenth_second`, `termination`, `advance`) |
| Manual · Importada | `outline` neutral | `Pencil` / `FileSpreadsheet` | run source (`manual`, `import`) |
| Atual | `outline` neutral | `CircleDot` | the latest version of a run |
| Substituída | `secondary` | `History` | an older version |
| Estornada | `secondary` | `Undo2` | a reversed run (as 6.5) |
| Confere | `success` | `CheckCircle2` | derived totals equal the accountant's; estimate equals guide within R$ 1,00; payable equals net pay |
| Não confere | `warning` | `TriangleAlert` | derived totals differ from the accountant's |
| Sem totais do contador | `outline` neutral | `Minus` | the accountant's totals were not informed |
| Diverge | `warning` | `TriangleAlert` | estimated and guide differ by more than R$ 1,00 (the difference is written beside it) |
| Guia pendente | `outline` neutral | `Clock` | no guide recorded yet for that charge and competência |
| Diferença | `warning` | `TriangleAlert` | net pay differs from the payable, payable still open |
| Conta paga | `warning` | `Lock` | difference on a settled payable: flagged, not adjustable (AC-32) |
| Rateio pendente de revisão | `warning` | `Clock` | allocation not yet confirmed by a member with Folha (AC-37) |
| Confirme com o contador | `warning` | `TriangleAlert` | charge profile version not yet confirmed |
| Confirmado pelo contador | `success` | `CheckCircle2` | profile version confirmed |
| Em vigor · Futura · Encerrada | `success` / `info` / `secondary` | `CircleCheck` / `CalendarClock` / `Archive` | profile version by date |
| Saldo negativo | `warning` | `TriangleAlert` | provision balance below zero |
| Provento · Desconto · Informativa | `outline` neutral / `outline` neutral / `info` | `Plus` / `Minus` / `Info` | rubric nature |
| Ativa · Inativa | `success` / `secondary` | `CheckCircle2` / `Archive` | rubric state |

## 6. Words (glossary additions for 11)

Folha (the company's payroll as a whole; "Folhas" the list), competência (always with the month, "Competência 10/2026"), rubrica, provento, desconto, líquido, centro de custo, rateio, encargos, guia, terceiros, FPAS, RAT, FAP, FGTS, INSS patronal (not "INSS da empresa"), "INSS descontado do funcionário" (not "INSS do empregado" in the UI; the management category of the catalog keeps the brief's name, **"INSS empregado"**), provisão, saldo, conta a pagar (never "título" for the user), "contador" (never "contabilidade" for the person). The word **"Folha"** also names the permission; the page titles say "Folha de 10/2026".

Standard strings:

- Success toasts: "Folha de 10/2026 registrada." · "Nova versão da folha de 10/2026 registrada." · "Folha de 10/2026 estornada." · "Perfil de encargos salvo." · "Rubrica salva." · "Rateio salvo." · "Rateio confirmado." · "Conta ajustada ao líquido." · "Guia registrada."
- Hidden value: "—" (never a masked number).
- Generic error: the API's message in a toast (9); network: "Sem conexão com o servidor. Confira a internet e tente de novo."
- Conflict (409 `conflict`): `Alert` of the form with the API's message and "Atualizar" (9).

## 7. Accessibility common to the folder

- Every table has a visually hidden `caption`, `scope` on headers, money right-aligned with `tabular-nums` and always "R$"; a derived value that differs from the accountant's is stated in words next to the badge ("diferença de R$ 12,00"), not only in color.
- Charts (`relatorios.md`) always have the same data as a table on the page, an `aria-label` that states the headline ("Custo total do empregador, 12 meses, Fazenda R$ ..., Cerealista R$ ..."), series told apart by color **and** pattern/marker **and** a direct label, tooltips reachable by keyboard (arrow keys over the marks), and `prefers-reduced-motion` turns the animation off. There is no chart guidance document in the design system beyond `tokens-color.md` (`chart-1..5`, 3:1 for marks), so `relatorios.md` states the chart rules it needs and proposes them for a new section.
- Dialogs follow 6.4/6.5 (focus into the first field or the safest button, Esc, return focus); the previews of "Ajustar conta ao líquido" are announced (`role="status"`) when they load.
- Targets 44 px on phones; reflow at 320 px with no page scroll (tables scroll inside their container, 6.1, or become blocks as each spec says).
- Salary values never appear in `aria-live` announcements triggered by other users' changes; announcements say counts ("3 folhas") and the member's own action results.

## 8. Integration notes (the designer folds these in at integration)

- `navigation.md`: the group "Folha" (1) and the `alsoActiveFor` entries; `screen-index.md` (12): the rows of the table in 3; `patterns-permissions-matrix.md`: the resource `payroll` (label, hint, actions) and its hint line; `patterns-badges.md`: section 5; `voice-tone.md`: section 6; `components.md`: section 4 under `features/payroll`; `patterns-finance.md` or a new 6.27: the chart rules of `relatorios.md` 1.
- Existing cost screens that gain a "Mão de obra (folha)" line fed by the allocation: `inventory/harvest-costs.md` (cost of a harvest by talhão) and the cost-per-machine report where it exists; the line is an **aggregate per cost center**, shown to whoever can open that report (AC-19, AC-22), and carries the "inclui rateio pendente de revisão" warning when it applies. Which screens exactly is an Architect/PO point (Q-PF5).
- `finance/titles.md` and `title.md`: a payable created by "Registrar guia" shows the badge "Folha de 10/2026" and a link to `/folha/encargos?competencia=2026-10` only to members with `payroll:read`; for the others the account looks like any account (the amount of a payroll-category account is as visible as the finance rules say, AC-39 covers the documents only).
- `staff/employee.md`: no payroll data is added to the employee page; a link "Ver custo do funcionário" (to `relatorios/custo-por-funcionario?funcionario={id}`) appears only with `payroll:read`.
- Audit (`audit/change-record.md`): every payroll write is a change record (AC-24); the screens link "Ver histórico de alterações" to `/auditoria` filtered by the record, for members who can open the audit, and the records never show salary values.
