# Source of the grain on a sale contract (sócio or the company)

**Status:** discovery, not ready (blocking questions open) · **Company kinds:** `GrainMerchant` (proposal, Q-S7) · **Owner:** Product Owner (Bússola) · **Target path:** `docs/product/features/sale-grain-source.md` on `build/po-sale-grain-source` (from `build/first-round`)

## Problem

User, 2026-11-05: "quero que nos contratos seja possível eu escolher de onde vai sair o milho de venda, porque eu já adicionei os sócios, então o milho pode sair dos sócios ou da própria cerealista."

Today the sócios are registered in finance settings ([board-price-and-settings](../../../backend/crates/finance/docs/board-price-and-settings.md), `shareholder_ids`) only so their grain counts as "da casa" in the harvest position and receiving capacity. A sale contract has no notion of where its grain comes from: a weighing ticket's stock owner is its `Producer` participant (the company's own stock, or a partner), and an exit from a sócio's balance is a *withdrawal*, never a sale ([harvest-position](harvest-position.md)). So a sale delivered with a sócio's grain is not represented as a sale of that contract.

## Facts that constrain the answer (confirmed in the docs)

- The NF-e issuer is the company's single fiscal profile (one CNPJ or CPF per company, [fiscal profile](../../../backend/crates/fiscal/docs/profile-and-certificate.md)). Nothing in the system issues a note in a sócio's name.
- A ticket's stock owner comes from its `Producer` participant ([weighing stock](../../../backend/crates/weighing/docs/stock.md)); `own_stock` means the company.
- A producer's balance may go negative on ticket exits (ADR 0013), a company's own stock may not (it feeds the harvest closing sobra técnica). **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md)): the company's own grain stock may go below zero by a confirmed manual movement; its ticket exits still may not.
- Sócios' balances and the company's are both "da casa": the position and the capacity panel already sum them.

## User stories

- As the owner, I want to say on a sale contract that its grain comes from a sócio or from the company's own stock, so that the contract's delivery reduces the right balance.
- As the owner, I want to see on the contract how much was delivered from each source, so that I know what each sócio supplied.
- As a financial clerk, I want to know what a sócio is owed for grain delivered under a contract, so that I can settle with him.

## Proposed behaviour (all proposals until the user answers)

- **AC-1** Given a sale contract of a grain merchant, when it is created or edited, then the member may choose a *source of grain*: "Estoque da companhia" (default) or one sócio (a partner registered as sócio in the finance settings).
- **AC-2** Given a source chosen, when a delivery ticket is linked to the contract, then the ticket's stock owner is the source (the sócio, or the company's own stock) and that balance is the one reduced.
- **AC-3** Given a contract with source sócio Marco, then the delivery counts as a delivery of the contract (to deliver decreases, totals of [contracts-totals](contracts-totals.md) include it) and is not shown as a "retirada" in the harvest position.
- **AC-4** Given a source that is not a sócio of the company (a partner never registered, or a partner removed from the sócios after the contract), then 422 `invalid` on the source; a sócio removed later keeps the deliveries already made.
- **AC-5** Given a member of another company, a sócio of another company, or an id of another company, then 404 (company isolation).
- **AC-6** Given a source change on a contract with deliveries already made, then the deliveries keep their source; only later deliveries use the new one (Q-S2).
- **AC-7** Given a sócio's balance below the delivery, then the ticket is accepted with the "Saldo negativo" warning of ADR 0013 (Q-S5).
- **AC-8** Existing contracts keep "Estoque da companhia" as the source; nothing is migrated or recalculated.
- **AC-9** Every source change is audited with the contract, the old source and the new one.
- **AC-10** Only a `GrainMerchant` sees the field; a `Farm` does not (Q-S7). Visible wording in pt-BR: "Origem do grão", "Estoque da companhia".

## Open questions (recommended option first)

- **Q-S1 Level.** (a) per contract, with a split later (recommended: smallest slice, matches the user's words "nos contratos"); (b) per ticket/load; (c) several sources with quantities per contract. Trade-off: (b) and (c) cover mixed deliveries but add screens and reconciliation.
- **Q-S2 One source or a split.** (a) one source per contract, changeable for future deliveries (recommended); (b) fixed forever; (c) split by quantity between sócios and the company.
- **Q-S3 Whose stock leaves.** (a) the source's balance (the sócio's or the company's) (recommended: the user said the corn "sai dos sócios"); (b) always the company's, with a debt to the sócio.
- **Q-S4 NF-e issuer.** (a) the note is always issued by the company's CNPJ, even for a sócio's grain (recommended: the only issuer the system supports; the fiscal and tax consequence is for the accountant to confirm); (b) in the sócio's name, which needs a fiscal profile and certificate per sócio, a large change. Ask the accountant through the Maestro before building.
- **Q-S5 Negative balance.** (a) allowed with the ADR 0013 warning (recommended: same rule the user already chose for producers); (b) refuse when the sócio has too little.
- **Q-S6 What the sócio gets and when.** (a) no automatic financial entry in this slice: the sócio's delivery is shown in a report and the owner settles by hand (recommended: the user did not ask for money flows; avoids inventing a payable); (b) a payable to the sócio per delivery, at the contract price; (c) at the contract's end. Needs the user's rule on price and date.
- **Q-S8 Existing sócios not yet partners with balance.** Default: they appear in the list but a delivery with no balance follows Q-S5.
- **Q-S7 Company kinds.** (a) `GrainMerchant` only (recommended: sócios exist only there); (b) also `Farm`.

## Slices

1. **Source on the contract + stock owner on delivery** (AC-1 to AC-6, AC-8, AC-10): blocked on Q-S1 to Q-S4.
2. **Delivered per source on the contract and in the position** (AC-3, AC-9 and a column): after 1.
3. **Money owed to the sócio** (Q-S6): after the user answers; not specified.

## Dependencies

[contract-and-partner-improvements](contract-and-partner-improvements.md) (#71 multi-CNPJ: a contract with several buyers may mix sources, to define with Q-S1), [contracts-totals](contracts-totals.md), [harvest-position](harvest-position.md), ADR 0013, Architect on ticket-to-contract linking, accountant on Q-S4.

## Out of scope

Purchase contracts; a sócio's own sales in his name; the sócio's profit sharing.
