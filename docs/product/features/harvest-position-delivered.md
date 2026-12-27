# "Entregue" apart from "A entregar" in the farm's harvest position (backlog #114)

**Status:** specified; blocked by Q1 and Q2 · **Track:** Normal (a read-only screen) · **Modules:** frontend (`finance`'s farm screen); no backend change on the recommended answers · **Company kinds:** `Farm` · **Rules:** [finance, The farm's harvest position](../../../backend/crates/finance/docs/harvest-position.md#the-farms-harvest-position), [Contract](../../../backend/crates/finance/docs/contracts.md#contract) (`delivered`, `closed_at`) · **Screen:** [harvest-position-farm](../../../frontend/docs/design/screens/finance/harvest-position-farm.md); parent spec: [farm-vs-grain-merchant](farm-vs-grain-merchant.md) (slice 2)

## Problem

The farm's owner sees one number, "Vendido em contrato", and can't tell what already left from what he still has to deliver; a contract closed short keeps looking like grain he owes. Decided by the user (2026-11-27, row P-057): the position separates "Entregue" from "A entregar", and a closed contract never inflates "Vendido em contrato" as still to deliver.

## What happens today

| Where | Today |
|---|---|
| `soldGrams`, `frontend/src/features/finance/lib/farm-position.ts` | "Vendido em contrato" sums the whole `quantity` of every sale contract of the safra, open or closed |
| `farm-harvest-position-page.tsx` (`frontend/src/features/finance/components/`) | four cards (Produzido, Vendido em contrato, Fixado, A vender) and a table with Comprador, Contrato, Quantidade, Fixado; nothing on deliveries, and no mark on a closed contract |
| `GET /contracts` (`ContractData`), read by `api/farm-position.ts` | already answers `delivered`, `status`, `closed_at`, and `over_delivered`: no new route or field is needed |
| The contract's page (`contract-page.tsx`, "Andamento") | already shows a farm "Entregue" and "Falta entregar" from the same `delivered` |
| The grain merchant's position | `to_deliver` already leaves closed contracts out ([The position](../../../backend/crates/finance/docs/harvest-position.md#the-position)) and has no screen: **nothing to change** |

**The limit of `delivered` on a farm.** It sums the sales allocated to the contract, and a farm's sale is born only from an exit of its own stock (`finance`, Applying a movement). A colheita never moves the stock ([harvest records](../../../backend/crates/farming/docs/harvest-records.md)), and a load that leaves from the cerealista is recorded in the cerealista's company. For those loads "Entregue" stays 0 in the farm: this is Q1.

## User stories

- As a farm's owner, I want to see how much of what I sold was already delivered and how much is still to deliver, so that I plan the loads.
- As a farm's owner, I want a closed contract to stop counting as grain to deliver, so that I don't hold grain for a contract that ended.

## Acceptance criteria

Example, Soja 2025/26: Produzido 12.000 sc. Contract 004/2026: open, 5.000 sc, 2.000 delivered. Contract 005/2026: closed, 3.000 sc, 2.500 delivered.

Decided:

- **AC-1** Given the example, then the page shows "Entregue" 4.500 sc and "A entregar" 3.000 sc as two figures: the closed contract's 500 undelivered sacas are not in "A entregar".
- **AC-2** Given an open contract of 1.000 sc with 1.200 delivered, then it adds 1.200 to "Entregue" and 0 to "A entregar", and never reduces another contract's rest.
- **AC-3** Given a removed contract, then it counts in no figure (as today).
- **AC-4** Given the contracts' table, then each row has "Entregue" and "A entregar", and a closed contract shows the badge "Encerrado" and "—" in "A entregar". On a 360 px phone the same values come as labeled lines.
- **AC-5** Given a member without `contract:read`, then "Entregue" and "A entregar" show "—" with "Você não tem permissão para ver os contratos.", as "Vendido em contrato" does.
- **AC-6** Given more than one page of contracts, or one repeated between pages, then each counts once (as today).
- **AC-7** "Produzido" and "Fixado" don't change.

On the recommended answers, **not decided**; built only after Q1 and Q2:

- **AC-8** (Q1, a) "Entregue" is the contracts' `delivered`, equal to the one on each contract's page; the card's note reads "vendas lançadas nos contratos", and below the cards: "Cargas que saíram direto da cerealista só entram em «Entregue» quando a venda é lançada nesta fazenda."
- **AC-9** (Q2, a) Given the example, then "Vendido em contrato" stays 8.000 sc and "A vender" 4.000 sc, and the page says "Encerrado sem entregar: 500,00 sacas"; without a closed contract short of its quantity, that line isn't drawn.

## Texts (pt-BR)

| Place | Text |
|---|---|
| Cards | "Entregue"; "A entregar", note "contratos abertos" |
| Table | columns "Entregue" and "A entregar"; badge "Encerrado" |
| Page description | "Quanto você colheu, quanto já vendeu em contrato, quanto já entregou e quanto falta entregar e vender." |

## Slices

| Slice | What | Needs |
|---|---|---|
| 1 | The two figures, the table's columns, the badge, and the closed rest (every AC), in one delivery | Q1 and Q2; the designer updates `harvest-position-farm.md` (six figures instead of four; its question 2 is answered here) |

The rest per contract already exists as `toDeliverOf` (`contract-select.tsx`); the new rule is only that a closed contract has none.

## Existing production data

Read-only: no migration, no write, no record changes. The figures come from the same contracts, computed when the page opens.

## Out of scope

- Registering deliveries, or a new way to create a sale in the farm.
- Reading the cerealista's tickets into the farm's contracts (Q1, option b).
- The grain merchant's position, the closing, and the contracts' totals panel.
- Reopening or changing closed contracts.

## Open questions

1. **Q1. Where does "Entregue" come from?**
   - (a) The sales recorded on the farm's contracts, the number each contract already shows. Ready at once, but loads that left straight from the cerealista stay out until someone records the sale in the farm. **Recommended**, with the notice of AC-8.
   - (b) The cerealista's tickets, through the link between the companies (#61). Automatic, but a new backend feature with its own rules (which load belongs to which contract); this item waits for it.
2. **Q2. A contract closed short: does the undelivered part leave "Vendido em contrato"?**
   - (a) It stays in "Vendido em contrato" and appears apart, as "Encerrado sem entregar". "A vender" doesn't grow. **Recommended**: while deliveries may be missing (Q1), removing it could show as free to sell grain that already left.
   - (b) It leaves: a closed contract counts only what was delivered. In the example, Vendido 7.500 and A vender 4.500. Right only when every delivery is recorded; "Fixado" would need the same cut.
