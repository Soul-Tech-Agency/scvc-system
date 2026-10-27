# party: links between companies

A link joins a farm (`Farm`) to its own partner record in a cerealista (`GrainMerchant`), so a member of both reads, from the farm, what the cerealista holds for that partner. Decided by the user, 2026-10-27 (option (a) of backlog #61); spec: `docs/product/features/farm-balance-at-grain-merchant.md` (at the repository root).

- **Created by the cerealista's owner who is also a member of the farm** (the cerealista owns the data that crosses), never by an integration key or `System` (else `UseCaseError::Forbidden`). The owner of either company may remove it; create and remove are audited in both companies (`party.company_link.create`, `.remove`).
- **The partner's document must be the farm company's document**, so only the farm's own balance crosses (code `link_partner_not_company`, 422, "O cadastro escolhido na cerealista não tem o documento da fazenda.").
- The farm must be a `Farm` and the other company a `GrainMerchant` (code `invalid_company_kind`, 422, "O vínculo liga uma fazenda a uma cerealista.").
- **One link per farm and cerealista** (code `company_link_exists`, 409, "Esta fazenda já está vinculada a esta cerealista."); a farm may link to several cerealistas.
- The partner removed keeps the link, but reads show "O cadastro da fazenda na cerealista foi removido."; the partner purged, or either company purged, deletes the link. A member of the farm only sees the cerealista's name, nothing of its data.
- **Read by a member of both companies**, with the transfer's membership check (see Transfer between companies in `crates/inventory/docs/transfers-and-reversals.md`): the active company through `actor.require`, the other through `MembershipDirectory`. A member of only one of them reads nothing of the other.
- **What it serves:** the farm's balance at the cerealista in its harvest position (`crates/finance/docs/harvest-position.md`, backlog #61) and, later, the harvest per field read from the cerealista's tickets (backlog #50).
- Same document root is not required: that rule stays the transfer's own.

What the farm reads through it, and the permission in the cerealista: The balance at the cerealista in `crates/finance/docs/harvest-position.md`.
