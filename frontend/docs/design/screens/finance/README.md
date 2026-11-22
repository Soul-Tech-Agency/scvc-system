# Finance screens: shared rules

Specs of `finance` (#9) screens. Contracts, fixations, and contract links (#10) are **not designed**, except what the purchase contract a fixar (#29) adds (`purchase-to-be-fixed.md`); where they will plug in is noted in each spec ("#10 seam"). API: `docs/architecture/wave-2-contract.md` section 6 and `backend/openapi.json`; rules: `backend/crates/finance/CLAUDE.md` and its `docs/stock-and-pricing.md`.

| Spec | Screens | Route (assumed, A2) |
|---|---|---|
| `titles.md` | contas a pagar e a receber: list, detail, manual title form | `/financeiro/titulos`, `/financeiro/titulos/[id]`, `/financeiro/titulos/novo` |
| `settlements.md` | baixas: list, register a baixa (dialog), estorno da baixa | `/financeiro/baixas` |
| `accounts.md` | contas e lançamentos: accounts, transactions, transfer between accounts | `/financeiro/contas`, `/financeiro/contas/[id]` |
| `purchases.md` | compras de grão: list, register, set the price of a pending purchase | `/financeiro/compras`, `/financeiro/compras/nova` |
| `sales.md` | vendas: list, detail, set buyer and price, cancel | `/financeiro/vendas` |
| `withdrawals.md` | retiradas: list, detail, fee, cancel | `/financeiro/retiradas` |
| `input-purchases.md` | compras de insumo: list, register, detail | `/financeiro/compras-de-insumo`, `/financeiro/compras-de-insumo/nova` |
| `board-prices.md` | lousa: prices in effect, history, new price | `/financeiro/lousa` |
| `freights.md` | fretes: list, register, edit, remove | `/financeiro/fretes` |
| `categories-report.md` | categorias and the report by category | `/financeiro/categorias`, `/financeiro/relatorio` |
| `purchase-to-be-fixed.md` | contratos de compra a fixar (#29): figures, overdue list, fixation, undo, close, delivery a fixar | `/financeiro/contratos`, `/financeiro/contratos/[id]` |
| `settings.md` | configurações do financeiro (markup, drying and cleaning fee) | `/financeiro/configuracoes` |

## Labels (`lib/finance-labels.ts`)

| Value | Label | Badge | Icon |
|---|---|---|---|
| title kind `payable` / `receivable` | A pagar / A receber | outline | `ArrowUpRight` / `ArrowDownLeft` |
| installment `open` | Em aberto | secondary | `Clock` |
| installment `partial` | Parcial | info | `CircleDashed` |
| installment `settled` | Paga (payable) / Recebida (receivable) | success | `CheckCircle2` |
| installment `overdue: true` (not settled) | Vencida (replaces Em aberto / Parcial) | destructive | `AlertTriangle` |
| title origin `manual` / `purchase` / `sale` / `fixation` / `withdrawal` / `freight` / `input_purchase` | Manual / Compra / Venda / Fixação (#10) / Retirada / Frete / Compra de insumo | text, link to the operation | |
| commercial status `pending` with a `contract_id` (a delivery a fixar, #29) | A fixar | warning | `Hourglass` |
| commercial status `pending` | Pendente | warning | `Hourglass` |
| commercial status `priced` | Com preço | success | `CheckCircle2` |
| commercial status `canceled` | Cancelada | muted | `Ban` |
| commercial status `reverted` | Desfeita, com baixa | warning | `Undo2` |
| input purchase `registered` / `canceled` / `reverted` | Registrada / Cancelada / Desfeita, com baixa | success / muted / warning | `CheckCircle2` / `Ban` / `Undo2` |
| account kind `bank` / `cash` | Banco / Caixa | outline | `Landmark` / `Wallet` |
| direction `in` / `out` | Entrada / Saída | text with sign (+/-) | |
| transaction origin `manual` / `settlement` / `transfer` | Manual / Baixa / Transferência | text, link | |
| category kind `expense` / `income` | Despesa / Receita | outline | |
| freight terms `cif` / `fob` | CIF (o vendedor paga) / FOB (o comprador paga) | outline | |
| freight method `per_km` / `per_ton` / `per_hour` / `fixed` | Por km / Por tonelada / Por hora / Valor fechado | text | |

"Desfeita, com baixa" (`reverted`) is the state the docs describe as "the title stays, for the user to settle by hand": the detail explains it (each spec) and links to the title. Statuses are the 6.3 pattern (icon + text). Labels are proposals; open with the user (Q2 extension).

## Conventions for every finance screen

- **Money** with `Money` / `MoneyInput` (5.9): integer cents, never floats. Prices per saca with `MoneyInput` suffix "/sc". Grain quantities: `QuantityInput unit="sc"` as primary input on commercial screens (purchases), kg shown live under it ("= 21.600 kg"), sent in grams; lists show sacas first and kg second (purchases, sales, withdrawals), which settles Q4 for finance screens only (stock screens keep kg first).
- **Value preview**: wherever a quantity meets a price, the computed value shows live under the inputs (5.2), computed with the API's rule (grams × price per saca / 60.000, integer math, half up) and labelled "Valor estimado"; the API's `value` is the authority after saving.
- **Periods**: finance date filters (`from`/`to` on `occurred_on`, `due_on`, `settled_on`, `purchased_on`, `sold_on`, `withdrawn_on`, the report) are **dates, both inclusive** (`YYYY-MM-DD`), unlike wave 1's date-time `[from, to)`. `PeriodFilter` in date mode (pattern 15.1). The lousa (`effective_at`) and freights use date-time `[from, to)`.
- **Names**: partners, products, harvests, accounts, categories, titles through `useEntityNames` (14.1), extended with `accounts`, `categories` (both small lists: fetched whole and cached) and `titles` (per id, Q42).
- **Operations follow the stock**: sales and withdrawals are never created in finance; purchases, sales, and withdrawals are never removed; a mistake is undone by reversing the movement in Estoque > Movimentos (`movements.md`, Estorno). Each operation's detail says so and links to its movement.
- **Generated titles**: purchases, sales, withdrawals, freights, and input purchases show their title (payable or receivable) in their detail. Finding it needs `GET /titles?origin=&origin_id=`, which the API lacks (Q44); until then the detail shows "Ver em Contas a pagar e a receber" linking to the list filtered by `origin` and the partner.
- **#10 seams**: `contract_id` on purchases and sales is always null in wave 2. Price sections are built so a third option "Contrato" can be added beside "Lousa" / "Preço digitado" without moving fields. The purchase side's "Contrato" option and the delivery a fixar are in `purchase-to-be-fixed.md`.
