# Texts people write have no limit of characters (backlog #163)

**Status:** partly built; part 1 built (2026-12-30: `finance` reads the long texts, nobody writes them yet) and parts 5 and 6 (2027-01-01); parts 2 to 4 can start; parts 7 to 9 go out after the release that widens the 12 checks · **Track:** Normal without the database, Full with it · **Modules:** `finance`, `inventory`, `party`, `tasks`, frontend · **Company kinds:** both · **Input:** user, 2026-12-29 (BAL-32), recorded in [decisions](../../delivery/decisions.md) ("no visible limit on reasons and notes") · **Corrects:** the survey `texto-longo.md`, made on an older line

## Problem

He asked "não quero que haja limite de caracteres" for every text with a limit. Part of the texts already changed; the rest still stop at 200, 500 or 2.000 characters, some with a counter, some cutting what is typed without saying so.

## Decision

A text that explains something (reason, note, description, comment, step of a task) takes up to **10.000** characters, the number weighing already uses: in practice, no limit. No counter is shown and typing never stops. Only above it, a message.

**Reading taken:** names, the titles in tasks ("Tarefa", "Ponto", "Ação"), codes, numbers, plates, searches and links keep their limits. So do the texts with somebody else's rule: SEFAZ's (reason of a cancellation or of a voided number, correction letter, additional information) and the fields of a printed form, which have the size of the paper. A minimum (10 characters in a reason) stays.

## The survey, corrected on the newest code

| Situation | Texts |
|---|---|
| Already up to 10.000 | every reason and note of weighing, staff, procurement, payroll, farming and drying; the reason of a stock movement and of its undo; the note of a payment account; in tasks: description, notes, cancellation, observation, "o que olhar"; in finance: reopening a harvest closing, interest or discount of a payment |
| Already up to 5.000, without showing it; stays | in finance: undoing a payment, change of a withheld tax, a broker's leftover |
| Limited, **no check in the way**, and an older version can't open a longer one | in finance, 200: notes of a contract, notes of a salary line, text of a quality item |
| Limited, **no check in the way**, already read up to 10.000 | in finance, 200: notes of an advance, of a salary payment, of a contract between partners and of a service contract; description of a bill, of an entry and of a card purchase; note of a Funrural recompute |
| Limited, and the database already takes 5.000 | in finance, 200: reopening an account or a month (checks widened by `20270209100000`); reopening a contract and removing a fixação (no check) |
| Limited **by a check** | the 12 below |

### The 12 checks

| Table | Check | Text | From |
|---|---|---|---|
| `finance.offsets` | `offsets_reason_check` | "Não cobrar" and encontro de contas | 200 |
| `finance.offsets` | `offsets_reversal_reason_check` | undoing them | 200 |
| `finance.shareholder_bill_marks` | `shareholder_bill_marks_reason_check` | taking the sócio's mark off a bill | 200 |
| `finance.waiver_shortfall_charges` | `waiver_shortfall_charges_reason_check` | dismissing the charge of a contract's shortfall | 500 |
| `finance.sale_allocations` | `sale_allocations_note_length_check` | correction of a divided load | 500 |
| `finance.withdrawal_waiver_allocations` | `withdrawal_waiver_allocations_note_length_check` | correction of a fee waiver | 500 |
| `finance.commission_reversals` | `commission_reversals_reason_check` | commission undone (the system writes it) | 200 |
| `finance.documents` | `documents_description_check` | description of a document | 200 |
| `inventory.grain_debt_actions` | `grain_debt_actions_reason_check` | "Não cobrar" of a grain debt | 200 |
| `inventory.grain_debt_actions` | `grain_debt_actions_reversal_reason_check` | undoing it | 200 |
| `tasks.task_steps` | `task_steps_text_check` | step of a task | 200 |
| `tasks.task_comments` | `task_comments_text_check` | comment | 2.000 |

All go to 10.000. It only widens: every row that passes still passes, and none changes. The migrations are **already in the newest line** (`20270214100000_widen_long_texts`, `20270214100100_validate_long_texts`, in the three modules), not in production. The owner allowed merging them on 2026-12-31 ("pode mesclar"); publishing waits for the owner's click.

