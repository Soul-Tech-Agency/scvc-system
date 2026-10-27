# party: links between companies

A link joins a farm (`Farm`) to its own partner record in a cerealista (`GrainMerchant`), so a member of both reads, from the farm, what the cerealista holds for that partner. Decided by the user, 2026-10-27 (option (a) of backlog #61); spec: `docs/product/features/farm-balance-at-grain-merchant.md` (at the repository root).

- **Set by the owner**, never by an integration key or `System`. Who exactly (the cerealista's owner as a member of the farm, or the owner of both) is Pending (see `CLAUDE.md`).
- **Read by a member of both companies**, with the transfer's membership check (see Transfer between companies in `crates/inventory/docs/transfers-and-reversals.md`): the active company through `actor.require`, the other through `MembershipDirectory`. A member of only one of them reads nothing of the other.
- **What it serves:** the farm's balance at the cerealista in its harvest position (`crates/finance/docs/harvest-position.md`, backlog #61) and, later, the harvest per field read from the cerealista's tickets (backlog #50).
- Same document root is not required: that rule stays the transfer's own.

The partner's document check, how the cerealista's harvests match the farm's safra, the permission in the cerealista, and how many cerealistas a farm links to are Pending (see `CLAUDE.md`).
