# Transfers and reversals

## Transfer purposes

A transfer inside one company says why the stock changes owner or harvest, so `finance` never guesses it from the lines.

| Purpose | Business term (pt-BR) | Origin line → destination line | For `finance` |
|---|---|---|---|
| `Purchase` | Compra | a partner → the company's own stock, in the same harvest; only from `finance` (see Purchases in `docs/tickets-and-purchases.md`) | the company buys that grain from the partner |
| `Sale` | Venda | the company's own stock → a partner, in the same harvest | the company sells that grain to the partner |
| `Correction` | Correção | any owner and harvest → another owner, another harvest, or both | neither: it fixes stock recorded under the wrong owner or harvest |
| `DebtWaived` | Dívida de grão não cobrada | the company's own stock → a partner, in the same harvest; only with origin `GrainDebtAction` (the waive of a grain debt, ADR 0046 D3.4); `POST /movements` refuses it ("Use a tela Dívidas de grão para esta operação.") | nothing: no sale and no title |

A purpose whose lines don't match its row is `DomainError::Invalid` with field `transfer_purpose`. Inside one company, a transfer's two lines always differ in owner, harvest, or both.

## Reversing a movement

A `Purchase` or `Sale` transfer, an input purchase's entry, or a manual `Exit`, `Loss` or `Adjustment` (ADR 0032), registered by mistake or superseded, is undone with `ReverseMovementUseCase` (`POST /movements/{id}/reverse`):

- Only for a `Transfer` with purpose `Purchase` or `Sale`, an `Entry` with origin `InputPurchase`, or an `Exit`, `Loss` or `Adjustment` with origin `Manual` (`Movement::is_manual_stock_change`), that wasn't reversed yet. Otherwise it is `movement_not_reversible` with `error.reason` (`Movement::reversibility`): `already_reversed` "Este movimento já foi estornado.", `is_reversal` "Um estorno não pode ser estornado.", or `not_reversible` "Este movimento não pode ser estornado." (a manual entry, a manual transfer, `Correction` included, and the origins ticket, field application and harvest closing). A `Correction` is undone with another `Correction`, a ticket's movement through `weighing`, and a field application's exits through `farming` (see Field applications in `docs/tickets-and-purchases.md`).
- It registers a `Reversal` with origin `Reversal(movement_id)`, the reversed movement's lines with their signs flipped (each line keeps its product, owner and line `harvest_id`, so grain returns to the harvest it left), at the reversed lines' known costs, and `occurred_at` = now. `used_in_harvest_id` is never copied: the harvest costs net a reversal through its link to the original (`used_in`), and the field is allowed only on an exit or a loss. The optional body `reason` is stored on the reversal under the movement reason rule (trimmed, blank is none, at most 200 characters, no control characters; otherwise `invalid` on `reason`); it is accepted on every reversal. For an input purchase's entry, it does so for every entry of that purchase, in one transaction (see Input purchases in `docs/tickets-and-purchases.md`). If a balance no longer has the quantity (e.g., the company already sold the grain it bought), it is `insufficient_stock`, and nothing is written.
- `finance` then cancels the purchase, the sale, or the input purchase and removes its title; if the title already has settlements, it keeps both, marked `Reverted`. To undo a purchase already paid, remove the settlement first (estorno da baixa), then reverse the transfer. The reversal of a manual exit from a producer's balance is undone in `finance` the same way: the withdrawal and its fee receivable are canceled, or marked `Reverted` when the receivable has settlements.

### Manual reversals (ADR 0032)