## Acceptance criteria

- **AC-1** Given a reason of 3.000 characters when undoing a movement, then it is saved whole and read whole on the movement, in the audit and in the export.
- **AC-2** Given 10.001 characters, then 422 `invalid` on the field, "O motivo deve ter no máximo 10.000 caracteres." ("As observações devem…", "A descrição deve…"), nothing is saved, and the text stays on the screen. Part 4 stops at 5.000 with its patch's text, "O motivo é grande demais para guardar.".
- **AC-3** No field of these shows a counter or a number, and none stops or cuts what is typed or pasted.
- **AC-4** Where a text is shown in a line (a list, a card of the bell, a toast), it is cut with "…" (in the bell, after 200 characters or 3 lines); the record's page shows it whole.
- **AC-5** Texts that exist don't change. An account's name with 201 characters and a reason with 9 are still refused.
- **AC-6** An integration key and the assistant have the same ceiling.
- **AC-7** Given the version before is put back, then it opens every record, also those with a long text.
- **AC-8** Permissions, company isolation, the audit, a closed month and the erasing of a partner's texts don't change.

## Parts (each at most a day; its screens go out with its server)

A longer text is written only in the publication **after** the one that reads it. The big publication already carries the reading of the texts "already read up to 10.000".

| # | What | Module | Goes out |
|---|---|---|---|
| 1 (built) | Reading up to 10.000: notes of a contract, of a salary line, text of a quality item | `finance` | in the big publication, or the writing waits one more |
| 2 | Writing: notes of contract, advance, contract between partners and service contract; quality item | `finance` | after 1 |
| 3 | Writing: descriptions of bill, entry and card purchase; notes of salary payment and salary line; Funrural recompute | `finance` | after 1 |
| 4 | Writing up to 5.000: reopening an account, a month and a contract; removing a fixação (`texto-longo-2.patch`, ready and forgotten: check it on the newest line) | `finance` | after the one that carries `20270209100000` |
| 5 (built, except the bell) | Writing: reason of a movement and of its undo | `inventory` | after the big one |
| 6 (built) | Writing: note of a payment account | `party` | after the big one |
| 7 | The texts of its 8 checks | `finance` | after the yes, one after the migration |
| 8 | The two of the grain debt | `inventory` | the same |
| 9 | Step and comment | `tasks` | the same |

## Notes for the Architect

- Servers: `finance` `text.rs:3` (`NOTES`, `DESCRIPTION`, `RECOMPUTE_NOTE`, `UNMARK_REASON`; the names in the same file keep 200), `contract.rs:485`, `salary_lines.rs:53`, `quality_limit.rs:130` (the three reads of part 1), `reopen_reason.rs:6`, `offset_reason.rs:4`, `waiver_shortfall_charge.rs:11`, `allocation.rs:8`, `document.rs:746` (not `:343`, which are names and numbers read from the paper); `inventory` `text.rs`, `grain_debt_reason.rs:4`; `party` `payment_account/mod.rs:8`; `tasks` `text.rs:3-5`.
- Screens, in `frontend/src/features`: search `maxLength={200}`, `_MAX = 200`, `= 500`, `= 2000` and "caracteres" in `finance`, `inventory`, `party` and `tasks`, and change only the fields above (`paid-by-other-schema.ts`, `withholding-tax-schema.ts` and "Nota" of an input purchase are names or numbers).
- Docs in the same change: the 200, 500 and 2.000 still written in the modules' docs and screens' specs of these fields.

**Out of scope:** line breaks where they are refused today; the 5.000 ones; the cut of what goes out by e-mail and WhatsApp.

## Question for the owner (named again before the click of the release that carries them)

- **Q1 (database). "Posso aumentar no banco o limite de 12 textos (motivos, descrições, etapas e comentários), de 200, 500 e 2.000 para 10.000 caracteres? Nenhum dado muda."** Example: a comment in a task stops at 2.000 today. **Recommended: yes.** Without it, parts 7 to 9 stay out, and the migrations must leave the publication that carries them.
