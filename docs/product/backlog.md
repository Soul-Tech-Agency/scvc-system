# Backlog

Features in priority order. Business rules live in each module's `CLAUDE.md` (`backend/crates/<module>/CLAUDE.md`); a feature's spec links to them.

**Status:** idea (not specified) · awaiting decision (aguardando decisão: a rule question is with the user or the accountant; nothing to build until answered) · specified (written, with open questions or an approval pending) · ready (rules decided, can be built) · postponed (the user chose to do it later) · in progress · done.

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
| 19 | Note for the return of stored grain on a withdrawal | idea; part of #51 | `fiscal`, `finance` | #11, #12; the accountant (CFOP and taxes) | [perguntas-para-o-contador](perguntas-para-o-contador.md), 2 |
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
| 30 | IBS/CBS on producer purchases: presumed credit on purchases from rural producers who aren't IBS/CBS taxpayers, and checking the IBS/CBS of received notes (the calculator does neither alone) | idea (deferred from #26 by the user, 2026-11-22, T3); awaiting decision: accountant (C4, 2026-11-23) | `fiscal`, `finance` (to confirm when specified) | #26; the accountant | [tax-reform-calculator, Later slices](features/tax-reform-calculator.md#later-slices-ideas-not-decided); [perguntas-para-o-contador](perguntas-para-o-contador.md), 4 |
| 31 | Funrural withheld on grain purchases from producers, only when the producer's note is linked to the purchase (asked 2026-11-22) | specified (draft; blocked by Q1–Q15); awaiting decision: the user and the accountant (C1, 2026-11-23) | `finance`, `fiscal` (read only), `party` (the producer's CPF/CNPJ) | #9, #11 (received notes); #28; #29 and fiscal Pending 7 for purchases a fixar; the accountant (rates, PF/PJ); a `finance` → `fiscal` read contract from the Architect | [funrural-withholding](features/funrural-withholding.md); [perguntas-para-o-contador](perguntas-para-o-contador.md), 1 |
| 32 | Negative grain balance: a grain owner's balance may go negative (outbound tickets beyond the balance are posted); items never (decided 2026-11-22, reverses block I) | specified (decided 2026-11-23, N1–N14; follow-ups: N8 fee timing in finance Pending 2, N14 with the accountant) | `inventory`, `weighing`, `finance`; `party` (purge text); `fiscal` (accountant question); frontend design | #5, #6, #9; touches #27 (summary) | [negative-grain-balance](features/negative-grain-balance.md) |

## Rules review of 2026-11-23 (awaiting decision)

