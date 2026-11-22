# Backlog

Features in priority order. Business rules live in each module's `CLAUDE.md` (`backend/crates/<module>/CLAUDE.md`); a feature's spec links to them.

**Status:** idea (not specified) · specified (written, with open questions or an approval pending) · ready (rules decided, can be built) · postponed (the user chose to do it later) · in progress · done.

## Base work (first)

| # | Feature | Status | Modules | Depends on / blocked by | Spec |
|---|---|---|---|---|---|
| 0 | Backend foundation: the kernel, the binary's wiring, users, companies, members, partners, login, sessions, integration keys | ready | `shared_kernel`, `app`, `party`, `auth` | company purge comes with #14 | [shared_kernel](../../backend/crates/shared_kernel/CLAUDE.md), [app](../../backend/app/CLAUDE.md), [party](../../backend/crates/party/CLAUDE.md), [auth](../../backend/crates/auth/CLAUDE.md) |

## Features

| # | Feature | Status | Modules | Depends on / blocked by | Spec |
|---|---|---|---|---|---|
| 1 | Add a member by an existing account, and tell the person | ready | `party`, `notification`, `shared_kernel` | #0; the message needs #3 | [add-member](features/add-member.md) |
| 2 | Change e-mail or phone with a code | ready | `party`, `auth`, `notification`, `shared_kernel` | #0; real delivery needs #3 (in development, codes go to the log) | [contact-change](features/contact-change.md) |
| 3 | Notifications: codes, alerts, and notices by e-mail and WhatsApp | ready | `notification` | #0 | [notification](../../backend/crates/notification/CLAUDE.md) |
| 4 | Audit of requests and changes, kept forever for now | ready | `audit` | #0 | [audit](../../backend/crates/audit/CLAUDE.md) |
| 5 | Stock: products, harvests, movements, balances, average cost | ready | `inventory` | #0 | [inventory](../../backend/crates/inventory/CLAUDE.md) |
| 6 | Scale tickets: import, linking, stock, alerts | ready | `weighing` | #5, #3 for alerts | [weighing](../../backend/crates/weighing/CLAUDE.md) |
| 7 | Correct a scale ticket, with a reason and the "Corrigido" mark | ready | `weighing` | #6 | [ticket-correction](features/ticket-correction.md) |
| 8 | Third-party weighing (pesagem avulsa), flagged by the scale and editable, never in the stock, never charged | ready | `weighing`, the scale automation | #6; the manual change is a correction (#7) | [third-party-weighing](features/third-party-weighing.md) |
| 9 | Finance: accounts, titles, settlements, categories, purchases, sales, withdrawals, input purchases, freight, the lousa's history | ready | `finance` | #5 | [finance](../../backend/crates/finance/CLAUDE.md) |
| 10 | Contracts: pricing, payment modalities, harvest, fixations, links between purchase and sale contracts, margin | ready | `finance` | #9 | [contract-payment-modalities](features/contract-payment-modalities.md) |
| 11 | Fiscal: profile, certificate (CNPJ or CPF), received notes, NF-e for a sale (one engine) | ready for homologation | `fiscal` | #9; production needs the accountant's tax data | [fiscal](../../backend/crates/fiscal/CLAUDE.md) |
| 12 | Tax rules per kind of customer: profiles registry, automatic choice | ready; values from the accountant | `fiscal` | #11 | [tax-rules](features/tax-rules.md) |
| 13 | Warn before the A1 certificate expires | ready | `fiscal`, `notification`, `shared_kernel`, `app` | #3, #11 | [certificate-expiry-warning](features/certificate-expiry-warning.md) |
| 14 | Company purge with a code, 24 hours to cancel, and the data export (.zip) | ready | new `data_export`; `party`, `auth`, `notification`, `audit`, and every module's `export_company` | #3; each module's export query, built with the module or here | [company-data-export](features/company-data-export.md) |
| 15 | Note of a sale a fixar (estimated price, complementary note?) | idea | `fiscal`, `finance` | #10, #11; the accountant | [fiscal, Pending 3](../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) |
| 16 | Correction letter (CC-e) | idea | `fiscal` | #11 | — |
| 17 | Voiding unused numbers (inutilização) | idea | `fiscal` | #11 | — |
| 18 | Contingency issuing (SEFAZ unavailable) | idea | `fiscal` | #11; the accountant (which contingency mode the state uses) | — |
| 19 | Note for the return of stored grain on a withdrawal | idea | `fiscal`, `finance` | #11, #12; the accountant (CFOP and taxes) | — |
| 20 | Note for a transfer to a company of another owner (a sale, with freight) | idea | `fiscal`, `inventory`, `finance` | #11, #12; the accountant (CFOP and taxes) | — |
| 21 | Position per harvest: bought, sold, uncovered, in stock | idea | `finance`, `inventory` | #10 | — |
| 22 | Purging a company that was removed, asked by its owners from the list of removed companies | ready | `party` | #14 | [party, Purging a company](../../backend/crates/party/CLAUDE.md#purging-a-company) |
| 23 | Platform admin: account recovery, records without a company, document dispute | postponed (near future) | `party`, `auth`, `audit`, `shared_kernel`, `app` | the user's go-ahead, then approval of the proposal | [platform-admin](features/platform-admin.md) |
| 24 | Storage fee (taxa de armazenagem) | idea, planned, not now | `inventory`, `finance`, `shared_kernel` | the user's go-ahead | [inventory, Pending 1](../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |
| 25 | SMS as a channel | idea, parked | `notification`, `shared_kernel` | the user's go-ahead | [notification, Pending 1](../../backend/crates/notification/CLAUDE.md#pending-do-not-implement-until-defined) |
| 26 | Tax reform calculator: IBS and CBS from the Receita Federal's official calculators (regime regular and Simples Nacional); slice A, the grain sale's NF-e | specified (direction decided; blocks K and L decided 2026-11-22; slice A blocked by fiscal Pending 1, 4 to 6, narrowed) | `fiscal`; the calculator's Java service(s) in `app`/infra; later slices `finance`, `inventory` | #11, #12; the Java service(s) running on the server; right after wave 2, with #11/#12 going to production; the accountant | [tax-reform-calculator](features/tax-reform-calculator.md) |
| 27 | Home dashboard: stock, finance, today's scale tickets, by permission and company kind; customizable grid, charts, formula cards | ready (decided 2026-11-22; slices A fixed dashboard, B customizing, C charts, D formulas; B needs the Architect's `dashboard` module) | `inventory`, `finance`, `weighing` (a summary read each), `party` (the member's own permissions), a new home for saved dashboards; frontend | #5, #6, #9; the frontend's start | [home-dashboard](features/home-dashboard.md) |
| 28 | A partner's several CNPJs: choose which one is paid and named on the note, on purchases, sales, and fixations | ready (decided 2026-11-22, Q1–Q18) | `party`, `finance`, `fiscal`, `data_export` | #9, #10; before #11 goes to production (recommended) | [branches](features/branches.md) |
| 29 | Purchase contract a fixar with partial fixations, for producers (changes #10's decided rules) | specified (F1–F15 decided 2026-11-22, G1–G4 in block L; follow-ups G5–G7 of G1 open; screen texts pending the designer) | `finance`, `inventory` (unchanged), `fiscal` (the producer's note pending, F9) | #10; #28 (the producer's CNPJ per fixation) | [purchase-to-be-fixed](features/purchase-to-be-fixed.md) |
| 30 | IBS/CBS on producer purchases: presumed credit on purchases from rural producers who aren't IBS/CBS taxpayers, and checking the IBS/CBS of received notes (the calculator does neither alone) | idea (deferred from #26 by the user, 2026-11-22, T3) | `fiscal`, `finance` (to confirm when specified) | #26; the accountant | [tax-reform-calculator, Later slices](features/tax-reform-calculator.md#later-slices-ideas-not-decided) |
| 31 | Funrural withheld on grain purchases from producers, only when the producer's note is linked to the purchase (asked 2026-11-22) | specified (draft; blocked by Q1–Q15) | `finance`, `fiscal` (read only), `party` (the producer's CPF/CNPJ) | #9, #11 (received notes); #28; #29 and fiscal Pending 7 for purchases a fixar; the accountant (rates, PF/PJ); a `finance` → `fiscal` read contract from the Architect | [funrural-withholding](features/funrural-withholding.md) |
| 32 | Negative grain balance: a grain owner's balance may go negative (outbound tickets beyond the balance are posted); items never (decided 2026-11-22, reverses block I) | specified (decided 2026-11-23, N1–N14; follow-ups: N8 fee timing in finance Pending 2, N14 with the accountant) | `inventory`, `weighing`, `finance`; `party` (purge text); `fiscal` (accountant question); frontend design | #5, #6, #9; touches #27 (summary) | [negative-grain-balance](features/negative-grain-balance.md) |

## Why this order

- The foundation and its two small features (#1, #2) come first: nothing works without users, companies, and login.
- Notifications and the audit (#3, #4) make the foundation usable in production. Slice #0 and wave 1 (#0 to #5) go to production together, in one deploy (decided 2026-11-22, board question 13).
- Stock (#5) comes before the scale (#6), which posts into it; correcting tickets and avulsa weighings (#7, #8) are small and remove the first operational pain at the scale.
- Finance (#9) and contracts (#10) follow the stock; contracts are decided, and a purchase contract a fixar with partial fixations (#29, decided 2026-11-22) changes them for contracts created from then on.
- Fiscal (#11, #12) can be built and tested in homologation; production waits for the accountant's values. The certificate warning (#13) is small and protects the issuing.
- The purge with its export (#14) needs every module's `export_company`, so it closes the first round; each module can build its query when it is built.
- The other notes (#15 to #20) follow the first issued notes and depend on the accountant. The platform admin (#23) is postponed by the user; until it exists, a user who loses both contacts has no way back, so it should come before many customers depend on the system.
