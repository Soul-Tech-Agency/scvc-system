# party: links between companies

A link joins a farm (`Farm`) to its own partner record in a cerealista (`GrainMerchant`), so a member of both reads, from the farm, what the cerealista holds for that partner. Decided by the user, 2026-10-27 (option (a) of backlog #61); spec: `docs/product/features/farm-balance-at-grain-merchant.md` (at the repository root).

- **Created by the cerealista's owner who is also a member of the farm** (the cerealista owns the data that crosses), never by an integration key or `System` (else `UseCaseError::Forbidden`). The owner of either company may remove it; create and remove are audited in both companies (`party.company_link.create`, `.remove`).
- **The partner's document (any of his active CNPJs, when he has several) must be the farm company's document**, so only what is the farm's own crosses: its balance, its inbound tickets, and its exits, never a buyer, a price, a plate, or a driver (code `link_partner_not_company`, 422, "O cadastro escolhido na cerealista não tem o documento da fazenda.").
- The farm must be a `Farm` and the other company a `GrainMerchant` (code `invalid_company_kind`, 422, "O vínculo liga uma fazenda a uma cerealista.").
- **One link per farm and cerealista** (code `company_link_exists`, 409, "Esta fazenda já está vinculada a esta cerealista."); a farm may link to several cerealistas.
- The partner removed keeps the link, but reads show "O cadastro da fazenda na cerealista foi removido."; the partner purged, or either company purged, deletes the link. A member of the farm only sees the cerealista's name, nothing of its data.
- **Read by a member of both companies**, with the transfer's membership check (see Transfer between companies in `crates/inventory/docs/transfers-and-reversals.md`): the active company through `actor.require`, the other through `MembershipDirectory`. A member of only one of them reads nothing of the other, but for the inbound tickets already picked in a colheita: their copy (code, day, weights) is the farm's own record, and it stays there when the link is removed.
- **What it serves:** the farm's balance at the cerealista in its harvest position (`crates/finance/docs/harvest-position.md`, backlog #61), its grain that left there (`crates/inventory/docs/movements.md`, Exits at a linked cerealista, backlog #161), and its inbound tickets there, picked in a colheita (`crates/farming/docs/harvest-records.md`).
- Same document root is not required: that rule stays the transfer's own.

What the farm reads through it, and the permission in the cerealista: The balance at the cerealista in `crates/finance/docs/harvest-position.md`.

## Technical design

Accepted in `docs/adr/0002-company-links.md` (at the repository root), with the request and answer bodies.

- **`CompanyLink`:** `id`, `farm_company_id`, `grain_merchant_company_id` (the active company at creation), `partner_id`, `created_by`, `created_at`. It never changes: no `version`, no `deleted_at`; `remove` deletes the row and the audit keeps its history.
- **Usecases:** `register` (`caller.require_user()` and `actor.require_owner()` in the cerealista; a farm the user isn't a member of, or that doesn't exist, is `Forbidden`; then kinds, `NotFound("partner")` for a partner not in the cerealista or removed, documents, and the pair); `list` (any member: the links where the active company is either side, `created_at DESC, id DESC`, paginated); `remove` (a user who owns the active company, one of the link's sides, `NotFound` otherwise). Each write records its `ActionPerformed` twice, one per company (a copy with the other side's `company_id`); `subject_ids` `[partner_id]` only on the cerealista's record; the farm's copy has no `partner_id` in `before`/`after`.
- **A link to a soft-deleted company** (either side) is left out of `list`, `find_by_id`, and the export of the other company, until the purge deletes it (decided by the user 2026-11-27, Phase 0 review, P-011).
- **Listing needs a user:** `list` calls `caller.require_user()`, so an integration key or `System` gets 403 `forbidden` (decided by the user 2026-11-27, Phase 0 review, P-010); the assistant's connection acts as a user and may list.
- **Routes:** `POST /company-links` (`farm_company_id`, `partner_id`), `GET /company-links`, `DELETE /company-links/{id}`. A link answers `farm` and `grain_merchant` (`id`, `name`), `partner` (`id`, `name`; `null` when the active company is the farm, or on the cerealista's side for a member without `partner:read`; decided by the user 2026-11-27, Phase 0 review, P-011), `partner_removed`, and `created_at`.
- **Purges:** the partner `purge` and the purge of either company delete their links in the same transaction.

| Table | Description |
|---|---|
| `party.company_links` | links; foreign keys to `party.companies` (both sides) and `party.partners`, `ON DELETE CASCADE`; unique `(farm_company_id, grain_merchant_company_id)`; index on `grain_merchant_company_id`; `CHECK (farm_company_id <> grain_merchant_company_id)` |
