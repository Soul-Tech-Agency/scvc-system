# ADR 0058: A partner with open items is not purged

**Status:** proposed (2026-12-27), waiting for review.
**Backlog:** #95. **Decided by the user** (2026-11-27, B11 and V-PURGE, `docs/delivery/decisions.md`): the block, its three reasons and the error text. **Rules:** [party, Partner usecases](../../backend/crates/party/docs/partners.md).

## Context

- `POST /partners/{id}/purge` deletes the partner at once, in one transaction. `inventory` and `finance` keep his id with no foreign key, so a balance, a title or a contract would be left without a name.
- `party` reads no other module today. Ports read through the pool, never through the caller's transaction ([events and queries](../../backend/docs/events-and-queries.md)).

## D1. Two ports, one guard

| Port of `party` | Answers | Provider |
|---|---|---|
| `StockDirectory::has_partner_balance` | a balance other than zero, above or below, of any product and harvest | `inventory::has_partner_balance` |
| `FinanceDirectory::partner_open_items` | `title`: an installment not fully settled, of a title not removed, that is his or is owed to him by a live reimbursement (ADR 0053). `contract`: one not closed and not removed: purchase, sale (additional buyers included), sócio (seller or buyer) or service | `finance::find_partner_open_items` |

- They answer booleans: the message needs no amount, and `party` learns no figure.
- Both take the `company_id` of the partner found in the actor's company, and every table read is filtered by it. What the same id has in another company never counts and is never revealed.
- `PartnerPurgeGuard` holds both and builds the one refusal, 422 `partner_has_open_items`, naming every reason that holds. A port that fails stops the purge.

## D2. Checked twice

1. At the request, after the owner check and after the partner is found: an integration key, a member or the assistant learns nothing.
2. In `PartnerRepository::purge`, after `SELECT ... FOR UPDATE` on the partner's row and before the first `DELETE`. A refusal rolls back: nothing is deleted, audited or published.

The second check reads committed data through another connection, so whatever was saved while the purge waited for the row is seen. A purge uses two connections for that moment. The second comes from the checks pool (at most 4 connections, opened at the first use, with the main pool's acquire timeout, shared with `fiscal`'s check of a note's title), never from the main one: purges at the same time would each hold a connection and wait for another.

## D3. The race that is left

A writer in `finance` or `inventory` checks the partner through its own port, then saves in its own transaction, and takes no lock in `party`. If it checked before the deletion and commits after the second check, its record is saved for a partner that no longer exists. The same holds for an event still in the outbox, such as a ticket's stock entry. The window is the time between that check and that commit, or the event's delay; the record keeps the id and shows no name, as every purged partner's does today.

| Option | Why not now |
|---|---|
| a lock per partner, shared by every write that names one and exclusive in the purge | closes it only if each writer also checks the partner again under the lock; it touches every write of `finance` and `inventory` |
| pass the purge's transaction to the ports | breaks the ports' rule and closes nothing: the other transaction still commits later |
| a foreign key | forbidden between modules |

Removing the partner first narrows it: a removed partner is refused by the `PartnerDirectory` ports, so only a write already under way can slip in.

## D4. No partner purge is scheduled

Only a **company's** purge waits (24 hours, `company_purge_requests`). A partner's runs inside the request, so no partner is ever "waiting to be purged", and there is no schedule to stop. Who asked, the owner, sees the refusal on the spot; a partner already removed stays removed and can be purged later, when nothing is open.

The company's purge deletes the whole company, its balances and titles included, and does not go through this guard.

If a partner's purge is ever scheduled, it has to call the guard when it runs. What a refusal does then, and who is told, is for the user to decide.

## Consequences

- No migration, event or permission. `openapi.json` gains the 422.
- After an employee is removed, his unpaid scheduled salaries are canceled by an event: a purge asked before it arrives is refused, and works moments later.
- A contract's **broker** is not blocked by the contract, only by his commission's title when there is one.
