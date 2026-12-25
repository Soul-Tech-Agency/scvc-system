# Module: dashboard

## Responsibility

"Meu painel": each member's own dashboard in a company. The member builds number cards from a fixed catalog of metrics and a formula over them, and adds ready-made charts of the money and the grain; this module stores the layout, checks who may read each number, and evaluates the cards live. The accepted plan is [ADR 0030](../../../docs/adr/0030-custom-dashboard.md) and the spec is [custom-dashboard.md](../../../docs/product/features/custom-dashboard.md).

**Not this module's responsibility:** the figures themselves (`finance` and `inventory` own their rules and queries), the "Avisos" of the home page, and any value stored over time.

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Rules every task needs

- A dashboard belongs to one member in one company. No route takes a user id; every query filters `company_id` and `user_id`. Integration keys get 403.
- A formula that uses another card is resolved (`References`) before anything checks or reads its leaves.
- Every leaf of a card is checked with its metric's permission **before any source call**. One unreadable leaf makes the card `no_permission`, with no value and no partial value.
- A chart needs every one of its permissions, checked before any source call. Payroll amounts are dropped before any sum for who has no payroll permission, and the answer says only that they are left out.
- An id that is unknown, removed or of another company gives `unavailable`, never 0 and never a 422 that tells the two apart.
- Values are exact `Ratio<i128>`, with checked operations only, and are rounded once, at the answer. No float and no `rust_decimal`.
- Nothing is cached and no value is stored. Logs never carry a title or a value.
- Card titles are personal data: every one goes in the audit's `personal_fields`, and so does the whole of a card this build cannot read.
- A stored card this build cannot read never stops the others and is never dropped by a save, which changes only its place.
- Each port method is one SQL statement on the evaluation's connection.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| [docs/layout-and-formula.md](docs/layout-and-formula.md) | cards, formulas, limits, versions, units, rounding, and the usecases that write | changing what a member may save, the arithmetic, or the errors of a save |
| [docs/catalog-and-evaluation.md](docs/catalog-and-evaluation.md) | the metrics with their permissions and kinds, the current harvest, the card states, the limits of an evaluation, and the suggestions | adding a metric, or changing what a card answers |
| [docs/charts.md](docs/charts.md) | the ready-made charts: ids, options, permissions, windows, notes, payroll, bars, and their route | adding a chart, or changing what one stores or answers |
| [docs/integration.md](docs/integration.md) | ports, the export query, events, audit, tables, and what `app` provides | changing what this module needs from or gives to the others |

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Meu painel | `Dashboard` |
| Card | `Card` |
| Gráfico | `ChartCard`, `ReadyChart` |
| Card de uma versão mais nova | `UnsupportedCard` |
| Conta (do card) | `Formula` |
| Card usado em outra conta | `Formula::Card`, `References` |
| Número do catálogo | `Metric` |
| Safra atual | `HarvestChoice::Current` |
| Tipo de safra ("Sem tipo") | `SeasonChoice` (`Untyped`, `none` in JSON) |
| Lousa | board price |

## This module's permissions

None of its own: `pub const PERMISSIONS` is empty. Editing one's own dashboard needs no permission; each metric uses the permission of the module that owns the figure (see `docs/catalog-and-evaluation.md`). It serves both company kinds.

## Pending (do not implement until defined)

1. The other charts of S2d (28, withdrawals by month, waits for the user: does one whose charge was canceled still count?; 33, the yield by talhão, waits too: does a talhão without colheita stay out?) and "Monte o seu gráfico" (`series`) (ADR 0030 S2d and S2c), dashboards built by the assistant, and dashboards the owner offers to members (S3 to S5).
2. Of the new model asked by the user on 2026-12-25, only what D-1 to D-4 decide still waits for the user: "Avisos" as cards, editing on the phone, empty spaces on the grid, and the order of the slices after G6. The rest is ADR 0030 D14; its server half is built for the grid, the chart sizes, the functions, a card used in another, and the past months of a balance. See [custom-dashboard-grid](../../../docs/product/features/custom-dashboard-grid.md).
