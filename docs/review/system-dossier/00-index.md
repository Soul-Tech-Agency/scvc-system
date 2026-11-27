# SCVC Sistemas — System Dossier

Prepared 2026-11-27 for an external architecture and domain review. Read-only: no code, migration, data or configuration was changed to produce it.

**Baseline.** Every statement about implemented behavior refers to the production lineage, `origin/main` = `build/first-round` at `ed520ad6` (what EasyPanel deploys; nothing newer is deployed). Work that exists only on unmerged branches is labelled "IN PROGRESS — branch X, not in production". An older, abandoned lineage (`archive/main-2026-11-20`) is ignored. Where the repository does not answer a question, the dossier says UNKNOWN or NOT FOUND. Production data was not accessible, so anything that lives only in data (account names, people, rates entered by users) is out of reach.

Status vocabulary: IMPLEMENTED (code and tests), PARTIAL, SPEC ONLY, IDEA, NOT STARTED.

## Contents

| File | Section |
|---|---|
| [01-purpose-and-scope.md](01-purpose-and-scope.md) | Purpose, companies served, plan to sell the system, everything hardcoded to Grupo SCVC |
| [02-architecture.md](02-architecture.md) | Repo layout, 16 modules, `shared_kernel`, module communication, company isolation, auth and permissions, frontend route map (184 routes), AI assistant layer (476 operations), scale app, deploy |
| [03-data-model.md](03-data-model.md) | Tables and constraints per schema; stored vs derived values; append-only vs mutable; how money and stock are linked |
| [04-domain-flows.md](04-domain-flows.md) | 19 end-to-end flows with trigger, steps, tables, status, tests and gaps |
| [05-business-rules.md](05-business-rules.md) | 13 business rules checked against the code |
| [06-specs-adrs-backlog.md](06-specs-adrs-backlog.md) | Every spec, ADR and contract with status; decisions agents took on their own; contradictions |
| [07-quality-and-risk.md](07-quality-and-risk.md) | Test coverage, known bugs, data-integrity risks, top 10 risks |
| [08-open-questions.md](08-open-questions.md) | 170 questions for the product owner, grouped by module |

## Current state in one paragraph

SCVC Sistemas is a Rust modular monolith (16 bounded contexts, one Postgres schema each, events through an outbox/inbox) with a Next.js frontend, a desktop scale-reading app and an AI-assistant (MCP) layer whose writes go through a hashed, single-use preview → confirm flow. It serves the grain merchant (cerealista) and the farms of Grupo SCVC, and the user has said it will be sold to other companies, but company isolation is enforced only in application code (one database role reaches every schema; no row-level security), and several defaults are SCVC-specific (farm payroll rubrics, employer-charge profiles, brand, scale program). Money and quantities are integers (cents, grams) throughout and dates are handled in Brasília time, which is a solid base; the weak points are elsewhere. Stock and money are linked only by events, with no reconciliation, and an event that fails ten times is parked silently. Stored totals (`inventory.stock_balances`, `finance.installments.settled`) are kept only by application code. Ticket- and application-driven stock movements have no database uniqueness on their origin. A settlement retry without `version` can post twice. The production branch has no CI for the backend or the frontend. On the domain side, three of the thirteen requested rules are contradicted by production code: Funrural is not tied to the purchase having an NF; its competence month is the purchase month, with the NF-based month only on an unmerged branch; outbound tickets take the newest safra, not the oldest. Several concepts the user named do not exist in the code: a partner with several CNPJs, receiving and conferência of insumos, card installments, recurring bills, a machine registry, employee transfers between companies, venda-futura handling. The drying module the user decided to remove is still in production. Much of the newest work (service contracts #84, cameras #85, Funrural competence, chunked upload, custom dashboard, printable forms) is reviewed or specified but not deployed.
