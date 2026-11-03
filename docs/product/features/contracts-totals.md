# Contracts totals: sale, purchase, and the current situation

**Status:** **ready** (slice 1; all questions answered by the user on 2026-11-02, see Decisions) · **Backlog:** #70 · **Modules:** `finance` (contracts; a read), frontend (contracts list and home) · **Company kinds:** `GrainMerchant` (totals and situation); `Farm` (sale contracts only, AC-14) · **Input:** the user's request of 2026-11-02: "nos contratos eu quero que tenha o total dos contratos de venda, compra e como está a situação atual (se tem mais compra do que venda ou vice-versa)" · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md) (Contract, ContractLink, figures `delivered`, `fixed`, `effective_price`, status `open`/`closed`), [harvest-position](harvest-position.md), [farm-vs-grain-merchant](farm-vs-grain-merchant.md)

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

## Decisions

All by the user, 2026-11-02 (the Maestro logs them in `docs/delivery/decisions.md`).

| # | Topic | Decision |
|---|---|---|
| Q-1 | Unit | **Sacas.** |
| Q-2 | Grouping | **Separated by safra** ("por enquanto"). Inside a safra, one block **per product**: sacas and reais of different products are never added into one number, and the situation is per product, because a purchase of Soja cannot offset a sale of Milho. **[assumption]** this is what "separado por safra" means for a safra with two products; if the user wants one number per safra across products, it is a short follow-up question. |
| Q-3 | Which contracts | **Open and closed both.** (what shows follows the Situação filter, AC-17) Open ones make the situation and the "a entregar/receber"; closed ones are shown apart as "Encerrados" (their contracted quantity and value), outside the situation. Removed never count. |
| Q-4 | Situation basis | **All three**, side by side: (1) on the **contracted** quantity, (2) on what is **still to deliver or receive**, (3) in **R$**, with the part of contracts "a fixar" shown as partial. |
| Q-5 | Where | **Both**: the contracts list and a card on the home ("Resumo"). |
| Q-6 | Company kinds | Cerealista: totals and situation. Farm: the sale total only. |
| Q-7 | Farm situation | None of its own; the farm keeps the harvest position (#58). |

**R$ rule [proposal inside the decision, for the Architect to confirm]:** the value of a quantity is that quantity × the contract's `effective_price` (`Fixed`: its price; `ToBeFixed`: average of its fixations (sale) or of its purchases (purchase)), counted **only for the part that has a price**: a `Fixed` contract, all of it; a `ToBeFixed` sale contract, its fixed part (to deliver: fixed − delivered, not below 0); a `ToBeFixed` purchase contract, only what was delivered (nothing to receive is priced, since each purchase takes the lousa on its day). The rest is shown as "{n} sc sem preço" and the R$ figure is labeled **parcial**. Gross values, as in the position: no Funrural, freight, drying, or commissions.

## User stories

- As the owner of a cerealista, I want to see on the contracts the total of sale contracts and the total of purchase contracts, so that I do not add the rows by hand.
- As the owner of a cerealista, I want to see whether I have more purchase or more sale contracted right now, and by how many sacas, so that I know whether I still must buy or have grain without destination.
- As a farm owner, I want the total of my sale contracts of a safra on the contracts screen, so that I do not have to open the harvest position for it.

## Acceptance criteria

Example used below: cerealista, safra Soja 2025/26, product Soja. Open sale contracts V1 3.500 sc at R$ 120,00 `Fixed` (1.500 delivered) and V2 1.000 sc `ToBeFixed` (600 fixed at R$ 118,00, 0 delivered). Open purchase contracts C1 1.500 sc at R$ 115,00 `Fixed` (1.000 delivered) and C2 2.000 sc `ToBeFixed` (0 delivered). A closed purchase contract C3 800 sc (800 delivered, average R$ 114,00). A removed sale contract V9 5.000 sc.

- **AC-1** Given the example, when the owner opens the contracts list, then for Soja 2025/26 it shows "Contratos de venda: 4.500,00 sc" and "Contratos de compra: 3.500,00 sc" (open contracts; C3 and V9 do not count), and apart "Encerrados": "Compra: 800,00 sc", "Venda: 0,00 sc".
- **AC-2** Given the example, then "A entregar nas vendas: 3.000,00 sc" (V1 2.000 + V2 1.000) and "A receber nas compras: 2.500,00 sc" (C1 500 + C2 2.000); the same figures as AC-6 of [harvest-position](harvest-position.md) for the same safra and product.
- **AC-3** Situation on the **contracted** quantity: given the example, "Mais venda do que compra: 1.000,00 sc" (4.500 − 3.500). Given purchase above sale, "Mais compra do que venda: {n} sc"; given equal, "Compra e venda equilibradas".
- **AC-4** Situation on **to deliver/receive**: given the example, "Mais venda do que compra: faltam 500,00 sc" (3.000 − 2.500); with more to receive than to deliver, "Mais compra do que venda: {n} sc sem venda"; equal, "Equilibrado".
- **AC-5** Situation in **R$** (user decision A, 2026-11-03): given the example, the R$ base shows the **sale value and the purchase value side by side, with no difference line**: contracted sales are V1 3.500 × 120,00 = R$ 420.000,00 plus V2's fixed 600 × 118,00 = R$ 70.800,00, so R$ 490.800,00 with "400,00 sc sem preço"; contracted purchases are C1 1.500 × 115,00 = R$ 172.500,00 plus C2's delivered 0, so R$ 172.500,00 with "2.000,00 sc sem preço". Each value is marked **parcial** while any part is unpriced (no mark when all is priced). The same two values exist for the to-deliver/receive base by the R$ rule (a sale value and a purchase value, side by side). No R$ difference or "Mais venda/Mais compra" verdict is shown in R$, because the two prices cover different quantities; the difference is shown **only in sacas** (AC-3, AC-4).
- **AC-6** Given the three bases, then each is its own line with its own label ("sobre o contratado", "sobre o que falta entregar/receber", "em R$"); none replaces another. The two sacas bases carry the verdict (more sale or more purchase, AC-3, AC-4) and may point in different directions; the R$ base carries two values and no verdict.
- **AC-7** Given a safra with two products (Soja and Milho), then the safra shows one block per product with its own totals and situation, and no number adds the two products or lets one offset the other. Given two safras, they are separate groups.
- **AC-8** Given the contracts list, when **any** of its filters changes (safra, product, partner, **Tipo**, **Pagamento**, **Situação**, broker, number, signed; user decision C, 2026-11-03: what is filtered is what is summed), then the totals and the situations follow the filtered contracts of **all pages**, not only the page on screen. Without a filter, every safra with contracts is shown. Consequences: (a) with **Tipo** = Venda or Compra only that side is summed, so there is no situation (it needs both sides) and the panel says "Situação indisponível com o filtro de tipo"; (b) **Pagamento** narrows both sides and the situation is computed on what remains; (c) a situation computed under a narrowing filter is that of the filtered contracts, not of the company.
- **AC-9** Given a contract changes (registered, closed, quantity edited, fixed, delivered) and the list is reloaded, then the figures are recomputed from current data; a closed contract leaves the situation and the "a entregar/receber" and moves to "Encerrados".
- **AC-10** Given an open contract whose `delivered` exceeds its `quantity`, then its remainder counts 0 and never reduces another contract's. **[assumption]** confirm against `contracts.md`.
- **AC-11** Given the home ("Resumo"), when a member who can read contracts opens it, then a card "Contratos: compra e venda" shows, per safra with open contracts and per product, the situation on to deliver/receive in sacas (AC-4) and a way to the list already filtered by that safra; given none, the card says "Nenhum contrato aberto" **[designer's call: hide or show]**; given a member who cannot read contracts, no card and the page keeps its behavior. The card lists a limited number of safras; how many and the order are the designer's.
- **AC-12** Given a member without `contract:read` (and not owner), then no totals and no card, and the API refuses the read as it does the list; another company's contracts never count; a safra or product of another company answers 404 as in the list.
- **AC-13** Given no contract in the filter, then the panel says "Nenhum contrato" with zero totals, never an error.
- **AC-14** Given a farm company, then it sees "Contratos de venda", "A entregar nas vendas", their R$ (AC-5 rule) and "Encerrados" for sale, and **no** purchase total and no situation, in the list and in the home card; given a cerealista, everything above.
- **AC-15** Given the coverage bar (#63) in the same list, then the labels differ: the bar speaks of "Coberto/Descoberto" by links, the totals of "Mais venda/Mais compra"; the totals do not read or change `covered`/`uncovered`. Final wording and placement are the designer's (pt-BR).
- **AC-16** Opening the list or the home writes nothing and changes no record in production ([production data](../../../backend/docs/production-data.md)).
- **AC-17** (D-2, **Situação** filter, decided by the PO under decision C) The sections follow the filter: **Abertos** shows the open figures and the situation only; **Encerrados** shows only the "Encerrados" lines and no situation (nothing open is counted); **Todos** shows both. No exception to AC-8: closed contracts are summed only when the filter lets them in. Given only closed contracts match with "Abertos", the group says "Nenhum contrato aberto" and shows no closed lines. AC-1's "Encerrados" lines therefore appear with **Todos** or **Encerrados**; the list's default Situação decides whether they show on arrival, and the Designer picks whether the default stays "Abertos" (design reading differs, see below).

## Interpretation notes (PO, 2026-11-03, answering the designer's D-2 to D-4 on `build/contracts-totals-design` @ 0da323d)

- **D-2** Strict reading of decision C, AC-17 above. This **differs from the design**, which shows "Encerrados" also under "Abertos"; the design drops that case. Trade-off: with the default "Abertos" the closed history is one filter click away (Todos), but the rule has no exception. If the user prefers closed lines always visible, it is a short follow-up.
- **D-3** AC-5 means two R$ values per side (contracted and to deliver/receive), side by side, **no difference line** (decision A). The design's two differences in R$ are dropped; the difference stays in sacas.
- **D-4** Kept: one number per product inside a safra (Q-2 assumption). Not contradicted by the user; if he wants one number per safra across products, only the grouping changes.
- **B** (decision, not a spec change here): the harvest position (#21/#58) adopts the same aggregate in a separate commit with an equivalence test; the spec's AC-2 already requires equal figures.

## Out of scope

- Margin, average price, and the result (the position holds them); net values after taxes, freight, drying or commissions.
- Stock in the situation (the position holds it).
- Changing the coverage bar, the links, or the harvest position.
- A farm's purchases (out of scope in #58).
- Export (CSV, PDF).

## Slices

| Slice | Delivers | State |
|---|---|---|
| 1 | AC-1 to AC-10, AC-12 to AC-16: the totals and the three situations on the contracts list | **ready** |
| 2 | AC-11: the home card | **ready**, after slice 1's read (same figures) |

## Left for the team

- Software Architect: where the aggregate is computed so it covers all pages and stays equal to the position's AC-6 figures (one definition, not two); whether it is a new read or part of the list.
- Product Designer: placement beside the coverage bar, the situation wording and states, phone layout.
- QA: a test with the example above (including the partial R$) and a cross-check with the harvest position; confirm the R$ rule and AC-10 with the Architect.
