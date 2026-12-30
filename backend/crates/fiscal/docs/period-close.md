# fiscal: closed month (#129)

Decided by the user (2026-12-10, decisions 1, 3 and 5; 2026-12-14, Q-10; 2026-12-15, Q-26 (fech.)), not built; slice 2 of `docs/product/features/period-close.md` (at the repository root). The close itself, its reopen and who may do them are `finance`'s: `crates/finance/docs/period-close.md`. This module reads whether a month of the company is closed through a port `finance` provides (design: ADR 0045 at the repository root, with the module's writer catalog in R2.10).

A month M is closed when every required account of the company is closed for M, or the owner closed it again with "Fechar mês". While M is closed:

| Write | Rule |
|---|---|
| Attach a received invoice whose `issued_on` is in M | refused, `period_closed` |
| Import (screen, assistant, integration key) | each note whose `issued_on` is in M is refused with the message; the rest of the batch goes on, and the batch reports each refused note |
| Update, remove, purge a received invoice whose `issued_on` is in M | refused, `period_closed` |
| Change an invoice's `issued_on` into or out of M | refused, `period_closed` |
| Issue an NF-e | not affected: it is dated today, which is never in a closed month |
| SEFAZ cancellation of a note issued in M (Q-10) | never refused: the answer is recorded; `finance` tells the owners and marks M's close "Alterado após o fechamento" (*proposed*); a later reopen and close starts without the mark, the old close keeps it (Q-26 (fech.)) |
| The mandatory purges (retention, partner's LGPD purge, company purge) | keep running, audited (Q-19) |

- **A late note of a closed month** (decision 3): the owner reopens the month ("Reabrir mês", with a reason) or one of its accounts, the note is attached, and the month is closed again; so the Funrural competence of M stays right.
- **Message:** "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*, the designer drafts, the user approves).
- **The assistant:** its preview of a write into a closed month shows the refusal.
