# Decisions

Append-only log of user decisions.

## 2026-10-25

- **#45 database change approved.** The stock takes each ticket's final weight (after discounts), with the migration already approved by QA. Context: plan in [stock-final-weight](../product/features/stock-final-weight.md). Rejected: keeping #45 unmerged.
- **#45 discounts and resends** (decided 2026-10-17). Discounts exist only at the desembarque (inbound). A ticket can be corrected by hand, but the user prefers correcting it at the scale: a resend updates the ticket (today a changed resend answers 409 `ticket_conflict`). Canonical doc: pending, Product Owner.
- **#38 drying "Outro horário"** (option A decided 2026-10-17; follow-up decided now). Only the half-hour grid; a reading at 07:48 goes on the 08:00 line, as on paper, and a reading may take the next slot early even though it is still in the future. Rejected: only slots already past. Canonical doc: pending, Product Owner.
- **Push of `build/first-round`** to GitHub authorized and done (6d408a0). No merge into `main`.
- **#45 slice 2, a scale resend updates the ticket.** A resend of a ticket already in the stock is refused (409 `ticket_in_stock`); a user undoes it first. Rejected for now: the system undoing and reposting by itself. A resend that changes the ticket marks it "Corrigido pela balança" with the changed fields (rejected: audit only). A ticket corrected by hand and resent with a third version: the scale wins, the correction stays in the history (rejected: 409). A resend changing `third_party` follows the same rule (rejected: keep 409). Canonical doc: [stock-final-weight](../product/features/stock-final-weight.md), Product Owner.
- **#38 drying, next slot.** Only the first slot after now may be taken early (07:48 → 08:00, not 08:30). Message for later slots: "O horário ainda não chegou: registre até as {próximo horário}." Canonical doc: `backend/crates/drying/docs/drying-log.md`.
- **Staff, linking an account to an employee** (security finding F1). Setting, changing or clearing an employee's `user_id` also requires `time_punch:update`. Rejected: only blocking a non-owner from linking their own account. Canonical doc: `backend/crates/staff/docs/employees.md` (Backend Developer Cinzel).
- **Staff, CPF and phone in write responses** (F2). Hidden unless the actor has `employee:read`. Rejected: documenting that write permissions include reading them.
- **#45 slice 2, neutral fields.** A resend that changes only fields that don't touch the stock (plate, scale code, first weighing) updates a ticket already in the stock; `ticket_in_stock` applies only to stock fields.
- **#45 slice 2, database.** Approved: the new column `last_sent_fingerprint` and the correction's `user_id` becoming nullable (both additive).
