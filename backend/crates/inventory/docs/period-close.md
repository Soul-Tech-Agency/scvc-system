# inventory: closed month (#129, slice 2b)

Decided by the user (2026-12-10, decisions 1 and 5; confirmed 2026-12-14: the month close also locks the stock, not only the Funrural), not built. It is slice 2b of `docs/product/features/period-close.md` (at the repository root), built right after the month close (slice 2): the rule is the user's and does not change; only its delivery is a slice of its own. The close itself is `finance`'s (`crates/finance/docs/period-close.md`); this module reads whether a month of a company is closed through a port `finance` provides.

While month M of a company is closed, no movement whose `occurred_at` (in Brasília) falls in M is written to that company's balances:

| Source | Rule |
|---|---|
| Manual movement: `POST /movements`, `/movements/batch`, and the batch preview | refused, 422 `period_closed`, nothing written; the batch names the item (`error.index`) |
| Transfer between companies | refused when M is closed in the origin's or the destination's company |
| A ticket (`TicketStockRequested`) | not posted: `weighing` sends the ticket to its review with the reason "Mês fechado no financeiro" (*proposed*); it is posted after the reopen, nothing is lost (Q-10b; `crates/weighing/docs/stock.md`). As a backstop, inventory answers `TicketStockRejected` with `period_closed` |
| A grain purchase's transfer, an input purchase's entries, a harvest closing's sobra | `finance` refuses the register (or the close) dated in a closed month, so the event never asks; as a backstop, inventory answers `PurchaseRejected` / `HarvestSurplusRejected` with `period_closed`, and an input purchase's event fails as an invalid one does |
| A field application (`FieldApplicationStockRequested`) | inventory answers `FieldApplicationStockRejected` with `period_closed`; the application ends `Rejected` and is sent again ("Lançar de novo") after the reopen (`crates/farming/docs/applications.md`) |
| A reversal (manual, a ticket's, an application's) | allowed: it is dated now (`docs/transfers-and-reversals.md`), in an open month. Except when its `finance` consequence is refused: the reversal of a purchase's transfer whose purchase competence is a closed month is refused with `period_closed` (Q-11: reopen first) |
| The mandatory purges (company purge) | keep running, audited (Q-19) |

- **Message:** "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*).
- **Before the first close** of a month, the stock corrections of `docs/product/features/manual-movement-reversal.md` are applied (the correction transfer dated 29/09/2026 would be refused once 09/2026 is closed), or later only through an authorized reopen.
- **For the Architect:** how the check is made without a race between `finance`'s close and an inventory write (the manual reversal's harvest-closing check accepts that race, ADR 0032 D8; here decision 6 says nothing of a closed period changes), and how a ticket reaches the review before or after it asks the stock.
