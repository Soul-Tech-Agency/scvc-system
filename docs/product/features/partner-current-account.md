# Conta corrente de sócio (sócio current account)

**Status:** specified: the model decided by the user on 2026-12-10, the Dr. Marco facts and the priority on 2026-12-11 (Decisions below); S0 (the read-only position, the user's goal of 2026-12-11) waits for Q-16 to Q-18 only; slices S1 to S3 wait for Q-1 to Q-9, S4 for Q-10 to Q-12, S5 for P-1 and P-2 (the user's OK and the accountant) · **Backlog:** number to be given by the Maestro · **Track:** Full (money, bank movements, permissions, personal data, a new aggregate and tables) · **Not before:** the finance module is free (after #123 is in production; user, 2026-12-10) · **Modules:** `finance` (new aggregate, settings sócios, titles, settlements, transactions, purchases, reports, export, audit), `inventory` (the grain debt, spec in parallel), `fiscal` (only if P-1 needs an NF), `mcp` (assistant), frontend · **Company kinds:** SCVC Cerealista (`GrainMerchant`); the farm is Q-8 · **Architect:** one model with #126 (encontro de contas, non-sócio partners) and the related features (see Relations)

The rules will live in a new finance topic file (proposed `backend/crates/finance/docs/shareholder-accounts.md`), written by the PO once the questions are answered; until then this spec holds the decisions. Existing rules it builds on: [Settings, sócios](../../../backend/crates/finance/docs/board-price-and-settings.md#settings), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [company kinds](../../../backend/crates/finance/docs/company-kinds.md), [negative producer balance](negative-producer-balance.md).

## Problem

The sócios of SCVC Cerealista (today Marco, Marco Filho and Carlos in Settings) and the company owe each other money all the time: a sócio sells his grain to the company with no money moving, puts money in (Carlos's aporte of R$ 50.000,00), takes money out, takes more corn than he had, and the company pays bills that are his. The accountant already sees this as one running current account per sócio. The system has no such thing: a grain sale becomes a payable to him, his bills are booked as company expenses (they inflate the expense report the sócios read, #76), his corn debt sits as a negative stock balance in sacas with no value, and "who owes whom" is worked out by hand.

## Who

- The owner and the finance clerk, who post the entries and settle in cash.
- The sócios, who want one balance they can trust.
- The accountant (Lucro Real), who reads the ledger and classifies its entries.

## Terms

- **Sócio:** a partner in Settings `shareholder_ids` ([Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)). Nothing else makes a partner a sócio.
- **Conta corrente do sócio (the ledger):** one running ledger in R$ per sócio per company (`ShareholderAccount`, name the Architect's).
- **Crédito:** the company owes the sócio more. **Débito:** the sócio owes the company more.
- **Saldo:** credits minus debits. Shown as "A favor de {sócio}" (positive), "A favor da empresa" (negative) or "Zerado".
- **Dívida de grão (grain debt):** the sacas a sócio took beyond his balance, kept in `inventory` (spec in parallel), with status "cobrada" (`charged`) once converted into R$.
- **Retirada de sócio:** money the sócio takes out. Not the grain "Retirada" (`Withdrawal`) of the glossary (see Contradictions C-4).

## Decisions (user, 2026-12-10)

| # | Decision |
|---|---|
| D-1 | The relationship between a sócio and SCVC Cerealista is a running current account, which is also how the accountant sees it. It builds on the existing "sócios" setting in finance. |
| D-2 | One running ledger per sócio, in R$, at SCVC Cerealista. |
| D-3 | Credits: the grain the sócio sells to the company (no bank movement); aportes (e.g. Carlos's R$ 50.000,00). |
| D-4 | Debits: bills the company pays on the sócio's behalf ("pagamento por conta do sócio" is born as a debit in his ledger, never as a company expense); retiradas de sócio. |
| D-5 | Cash settlements move both a bank account and the ledger. |
| D-6 | The balance shows who owes whom; netting is implicit; there is no offset operation. |
| D-7 | Grain owed in sacas stays in `inventory` as a grain debt until a price is set. A price per saca can be set for a grain debt to convert it into R$: the conversion closes the grain debt (status `charged`) and posts a debit of sacas × price in the sócio's ledger, recording the price, the date and who set it. It is reversible only by a reversal plus a new entry. |
| D-8 | Dr. Marco (Marco Antônio Martins Ramos): his corn debt is priced at R$ 60,00 per saca. At today's balance (about 3.006 sc, about R$ 180.380) for illustration only: the conversion uses the balance confirmed at conversion time. |
| D-9 | Track Full. No code until the finance module is free (after #123 is in production). |
| D-10 | Hard rules: no change to existing production data without the user's explicit OK; history migrations only by reversal plus new entry, never delete; audit on everything; the assistant writes only through preview and confirm. |

## Decisions (user, 2026-12-11)

Priority of the day: get the Cerealista's stock and finances right. Goal: one screen or report with Dr. Marco's position: R$ owed, sacas owed, and the net after the offset (S0).

| # | Decision | Effect here |
|---|---|---|
| E-1 | Dr. Marco owes the Cerealista corn in sacas; that debt is priced at R$ 60,00 per saca so it can be shown in R$. | D-8 confirmed; S0 shows the sacas and their value (AC-25). Whether showing it also posts the conversion now is Q-16. |
| E-2 | His corn sale to the Cerealista on 23/09/2026 was not paid in cash: it is settled against his debt (offset). | P-2 and Q-13 narrowed: that sale's value is a credit against his debt, never a cash payment to him (AC-26). In the ledger the netting stays implicit (D-6). |
| E-3 | His retiradas de sócio are disregarded for now (still unclear what they were). | Past retiradas enter neither S0 nor the ledger history (S5); the "Retirada de sócio" kind of D-4 is unchanged; A-1's retirada part waits. |
| E-4 | Carlos's R$ 50.000,00 aporte is a debt the Cerealista owes Carlos. | A credit in Carlos's ledger (D-3), "A favor de Carlos"; A-1's aporte part answered by the user (a loan, not capital); whether it is in production and how stays in P-2. |
| E-5 | Sócios are not charged the Cerealista's fees (armazenagem, limpeza, secagem, quirera). | No fee is a debit in a sócio's ledger or a line of S0. Drying and cleaning on withdrawals: #123 ([Sócios fee-free](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal)); storage: not defined yet ([inventory Pending](../../../backend/crates/inventory/CLAUDE.md), item 1); quirera: Q-19; existing fee receivables of sócios: Q-20. |
| E-6 | Salaries and Marco Filho's stored corn (already paid) do not enter the sócio settlement. | Out of the ledger and of S0 (AC-26); Q-13 narrowed. |
| E-7 | The Hiperagro deal was Marco's own direct sale; the Cevamix CTR2610 deal belongs to Marco Filho, not the Cerealista. | Neither deal credits or debits a ledger; they stay partner contracts ([sale-allocations](sale-allocations.md) AC-34, ADR 0038). Marco's withdrawals for Hiperagro stay in his grain balance, so they count in his sacas owed. See C-7. |
| E-8 | Producers with negative grain balances (named by the user) are fine and not charged yet; a "Deixar de cobrar" option is included. | Rule of #127 (inventory-reality rule 2, AC-12, its Q-4 and Q-5), not of this feature; whether it also applies to a sócio's grain debt is Q-21. |

## User stories

- **US-1** As the owner, I want one ledger per sócio with its running balance, so that I know at any moment who owes whom and how much.
- **US-2** As the finance clerk, I want to post an aporte or a retirada de sócio from a bank or cash account, so that the account and the ledger move together.
- **US-3** As the finance clerk, I want to settle a balance in cash in either direction, so that the ledger goes down with the bank movement.
- **US-4** As the finance clerk, I want to pay a bill "por conta do sócio", so that it debits his ledger and never shows as a company expense.
- **US-5** As the owner, I want to set a price per saca on a sócio's grain debt and convert it into R$, so that the sacas he owes become money in his ledger.
- **US-6** As the finance clerk, I want the grain a sócio sells to the company to credit his ledger, so that no payable to him is paid in cash for it.
- **US-7** As the owner, I want to correct an entry only by reversing it and posting a new one, so that the history the accountant read never changes.
- **US-8** As the owner and the accountant, I want the statement of a period on screen and exported, so that it can be checked and booked.
- **US-9** (E-1, E-2) As the owner, I want one screen with a sócio's position (the R$ he owes or is owed, the sacas he owes, and the net after the offset), so that I can settle with Dr. Marco now, before the ledger and the accountant's answers.

## Acceptance criteria

Texts users read are pt-BR. Money in cents in the API, R$ on screen; quantities in grams in the API, sacas of 60 kg on screen. Every AC whose rule is new points to the topic file to be written (`shareholder-accounts.md`, "SA" below) and to the decision it comes from.

**The sócio's position, read only (S0; E-1, E-2; waits for Q-16 to Q-18)**

- **AC-25** (E-1; [stock balances, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances)) Given Dr. Marco with a negative corn balance, when a member with the read permission (Q-6) opens his "Posição do sócio", then each negative balance is a line "Grão devido: {produto} {safra}: {sc} sc", valued at the reference price of E-1 (`quantity_grams × price_per_sack / 60_000`, half up to the cent) as "Valor de referência: R$ {valor} (R$ 60,00/sc)"; at the illustration of AC-17, 3.006,33 sc give R$ 180.379,80. The sacas are the system's balance at that moment, never typed (how much of it is missing history is #127 Q-23).
- **AC-26** (E-2, E-5, E-6) Given his open titles with the company, then the screen lists, line by line, what the company owes him (the 23/09/2026 corn purchase's payable, at its open amount) and what he owes the company, leaving out salaries (titles of origin `EmployeePayment`), fee receivables (E-5, Q-20) and anything already paid; once S1 exists, the ledger's balance is one more line.
- **AC-27** (E-1, E-2; AC-2 texts) Given those lines, then "Saldo após o encontro" = what the company owes him − what he owes − the grain debt's reference value, shown "A favor de {sócio}: R$ x", "A favor da empresa: R$ x" or "Zerado".
- **AC-28** (D-10) Given the screen, then nothing is written: no title is settled, no grain debt is charged, no ledger entry is posted; it carries "Posição para conferência: nada foi lançado." Posting follows S1 to S5 (and Q-16).
- **AC-29** (A-2) Given the 23/09/2026 purchase, then its line shows the gross value, the taxes withheld as registered, and the net that counts in the net, until the accountant answers A-2; a different answer changes the purchase's withholdings by its own rules ([withholdings](../../../backend/crates/finance/docs/withholdings.md)), never this screen.

**The ledger (S1)**

- **AC-1** (D-1, D-2; [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)) Given a partner in Settings `shareholder_ids` of SCVC Cerealista, when a member with the read permission (Q-6) opens "Financeiro › Conta corrente de sócios", then the sócio is listed with his balance; a partner who is not a sócio has no ledger and an entry for him answers 422 "Só um sócio cadastrado nas configurações tem conta corrente." (SA, Entities).
- **AC-2** (D-2, D-6; SA, Balance) Given a sócio's entries, then the balance is the sum of the credits minus the debits not reversed, computed, never stored by hand, and shown as "A favor de {sócio}: R$ x", "A favor da empresa: R$ x" or "Zerado"; there is no offset operation and no entry pairs credits with debits.
- **AC-3** (D-1; SA, Entities) Given each entry, then it carries its kind, direction (crédito or débito), amount above 0 (capped as every money input, [finance CLAUDE.md, Money](../../../backend/crates/finance/CLAUDE.md#money-prices-and-quantities)), its date, a description, who posted it and when, and its origin (the account movement, title, purchase or grain debt that caused it).
- **AC-4** (D-3, D-5; [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md)) Given Carlos is a sócio, when the clerk posts an "Aporte" of R$ 50.000,00 on 05/12/2026 into the bank account "Sicredi", then in one transaction the account gets an entry (`In`) of R$ 50.000,00 and Carlos's ledger a credit of R$ 50.000,00; the account's entry shows "Aporte de Carlos" and opens his ledger. (Whether Carlos's real aporte is already in production is P-2.)
- **AC-5** (D-4, D-5) Given Marco is a sócio, when the clerk posts a "Retirada de sócio" of R$ 10.000,00 from the account "Caixa", then the account gets an `Out` of R$ 10.000,00 and Marco's ledger a debit of R$ 10.000,00.
- **AC-6** (D-5, D-6) Given Marco's balance "A favor da empresa: R$ 30.000,00", when the clerk posts an "Acerto em dinheiro" received from Marco of R$ 30.000,00 into "Sicredi", then the account gets an `In` and the ledger a credit, and the balance becomes "Zerado"; the same in the other direction (the company pays, `Out` and debit). The amount is never limited by the balance: a settlement above it reverses who owes whom (Q-4).
- **AC-7** (D-5; [accounts and transactions, Transaction](../../../backend/crates/finance/docs/accounts-and-transactions.md#transaction)) Given an entry that moves an account, then its account entry obeys the account's rules (a live account of the company, date not before its opening) and is created and reversed only through the ledger entry ("Este lançamento é da conta corrente de um sócio: estorne pela conta corrente.").
- **AC-8** (D-7, D-10; SA, Reversal) Given an entry, when a member with the write permission reverses it with a reason, then a reversing entry of the same amount and opposite direction is posted, linked to it, with its own date, and the account movement it caused is reversed in the same transaction; the original stays visible as "Estornado". An entry is reversed once ("Este lançamento já foi estornado."); no entry is ever edited or deleted (Q-5).
- **AC-9** (D-10; [integration, Audit](../../../backend/crates/finance/docs/integration.md)) Given any write (post, reverse, convert), then it is audited with the sócio as subject, amounts and descriptions as personal fields, and the read permission of the ledger as `read_permission`.
- **AC-10** (SA, Routes) Given the statement of a sócio for a period, then it lists the opening balance, each entry by date with its running balance, and the closing balance; it is exported in CSV and PDF (Q-7), and the company export (`export_company`) carries every ledger entry, reversed ones included.
- **AC-11** (D-1; [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)) Given a sócio removed from `shareholder_ids`, then his ledger, its history and its balance stay visible; what he may still receive is Q-3.

**Pagamento por conta do sócio (S2)**

- **AC-12** (D-4; [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md)) Given a bill of Marco's farm (energy, R$ 2.400,00, payee the energy company), when the clerk registers it marked "Por conta do sócio: Marco" and pays it from "Sicredi", then the account gets the `Out` as any payment, and Marco's ledger a debit of the amount paid (interest included, discount deducted), linked to the bill; the moment of the debit (at registration or at payment) is Q-2.
- **AC-13** (D-4; [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md)) Given such a bill, then it is never in the expense report (no line, total or supplier) nor counted as an expense in the category report, as the inter-company categories are left out today; the way it is classified is Q-9.
- **AC-14** (D-7, D-10) Given the payment of such a bill reversed (estorno da baixa), then the debit is reversed with it (AC-8).

**Grain debt converted into R$ (S3; depends on the inventory grain debt spec)**

- **AC-15** (D-7; SA, Grain debt) Given a sócio with a grain debt in `inventory`, when the owner (or the permission of Q-6) opens "Cobrar em R$", types a price per saca and the date, then the preview shows the confirmed balance in sacas at that moment, the price, the value (`quantity_grams × price_per_sack / 60_000`, rounded half up to the cent, [Money](../../../backend/crates/finance/CLAUDE.md#money-prices-and-quantities)) and the resulting ledger balance; nothing is written until confirmed.
- **AC-16** (D-7) Given the confirmation, then in one transaction the grain debt becomes `charged` and the ledger gets a debit of the value, recording the sacas, the price, the date and who set it; when the grain debt changed since the preview, nothing is written and the answer is 409 "A dívida de grão mudou desde a prévia. Confira e confirme de novo."
- **AC-17** (D-8) Given Dr. Marco's corn debt confirmed at conversion as, for example, 3.006,33 sc, and the price R$ 60,00 per saca, then the debit is R$ 180.379,80; the real figure is the balance confirmed at that moment, never the illustration.
- **AC-18** (D-7, D-10) Given a conversion, when it is reversed, then the debit is reversed and the grain debt goes back to open in `inventory` (the inventory spec defines how); a new price is a new conversion. A conversion is never edited.
- **AC-19** (P-1) No conversion is posted in production until P-1 is answered (NF and tax of the corn the company delivered).

**The sócio's grain sold to the company (S4; blocked by Q-10 to Q-12)**

- **AC-20** (D-3; [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md)) Given a sócio's grain bought by the company and priced, then his ledger gets a credit of the value set by Q-10 and Q-12 and no cash payment to him is due for it; the stock, the harvest position and the purchase's figures stay as for any purchase. When the purchase is undone, the credit is reversed (AC-8).

**Assistant, permissions, company kinds**

- **AC-21** (D-10; [mcp-assistant](mcp-assistant.md)) Given the assistant, then every ledger write it makes goes through a preview and the member's confirmation; whether it gets ledger operations at all in S1 is Q-6.
- **AC-22** (Q-6) Given a member without the ledger read permission, then the menu entry is hidden and the routes answer 403; the ledger of one company is never seen from another.
- **AC-23** (Q-8; [company kinds](../../../backend/crates/finance/docs/company-kinds.md)) Given a farm company, then the screens hide the feature, as they hide the Settings sócios today, unless Q-8 says otherwise.

**History (S5; blocked by P-2)**

- **AC-24** (D-10) The release changes no existing title, settlement, transaction, purchase, balance or category. Moving past records into a ledger runs only after the user's explicit OK, by reversal plus new entry, never by edit or delete, through a dry run listed to the user first, and before the affected months are closed ([period-close](period-close.md), spec in parallel).

## Slices

| # | Slice | Contents | State |
|---|---|---|---|
| S0 | Sócio's position, read only (Dr. Marco first) | AC-25 to AC-29 | waits for Q-16 to Q-18; needs no accountant answer, no ledger and no write; first to build when the finance module is free |
| S1 | The ledger with cash entries | AC-1 to AC-11, AC-21 to AC-23: aporte, retirada de sócio, acerto em dinheiro, reversal, statement and export | specified; waits for Q-1, Q-3 to Q-8 and the Architect; no code before #123 is in production |
| S2 | Pagamento por conta do sócio | AC-12 to AC-14 | waits for Q-2, Q-9 |
| S3 | Grain debt into R$ | AC-15 to AC-19 | waits for the inventory grain debt spec, Q-1 and P-1 for production |
| S4 | Grain sold by a sócio credits the ledger | AC-20 | waits for Q-10 to Q-12 |
| S5 | History | AC-24 | waits for P-2 (the user and the accountant) |

## Out of scope

- Offsets for partners who are not sócios (#126 encontro de contas).
- Interest or monetary correction on the balance, unless Q-4 says otherwise.
- The sócio's own sales of his grain to third parties (partner contracts, ADR 0019): unchanged.
- Issuing any NF (only if P-1 requires it, in `fiscal`, as its own feature).
- Changing any past record (S5 only on the user's OK).
- (2026-12-11) Past retiradas de sócio (E-3); salaries and Marco Filho's stored corn already paid (E-6); the Hiperagro and Cevamix CTR2610 deals (E-7); any fee charged to a sócio (E-5).
- Charging or waiving the grain debts of producers who are not sócios: #127 (E-8).

## Relations and dependencies

- **#126 encontro de contas** (spec on `agent/po-offset`): offsets for non-sócios; a sócio never needs it (D-6). The Architect defines one model for both. Still needed on its own (2026-12-11): it serves every producer who is not a sócio, both company kinds, e.g. a charged grain debt (#127 AC-8) netted against his next purchase; settling the 23/09/2026 payable against Dr. Marco's ledger (Q-13) needs the same "settlement without an account".
- **#127 inventory reality** (spec on `agent/po-inventory`): the grain debt, its charge and "Deixar de cobrar" (E-8). Its Q-7 (a sócio's debt as an ordinary receivable) is superseded by D-7 here (C-6); its Q-6 (refuse a charge above the company's own stock) would refuse Dr. Marco's conversion (about 3.006 sc against about 1.329 sc of own corn), and its Q-23 (how much of his balance is missing history) changes his sacas owed; neither blocks S0.
- **#108 Retirada de sócio** (backlog idea, 2026-11-26): overlaps this feature and conflicts with D-3/D-6 (C-1).
- **#71** as named in the task is, in the backlog, "Sale contract with several buyer CNPJs" (C-5).
- **Inventory grain debt** (spec in parallel) and **#72** negative producer balance: the grain debt and its `charged` status come from there.
- **Period close** (spec in parallel): entries dated into a closed month, and S5's deadline.
- **#76 expense report** and the category report: AC-13.
- **ADR 0038 §3** (Marco Filho's settlement as a manual title linked to the partner contract): C-3.

## Open questions

- **Q-1: Which balance does a grain debt conversion take: per product and harvest, or all harvests of the product together; and may part of it be converted?** | Recommended: one product and harvest at a time, the whole confirmed balance (matches how inventory keeps balances; a partial price is a second conversion later) | Options: per product and harvest, whole / per product across harvests / partial quantity allowed.
- **Q-2: When is a "pagamento por conta do sócio" debited: when the bill is registered or when it is paid?** | Recommended: when paid, by the amount actually paid ("bills the company pays"; an unpaid bill has not cost the company yet) | Options: at payment / at registration.
- **Q-3: May a former sócio (removed from Settings) still get entries?** | Recommended: only reversals and cash settlements, so his balance can be closed; no new aportes, retiradas, bills or conversions | Options: that / nothing at all / everything as before.
- **Q-4: Limits and interest: may the balance go either way without limit, and does it bear interest?** | Recommended: no limit, no block, no interest (D-6 shows who owes whom; the accountant may say IOF or interest is due on a loan to a sócio under Lucro Real, see A-3) | Options: no limit, no interest / a warning above a value / interest.
- **Q-5: Correcting a typing mistake: only reversal and new entry, or also a correction in place (as settlements and lançamentos have, ADR 0022)?** | Recommended: only reversal and new entry, for every entry (D-7/D-10, and the accountant reads the ledger) | Options: reversal only / correction in place while the month is open.
- **Q-6: Permissions and the assistant.** | Recommended: new permissions "Ver conta corrente de sócios" and "Lançar na conta corrente de sócios" (names the Architect's), granted only by an owner (like `shared_account:use`), the grain debt price owner-only; the assistant reads with the read permission and writes with preview and confirm | Options: that / owner only for everything / reuse `title:*` and `transaction:*`; assistant closed (like partner contracts) / open with preview.
- **Q-7: The statement: screen only, or also CSV and PDF; and may each sócio see his own?** | Recommended: screen plus CSV and PDF for the office; no access for the sócio himself now | Options: screen only / with CSV and PDF / a sócio's own login view later.
- **Q-8: Company kinds: only the grain merchant, or the farm too?** | Recommended: grain merchant only on the screens, as the Settings sócios are today; the farm later if asked | Options: grain merchant only / both.
- **Q-9: How is "pagamento por conta do sócio" classified so it stays out of expenses: a system category left out of the reports, or a bill with no category?** | Recommended: a system category "Por conta de sócio" left out of the category and expense reports, as the inter-company ones are (keeps every title with a category) | Options: system category excluded / no category / an ordinary category the reports ignore.
- **Q-10: How is the grain a sócio sells to the company valued?** | Recommended: by the purchase's own price as today (lousa in effect plus premium, or his purchase contract), so the harvest position and the ledger agree | Options: the purchase's price / always the lousa / a price typed for the sócio.
- **Q-11: When is that credit posted: at the ticket or when the purchase is priced?** | Recommended: when priced (an unpriced purchase has no value) | Options: at pricing / at the ticket with a provisional value.
- **Q-12: Funrural on a sócio's grain sale: is the credit the gross or the net of the withheld taxes, and are they withheld at all?** | Recommended: the net, with the taxes withheld as for any producer per his withholding setting, until the accountant says otherwise (A-2) | Options: net with withholding / gross without withholding / the accountant decides per sócio.
- **Q-13: Titles the company already has with a sócio as partner (a receivable for grain sold to him, a payable for his grain): settled against his ledger, or left as titles paid in cash?** Narrowed 2026-12-11: the 23/09/2026 purchase of Dr. Marco's corn is settled against his debt (E-2); salaries and Marco Filho's stored corn already paid stay out (E-6); open is the mechanism and the other titles. | Recommended: a settlement "contra a conta corrente" moves them into the ledger, by hand, one at a time; the Architect checks it is the same mechanism as S2 and S4 | Options: settle against the ledger / keep them as titles / move them all automatically (needs P-2).
- **Q-14: Naming: "Retirada de sócio" (money) next to "Retirada" (grain withdrawal) on the same screens.** | Recommended: always the full "Retirada de sócio" for money and never "Retirada" alone in this feature | Options: "Retirada de sócio" / "Distribuição ao sócio" / the accountant's term.
- **Q-15: Is an aporte always through an account, and is it told apart from a cash settlement?** | Recommended: yes to both: kind "Aporte" vs "Acerto em dinheiro", both through an account, because the accountant books capital and loan repayment differently (A-1) | Options: two kinds / one kind "Entrada do sócio". Note 2026-12-11: Carlos's aporte is a loan the company owes him (E-4), so both kinds may be booked the same way; the two kinds still tell the history apart.
- **Q-16: Does the R$ 60,00 per saca only show Dr. Marco's corn debt in R$ (S0), or also post the conversion into his ledger now?** | Recommended: show only, as "Valor de referência", until P-1 is answered and S3 exists (posting is a sale of corn to him in practice, P-1; and #127 Q-6 would refuse it today) | Options: show only / post now (needs P-1 and #127 Q-6 (b)).
- **Q-17: Where is the reference price kept?** | Recommended: typed by the owner on the sócio's position, per product, stored with who and when, audited; never in code or seed | Options: typed and stored / typed each time, not stored.
- **Q-18: What is "R$ owed" by Dr. Marco on S0: only the corn debt and the 23/09/2026 sale, or also the bills the Cerealista paid on his behalf (today company expenses, P-2)?** | Recommended: S0 shows his open titles and the grain debt (AC-26); past bills enter only through S5, one by one, after the user's OK, so S0 never guesses which expense was his | Options: titles and grain debt only / also a list of bills the user marks now.
- **Q-19: "Quirera" in E-5: is it the impurity discount taken at intake from the sócio's grain, the cleaning residue, or a fee?** | Recommended: the user says which; if it is the impurity discount, see C-8 | Options: the discount is not applied to sócios' tickets / the residue stays the company's (#127 rule 3) and no fee is charged / other.
- **Q-20: Fee receivables already charged to sócios in production (drying and cleaning on withdrawals): canceled, or kept?** | Recommended: kept as they are and listed by the #123 filter for the office to cancel one by one with the user's OK (#123's decision for existing withdrawals; a change to production data needs the user's OK); S0 leaves them out (AC-26) | Options: the office cancels them one by one / all canceled after a dry run and the user's OK / kept and charged.
- **Q-21: Does "Deixar de cobrar" (E-8, #127 AC-12) also apply to a sócio's grain debt?** | Recommended: yes, the same rule (owner only, reason required, the company's loss), so a sócio's debt can be closed without a conversion | Options: yes / no, a sócio's debt is only converted (D-7).

**Pending, with the user and the accountant (not decided; recorded as asked)**

- **P-1: Valuing the company's corn delivered to a sócio is in practice a sale of corn from the company to him: does it need an NF, and how is it taxed, before anything is posted?** The accountant must confirm. Blocks AC-19 in production.
- **P-2: History.** Decided 2026-12-11: Dr. Marco's corn sale of 23/09/2026 is settled against his debt (E-2); his past retiradas stay out (E-3); salaries and Marco Filho's stored corn stay out (E-6); Carlos's aporte is a debt owed to him (E-4). Still open: which past bills paid on Dr. Marco's behalf move from company expense to his ledger (by reversal plus new entry, never delete), with the user's OK and the accountant's view (Lucro Real), before the affected months are closed (period-close); how the 23/09/2026 sale and Carlos's aporte are recorded in production today (a read-only check before S5).

**For the accountant (through the user)**

- **A-1:** the aporte is a loan from the sócio (user, E-4): which form and booking (mútuo; not AFAC, which is future capital)? Retirada de sócio: distribution of profit, pró-labore, or loan to the sócio (waits, E-3)?

None of A-1 to A-3 or P-1 blocks S0: it writes nothing and shows the purchase as registered (AC-28, AC-29).

## Contradictions

C-1 to C-5 were reported on 2026-12-10 (see Relations). New on 2026-12-11, not settled here:

| # | Between | What |
|---|---|---|
| C-6 | #127 Q-7 and AC-8, AC-15 vs D-7 | #127 still treats a sócio's grain debt as an ordinary receivable (a `Sale` transfer from the company's own stock); D-7 (user, 2026-12-10) converts it into a ledger debit. #127 Q-7 should read as answered by D-7, and its charge mechanism and this conversion must be one (the Architect). |
| C-7 | E-7 vs [sale-allocations](sale-allocations.md) AC-34 and ADR 0038 §3 | AC-34 says contract 006 (Cevamix) was sold in Marco Filho's name "with the company's money" and keeps a settlement title between Marco Filho and the Cerealista; E-7 says the deal belongs to Marco Filho, not the Cerealista. Whether CTR2610 is contract 006 and whether that settlement title is still due needs the user. #127 AC-25 also uses CTR2610 (122%) as a company contract's over-delivery. |
| C-8 | E-5 "quirera" vs [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock) and #127 rule 3 | the stock takes the ticket's final weight (net minus the scale's discounts) for every owner; if "not charged quirera" means no impurity discount for sócios, it changes that rule (Q-19). |
| C-9 | E-5 vs #123 | #123 waives a sócio's drying and cleaning only while the per-company switch `shareholder_withdrawals_fee_free` is on (off by default) and only for withdrawals created after; existing fee receivables stay (Q-20). The switch must be on at SCVC Cerealista for E-5 to hold. |
| C-10 | #127 privacy note vs this spec | #127 names natural persons only by labels in the repository; this spec names the sócios. The non-sócio producers of E-8 are not named here. |
- **A-2:** Funrural and the producer's NF on a sócio's grain sale to the company (Q-12).
- **A-3:** IOF or interest on a debit balance of a sócio (a loan from the company to a natural person) under Lucro Real (Q-4).
