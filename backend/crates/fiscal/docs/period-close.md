# fiscal: closed month (#129)

Decided by the user (2026-12-10, decisions 1, 3 and 5; 2026-12-14, Q-10; 2026-12-15, Q-26 (fech.)), received notes built (FEC-S2-1); slice 2 of `docs/product/features/period-close.md` (at the repository root). The close itself, its reopen and who may do them are `finance`'s: `crates/finance/docs/period-close.md`. This module reads whether a month of the company is closed through a port `finance` provides (design: ADR 0045 at the repository root, with the module's writer catalog in R2.10).

A month M is closed when every required account of the company is closed for M, or the owner closed it again with "Fechar mês". While M is closed:

| Write | Rule |
|---|---|
| A new received note whose `issued_on` is in M (attach, import) | accepted with its real date, `recorded_month` = current month, `late_remark` "Nota de mm/aaaa lançada depois do fechamento." (user, 2026-12-29) |
| Attach or import onto an existing note of M, restore | refused, `period_closed`; an import skips that file and goes on. A late note takes its XML while its `recorded_month` is open |
| Update, link, tie to a ticket or untie, remove, purge by a person of a received invoice of M | refused, `period_closed`; a late note's month here is its `recorded_month`, so it is corrected, linked and removed while that month is open |
| The link of a note of M to the purchase registered from it, when its message arrives | never refused: the purchase was accepted before the close (#154, AC-35) |
| Open a purchase from a received note of M (its draft, which writes nothing) | refused, `period_closed`, before anything is typed; a late note opens while its `recorded_month` is open |
| Change an invoice's `issued_on` into or out of M | refused, `period_closed` |
| Issue an NF-e | not affected: it is dated today, which is never in a closed month |
| SEFAZ cancellation of a note issued in M (Q-10) | never refused: the answer is recorded; `finance` tells the owners and marks M's close "Alterado após o fechamento" (*proposed*); a later reopen and close starts without the mark, the old close keeps it (Q-26 (fech.)) |
| The mandatory purges (retention, partner's LGPD purge, company purge) | keep running, audited (Q-19) |

- **A late note of a closed month** (user, 2026-12-29, replaces decision 3): nothing of M changes; the month of its Funrural is pending with the user (FEC-Q1). Until the answer, linking it to a purchase moves no Funrural into or out of M: the move is held (`held_period_closed`).
- **Message:** "O mês {mm/aaaa} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." (*proposed*, the designer drafts, the user approves).
- **The assistant:** its preview of a write into a closed month shows the refusal.

## Writer catalog

`ClosedMonths` port (`app` adapter over `finance`), month keys shared before the row lock (`infra/database/note_writes.rs`):

| Writer | Check |
|---|---|
| `PgInvoiceRepository::save`/`save_with_mark` (received only), `save_received`, `save_ticket`, `purge` | `refuse_closed` |
| `note_writes::apply` `Change` (`restore_received`, import) | `refuse_closed` |
| `register_received`, `apply` `Create` | `mark_late` |
| `link_purchase` | none |
| issuing, SEFAZ answers, retention and company purges | none |
