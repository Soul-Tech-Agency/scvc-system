# Transfers and reversals

## Transfer purposes

A transfer inside one company says why the stock changes owner or harvest, so `finance` never guesses it from the lines.

| Purpose | Business term (pt-BR) | Origin line → destination line | For `finance` |
|---|---|---|---|
| `Purchase` | Compra | a partner → the company's own stock, in the same harvest; only from `finance` (see Purchases in `docs/tickets-and-purchases.md`) | the company buys that grain from the partner |
| `Sale` | Venda | the company's own stock → a partner, in the same harvest | the company sells that grain to the partner |
| `Correction` | Correção | any owner and harvest → another owner, another harvest, or both | neither: it fixes stock recorded under the wrong owner or harvest |

A purpose whose lines don't match its row is `DomainError::Invalid` with field `transfer_purpose`. Inside one company, a transfer's two lines always differ in owner, harvest, or both.

## Reversing a movement

A `Purchase` or `Sale` transfer, or an input purchase's entry, registered by mistake is undone with `ReverseMovementUseCase` (`POST /movements/{id}/reverse`):

- Only for a `Transfer` with purpose `Purchase` or `Sale`, or an `Entry` with origin `InputPurchase`, that wasn't reversed yet; otherwise `DomainError::Rule` with code `movement_not_reversible`. A `Correction` is undone with another `Correction`, a ticket's movement through `weighing`, and a field application's exits through `farming` (see Field applications in `docs/tickets-and-purchases.md`).
- It registers a `Reversal` with origin `Reversal(movement_id)`, the reversed movement's lines with their signs flipped, and `occurred_at` = now. For an input purchase's entry, it does so for every entry of that purchase, in one transaction (see Input purchases in `docs/tickets-and-purchases.md`). If a balance no longer has the quantity (e.g., the company already sold the grain it bought), it is `insufficient_stock`, and nothing is written.
- `finance` then cancels the purchase, the sale, or the input purchase and removes its title; if the title already has settlements, it keeps both, marked `Reverted`. To undo a purchase already paid, remove the settlement first (estorno da baixa), then reverse the transfer.

### Route

- `POST /movements/{id}/reverse` has no body and answers the reversed movement, with its `reversed_by_id`.

## Transfer between companies

A `Transfer` whose destination line is in another company moves stock from the active company to another company of the same owner.

- Two companies have the same owner when their documents have the same root (the kernel's `Document::root()`): the same CPF, or CNPJs with the same first 8 characters (matriz and filiais). The documents come from the `CompanyDirectory` port. Otherwise, it returns `DomainError::Rule` with code `companies_not_same_owner`: between different owners, grain moves as a sale, with nota fiscal and freight, and those notes aren't defined yet (see `crates/fiscal/docs/pending.md`).
- Only a user can do it, with `movement:create` (or as owner) in both companies: in the active one through `actor.require`, and in the destination through the `MembershipDirectory` port. Otherwise, and for integrations and `System`, it returns `UseCaseError::Forbidden`.
- The destination line's product is read from this module's own tables with the destination's `company_id`, after the membership check: a product of the destination company, not removed, with the same category, sub-item, and unit as the origin line's. So is its harvest, for grain: a harvest of the destination company with the same crop, or `None`. Its owner, when set, must exist in the destination company (`PartnerDirectory` with the destination's `company_id`).
- The movement is visible in both companies: movement `get` and `list` return the movements with a line in the active company. These reads, the checks above, and the balance at a linked cerealista (see Balance at a linked cerealista in `docs/stock-balances.md`) are the only ones in this module outside the active company.
- When the grain is weighed at both ends, the origin's outbound ticket and the destination's inbound ticket already record the exit and the entry (see Tickets in `docs/tickets-and-purchases.md`). A transfer between companies is for moves without tickets.
- **Purging a company (`CompanyPurged`):** while any company of a transfer between companies still exists, the movement and both its lines stay unchanged, as that company's history. The purge of the last of its companies, in either order, deletes the movement with all its lines. This module tells a purged company from its own tables, never from `party`: the product `purge` usecase never purges a product in a movement line (see Usecases in `docs/products-and-harvests.md` and Concurrency in `docs/integration.md`), but the company purge deletes every product of the company, those in kept transfers included. So a line whose product no longer exists belongs to a company already purged, and that is how a purge sees that the other end of a transfer is gone.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `movement_not_reversible` | 422 | Este movimento não pode ser estornado. | `reverse` of a movement that isn't reversible or already was |
| `companies_not_same_owner` | 422 | A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda. | a transfer to a company of another owner |

The 403 for a destination company is in Errors in `docs/movements.md`.
