# inventory: closed month (#129, slice 2b)

Decided by the user (2026-12-10, decisions 1 and 5; confirmed 2026-12-14: the month close also locks the stock, not only the Funrural; 2026-12-15: Q-21, Q-35), not built. It is slice 2b of `docs/product/features/period-close.md` (at the repository root), built right after the month close (slice 2): the rule is the user's and does not change; only its delivery is a slice of its own. The close itself is `finance`'s (`crates/finance/docs/period-close.md`); this module reads whether a month of a company is closed through a port `finance` provides.

While month M of a company is closed, no movement whose `occurred_at` (in Brasília) falls in M is written to that company's balances:

| Source | Rule |
|---|---|
| Manual movement: `POST /movements`, `/movements/batch`, and the batch preview | refused, 422 `period_closed`, nothing written; the batch names the item (`error.index`) |
| Transfer between companies | refused when M is closed in the origin's or the destination's company |
| A ticket (`TicketStockRequested`) | inventory answers `TicketStockRejected` with `period_closed`; the ticket stays "recusado: mês fechado no financeiro" and is posted by itself when the month reopens, nothing is lost (Q-10b, Q-35; `crates/weighing/docs/stock.md`) |
| A grain purchase's transfer, an input purchase's entries, a harvest closing's sobra | `finance` refuses the register (or the close) dated in a closed month, so the event never asks; as a backstop, inventory answers `PurchaseRejected` / `HarvestSurplusRejected` with `period_closed`, and an input purchase's event fails as an invalid one does |
| A field application (`FieldApplicationStockRequested`) | inventory answers `FieldApplicationStockRejected` with `period_closed`; the application ends `Rejected` and is sent again ("Lançar de novo") after the reopen (`crates/farming/docs/applications.md`) |
| A reversal (manual, a ticket's, an application's) | allowed: it is dated now (`docs/transfers-and-reversals.md`), in an open month. Except when its `finance` consequence is refused: the reversal of a purchase's transfer whose purchase competence is a closed month is refused with `period_closed` (Q-11: reopen first) |
| The mandatory purges (company purge) | keep running, audited (Q-19) |

- **Message:** "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*).
- **Before the first close** of a month, the stock corrections of `docs/product/features/manual-movement-reversal.md` are applied (the correction transfer dated 29/09/2026 would be refused once 09/2026 is closed), or later only through an authorized reopen.
- **Before slice 2b ships** (Q-21, user 2026-12-15), a closed month shows "Neste mês o estoque ainda não fica travado." (*proposed*); once it ships, this lock applies to every month already closed.
- **Design:** ADR 0045 (at the repository root): the check takes the month's period key in the write's own transaction, so a close and a movement never cross (the harvest-closing race accepted in ADR 0032 D8 is not reused here).
