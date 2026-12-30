# payroll: closed month (#129)

Decided by the user (2026-12-10, decisions 1 and 5; 2026-12-14, Q-17; 2026-12-15, Q-33 and Q-24 (fech.)), built (2026-12-29); design in ADR 0045 (D7.4; R2.10, the writer catalog); slice 2 of `docs/product/features/period-close.md` (at the repository root). The close, its reopen and who may do them are `finance`'s (`crates/finance/docs/period-close.md`); this module reads whether a month of the company is closed through its port `ClosedMonths`, which `finance` answers.

While month M is closed in the financeiro:

| Write | Rule |
|---|---|
| Record a run of competência M | refused, 422 `period_closed`, nothing written |
| Record a correction version (n+1) or a reversal version of a run of competência M | refused, `period_closed` |
| The payroll import (`import/commit`) | counts as recording runs: each run of competência M in the file is refused with `period_closed` |
| Guides of competência M: record, update, remove (Q-33) | refused, `period_closed` (they change the month's cost) |
| Allocations to cost centers of month M: set, clear, and the snapshot written when a run is recorded (Q-33) | refused, `period_closed` |
| Charge profile versions (any `valid_from`) | not locked |
| Provision openings (any `as_of`) | not locked |
| The accountant's PDF of a run of competência M: attach or replace (Q-24 (fech.)) | allowed: it changes no figure |
| The employee time sheet | not this lock: `staff` keeps its own "mês fechado" (`crates/staff/docs/time-clock.md`) |
| The company purge and the PDFs' retention purge | keep running, audited (Q-19) |

- **Where it is checked:** `ensure_open` (`infra/database/open_month.rs`), at the start of the write's transaction: it shares the month's key with the close (`period_lock::share_periods`), then asks the port, which answers on connections of its own. A write that meets a close in progress waits for it and is refused. `PgRunRepository`, `PgGuideRepository` and `PgAllocationRepository` can't write without the port.
- An allocation is refused by its `valid_from`, so a default split that starts in a closed month is refused too.
- The lock applies to every closed month, those closed before it shipped included. It changes nothing already recorded.
- An import already committed answers its run again in a closed month: it writes nothing.
- **Message:** "O mês {mm/aaaa} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." (*proposed*). Screens say "fechado no financeiro" so it is never confused with the time sheet's close.
- A run of M is corrected after the close only through a reopen ("Reabrir mês" or an account's reopen, owner, with a reason), then the month is closed again.
