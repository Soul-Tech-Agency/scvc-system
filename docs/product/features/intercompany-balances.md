# Intercompany payments and balances between the Fazenda and the Cerealista

**Status:** specified (user request of 2026-12-11, urgent); Q-1 to Q-8 open, none blocks the Architect · **Backlog:** #131 · **Priority (user):** together with #126, right after #128 S0 (the Dr. Marco position), on the same settlement mechanism · **Track:** Full (money in two companies, company isolation, permissions, a migration) · **Modules:** `finance` (titles, settlements, transactions, the inter-company payment, sharing links, reports, export, audit), `farming` (reads the expense on the plantio: unchanged), `party` and `auth` (owners, owner-granted permissions, company isolation), `mcp`, frontend · **Company kinds:** any pair of companies with a common owner; first case `Farm` (Fazenda) + `GrainMerchant` (Cerealista) · **Builds on:** [shared-company-accounts](shared-company-accounts.md) (#78, ADR 0025) · **Shares one mechanism with:** [offset-settlement](offset-settlement.md) (#126, on `agent/po-offset`) and [partner-current-account](partner-current-account.md) (#128): the settlement without a bank account and "Não cobrar", designed once by the Architect.

Rules linked, not copied: [finance, intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), [finance, sharing links](../../../backend/crates/finance/docs/sharing-links.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [planting expenses](../../../backend/crates/finance/docs/planting-expenses.md), [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [farming, costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md), [backend authorization](../../../backend/docs/authorization.md).

## Problem

The user (2026-12-11): sometimes the Cerealista pays the Fazenda's bills, and vice versa; sometimes the companies settle it between them, sometimes not; a "não cobrar" option is needed. Today the payment itself exists (#78), but the balance it creates can only be paid off by two unrelated ordinary settlements, one in each company; it can't be offset against balances going the other way, can't be waived, and there is no screen with the net position between the two companies.

Who has it: the owner (who decides whether to charge), the finance clerks of both companies (who launch and settle), the accountant (Lucro Real at the Cerealista).

## What exists and what is reused

| User's rule | Today (on main, finance docs) | This feature |
|---|---|---|
| R1 The expense is the company that used it | #78: company B pays **its own** payable with an account company A offered (`POST /intercompany-payments`); B's expense and category reports count it, A's don't; a manual payable of the Fazenda with a plantio counts in that plantio's cost ([planting expenses](../../../backend/crates/finance/docs/planting-expenses.md), [costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md)) | reused as is; per machine: Q-4 |
| R2 Payment from the payer's account; a receivable and a payable linked | #78 AC-4: A's `Out`, A's inter-company receivable, B's inter-company payable, one `IntercompanyPayment` linking them, system categories "Acerto entre companhias", left out of the reports | reused as is |
| R3a Settle by bank transfer | each company settles its own inter-company title by an ordinary settlement, separately (#78 OQ-1 default) | one linked operation (AC-6, Q-5) |
| R3b Offset against balances the other way | none; inter-company titles can't be offset (#78 AC-33) | new, on the shared no-bank mechanism (AC-7) |
| R3c "Não cobrar" | none | new, on the shared mechanism (AC-8) |
| R4 Partial settlement | an ordinary settlement may be partial | transfer, offset and waiver all partial (AC-9) |
| R5 Net position screen | `GET /intercompany-payments` lists the payments of the active company | new screen (AC-11) |
| R6 "Pago pela X, despesa da Y" in the same launch | two steps in B: register the payable, then pay it with A's offered account; cards are accounts of kind `Card` (#78 S2) | one step (AC-1 to AC-5) |
| Permissions and isolation | link and offers by owners of both; `shared_account:use` granted only by an owner; live shared-owner check; only names cross companies (#78 AC-2, AC-31, AC-32) | reused; who may offset or waive: Q-1 |

## Decisions (user, 2026-12-11)

| # | Decision |
|---|---|
| I-1 | The expense always belongs to the company that used it, even when the other paid. Example: Fazenda diesel paid from the Cerealista's Sicredi account is a Fazenda expense (it shows in the Fazenda's costs per talhão and safra), not a Cerealista expense. |
| I-2 | The payment comes out of the paying company's account, and the system creates an intercompany balance: a receivable on the payer's side and a payable on the other side, linked. |
| I-3 | The balance closes in three ways: (a) a bank transfer between the companies; (b) an offset against balances going the other way, on the same no-bank settlement mechanism as #126 and #128, designed once; (c) "Não cobrar": waive the balance, recorded with who decided, when and why; the expense stays in the company that used it. |
| I-4 | Partial settlement: settle part, waive part, leave the rest open. |
| I-5 | A screen or report with the net intercompany position: what each owes the other, open, settled, waived. |
| I-6 | When launching any bill or card purchase, "paid by company X, expense of company Y" is said in the same launch. |
| I-7 | Priority: with #126, right after #128 S0. |

## User stories

- **US-1** As a finance clerk, I want to launch a bill or a card purchase as "pago pela {X}, despesa da {Y}" in one step, so that the expense lands in the company that used it and the balance between the companies is created at once.
- **US-2** As the owner, I want to close a balance between the companies by transfer, by offset against the other direction, or by not charging it, wholly or in part, so that the books match what we agreed.
- **US-3** As the owner, I want one screen with the net position between the Fazenda and the Cerealista, with what is open, settled and not charged, so that I know who owes whom.

## Acceptance criteria

Texts users read are pt-BR. Money in cents in the API. "A" is the company whose account pays; "B" the company whose expense it is.

### S1. One launch: paid by A, expense of B (I-1, I-2, I-6)

- **AC-1** Given the Fazenda (B) linked to the Cerealista (A), with A's account "Sicredi" offered to B ([sharing links](../../../backend/crates/finance/docs/sharing-links.md)), when a member of B with `title:create`, `settlement:create` and `shared_account:use` launches a manual payable and sets "Pago por: Cerealista · Sicredi" with the payment date, then in **one** operation B's payable is registered (its category, payee, plantio as any manual payable) and paid by an inter-company payment as [#78 AC-4](shared-company-accounts.md) does: B's settlement of kind `intercompany`, A's `Out`, A's inter-company receivable and B's inter-company payable, linked. Either everything exists or nothing does; every check of the payment ([intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), "The register") applies before any write.
- **AC-2** (I-1, the user's example) Given AC-1 with "Diesel S10", R$ 8.000,00, payee the fuel station, plantio "Talhão 3 · Soja 2026/27", paid on 10/12/2026, then: the Fazenda's plantio cost grows by R$ 8.000,00 ([costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md)); the Fazenda's expense and category reports count R$ 8.000,00 as paid; the Cerealista's reports don't change; the Cerealista's Sicredi balance falls by R$ 8.000,00 ("Pagamento da Fazenda: Diesel S10"); the Cerealista has a receivable and the Fazenda a payable "Acerto entre companhias" of R$ 8.000,00, each naming the other company.
- **AC-3** Given A's card account (kind `Card`, #78 S2) offered to B, then a card purchase is launched the same way ("Pago por: Cerealista · Cartão"), the card's balance in A falls, the expense is B's.
- **AC-4** [pending Q-3] Given B's outgoing lançamento form (an expense with no payable), then "Pago por outra companhia" launches it as a payable already paid by AC-1, so the plantio and the reports behave as AC-2.
- **AC-5** [pending Q-2] The launch is made in B (the active company is the expense's); from A, a shortcut opens the launch in B for a user who is a member of B.

### S2. Closing a balance (I-3, I-4)

- **AC-6** (I-3 a) [pending Q-5 (a)] Given B's inter-company payable to A of R$ 8.000,00, when a member of B with `settlement:create` and `shared_account:use` records "Acerto por transferência" of R$ 3.000,00 on 15/12/2026 from B's account "Banco do Brasil" into A's account "Sicredi" (an account A offered to B for receiving), then in one operation B's account gets an `Out`, A's account an `In`, B's payable and A's receivable each a settlement of R$ 3.000,00, linked to each other; R$ 5.000,00 stays open on both. Until Q-5 is answered, each company records its own ordinary settlement, as today.
- **AC-7** (I-3 b) Given the Cerealista owing the Fazenda R$ 2.000,00 (an earlier payment the other way) and the Fazenda owing the Cerealista R$ 5.000,00, when [pending Q-1] records "Encontro entre companhias" of R$ 2.000,00, with the date of the agreement and a reason (required), then in one operation, with no account moving, each of the four inter-company installments involved (the pair of each direction) gets a settlement of the shared no-bank kind (#126) of R$ 2.000,00, linked by one record; the Cerealista owes nothing and the Fazenda owes R$ 3.000,00. Amount at most the open amount of every installment involved; date today or earlier and not in a closed period ([period close](period-close.md), #129).
- **AC-8** (I-3 c) Given an open inter-company balance, when [pending Q-1] chooses "Não cobrar", types the amount (at most what is open) and a reason (required: "Informe o motivo para não cobrar."), and confirms, then in one operation, with no account moving, A's receivable and B's payable each get a settlement of the shared "Não cobrar" kind for that amount, linked, recording who decided, when and why; both titles show "Não cobrado: R$ {valor} · {motivo} · {quem}, {data}". The expense stays B's: B's original settlement, its category, its plantio and its reports don't change (I-1). The same mechanism as #128 E-12.
- **AC-9** (I-4) Given the R$ 8.000,00 of AC-2, then R$ 3.000,00 by transfer (AC-6), R$ 2.000,00 not charged (AC-8) and R$ 3.000,00 left open is valid in any order; each step is refused above what is open ("O valor passa do que está em aberto.").
- **AC-10** [pending Q-6] Given an offset or a waiver, when it is reversed with a reason, then all its settlements in both companies are reversed together, audited in both; the titles open again. The payment of AC-1 can be reversed only after every settlement of its inter-company titles is reversed (#78 AC-10, unchanged).

### S3. The position (I-5)

- **AC-11** Given a member with `settlement:read` (and `shared_account:use` or an owner) in the active company, when they open "Acerto entre companhias", then for each linked company it shows "A {outra} deve à {esta}: R$ x", "A {esta} deve à {outra}: R$ y" and "Saldo: a favor da {companhia}: R$ z" or "Zerado", and three lists: open items (date, description of the original expense, amount, open), settled (by transfer or by encontro, with the date) and not charged (amount, who, when, reason), with a period filter. It is computed only from the active company's own inter-company titles and their settlements (which mirror the other side), so nothing of the other company crosses but names (#78 AC-2).
- **AC-12** Given the position, then it is exported in CSV; the company export carries the offsets and waivers with their reasons.

### Reports, audit, assistant, data

- **AC-13** Given an offset or a waiver of inter-company titles, then, as the inter-company titles today, they stay out of the category and expense reports and move no account; the accounts' statements and "Caixa" are unchanged; the accountant's answer (A-1) may change how a waiver is booked, never the expense of I-1.
- **AC-14** Given any write of S1 to S3, then it is audited in both companies, each copy with its own ids and the other company's name only; reasons are personal fields.
- **AC-15** Given the assistant, then each write is a preview and confirmation, with write consent on both companies (#78 Q9); closed until its enricher exists.
- **AC-16** Given the release, then no existing title, settlement, payment or transaction changes. Past expenses booked in the company that paid instead of the one that used them stay as they are (Q-7).

## Slices

| # | Slice | ACs | Depends on |
|---|---|---|---|
| S1 | One launch "pago pela X, despesa da Y" | AC-1 to AC-5 | #78 S1 on main; Q-2, Q-3 |
| S2 | Position screen | AC-11, AC-12 | nothing new (reads existing titles); shows waivers and offsets once S3/S4 exist |
| S3 | "Não cobrar" and offset | AC-7 to AC-10, AC-13 to AC-15 | the Architect's shared mechanism (#126, #128); Q-1, Q-6 |
| S4 | Transfer as one operation | AC-6 | Q-5 |

S2 is the thinnest useful slice: the user sees the net position from the payments already made.

## Out of scope

- Cost per machine (Q-4).
- Receiving money into the other company's account other than AC-6 (#78 U-1).
- Companies without a common owner; more than two companies in one offset.
- Any NF between the companies.

## Conflicts with module docs and specs (not settled here)

| # | Where | Today | This request |
|---|---|---|---|
| K-1 | [intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), "Indirect paths"; #78 AC-33 (security condition accepted by the Maestro) | inter-company titles can't be settled by a credit or a barter offset; their indirect paths are closed | an offset (AC-7) and a waiver (AC-8) settle them: the Architect and QA [Security] reopen it on the shared mechanism only |
| K-2 | #126 Out of scope | "offsets between two companies (inter-company payments, ADR 0025) are a separate concept" | the user wants one mechanism (I-3 b): #126 is noted accordingly |
| K-3 | #78 U-1 (user, 2026-11-11) | payments only; nothing is received into the other company's account | AC-6's one-operation transfer receives into A's account (Q-5) |
| K-4 | #78 OQ-1/U-5 | open with the default "ordinary settlements in each company"; S7 "only if OQ-1 asks" | I-3 answers OQ-1: this feature is #78's S7 |
| K-5 | `settlements_kind_check` (ADR 0025 Delta 11; #126 notes) | kinds `payment`, `offset`, (`credit`), `intercompany` | a "Não cobrar" kind, or the offset widened: the Architect, with #126 and #128 |
| K-6 | [farming, costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md) | costs per talhão and safra only; no machine | the user names "per machine" (Q-4) |
| K-7 | ADR 0025 (one operation writes in two companies only for the payment and its reversal) | — | offsets, waivers and the transfer write in both companies: the Architect (isolation, lock order) |
| K-8 | [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), inter-company categories left out of the reports | a waiver has no effect on any report | the accountant may require one (A-1) |

## Open questions (for the user)

- **Q-1: Who may record an offset or "Não cobrar" between the companies?** | Recommended: an owner of both companies, as for the link (#78 AC-8), with a required reason (a waiver is a decision to give money away between two legal persons) | Options: an owner of both / any member with `settlement:create` and `shared_account:use` in either company / a new owner-granted permission.
- **Q-2: May the launch be made from the paying company's screen?** | Recommended: no, it is made in the expense's company (each request writes in the active company; #78 already works so); from A a shortcut opens B for a user who is B's member | Options: only in B / from either company.
- **Q-3: An expense with no payable (an outgoing lançamento) paid by the other company.** | Recommended: the lançamento form's "Pago por outra companhia" registers it as a payable already paid (AC-1), so the plantio and reports work the same | Options: that / allow inter-company lançamentos as a new kind.
- **Q-4: "Costs per machine".** No machine exists in `farming` or `finance`. | Recommended: a separate backlog item; here the expense counts per talhão and safra through its plantio | Options: separate item / add a machine field to the launch now.
- **Q-5: The bank transfer as one linked operation.** | Recommended: (a) one operation in the paying company, choosing its account and an account the other company offered for receiving, which settles both titles; it widens #78 U-1 for this case | Options: (a) / (b) keep today's two ordinary settlements, one in each company.
- **Q-6: Reversing an offset or a waiver.** | Recommended: allowed with a reason, by the same people as Q-1, both companies together | Options: that / not reversible.
- **Q-7: Past expenses booked in the company that paid.** | Recommended: no change now; if the user wants them moved, a dry-run list and his OK, each by reversal plus new entry, never edit | Options: that / leave them.
- **Q-8: The inter-company titles are due on the payment date (#78 AC-5 assumption), so they all read as overdue.** | Recommended: the position screen shows them by date, without "vencido" | Options: no due date shown / a due date per company pair.

## For the accountant (through the user; doesn't block building)

- **A-1:** how to book a waived intercompany balance ("Não cobrar") with the Cerealista on Lucro Real: on the creditor's side (loss, expense, donation; deductible or not) and on the debtor's side (revenue from debt forgiveness; PIS/COFINS, IRPJ/CSLL).
- **A-2:** does an offset between the two companies need any document beyond the agreement, and how is it booked?
- **A-3:** do balances left open between the companies count as a loan (mútuo) subject to IOF or interest?