- **Harvest closing.** A manual reversal is refused with `harvest_closing_in_force` (`error.harvest_id`) "A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar este movimento." while a harvest it touches has a closing in force (not reopened, partial closings included). The harvests are the original's `used_in_harvest_id`, then each line's `harvest_id` (`Movement::touched_harvests`); the first closed one is named. The check reads finance through the `HarvestClosingDirectory` port (wired in `app` over `finance::find_harvests_with_closing_in_force`), just before the write. It is not in inventory's transaction and takes no cross-module lock, so a closing committed in the same instant is not seen; that race is accepted (ADR 0032 D8, user Q-8): the harvest cost report shows the reversal anyway, and the next reopen and close recomputes the grain figures. The purchase, sale and input-purchase reversals never ask.
- **Negative balances.** The reversal of a manual movement carries `reverses_manual` (in memory only, never stored), and `stock_policy::negative_policy` gives its lines that take stock `OnConfirmation` (only the reversal of an increase adjustment takes stock) when they are a partner's or the company's own balance of a `Grain` product (#145, user 2026-12-17). Without the body's `confirm_negative_balance` it is `negative_balance_unconfirmed` with `error.balance`, exactly as on `POST /movements` (ADR 0031 D2/D3); with it, the reversal is written and `negative_balances` lists the balances it left below zero (`owner_id` null for the company), and the audit `after` carries `negative_balance_confirmed`. The company's own stock outside `Grain` is never below zero: `insufficient_stock` "Saldo insuficiente no estoque da companhia." with `error.balance`, flag or not (ADR 0032 D4's "company stock, flag or not" is **reversed 2026-12-17 for manual grain movements, see #145**). An integration key's or an assistant's flag is not honoured (ADR 0032 D6). Every other reversal keeps `Never` and today's `insufficient_stock`.

### Route

- `POST /movements/{id}/reverse` takes an optional body `{ "reason"?: string | null, "confirm_negative_balance"?: boolean }` (unknown fields are a 400); no body, an empty body (with or without `Content-Type`) and `{}` reverse as before. It answers the reversed movement, with its `reversed_by_id`, and `negative_balances`. Two reversals of one movement at once: the loser hits `movements_reversal_key` and gets 409 `conflict`, with nothing written.

## Transfer between companies

A `Transfer` whose destination line is in another company moves stock from the active company to another company of the same owner.

- Two companies have the same owner when their documents have the same root (the kernel's `Document::root()`): the same CPF, or CNPJs with the same first 8 characters (matriz and filiais). The documents come from the `CompanyDirectory` port. Otherwise, it returns `DomainError::Rule` with code `companies_not_same_owner`: between different owners, grain moves as a sale, with nota fiscal and freight, and those notes aren't defined yet (see `crates/fiscal/docs/pending.md`).
- Only a user can do it, with `movement:create` (or as owner) in both companies: in the active one through `actor.require`, and in the destination through the `MembershipDirectory` port. Otherwise, and for integrations and `System`, it returns `UseCaseError::Forbidden`.
- The destination line's product is read from this module's own tables with the destination's `company_id`, after the membership check: a product of the destination company, not removed, with the same category, sub-item, and unit as the origin line's. So is its harvest, for grain: a harvest of the destination company with the same crop, or `None`. Its owner, when set, must exist in the destination company (`PartnerDirectory` with the destination's `company_id`).
- The movement is visible in both companies: movement `get` and `list` return the movements with a line in the active company. These reads, the checks above, and the balance at a linked cerealista (see Balance at a linked cerealista in `docs/stock-balances.md`) are the only ones in this module outside the active company.
- **The other company's line (user, 2026-11-27; not built, backlog #92):** in movement `get` and `list`, a line that belongs to the other company never carries any internal record id of that company: not its `product_id`, `owner_id`, or `harvest_id`, nor the id of any of its movements, balances, or tickets (an origin pointing at the other company's ticket included). The line shows the counterparty company's name (from `CompanyDirectory`) and keeps its `company_id`, which stays visible. The data export already leaves those ids out.
- No nota fiscal is issued for it today. Whether one is needed (head office and branch, registrations of the same CPF, across states) is asked to the accountant (A3, 2026-11-27; `crates/fiscal/docs/pending.md`, item 2).
- When the grain is weighed at both ends, the origin's outbound ticket and the destination's inbound ticket already record the exit and the entry (see Tickets in `docs/tickets-and-purchases.md`). A transfer between companies is for moves without tickets.
- **Purging a company (`CompanyPurged`):** while any company of a transfer between companies still exists, the movement and both its lines stay unchanged, as that company's history. The purge of the last of its companies, in either order, deletes the movement with all its lines. This module tells a purged company from its own tables, never from `party`: the product `purge` usecase never purges a product in a movement line (see Usecases in `docs/products-and-harvests.md` and Concurrency in `docs/integration.md`), but the company purge deletes every product of the company, those in kept transfers included. So a line whose product no longer exists belongs to a company already purged, and that is how a purge sees that the other end of a transfer is gone.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `grain_debt_charge_reversal_unavailable` | 422 | Estornar a cobrança ainda não está disponível. | `reverse` of a grain-debt charge (a `Sale` with origin `GrainDebtAction`), before any write, until R2's "Estornado" (ADR 0046 R5.7 option (B); see Grain debts in `docs/stock-balances.md`) |
| `movement_not_reversible` | 422 | Este movimento não pode ser estornado. / Este movimento já foi estornado. / Um estorno não pode ser estornado. | `reverse` of a movement that isn't reversible (`error.reason` `not_reversible`), already was (`already_reversed`), or is a reversal (`is_reversal`) |
| `harvest_closing_in_force` | 422 | A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar este movimento. | a manual reversal touching a harvest with a closing in force (`error.harvest_id`) |
| `companies_not_same_owner` | 422 | A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda. | a transfer to a company of another owner |

The 403 for a destination company is in Errors in `docs/movements.md`.
