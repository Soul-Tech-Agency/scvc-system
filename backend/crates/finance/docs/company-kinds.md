# Company kinds: what a farm and a grain merchant see

`finance` serves both company kinds (`COMPANY_KINDS = [Farm, GrainMerchant]`), so every route answers both, except the routers of the service contracts (#84), the sócio's position, and the withheld taxes (below). Some of its features are a cerealista's: they exist for grain stored for third parties, priced by the lousa and charged by drying fees. A farm grows and sells its own grain, and that grain is at the cerealista, as the farm's balance there (see `crates/farming/docs/harvest-records.md`). Decided by the user, 2026-10-26; spec: `docs/product/features/farm-vs-grain-merchant.md` (at the repository root).

**For now, only the screens restrict** (as with the receiving capacity), except those three routers and the taxes of a farm's purchase: the menu hides the entry and its pages show the "not available" state without calling the API. The routes and the usecases don't change, and usecases never check the kind, those of purchases excepted (see Company kinds in `backend/docs/authorization.md`). Enforcing it in the API, with the permission matrix by kind, comes later (backlog #59).

| Feature | Topic file | `Farm` | `GrainMerchant` | Why |
|---|---|---|---|---|
| Lousa (`BoardPrice`) | `docs/board-price-and-settings.md` | no | yes | the price the warehouse posts to buy producers' grain and to sell grain to a producer who withdraws |
| Grain purchases (`Purchase`) | `docs/purchases-sales-withdrawals.md` | no | yes | a purchase is a producer's grain already in the company's warehouse, priced by the lousa or a purchase contract |
| Withdrawals (`Withdrawal`) | `docs/purchases-sales-withdrawals.md` | read-only, without the fee | yes | a producer taking his stored grain and paying the drying and cleaning fee; on a farm, see A farm's withdrawals |
| Finance settings (`Settings`): every field | `docs/board-price-and-settings.md` | no | yes | the withdrawal markup and the drying and cleaning fee serve withdrawals; the sócios serve only the receiving capacity and the harvest position; the payment terms, the receiving capacity and the due date of a bill without a contract, which in a farm that never set them is the operation's day |
| Taxes withheld (Funrural and others) | `docs/withholdings.md` | no | yes | the buyer of a producer's grain withholds them; a farm selling its grain is withheld from, it doesn't withhold; enforced in the API too (user, 2026-12-29): `app` mounts `finance::withholdings_router` with `finance::WITHHOLDING_COMPANY_KINDS = [GrainMerchant]`, so every route of `docs/withholdings.md` answers a farm 404 (see A farm's withheld taxes) |
| Purchase contracts | `docs/contracts.md` | no | yes | a contract with a producer for grain he stores and sells to the company |
| Sale contracts, their fixations, quality standards, and brokers | `docs/contracts.md`, `docs/quality-standards.md`, `docs/brokerage.md` | yes | yes | a farm sells its harvest by contract, often through a broker |
| Contract links (purchase × sale) | `docs/contracts.md` | no | yes | they need a purchase contract |
| Sales (`Sale`) | `docs/purchases-sales-withdrawals.md` | yes | yes | an exit from the company's own stock: a farm has them only for grain in its own stock (its own silo) |
| Company withdrawals (`CompanyWithdrawal`) | `docs/purchases-sales-withdrawals.md` | yes | yes | its own grain that left without a buyer, from a canceled sale; the farm's screen shows no cost, because a farm buys no grain |
| Harvest position | `docs/harvest-position.md` | read-only farm version | yes | the farm's version is produced × sold by contract; see The farm's harvest position in that file |
| Harvest closing ("Fechar safra") | `docs/harvest-position.md` | no | yes | it keeps a warehouse's figures and the sobra técnica |
| The permission "Negociar preço" (`price:negotiate`, #97) | `docs/routes-and-permissions.md` | no | yes | it is about the lousa, in purchases, their fixações, and the harvest closing |
| Receiving capacity | `docs/receiving-capacity.md` | no | yes | third parties' grain at the lousa |
| Service contracts (cleaning and drying, #84) | `docs/service-contracts.md` | no | yes | a warehouse cleaning and drying a client's grain; unlike the rows above, enforced in the API too: `app` mounts each `finance` router through its per-router company-kind gate (`company_kind::serving`), and mounts `finance::service_contracts_router` with `finance::SERVICE_COMPANY_KINDS = [GrainMerchant]`, so every service route answers a farm 404 (S15; ADR 0034 D2) |
| Accounts, lançamentos, payables and receivables, categories and their report, input purchases, freight, commissions, payments to employees | the other topic files | yes | yes | every company's money |

- **A farm buying third parties' grain is out of scope** (decided by the user): in this system, a company that buys and stores grain of others is a grain merchant.
- Grain purchase requests (`procurement`) serve both kinds: hiding the grain purchases from a farm never hides its purchase requests.

## A farm's withdrawals

When grain of another owner leaves a farm's stock, a withdrawal is created, as in a cerealista (user, 2026-12-29: "O certo era ser criado uma retirada"). The farm's screens show it read-only: whose grain left, how much passed his balance, and how to undo it (reversing the movement cancels the withdrawal). "Definir taxa", "Não cobrar", the link to a sócio's contract, and the permission `withdrawal:update` stay a cerealista's. A withdrawal that has a bill still shows the way to it.

The usecase doesn't check the kind: a farm with a `drying_cleaning_fee_per_sack` stored from before its Settings page was hidden still charges it on each new withdrawal. **[pending, the user]** whether a farm ever charges this fee.

## A farm's withheld taxes

A farm can't register, read, or change a tax, a producer's setting, or a competence (404 `not_found`, "route"). Nothing stored changes: taxes, producers' settings, purchases, months, and their payables of a farm that already has them stay as they are, its payables are still seen and paid in Contas a pagar, and the export still carries them.

The purchases' routes serve both kinds, but a farm withholds nothing on a new purchase, even with an active tax `withheld_by_default` from before (see Routes in `docs/withholdings.md`).
