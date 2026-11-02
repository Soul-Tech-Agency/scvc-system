# Contracts totals: sale, purchase, and the current situation

**Status:** specified; **not ready**, blocked by the user's answers Q-1 to Q-7 below (the criteria are written on my proposals and say so) · **Backlog:** #70 · **Modules:** `finance` (contracts; a read), frontend (contracts list, maybe the home) · **Company kinds:** `GrainMerchant` (both totals and the situation); `Farm` (sale contracts only, see AC-8) · **Input:** the user's request of 2026-11-02: "nos contratos eu quero que tenha o total dos contratos de venda, compra e como está a situação atual (se tem mais compra do que venda ou vice-versa)" · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md) (Contract, ContractLink, figures `delivered`, `fixed`, `covered`, `uncovered`, status `open`/`closed`), [harvest-position](harvest-position.md), [farm-vs-grain-merchant](farm-vs-grain-merchant.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation, needs a go · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Problem

The contracts list shows one contract per row. To know whether the company has promised more grain to buyers than it has contracted from producers (or the opposite), the owner adds the rows by hand. **[confirmed]** the user wants, in the contracts, the total of sale contracts, the total of purchase contracts, and the current situation: more purchase than sale, or more sale than purchase.

## How this relates to what exists

Three different questions already answer parts of it; this feature must not contradict them.

| Existing | Question it answers | Basis | Relation to this feature |
|---|---|---|---|
| **Coverage bar** (#63, [slice 1](contract-and-partner-improvements.md), board line "Contracts coverage as a progress bar", my discovery) | "How much of **this** sale contract is tied to purchase contracts?" | the explicit `ContractLink` (`covered` / `uncovered`) of one contract, in sacas | Per contract, by manual links. This feature is the **aggregate of all contracts**, with or without links. Different numbers are expected: a sale contract can be uncovered by links and still be offset by a larger purchase contract nobody linked. The two must be labeled so they are not confused. The board line stays as is (the bar is #63, ready, waiting for the designer); this feature is **not** that bar and does not change it. |
| **Posição da safra** (#21 [harvest-position](harvest-position.md), grain merchant) | "How much is still uncovered?" = sale contracts to deliver − (company's own stock + purchase contracts to receive); also bought/sold, prices, result | contracts **plus stock and deliveries**, per safra and product | This feature is the **contracts-only slice** of the same idea, without stock, prices or result, **in the contracts area**. Its "a entregar" and "a receber" figures must be the very same ones as AC-6 of the position (sale to deliver, purchase to receive), so the two screens agree; the position adds the stock. |
| **Posição da safra da fazenda** (#58 slice 2, [farm-vs-grain-merchant](farm-vs-grain-merchant.md) AC-9 to AC-11) | "How much of what I produced is still unsold?" | produced (colheitas) × sale contracts: Vendido em contrato, Fixado, A vender | The farm has **no purchase contracts** (#58 AC-4). For it, "total de venda" already exists in that position as "Vendido em contrato". No new situation for the farm unless Q-7 says otherwise. |

## Terms (from [contracts](../../../backend/crates/finance/docs/contracts.md))

- A contract is **open** or **closed** (`closed_at`), or **removed** (soft delete). There is **no** "cancelado" status; a contract that "ended" is closed, or has `delivered` = `quantity`.
- `quantity` is the contracted amount (stored in grams, shown in sacas with 2 places); `delivered` is what the purchases/sales not `Canceled` allocated to it brought; to deliver/receive = `quantity` − `delivered`.
- Every contract is for **one product and one safra**; links between contracts only exist inside the same product and safra. So a total across products or safras mixes things that never offset each other.

## Questions to the user (blockers)

| # | Question | Options and trade-off | My recommendation |
|---|---|---|---|
| **Q-1** | Unit of the totals | (a) sacas only; (b) sacas and R$; (c) tons. R$ of a `ToBeFixed` contract is unknown until fixed/delivered (partial, needs a "parcial" flag, as the position's margin); a total in R$ also mixes different prices. | **(a) sacas**; R$ later as its own slice if wanted. Sacas is what the position and the coverage use. |
| **Q-2** | Per what? | (a) general (all products and safras in one number); (b) per safra and product, grouped; (c) follows the list's filters (safra, product), grouped by safra/product when none is chosen. A general sum puts Soja and Milho together. | **(c)**: grouped per safra and product by default, the filters narrow it; never one number across different products. |
| **Q-3** | Which contracts enter | Real statuses are open, closed, removed. (a) open only (what is still to move); (b) open + closed, closed shown apart as "encerrados"; (c) include the ones already fully delivered. Removed never. | **Totals: open contracts only**; closed ones shown apart as history (their quantity, not in the situation). Delivered-in-full but still open count with remainder 0. |
| **Q-4** | Situation by quantity or value; on what | (a) on contracted `quantity` (total promised); (b) on what is **still to deliver/receive** (quantity − delivered); (c) in R$. (b) says "como está agora" and equals the position's figures. | **(b)**, with the contracted totals also visible. Not R$ (see Q-1). |
| **Q-5** | Where it appears | (a) top of the contracts list; (b) home ("Resumo"); (c) both. The home already has the "Contratos sem via assinada" card (#68). | **(a)** first; (b) as a follow-up card if the owner wants it without opening the list. |
| **Q-6** | Which company kinds | cerealista has both kinds; farm has only sale contracts. | **Cerealista: totals + situation. Farm: sale total only** (no situation, since there is no purchase side; the farm keeps its position from #58). |
| **Q-7** | Does the farm need a "situation" at all? | The farm's equivalent is produced × sold (already specified in #58 slice 2). | No new farm situation; it uses #58. Tell me if you want something else. |

## User stories

- As the owner of a cerealista, I want to see on the contracts the total of sale contracts and the total of purchase contracts, so that I do not add the rows by hand.
- As the owner of a cerealista, I want to see whether I have more purchase or more sale contracted right now, and by how many sacas, so that I know whether I still must buy or have grain without destination.
- As a farm owner, I want the total of my sale contracts of a safra on the contracts screen, so that I do not have to open the harvest position for it.

## Acceptance criteria (on the proposals above; they change if the answers change)

Example used below: cerealista, Soja 2025/26. Open sale contracts V1 3.500 sc (1.500 delivered) and V2 1.000 sc (0 delivered). Open purchase contract C1 1.500 sc (1.000 delivered), C2 2.000 sc (0 delivered). A closed purchase contract C3 800 sc (800 delivered). A removed sale contract V9 5.000 sc.

- **AC-1** Given the example, when the owner opens the contracts, then for Soja 2025/26 it shows "Contratos de venda: 4.500,00 sc" and "Contratos de compra: 3.500,00 sc" (open contracts only; C3 and V9 do not count).
- **AC-2** Given the example, then it also shows "A entregar nas vendas: 3.000,00 sc" (V1 2.000 + V2 1.000) and "A receber nas compras: 2.500,00 sc" (C1 500 + C2 2.000); these are the same figures as AC-6 of [harvest-position](harvest-position.md) for the same safra and product.
- **AC-3** Given the example, then the situation reads "Mais venda do que compra: faltam 500,00 sc" (3.000 − 2.500). Given 2.500 to deliver and 3.000 to receive, "Mais compra do que venda: 500,00 sc sem venda". Given equal, "Compra e venda equilibradas".
- **AC-4** Given the contracts list with a filter (safra, product, partner, status, broker, number, signed), when it changes, then the totals and the situation follow the filtered contracts of **all pages**, not only the page on screen. Given no product or safra filter, then the totals are shown per safra and product, never added across different products or safras.
- **AC-5** Given a contract is closed, removed, or registered/edited/closed after the screen was opened, then reloading the list recomputes the totals from the current data; a closed contract leaves the situation and the "a entregar/receber" figures (its history stays in the list).
- **AC-6** Given an open contract whose `delivered` exceeds its `quantity`, then its remainder counts as 0 and never reduces another contract's. **[assumption]** confirm against `contracts.md`; if over-delivery is impossible, the case does not exist.
- **AC-7** Given a `ToBeFixed` sale contract with part fixed, then the totals are in sacas and ignore pricing; fixing does not change them.
- **AC-8** Given a farm company, then it sees "Contratos de venda" (and "A entregar nas vendas") and no purchase total and no situation; given a cerealista, both sides and the situation.
- **AC-9** Given a member without `contract:read` (and not owner), then the totals are not shown and the API refuses the read as it does the list; another company's contracts never count; a product or safra of another company is a 404, as in the list.
- **AC-10** Given no open contract in the filter, then the panel says "Nenhum contrato aberto" with zero totals, never an error.
- **AC-11** Given the coverage bar (#63) in the same list, then the two use distinct labels: the bar speaks of "Coberto/Descoberto" by links; the totals speak of "Mais venda/Mais compra". The user-visible wording above is a proposal; the designer decides placement and final text (pt-BR).
- **AC-12** Opening the totals writes nothing and changes no record in production ([production data](../../../backend/docs/production-data.md)).

## Out of scope

- Totals or situation in R$, margin, average price (Q-1; the position holds the prices and the result).
- Stock in the situation (the position holds it).
- Changing the coverage bar, the links, or the harvest position.
- A farm's purchases (out of scope in #58).
- Export (CSV, PDF).

## Slices

| Slice | Delivers | State |
|---|---|---|
| 1 | AC-1 to AC-12 on the contracts list | **specified; not ready** until Q-1 to Q-7 are answered |
| 2 (optional) | the same on the home card (Q-5) | idea, after slice 1 |

## Left for the team

- Software Architect: where the aggregate is computed so it covers all pages and stays equal to the position's AC-6 figures (one definition, not two); whether it is a new read or part of the list.
- Product Designer: placement beside the coverage bar, the situation wording and states, phone layout.
- QA: a test with the example above and a cross-check with the harvest position.
