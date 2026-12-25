# Module: dashboard

## Responsibility

"Meu painel": each member's own dashboard in a company. The member builds number cards from a fixed catalog of metrics and a formula over them; this module stores the layout, checks who may read each number, and evaluates the cards live. The accepted plan is [ADR 0030](../../../docs/adr/0030-custom-dashboard.md) and the spec is [custom-dashboard.md](../../../docs/product/features/custom-dashboard.md).

**Not this module's responsibility:** the figures themselves (`finance` and `inventory` own their rules and queries), the "Avisos" of the home page, charts, and any value stored over time.

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Rules every task needs

- A dashboard belongs to one member in one company. No route takes a user id; every query filters `company_id` and `user_id`. Integration keys get 403.
- A formula that uses another card is resolved (`References`) before anything checks or reads its leaves.
- Every leaf of a card is checked with its metric's permission **before any source call**. One unreadable leaf makes the card `no_permission`, with no value and no partial value.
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
| [docs/integration.md](docs/integration.md) | ports, the export query, events, audit, tables, and what `app` provides | changing what this module needs from or gives to the others |

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Meu painel | `Dashboard` |
| Card | `Card` |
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

1. Charts, dashboards built by the assistant, and dashboards the owner offers to members (ADR 0030 S2 to S5).
2. The new model asked by the user on 2026-12-25 (grid positions, models by size, functions, a card used in another), from slice G3 on: it waits for D-1 to D-4 and the amendment of ADR 0030. See [custom-dashboard-grid](../../../docs/product/features/custom-dashboard-grid.md).