From the report "Regras do SCVC" (2026-11-22), compared with other agribusiness systems. Nothing here is built or changed: each item is Pending in its module until decided. B items are for the user, with options, recommendation, and built-code impact in [decisoes-para-o-luan](decisoes-para-o-luan.md) (under the item's code); C items are for the accountant, in [perguntas-para-o-contador](perguntas-para-o-contador.md). Suggested order: B1 first (it changes every producer's balance), then B2 (before #10), then B3 and B4. "Reopens" marks an item that proposes changing a past decision, which stands until the user reopens it.

| # | Item | Status | Modules | Depends on / blocked by | Rule doc |
|---|---|---|---|---|---|
| 33 | B1.1 Weighing discounts reduce the producer's balance (final weight to the stock) | awaiting decision | `weighing`, `inventory` | decide first; before go-live | [weighing, Pending 1](../../backend/crates/weighing/CLAUDE.md#pending-do-not-implement-until-defined) |
| 34 | B1.2 Drying and cleaning fee charged on receipt, tiered by moisture (reopens #32 N8; answers finance Pending 2) | awaiting decision | `finance`, `inventory`, `weighing` | #33 (moisture discount); transition per harvest | [finance, Pending 2](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 35 | B1.3 Quebra técnica on third-party grain | awaiting decision (recommended: with #24) | `inventory`, `finance` | #24 | [inventory, Pending 2](../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |
| 36 | B2.4 Lousa of a past-dated purchase or fixation: the deal's time, default now | awaiting decision | `finance` | before #10 | [finance, Pending 3](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 37 | B2.5 Negative premium (below the lousa), with a permission | awaiting decision | `finance`, `party` (permission catalog) | before #10 | [finance, Pending 4](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 38 | B2.6 Typed fixation price with permission and reason (reopens #29 F2, G4) | awaiting decision | `finance` | before #10/#29 | [finance, Pending 5](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 39 | B2.7 One lousa per product, or per harvest (confirm #10's "not now") | awaiting decision | `finance` | before #10 | [finance, Pending 6](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 40 | B2.8 Average cost of the company's own grain (derived, per product and harvest) | awaiting decision | `finance` (`inventory` unchanged if derived) | #21 | [finance, Pending 7](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 41 | B3.9 Outbound ticket takes the oldest harvest first (reopens #32 N4, Q-N2) | awaiting decision | `inventory`, `weighing` (design) | — | [inventory, Pending 3](../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |
| 42 | B3.10 24-hour alert also for rejected tickets | awaiting decision | `weighing`, `notification`, `app` | #3 | [weighing, Pending 2](../../backend/crates/weighing/CLAUDE.md#pending-do-not-implement-until-defined) |
| 43 | B3.11 Outbound ticket without a producer goes out of own stock, flagged | awaiting decision | `weighing` | — | [weighing, Pending 3](../../backend/crates/weighing/CLAUDE.md#pending-do-not-implement-until-defined) |
| 44 | B3.12 Warning for grain sem safra (ticket mark, dashboard figure) | awaiting decision | `inventory`, `weighing`, frontend | #27 | [inventory, Pending 4](../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |
| 45 | B3.13 Partner purge also blocked by open titles and open contracts | awaiting decision | `party`, `finance` | contracts part with #10 | [party, Pending 3](../../backend/crates/party/CLAUDE.md#pending-do-not-implement-until-defined) |
| 46 | B3.14 Scale as a module turned on per company (a farm with a scale) | awaiting decision | `app`, `weighing`, `party`, `auth`, `shared_kernel` | the Software Architect | [weighing, Pending 4](../../backend/crates/weighing/CLAUDE.md#pending-do-not-implement-until-defined) |
| 47 | B4.15 Company data export on demand, without purging | awaiting decision | `data_export`, `party` | #14 | [data_export, Pending 1](../../backend/crates/data_export/CLAUDE.md#pending-do-not-implement-until-defined) |
| 48 | B4.16 Every owner downloads the .zip (reopens #14's "only the owner who asked") | awaiting decision | `data_export` | #14 | [data_export, Pending 2](../../backend/crates/data_export/CLAUDE.md#pending-do-not-implement-until-defined) |
| 49 | B4.17 Audit retention: changes 5 years, requests 1 year | awaiting decision; removing data needs the user's explicit approval | `audit`, `app` | #4 | [audit, Pending 2](../../backend/crates/audit/CLAUDE.md#pending-do-not-implement-until-defined) |
| 50 | B4.18 "Margem bruta" label on contract margins; net margin later under #21 | awaiting decision | `finance`, frontend | #10 | [finance, Pending 8](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) |
| 51 | C2 Warehouse notes of the day to day: remessa para depósito, retorno de depósito (#19), purchase of grain already deposited with retorno simbólico, nota de entrada for a producer without his own note; the excess of a withdrawal (#32 N14) | awaiting decision: accountant | `fiscal`, `finance`, `inventory` | #11, #12 | [fiscal, Pending 2](../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined); [perguntas-para-o-contador](perguntas-para-o-contador.md), 2 |
| 52 | C3 NF-e for a transfer between companies of the same owner (matriz/filial, same CPF), today moved with no note | awaiting decision: accountant | `fiscal`, `inventory` | #11; if a note is required, before transfers between companies go to production | [inventory, Transfer between companies](../../backend/crates/inventory/CLAUDE.md#transfer-between-companies); [perguntas-para-o-contador](perguntas-para-o-contador.md), 3 |
| 53 | C5 IBS/CBS contingency: what to do when the calculator or the rates are missing (today the note is refused) | awaiting decision: accountant, then the user (may reopen T4/T7) | `fiscal` | #26 | [fiscal, Pending 6](../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined); [perguntas-para-o-contador](perguntas-para-o-contador.md), 5 |
| 54 | C6 Service note (NFS-e) for the withdrawal/drying fee and the storage fee | awaiting decision: accountant | `fiscal`, `finance` | #26 slice E, #24 | [fiscal, Pending 8](../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined); [perguntas-para-o-contador](perguntas-para-o-contador.md), 6 |
| 55 | Live security cameras per company: register a camera (push URL shown once, key rotation), live view (WebRTC, HLS fallback); slice 2 recording and playback; slice 3 offline alerts; AI detection is future work (groundwork only in slices 1–3) | specified, decided (2026-11-23, A1–A14, B1–B15; A9 waits for the field test; the ADR before any code) | new `monitoring`, `party` (permission catalog), `notification` (slice 3), `audit`, `app`, `shared_kernel`, infrastructure (a separate media server, Tailscale), CI (GitHub Actions license gate) | #3 for alerts; the user's camera test (credential placement, A9) | [live-cameras](features/live-cameras.md) |
| 56 | Service contracts (cleaning and drying) for grain merchants: contract with service lines (per sack, per tonne, drying per moisture point), linking the client's inbound tickets, statements (medição) with preview, a receivable per statement, reversal; out of coverage, links, and margin | decided 2026-11-24 (S1–S19); open: S5 (payment in grain) and S9.1 (contract number, signed flag, signed copy); S6 runs after "pode aplicar" | `finance`, `weighing` (ticket query; moisture discount kind), `app` (port, permissions, company-kind gate), frontend | #10; overlaps #34 (S8); the withdrawal fee (S7); #54 for NFS-e | [service-contracts](features/service-contracts.md) |

C1 (Funrural) is #31 and C4 (presumed credit) is #30, above. C7 (the accountant items already open: fiscal Pending 1, 3, 4, 5, 7, #26 T8, #32 N14, block L) is in [perguntas-para-o-contador](perguntas-para-o-contador.md), 7, with no backlog item of its own.

## Before the first real customer (recommendation, awaiting the user's approval)

Proposed by the rules review of 2026-11-23; nothing changes in the order above until the user approves.

| Order | Items | Why before a real customer |
|---|---|---|
| 1 | #1 add a member, #2 change contact | a customer can't bring his team in, or fix a wrong e-mail or phone, without them |
| 2 | First stage of #23 (account recovery only) | until it exists, a user who loses both contacts has no way back (see Why this order); the user postponed #23 on 2026-11-22, so this reopens the timing of its first stage only |
| 3 | #14 company purge with export, and #22 purge of a removed company | a sole owner can't delete his own account (`sole_owner`) until his company can be purged: today an LGPD deletion request from a sole owner can't be met |
| 4 | Terms of use and privacy acceptance at sign-up (design Q7, `frontend/docs/design/design-system.md`) | LGPD: consent and the privacy notice before collecting personal data; needs the texts and a stored acceptance field |
| 5 | B1.1 (#33), and B1.2 (#34) if decided (added by the Product Owner, not in the review's list) | they change how every producer's balance is formed; changing them after go-live leaves history that never matches |

## Why this order

- The foundation and its two small features (#1, #2) come first: nothing works without users, companies, and login.
- Notifications and the audit (#3, #4) make the foundation usable in production. Slice #0 and wave 1 (#0 to #5) go to production together, in one deploy (decided 2026-11-22, board question 13).
- Stock (#5) comes before the scale (#6), which posts into it; correcting tickets and avulsa weighings (#7, #8) are small and remove the first operational pain at the scale.
- Finance (#9) and contracts (#10) follow the stock; contracts are decided, and a purchase contract a fixar with partial fixations (#29, decided 2026-11-22) changes them for contracts created from then on.
- Fiscal (#11, #12) can be built and tested in homologation; production waits for the accountant's values. The certificate warning (#13) is small and protects the issuing.
- The purge with its export (#14) needs every module's `export_company`, so it closes the first round; each module can build its query when it is built.
- The other notes (#15 to #20) follow the first issued notes and depend on the accountant. The platform admin (#23) is postponed by the user; until it exists, a user who loses both contacts has no way back, so it should come before many customers depend on the system.
