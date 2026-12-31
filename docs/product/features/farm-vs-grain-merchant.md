# Farm vs grain merchant: what each company kind sees

**Status:** ready (slice 1, after the data check in AC-1; slice 2) · **Modules:** frontend only (`finance`'s and `procurement`'s screens, the menu); no backend change · **Company kinds:** `Farm`, `GrainMerchant` · **Rules:** [finance, company kinds](../../backend/crates/finance/docs/company-kinds.md), [Company kinds](../../backend/docs/authorization.md#company-kinds)

## Problem

The menu shows Lousa, Retiradas, grain Compras, Impostos retidos, the finance Configurações, and the harvest closing to every company. The user (2026-10-26): "A fazenda não tem retirada de taxa de secagem e nem lousa, certas coisas ali são somente do módulo Cerealista." A farm grows and sells its own grain, and that grain is at the cerealista, as the farm's balance there; the lousa, grain purchases, withdrawals, and their settings exist for grain a cerealista stores for third parties.

## Decisions (user, 2026-10-26, `docs/delivery/decisions.md`)

- Grain merchant only: lousa, grain purchases, the withdrawals' fee, purchase contracts (and contract links), taxes withheld (Funrural), the finance settings, the harvest closing, the receiving capacity (already).
- Withdrawals (user, 2026-12-29: "O certo era ser criado uma retirada"): grain of another owner that leaves a farm's stock is a withdrawal, so a farm sees them read-only, without the fee.
- Both: sale contracts (with fixations, brokers, quality standards), sales, purchase requests, and the rest of Financeiro, Fiscal, and the other groups.
- The farm keeps a read-only harvest position: produced × sold by contract. The balance at the cerealista is pending (see Open questions).
- A farm buying third parties' grain is out of scope.
- Restrict on the screens only for now; the API comes later (backlog #59).
- Before the frontend hides anything, query production for farms with lousa, grain purchases, or withdrawals recorded, and whether they affect balances or accounts; if any exist, tell the user before hiding.

## User stories

- As a farm's owner, I want a menu without the cerealista's features, so that I find my work and don't register things that don't apply to me.
- As a farm's owner, I want to see how much of a safra I produced and how much I already sold by contract, so that I know what is still to sell.

## Slices

| Slice | What | Status | Depends on |
|---|---|---|---|
| 1 | The menu and pages by kind (AC-1 to AC-8) | ready, after AC-1's check | the designer's navigation update |
| 2 | The farm's read-only harvest position (AC-9 to AC-11) | ready | slice 1 (the same entry); the designer's screen spec |

## Acceptance criteria

- **AC-1** Given production, before slice 1 is released, then a query counts, per farm company, its lousa entries, grain purchases, withdrawals, purchase contracts, taxes withheld, harvest closings, and stored finance settings, and whether those purchases and withdrawals have titles or settlements (they change accounts and balances); when any count is above 0, the user is told and decides before anything is hidden ([production data](../../backend/docs/production-data.md)).
- **AC-2** Given a farm company, then the sidebar has no Lousa, Impostos retidos, Configurações (Financeiro), or Capacidade de recebimento; and opening `/comercial/lousa`, `/financeiro/impostos-retidos`, `/financeiro/configuracoes`, `/comercial/fechamentos-de-safra/...`, or the grain purchases' pages (`/comercial/compras`, `/comercial/compras/nova`, `/comercial/compras/{id}`) by address shows the "not available" state without calling the API.
- **AC-3** Given a farm member with `purchase_request:read`, then "Compras" opens the purchase requests (`/comercial/compras/pedidos`) with no tab bar, and every request page works as today; one without it doesn't see "Compras".
- **AC-4** Given a farm company, then Contratos lists and registers only sale contracts: no kind choice ("Compra" absent), no purchase-contract filter, no contract links; a purchase contract opened by address shows the "not available" state.
- **AC-5** Given a farm company, then Vendas, Padrões de classificação, Comissões, and the rest of Financeiro and Fiscal stay as today.
- **AC-6** Given a farm company, then the permissions matrix (members, integration keys) doesn't offer `board_price`, `purchase`, `withholding_tax`, `receiving_capacity`, or `harvest_closing` resources, and of `withdrawal` offers only "Ver"; a permission already granted stays stored and unchanged.
- **AC-7** Given a grain merchant company, then everything above stays as today.
- **AC-8** Given a farm company, then no data is changed or deleted: the routes still answer both kinds; only the screens hide.
- **AC-9** Given a farm with colheitas of "Soja 2025/26" totaling 12.000 sacas (peso final) and two sale contracts of that safra of 5.000 and 3.000 sacas, one `Fixed` and one a fixar with 1.000 fixed, when it opens "Posição da safra" for that safra, then it sees Produzido 12.000 sacas, Vendido em contrato 8.000, Fixado 6.000, A vender 4.000, with no purchases, average prices, balances per owner, sobra, or "Fechar safra" ([The farm's harvest position](../../backend/crates/finance/docs/harvest-position.md#the-farms-harvest-position)).
- **AC-10** Given contracts above the production, then A vender shows the excess as "Vendido acima do produzido: {n} sacas".
- **AC-11** Given a farm member without `field_cost:read` (not owner), then the produced figure is unavailable and the contracts still show; without `contract:read`, the opposite; without both, the entry is hidden.
- **AC-12** Given a farm, when grain of another owner leaves its stock, then "Retiradas" lists it and its page says whose grain left, how much passed his balance, and that reversing the movement undoes it, with no fee, value, "Definir taxa", "Não cobrar", or notice about the missing fee; one with a bill shows the way to it.

## Out of scope

- Enforcing the restriction in the API (backlog #59), except for the withheld taxes, enforced since 2026-12-29 (user).
- A farm buying third parties' grain.
- The farm's balance at the cerealista (backlog #61, Pending in `finance`).
- Barter, a sale contract paid in inputs (backlog #60).

## Open questions

1. ~~The farm's balance at the cerealista~~: resolved 2026-10-27, option (a), a link between companies set by the owner; specified in [farm-balance-at-grain-merchant](farm-balance-at-grain-merchant.md) (#61).
