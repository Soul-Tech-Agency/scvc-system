# Conta corrente de sócio (sócio current account)

**Status:** specified: the model decided by the user on 2026-12-10, the Dr. Marco facts, the priority and the answers on 2026-12-11, and Q-1 to Q-15 and P-2 answered on 2026-12-14 (Decisions below). S0 to S4 have no open question: ready for the Architect (one ADR with #126 and #131) and `ux-ui-designer`. Night decisions of 2026-12-14 (G-1 to G-5) and answers of 2026-12-15 (H-1 to H-6) added. No question open with the user. Open: P-1 (sócio) with the accountant (posting a conversion in production), H-5's simulation before it, A-1 to A-3, and the accountant's A-1 to A-3, none blocking the build · **Backlog:** number to be given by the Maestro (#128 in the specs) · **Track:** Full (money, bank movements, permissions, personal data, a new aggregate and tables) · **Not before:** the finance module is free (after #123 is in production; user, 2026-12-10) · **Modules:** `finance` (new aggregate, settings sócios, titles, settlements, transactions, purchases, reports, export, audit), `inventory` (the grain debt, #127), `fiscal` (only if P-1 needs an NF), `mcp` (assistant), frontend · **Company kinds:** SCVC Cerealista (`GrainMerchant`); the farm is Q-8 · **Architect:** one model with #126 (encontro de contas, non-sócio partners), #131 (intercompany balances) and #127's grain debt charge (C-6): the settlement without a bank account and "Não cobrar" are **one shared mechanism** for #126, #128 and #131, designed once

The rules live in the finance topic file [shareholder-accounts.md](../../../backend/crates/finance/docs/shareholder-accounts.md) ("SA" in the ACs), written on 2026-12-14. Existing rules it builds on: [Settings, sócios](../../../backend/crates/finance/docs/board-price-and-settings.md#settings), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [company kinds](../../../backend/crates/finance/docs/company-kinds.md), [negative producer balance](negative-producer-balance.md).

## Problem

The sócios of SCVC Cerealista (today Marco, Marco Filho and Carlos in Settings) and the company owe each other money all the time: a sócio sells his grain to the company with no money moving, puts money in (Carlos's aporte of R$ 50.000,00), takes money out, takes more corn than he had, and the company pays bills that are his. The accountant already sees this as one running current account per sócio. The system has no such thing: a grain sale becomes a payable to him, his bills are booked as company expenses (they inflate the expense report the sócios read, #76), his corn debt sits as a negative stock balance in sacas with no value, and "who owes whom" is worked out by hand.

## Who

- The owner and the finance clerk, who post the entries and settle in cash.
- The sócios, who want one balance they can trust.
- The accountant (Lucro Real), who reads the ledger and classifies its entries.

## Terms

- **Sócio:** a partner in Settings `shareholder_ids` ([Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)). Nothing else makes a partner a sócio.
- **Conta corrente do sócio (the ledger):** one running ledger in R$ per sócio per company (`ShareholderAccount`, name the Architect's).
- **Posição do sócio (S0):** a read-only screen that sums what the company owes the sócio, what he owes it in R$ and in sacas, and the net, from existing records, before and alongside the ledger.
- **Crédito:** the company owes the sócio more. **Débito:** the sócio owes the company more.
- **Saldo:** credits minus debits. Shown as "A favor de {sócio}" (positive), "A favor da empresa" (negative) or "Zerado".
- **Dívida de grão (grain debt):** the sacas a sócio took beyond his balance, kept in `inventory` (#127), with status "cobrada" (`charged`) once converted into R$, or "perdoada" once not charged.
- **Valor de referência:** the grain debt in R$ at the reference price the owner typed; shown, never posted.
- **Contas pagas pela Cerealista em nome do sócio:** existing company payables the owner marks as paid on a sócio's behalf; shown as his debt on S0, the books unchanged.
- **Retirada de sócio:** money the sócio takes out. Not the grain "Retirada" (`Withdrawal`) of the glossary; always written in full (Q-14, F-1).
- **Não cobrar / Deixar de cobrar:** the decision not to charge a charge or a debt, at launch ("Não cobrar") or later ("Deixar de cobrar"), recorded with who decided and the reason (E-12); the same mechanism as #131's waiver of an intercompany balance.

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

Priority of the day: get the Cerealista's stock and finances right. Goal: one screen with Dr. Marco's position: R$ owed, sacas owed, and the net after the offset (S0). #126 and #131 come after S0, with one settlement mechanism.

| # | Decision | Effect here |
|---|---|---|
| E-1 | Dr. Marco owes the Cerealista corn in sacas; that debt is priced at R$ 60,00 per saca so it can be shown in R$. The price is **shown only**, as "Valor de referência" (Q-16), typed by the owner, stored and audited, never in code (Q-17). | D-8 confirmed; S0 (AC-25, AC-25a); posting the conversion stays S3, in production after P-1. |
| E-2 | His corn sale to the Cerealista on 23/09/2026 was not paid in cash: it was settled precisely against the bills the Cerealista paid on his behalf. | S0 shows the sale as a credit and those bills as his debt (AC-26, AC-26a); never a cash payment to him. |
| E-3 | His retiradas de sócio are disregarded for now (still unclear what they were). | Past retiradas enter neither S0 nor the history (S5); the "Retirada de sócio" kind of D-4 stays. |
| E-4 | Carlos's R$ 50.000,00 aporte is a debt the Cerealista owes Carlos. | A credit in his ledger; A-1's aporte part answered by the user (a loan, not capital). |
| E-5 | Sócios are not charged armazenagem, limpeza or secagem. **Quirera can be charged to sócios** (Q-19; removed from the free fees). | No storage, cleaning or drying fee is a debit or an S0 line; a quirera charge is an ordinary charge, with "Não cobrar" (E-12). Drying and cleaning on withdrawals: #123 ([Sócios fee-free](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal)); storage: not defined yet ([inventory Pending](../../../backend/crates/inventory/CLAUDE.md), item 1). |
| E-6 | Salaries and Marco Filho's stored corn (already paid) do not enter the sócio settlement. | Out of the ledger and S0 (AC-26, AC-26a). |
| E-7 | The Hiperagro deal was Marco's own direct sale; the Cevamix CTR2610 deal belongs to Marco Filho, not the Cerealista, and there is **no settlement** between Marco Filho and the Cerealista for it (the decision of 2026-12-04 wins). CTR2610 is the Cerealista's sale contract 006/2026 in production (checked read-only); nothing in production changes until the user decides. | Neither deal credits or debits a ledger; [sale-allocations](sale-allocations.md) AC-34 updated; C-3 and C-7 resolved. Marco's withdrawals for Hiperagro stay in his grain balance, so they count in his sacas owed. |
| E-8 | Producers with negative grain balances (named by the user) are fine and not charged yet; a "Deixar de cobrar" option exists, also for a sócio's grain debt (Q-21). | #127's rule; AC-30. |
| E-9 | Fee receivables already charged to sócios are kept; the office cancels them one by one with the user's OK (Q-20). | S0 leaves drying, cleaning and storage fee receivables out (AC-26). |
| E-10 | (Q-18, the recommendation rejected) The bills the Cerealista paid on Dr. Marco's behalf are listed and summed on S0 as his debt in R$, as "Contas pagas pela Cerealista em nome do sócio"; without them the 23/09/2026 sale would read as money still owed to him. If reclassifying them in the books depends on the accountant, the books stay as they are for now. | AC-26a: the owner marks existing paid payables; the titles, categories and reports don't change. |
| E-11 | (#127 Q-23) Dr. Marco's ~3.006 sacas are all real debt: he sold corn he didn't have and delivered the Cerealista's corn to fulfil that sale. The system's number is used as is; no opening-balance adjustment. | AC-25 reads the balance as is; #127 DF-8 drops. |
| E-12 | **Every charge or debt** (quirera, fees, grain debt) offers "Não cobrar" when it is launched, recorded with who decided and the reason; the same mechanism as "Deixar de cobrar" later, and as #131's "Não cobrar" of an intercompany balance. **Also on the charge itself after it is created** (user, 2026-12-11, note for the Architect): the withdrawal fee and the grain debt are created automatically, with no launch by a person, so "Não cobrar" must be available on the existing charge, otherwise an automatic charge could never be waived. | AC-30, AC-31 here; the other modules in C-11. |
| E-13 | The recommendations the user saw and accepted on 2026-12-11: **Q-6** (permissions and the assistant), **Q-16**, **Q-17**, **Q-20**, **Q-21**. Q-18 rejected (E-10); Q-19 answered (E-5); #127 Q-23 answered (E-11); C-7 settled (E-7). Q-1 to Q-5 and Q-7 to Q-15 were not presented to the user then (answered 2026-12-14, F-1). | Q-6 in the ACs' permissions; the others as cited. |

## Decisions (user, 2026-12-14)

Answers to the consolidated question list, group E ([decisions log](../../delivery/decisions.md), entry "2026-12-14 (evening)"). "F" numbers them here, apart from the D and E series above.

| # | Decision | Effect here |
|---|---|---|
| F-1 | Every recommendation of **Q-1 to Q-15** accepted, Q-12 with F-2's change: Q-1 one product and harvest at a time, the whole confirmed balance; Q-2 debited when paid, by the amount paid; Q-3 a former sócio takes only reversals and cash settlements; Q-4 no limit, no block, no interest; Q-5 reversal and new entry only; Q-7 screen plus CSV and PDF for the office, no sócio access now; Q-8 grain merchant only on the screens; Q-9 a system category "Por conta de sócio" left out of the category and expense reports; Q-10 the purchase's own price; Q-11 at pricing; Q-13 existing titles settled "contra a conta corrente" by hand, one at a time; Q-14 always "Retirada de sócio" for money; Q-15 two kinds, "Aporte" and "Acerto em dinheiro", both through an account. | AC-4 to AC-6, AC-10 to AC-13, AC-15, AC-20, AC-23, AC-32; rules in SA |
| F-2 | (Q-12) The credit for a sócio's grain sold to the company is the purchase's net; **Funrural is withheld only when the purchase has the producer's NF**, a purchase "S/ Nota" has none (the user's A-7 rule, the same for every producer). | AC-20, AC-29; C-13 |
| F-3 | (P-2) Yes: Dr. Marco's old bills move into his sócio account, and his corn sale of 23/09/2026 is settled against that debt, with no bank payment. | AC-24, AC-24a; P-2 and A-4 closed; C-12 settled, its report part is Q-22 |
| F-4 | Dr. Marco's grain debt is priced at R$ 60,00 per saca (confirms D-8 and E-1). | AC-25, AC-17; posting the conversion in production still waits P-1 |
| F-5 | Carlos's R$ 50.000,00 is the Cerealista's debt to him: an "Aporte" in his sócio account. How it is recorded in production today: the user answers separately (P-3). | AC-24b |
| F-6 | Sócios pay no storage, cleaning or drying fees; quirera may be charged to sócios (confirms E-5). | AC-33 |
| F-7 | #108 "Retirada de sócio" is replaced by this feature. | C-1 settled |
| F-8 | The accountant's A-1 to A-3 stay open. | Pending in SA; none blocks the build |
| F-9 | Hard rule restated: no change to production data; any data move (F-3, F-5) only after the user's "pode aplicar" on a dry run. | AC-24 |

## Decisions (user, 2026-12-14, night)

Entries "2026-12-14 (night)" and "2026-12-14 (night, 2)" of the [decisions log](../../delivery/decisions.md), where Dr. Marco is "S1".

| # | Decision | Effect here |
|---|---|---|
| G-1 | (reading (b)) Dr. Marco's corn purchase of 23/09/2026 (**R$ 120.011,40**) and the loan (**R$ 170.570,45**) are entries in his sócio account; the balance of **R$ 50.559,05** stays in his account, owed by him. **No encontro de contas between the Cerealista and the Fazenda** for this (the Fazenda is his, in his CPF). Supersedes the same night's "offset them in an encontro de contas". | AC-24a; #131 doesn't take these two items |
| G-2 | The same account takes his grain debt: about 3.006 sc of corn at R$ 60,00/saca. **The user informs the opening quantity; the rest is debt.** Supersedes E-11 ("all is debt, no opening-balance adjustment"). **Settled by H-2 (2026-12-15): the opening quantity is 0, so E-11 holds.** | AC-25, AC-24a |
| G-3 | The same account takes his **192 sc of quirera** (corn residue). Quirera is **charged in grain, never in money**; "Não cobrar" applies per balance, with a reason. | AC-26, AC-33, AC-24a; replaces the money reading of E-5 and F-6 for quirera |
| G-4 | Sócio fees exempt **always**, not tied to #123's switch `shareholder_withdrawals_fee_free`: no storage, cleaning or drying; quirera may be charged (in grain, G-3). | AC-33; C-9 settled; C-14, Q-24 |
| G-5 | How the loan is recorded in production today is read by the dry run. | AC-24a |

## Decisions (user, 2026-12-15)

Entry "2026-12-15" of the [decisions log](../../delivery/decisions.md) (questions-2026-12-15.md, section 4). Question codes that repeat across specs carry their suffix: "(sócio)" here, "(fech.)" in period-close.

| # | Decision | Effect here |
|---|---|---|
| H-1 | **Q-22 (sócio): yes.** Dr. Marco's past bills, when moved into his ledger, leave the expense reports of the months they were paid in: re-categorized "Por conta de sócio" through the dry run and "pode aplicar", audited, **only in months not closed**. | AC-24a |
| H-2 | **Q-23 (sócio): his opening corn is 0 sc.** No opening entry; his whole negative corn balance (3.006,35 sc in the production check of 2026-12-15) is debt. Supersedes G-2's opening quantity and restores E-11. | AC-25, AC-24a; C-15 settled |
| H-3 | **Q-24 (sócio): yes.** The #123 switch "Retiradas de sócios sem taxa" is hidden from the Settings screen; nothing is dropped from the database; the exemption holds always (G-4). | AC-33 |
| H-4 | **P-3 answered:** Carlos's R$ 50.000,00 is recorded in production as an aporte. | AC-24b |
| H-5 | **#127's P-1 (conversion refused when the Cerealista's own stock lacks the corn): conditional.** Before keeping that refusal, the conversion is simulated with Dr. Marco's real debt; if it would be refused (the corn already left physically), the rule goes back to the user, since it would be wrong. | AC-15, AC-19; C-6 |
| H-6 | Residues (quirera and others) may or may not be charged, case by case; "Não cobrar" where it applies. | AC-33 (confirms G-3) |

## User stories

- **US-1** As the owner, I want one ledger per sócio with its running balance, so that I know at any moment who owes whom and how much.
- **US-2** As the finance clerk, I want to post an aporte or a retirada de sócio from a bank or cash account, so that the account and the ledger move together.
- **US-3** As the finance clerk, I want to settle a balance in cash in either direction, so that the ledger goes down with the bank movement.
- **US-4** As the finance clerk, I want to pay a bill "por conta do sócio", so that it debits his ledger and never shows as a company expense.
- **US-5** As the owner, I want to set a price per saca on a sócio's grain debt and convert it into R$, so that the sacas he owes become money in his ledger.
- **US-6** As the finance clerk, I want the grain a sócio sells to the company to credit his ledger, so that no payable to him is paid in cash for it.
- **US-7** As the owner, I want to correct an entry only by reversing it and posting a new one, so that the history the accountant read never changes.
- **US-8** As the owner and the accountant, I want the statement of a period on screen and exported, so that it can be checked and booked.
- **US-9** (E-1, E-2, E-10) As the owner, I want one screen with a sócio's position (what the company owes him, the bills it paid for him, the sacas he owes and their value, and the net), so that I can settle with Dr. Marco now, before the ledger and the accountant's answers.
- **US-10** (E-12) As the owner, I want to decide not to charge a charge or a debt, when it is launched or later, with my reason recorded, so that nothing is charged by accident and every waiver is traceable.

## Acceptance criteria

Texts users read are pt-BR. Money in cents in the API, R$ on screen; quantities in grams in the API, sacas of 60 kg on screen. Every AC whose rule is new points to [shareholder-accounts.md](../../../backend/crates/finance/docs/shareholder-accounts.md) ("SA" below) and to the decision it comes from. Permissions (Q-6, accepted 2026-12-11): "Ver conta corrente de sócios" (read) and "Lançar na conta corrente de sócios" (write), names the Architect's, granted only by an owner (like `shared_account:use`); a grain debt's price is owner only; the assistant reads with the read permission and writes with preview and confirm.

**The sócio's position (S0; E-1, E-2, E-8 to E-12)**

- **AC-25** (E-1, E-11; [stock balances, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances)) Given Dr. Marco with a negative corn balance, when a member with "Ver conta corrente de sócios" opens his "Posição do sócio", then each negative balance is a line "Grão devido: {produto} {safra}: {sc} sc", valued at the stored reference price (AC-25a) as "Valor de referência: R$ {valor} (R$ {preço}/sc)" (`quantity_grams × price_per_sack / 60_000`, half up to the cent); at the illustration of AC-17, 3.006,33 sc at R$ 60,00 give R$ 180.379,80. The sacas are the system's balance at that moment, never typed on this screen. His opening corn is 0 sc (H-2): no opening entry, the whole negative balance is debt. Without a reference price, the line shows the sacas and "Sem preço de referência", and the net says "Saldo sem o valor do grão".
- **AC-25a** (E-1, Q-16, Q-17) Given the position, when the owner types "Preço de referência" for a product (above 0, capped as every money input), then it is stored for that sócio and product with who and when, audited; a new price replaces it for the screen and keeps the old one in the history; no price exists in code or seed. It posts nothing: no conversion, no title, no ledger entry.
- **AC-26** (E-2, E-5, E-6, E-9) Given his records, then the screen lists, line by line: **"A Cerealista deve ao sócio"**: his open payables, the 23/09/2026 corn purchase's payable at its open amount (AC-29), and, once S1 exists, the ledger's credit balance; **"O sócio deve à Cerealista"**: the bills of AC-26a by their paid amount, his open receivables except drying, cleaning and storage fees, and the grain debt of AC-25; quirera owed is a line in sacas only, outside the R$ sums (AC-33, G-3). Titles of origin `EmployeePayment` (salaries), anything already paid to him, and grain debts or charges marked "Não cobrado" (AC-30, AC-31) are never in the sums; a line "Não cobrado" shows below, with who and the reason.
- **AC-26a** (E-10) Given an existing company payable with at least one settlement, when a member with "Lançar na conta corrente de sócios" chooses "Pago em nome do sócio" on it, picks the sócio and confirms, then a link (title, sócio, who, when) is stored, audited; the title itself (amount, category, payee, settlements) and every report stay unchanged (the books as they are, E-10). On S0 it is a line under "Contas pagas pela Cerealista em nome do sócio" with its payee, description, date and the amount settled (interest included, discount deducted; a settlement reversed later leaves the sum). A title is linked to one sócio at most ("Esta conta já está marcada para {sócio}."); a title of origin `EmployeePayment` can't be marked ("Salários não entram no acerto do sócio."). Unmarking needs a reason, is audited, and keeps the history. The office finds candidates through the existing payables list (filters by payee, category, period); S0 never guesses which expense was his.
- **AC-27** (E-1, E-2; AC-2 texts) Given those lines, then "Saldo após o encontro" = "A Cerealista deve ao sócio" − "O sócio deve à Cerealista", shown "A favor de {sócio}: R$ x", "A favor da empresa: R$ x" or "Zerado". Example [illustrative amounts]: 23/09/2026 purchase net R$ 150.000,00; marked bills R$ 40.000,00; grain debt 3.006,33 sc × R$ 60,00 = R$ 180.379,80 → "A favor da empresa: R$ 70.379,80".
- **AC-28** (D-10) Given the screen, then it posts nothing to the books: no title is settled, no grain debt is charged, no ledger entry is posted; only the reference price (AC-25a), the marks (AC-26a) and the "Não cobrar" decisions (AC-30) are stored. It carries "Posição para conferência: nada foi lançado." Posting follows S1 to S5.
- **AC-29** (A-2, F-2) Given the 23/09/2026 purchase, then its line shows the gross value, the taxes withheld as registered, and the net that counts. When F-2's rule (Funrural only with the producer's NF) or the accountant's A-2 changes its withholdings, they change by their own rules ([withholdings](../../../backend/crates/finance/docs/withholdings.md)), never on this screen.

**"Não cobrar" (E-8, E-12, Q-21; one mechanism with #131)**

- **AC-30** (E-8, E-12, Q-21; #127 AC-12) Given a sócio's open grain debt, when the owner chooses "Deixar de cobrar", types the quantity (at most the open quantity) and a reason (required: "Informe o motivo para não cobrar."), and confirms, then it follows #127's waiver (the company's loss, the day's lousa as reference value), and S0 shows it under "Não cobrado" with who, when and the reason.
- **AC-31** (E-12) Given any debit this feature launches (a conversion, S3; a pagamento por conta do sócio, S2) or a quirera charge on a sócio, then the launch dialog offers "Não cobrar" with a required reason; choosing it posts no debit and records the decision (who, when, reason, the amount not charged), audited, shown on S0 and the statement as "Não cobrado". A pagamento por conta not charged stays a company expense. Undoing it is a new launch, never an edit.

**The ledger (S1)**

- **AC-1** (D-1, D-2; [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)) Given a partner in Settings `shareholder_ids` of SCVC Cerealista, when a member with "Ver conta corrente de sócios" opens "Financeiro › Conta corrente de sócios", then the sócio is listed with his balance; a partner who is not a sócio has no ledger and an entry for him answers 422 "Só um sócio cadastrado nas configurações tem conta corrente." (SA, Entities).
- **AC-2** (D-2, D-6; SA, Balance) Given a sócio's entries, then the balance is the sum of the credits minus the debits not reversed, computed, never stored by hand, and shown as "A favor de {sócio}: R$ x", "A favor da empresa: R$ x" or "Zerado"; there is no offset operation and no entry pairs credits with debits.
- **AC-3** (D-1; SA, Entities) Given each entry, then it carries its kind, direction (crédito or débito), amount above 0 (capped as every money input, [finance CLAUDE.md, Money](../../../backend/crates/finance/CLAUDE.md#money-prices-and-quantities)), its date, a description, who posted it and when, and its origin (the account movement, title, purchase or grain debt that caused it).
- **AC-4** (D-3, D-5, E-4; [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md)) Given Carlos is a sócio, when the clerk posts an "Aporte" of R$ 50.000,00 on 05/12/2026 into the bank account "Sicredi", then in one transaction the account gets an entry (`In`) of R$ 50.000,00 and Carlos's ledger a credit of R$ 50.000,00; the account's entry shows "Aporte de Carlos" and opens his ledger. "Aporte" and "Acerto em dinheiro" are two kinds, both through an account (Q-15, F-1; SA, Entry kinds). Carlos's real aporte, already in the bank, is moved by AC-24b, never posted again here.
- **AC-5** (D-4, D-5) Given Marco is a sócio, when the clerk posts a "Retirada de sócio" of R$ 10.000,00 from the account "Caixa", then the account gets an `Out` of R$ 10.000,00 and Marco's ledger a debit of R$ 10.000,00. Every screen, statement and export of this feature says "Retirada de sócio" in full, never "Retirada" alone (Q-14, F-1).
- **AC-6** (D-5, D-6) Given Marco's balance "A favor da empresa: R$ 30.000,00", when the clerk posts an "Acerto em dinheiro" received from Marco of R$ 30.000,00 into "Sicredi", then the account gets an `In` and the ledger a credit, and the balance becomes "Zerado"; the same in the other direction (the company pays, `Out` and debit). The amount is never limited by the balance: a settlement above it reverses who owes whom. The balance has no limit, no warning and no interest or monetary correction in either direction (Q-4, F-1; A-3 open with the accountant).
- **AC-7** (D-5; [accounts and transactions, Transaction](../../../backend/crates/finance/docs/accounts-and-transactions.md#transaction)) Given an entry that moves an account, then its account entry obeys the account's rules (a live account of the company, date not before its opening) and is created and reversed only through the ledger entry ("Este lançamento é da conta corrente de um sócio: estorne pela conta corrente.").
- **AC-8** (D-7, D-10; SA, Reversal) Given an entry, when a member with "Lançar na conta corrente de sócios" reverses it with a reason, then a reversing entry of the same amount and opposite direction is posted, linked to it, with its own date, and the account movement it caused is reversed in the same transaction; the original stays visible as "Estornado". An entry is reversed once ("Este lançamento já foi estornado."); no entry is ever edited or deleted, not even a typing mistake in an open month: reversal plus new entry (Q-5, F-1).
- **AC-9** (D-10; [integration, Audit](../../../backend/crates/finance/docs/integration.md)) Given any write (post, reverse, convert, mark, reference price, not charge), then it is audited with the sócio as subject, amounts, descriptions and reasons as personal fields, and the read permission of the ledger as `read_permission`.
- **AC-10** (SA, Routes) Given the statement of a sócio for a period, then it lists the opening balance, each entry by date with its running balance, and the closing balance; it is on screen and exported in CSV and PDF for the office, the Position (S0) too; a sócio has no access of his own to it for now (Q-7, F-1); the company export (`export_company`) carries every ledger entry, reversed ones included.
- **AC-11** (D-1; [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)) Given a sócio removed from `shareholder_ids`, then his ledger, its history and its balance stay visible, and he takes only reversals (AC-8) and "Acerto em dinheiro" (AC-6), so his balance can be closed; an aporte, a retirada de sócio, a pagamento por conta, a conversion, a grain credit or a baixa contra a conta corrente for him answers 422 "Só um sócio cadastrado nas configurações tem conta corrente." (Q-3, F-1; SA, Rules).

**Pagamento por conta do sócio (S2)**

- **AC-12** (D-4; [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md)) Given a bill of Marco's farm (energy, R$ 2.400,00, payee the energy company), when the clerk registers it marked "Por conta do sócio: Marco" and pays it from "Sicredi", then the account gets the `Out` as any payment, and Marco's ledger a debit of the amount paid (interest included, discount deducted), linked to the bill, posted **at the payment**, never at registration: an unpaid bill debits nothing, and each partial payment debits what it paid (Q-2, F-1). The launch offers "Não cobrar" (AC-31).
- **AC-13** (D-4; [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md)) Given such a bill, then it is never in the expense report (no line, total or supplier) nor counted as an expense in the category report, as the inter-company categories are left out today: it takes the system category "Por conta de sócio", which both reports leave out with every amount of its titles (Q-9, F-1; [categories and report](../../../backend/crates/finance/docs/categories-and-report.md)).
- **AC-14** (D-7, D-10) Given the payment of such a bill reversed (estorno da baixa), then the debit is reversed with it (AC-8).

**Grain debt converted into R$ (S3; depends on #127)**

- **AC-15** (D-7; SA, Grain debt) Given a sócio with a grain debt in `inventory`, when the owner opens "Cobrar em R$", types a price per saca (the reference price of AC-25a prefilled) and the date, then the preview shows the confirmed balance in sacas at that moment, for one product and harvest, the whole balance, never a part (a later debt is a new conversion; Q-1, F-1), the price, the value (`quantity_grams × price_per_sack / 60_000`, rounded half up to the cent, [Money](../../../backend/crates/finance/CLAUDE.md#money-prices-and-quantities)) and the resulting ledger balance, and offers "Não cobrar" (AC-31); nothing is written until confirmed.
- **AC-16** (D-7) Given the confirmation, then in one transaction the grain debt becomes `charged` and the ledger gets a debit of the value, recording the sacas, the price, the date and who set it; when the grain debt changed since the preview, nothing is written and the answer is 409 "A dívida de grão mudou desde a prévia. Confira e confirme de novo."
- **AC-17** (D-8) Given Dr. Marco's corn debt confirmed at conversion as, for example, 3.006,33 sc, and the price R$ 60,00 per saca, then the debit is R$ 180.379,80; the real figure is the balance confirmed at that moment, never the illustration.
- **AC-18** (D-7, D-10) Given a conversion, when it is reversed, then the debit is reversed and the grain debt goes back to open in `inventory` (#127 defines how); a new price is a new conversion. A conversion is never edited.
- **AC-19** (P-1 (sócio), H-5) No conversion is posted in production until P-1 (sócio) is answered (NF and tax of the corn the company delivered). Before that, the conversion is simulated with Dr. Marco's real debt under #127's rule (refused when the Cerealista's own stock lacks the corn); if the simulation is refused because the corn already left physically, the rule goes back to the user and nothing is posted. Until then S0 shows the reference value only (Q-16).

**The sócio's grain sold to the company (S4)**

- **AC-20** (D-3, F-1, F-2; SA, Grain sold by a sócio; [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md)) Given a sócio's grain bought by the company, when the purchase is priced (never before: an unpriced purchase credits nothing, Q-11), at the purchase's own price (the lousa in effect plus premium, or his purchase contract, Q-10), then his ledger gets a credit of the purchase's net and no cash payment to him is due for it; the stock, the harvest position and the purchase's figures stay as for any purchase. When the purchase is undone, the credit is reversed (AC-8).
- **AC-20a** (F-2) Given a sócio's purchase with the producer's NF, gross R$ 50.000,00 and Funrural 1,63%, then R$ 815,00 is withheld and the credit is R$ 49.185,00; given the same purchase "S/ Nota", then no Funrural is withheld and the credit is R$ 50.000,00. The rule is the general one for every producer (A-7, C-13), never a sócio-only exception.

**Assistant, permissions, company kinds**

- **AC-21** (D-10, Q-6; [mcp-assistant](mcp-assistant.md)) Given the assistant, then it reads the ledger and the position with "Ver conta corrente de sócios" and writes only through a preview and the member's confirmation, with "Lançar na conta corrente de sócios"; owner-only actions stay owner only.
- **AC-22** (Q-6) Given a member without "Ver conta corrente de sócios", then the menu entry is hidden and the routes answer 403; the ledger of one company is never seen from another. Both permissions are granted only by an owner.
- **AC-23** (Q-8, F-1; [company kinds](../../../backend/crates/finance/docs/company-kinds.md)) Given a farm company, then the screens hide the feature (menu entry, Position, ledger), as they hide the Settings sócios today; a farm comes later only if asked.

**Existing titles of a sócio (S4; Q-13)**

- **AC-32** (Q-13, F-1; SA, Existing titles) Given an open title of a sócio (a payable for his grain, a receivable, any origin but `EmployeePayment`), when a member with "Lançar na conta corrente de sócios" chooses "Baixar contra a conta corrente", types the amount (at most the installment's open amount, `settlement_exceeds_installment` otherwise) and the date, and confirms, then in one transaction the installment gets a settlement with no account and no transaction, and his ledger a credit (payable) or a debit (receivable) of that amount, linked to it; one title and installment at a time, never automatically. Reversing either reverses both. `EmployeePayment`: 422 "Salários não entram no acerto do sócio.". The mechanism is the one shared with #126 and #131 (the Architect).

**Fees (F-6)**

- **AC-33** (E-5, F-6, G-3, G-4; SA, Rules) Given a sócio, then no storage, cleaning or drying fee is ever charged to him, a debit in his ledger or a line of his Position, whatever the switch `shareholder_withdrawals_fee_free` says (G-4); the Settings screen no longer shows the switch ("Retiradas de sócios sem taxa"), and its stored value stays as is, nothing dropped (H-3). Given quirera he owes (a negative balance of the corn residue product), then it is owed **in grain**: the Position shows "Quirera devida: {sc} sc" with no value in R$, no conversion into R$ is offered, and "Não cobrar" applies per balance with a reason (as AC-30). How quirera owed in grain is settled (grain delivered, a transfer) follows #127.

**History (S5; F-3, F-5)**

- **AC-24** (D-10, F-9) The release changes no existing title, settlement, transaction, purchase, balance or category. Moving past records into a ledger runs only after the user's "pode aplicar" on a dry run listed to the user first, by reversal plus new entry, never by edit or delete, audited, and before the affected months are closed ([period-close](period-close.md), spec in parallel). The marks of AC-26a are the list of bills a dry run starts from.
- **AC-24a** (F-3, G-1 to G-3, G-5; SA, History) Given Dr. Marco's records, when the dry run runs, then it lists, read-only, each item with what it will post in his ledger and how it stands in production today:
  - the corn purchase of 23/09/2026: a **credit of R$ 120.011,40** when its payable is settled against his ledger (AC-32), with no bank payment; how the payable stands today (open, or settled on an account, and which);
  - the loan: a **debit of R$ 170.570,45**; how it is recorded today (which company, titles, transactions, inter-company payments); never an encontro de contas between the Cerealista and the Fazenda (G-1);
  - the net of those two, **"A favor da empresa: R$ 50.559,05"**, which stays in his account (no cash settlement is posted);
  - each other bill marked "Pago em nome do sócio", with the debit it will post (its paid amount), checked against the loan so nothing is counted twice;
  - the grain debt: his whole negative corn balance (opening corn 0 sc, H-2; 3.006,35 sc in the check of 2026-12-15) as debt at R$ 60,00/saca at its reference value; posted as a conversion (AC-15) only after P-1 (sócio), and only once the conversion's simulation (H-5) is not refused for lack of the Cerealista's own corn;
  - the quirera: his 192 sc of corn residue owed **in grain**, never valued in R$ (AC-33);
  - his resulting balance in R$, and the sacas owed apart.

  Given the user's "pode aplicar", then exactly that is posted; a purchase payable found settled on an account is first reversed (estorno da baixa, which returns that account's amount) only if the dry run showed it and the user approved it. The moved bills leave the expense reports of their months (H-1): the dry run lists, per month, each bill re-categorized "Por conta de sócio" and the month's expense total before and after; a bill in a closed month is listed and left as it is.
- **AC-24b** (F-5, H-4) Given Carlos's R$ 50.000,00, recorded in production as an aporte, then the dry run lists that record and the "Aporte" credit it will post in his ledger, linked to it and to the money already in the account, never a second `In`; it is posted on "pode aplicar".

## Slices

| # | Slice | Contents | State |
|---|---|---|---|
| S0 | Sócio's position (Dr. Marco first): grain debt at the reference price, the 23/09/2026 purchase, the bills marked "Pago em nome do sócio", the net; "Deixar de cobrar" on a sócio's grain debt | AC-25 to AC-30, AC-9, AC-21, AC-22 | ready for the Architect and `ux-ui-designer`; AC-30 needs #127's waiver; no open question |
| S1 | The ledger with cash entries | AC-1 to AC-11, AC-21 to AC-23, AC-33 | ready for the Architect; no code before #123 is in production |
| S2 | Pagamento por conta do sócio | AC-12 to AC-14, AC-31 | ready for the Architect |
| S3 | Grain debt into R$ | AC-15 to AC-19, AC-31 | waits for #127 and C-6; first the simulation with Dr. Marco's real debt (H-5); P-1 (sócio) for production |
| S4 | Grain sold by a sócio credits the ledger; existing titles settled against it | AC-20, AC-20a, AC-32 | ready for the Architect; AC-20a's "S/ Nota" case needs A-7 in withholdings (C-13) |
| S5 | History (Dr. Marco, Carlos) | AC-24, AC-24a, AC-24b | after S1, S2, S4; dry run, then the user's "pode aplicar"; no open question (H-1 to H-4); the grain debt's conversion waits for P-1 (sócio) and H-5's simulation |

## Out of scope

- Offsets for partners who are not sócios (#126 encontro de contas), and balances between the Fazenda and the Cerealista (#131); both after S0, on the same mechanism.
- Interest or monetary correction on the balance (Q-4, F-1), unless the accountant's A-3 requires it.
- The sócio's own sales of his grain to third parties (partner contracts, ADR 0019), Hiperagro and Cevamix CTR2610 included (E-7).
- Issuing any NF (only if P-1 requires it, in `fiscal`, as its own feature).
- Changing any past record outside S5's dry run and the user's "pode aplicar" (AC-24); marking a bill (AC-26a) changes nothing in the books by itself (E-10).
- Past retiradas de sócio (E-3); salaries and Marco Filho's stored corn already paid (E-6); storage, cleaning and drying fees on a sócio (E-5).
- Charging or waiving the grain debts of producers who are not sócios: #127 (E-8).

## Relations and dependencies

- **One shared mechanism (user, 2026-12-11):** the settlement without a bank account (an offset or a settlement "contra a conta corrente") and "Não cobrar" are designed once by the Architect for #126, #128 and #131 ([intercompany-balances](intercompany-balances.md)).
- **#126 encontro de contas** (spec on `agent/po-offset`): offsets for non-sócios; a sócio never needs it (D-6). Still needed on its own: it serves every producer who is not a sócio, both company kinds (e.g. a charged grain debt, #127 AC-8, netted against his next purchase). Built after S0 (user, 2026-12-11), together with #131.
- **#131 intercompany balances**: the Fazenda and the Cerealista paying each other's bills; its waiver ("Não cobrar") and its offset are this mechanism.
- **#127 inventory reality** (spec on `agent/po-inventory`): the grain debt, its charge, "Deixar de cobrar" (AC-30) and "Não cobrar" at launch (E-12). Its Q-7 is answered by D-7 (C-6); its Q-23 by E-11 (DF-8 drops); its Q-6 (refuse a charge above the company's own stock) would refuse Dr. Marco's conversion (about 3.006 sc against about 1.329 sc of own corn): C-6, for the Architect.
- **#130 purchase split** ([purchase-split](purchase-split.md)): unrelated to the ledger; a sócio's grain sold to the company through a split is still S4.
- **#123 sócio withdrawals fee-free**: E-5 for drying and cleaning (C-9); E-9 for the existing receivables.
- **#108 Retirada de sócio** (backlog idea, 2026-11-26): replaced by this feature (user, 2026-12-14, F-7); the backlog owner marks it so.
- **#71** as named in the task is, in the backlog, "Sale contract with several buyer CNPJs" (C-5).
- **#72** negative producer balance.
- **Period close** (#129, spec on `agent/po-close`): entries dated into a closed month, and S5's deadline.
- **#76 expense report** and the category report: AC-13; the bills marked under AC-26a stay in them (E-10).
- **ADR 0038 §3**: the Marco Filho settlement title is gone (E-7); the Architect updates the ADR.

## Open questions

Q-6 and Q-16 to Q-21 were answered on 2026-12-11 (E-13); Q-1 to Q-5 and Q-7 to Q-15 on 2026-12-14, as recommended, Q-12 with F-2's change (F-1). Q-22 (sócio), Q-23 (sócio) and Q-24 (sócio) were answered on 2026-12-15 (H-1 to H-3). No question of this spec is open with the user; P-1 (sócio) and A-1 to A-3 stay with the accountant, and H-5's simulation may bring a question back.

The former questions, kept for the history of their wording:

- **Q-22 (sócio): Dr. Marco's past bills moved into his ledger (F-3): do they leave the expense reports of the months they were paid in?** Moving them makes them his debt; left as they are, the same money is both a company expense and a debit of his in those months' figures, which the sócios read (#76). Leaving the reports means re-categorizing each bill as "Por conta de sócio" (Q-9): an update of existing titles, made only through the dry run and the user's "pode aplicar", audited, and only in months not yet closed. | Recommended: (a) re-categorize them in the same dry run, which lists the change in each month's expense total before anything is applied (why: it is what "move to his account" means, and it matches how new bills are classified, D-4) | Options: (a) re-categorize, the past months' expense figures go down / (b) keep them as company expenses in the past reports, the ledger debit only (the past figures don't change, but the expense is counted twice in the view of the sócio's money) / (c) wait for the accountant (A-1 to A-3 are already with him).

- **Q-23 (sócio): Dr. Marco's opening corn quantity (G-2): how is it recorded, so that only the rest is debt?** | Recommended: (a) an opening-balance entry in `inventory` for him, with the quantity the user informs and a reason, through #127's mechanism, listed in the S5 dry run and applied on "pode aplicar"; his negative balance then is the debt, and the Position and the conversion read it as is (why: the stock and the debt agree in one place; nothing is typed on the finance screens) | Options: (a) opening entry in `inventory` / (b) a quantity typed on the conversion, the stock left as is (the stock balance and the debt would disagree).
- **Q-24 (sócio): #123's switch `shareholder_withdrawals_fee_free`, now that sócios are exempt always (G-4).** | Recommended: (a) the exemption ignores the switch; the switch is hidden from the Settings screen and its stored value stays as is (no database change, no data loss) | Options: (a) ignore and hide it / (b) remove the column (narrows the database: needs the user's explicit approval, and is pointless if (a) holds).

- **Q-1: Which balance does a grain debt conversion take: per product and harvest, or all harvests of the product together; and may part of it be converted?** | Recommended: one product and harvest at a time, the whole confirmed balance (matches how inventory keeps balances; a partial price is a second conversion later) | Options: per product and harvest, whole / per product across harvests / partial quantity allowed.
- **Q-2: When is a "pagamento por conta do sócio" debited: when the bill is registered or when it is paid?** | Recommended: when paid, by the amount actually paid ("bills the company pays"; an unpaid bill has not cost the company yet) | Options: at payment / at registration.
- **Q-3: May a former sócio (removed from Settings) still get entries?** | Recommended: only reversals and cash settlements, so his balance can be closed; no new aportes, retiradas, bills or conversions | Options: that / nothing at all / everything as before.
- **Q-4: Limits and interest: may the balance go either way without limit, and does it bear interest?** | Recommended: no limit, no block, no interest (D-6 shows who owes whom; the accountant may say IOF or interest is due on a loan to a sócio under Lucro Real, see A-3) | Options: no limit, no interest / a warning above a value / interest.
- **Q-5: Correcting a typing mistake: only reversal and new entry, or also a correction in place (as settlements and lançamentos have, ADR 0022)?** | Recommended: only reversal and new entry, for every entry (D-7/D-10, and the accountant reads the ledger) | Options: reversal only / correction in place while the month is open.
- **Q-7: The statement: screen only, or also CSV and PDF; and may each sócio see his own?** (also S0's export) | Recommended: screen plus CSV and PDF for the office; no access for the sócio himself now | Options: screen only / with CSV and PDF / a sócio's own login view later.
- **Q-8: Company kinds: only the grain merchant, or the farm too?** | Recommended: grain merchant only on the screens, as the Settings sócios are today; the farm later if asked | Options: grain merchant only / both.
- **Q-9: How is "pagamento por conta do sócio" classified so it stays out of expenses: a system category left out of the reports, or a bill with no category?** | Recommended: a system category "Por conta de sócio" left out of the category and expense reports, as the inter-company ones are (keeps every title with a category) | Options: system category excluded / no category / an ordinary category the reports ignore.
- **Q-10: How is the grain a sócio sells to the company valued?** | Recommended: by the purchase's own price as today (lousa in effect plus premium, or his purchase contract), so the harvest position and the ledger agree | Options: the purchase's price / always the lousa / a price typed for the sócio.
- **Q-11: When is that credit posted: at the ticket or when the purchase is priced?** | Recommended: when priced (an unpriced purchase has no value) | Options: at pricing / at the ticket with a provisional value.
- **Q-12: Funrural on a sócio's grain sale: is the credit the gross or the net of the withheld taxes, and are they withheld at all?** | Recommended: the net, with the taxes withheld as for any producer per his withholding setting, until the accountant says otherwise (A-2) | Options: net with withholding / gross without withholding / the accountant decides per sócio.
- **Q-13: Titles the company already has with a sócio as partner (a receivable for grain sold to him, a payable for his grain): settled against his ledger, or left as titles paid in cash?** Narrowed 2026-12-11: the 23/09/2026 purchase of Dr. Marco's corn was settled against the bills paid on his behalf (E-2, shown on S0); salaries and Marco Filho's stored corn already paid stay out (E-6); open is the mechanism in the ledger and the other titles. | Recommended: a settlement "contra a conta corrente" moves them into the ledger, by hand, one at a time; the Architect checks it is the same mechanism as S2, S4, #126 and #131 | Options: settle against the ledger / keep them as titles / move them all automatically (needs P-2).
- **Q-14: Naming: "Retirada de sócio" (money) next to "Retirada" (grain withdrawal) on the same screens.** | Recommended: always the full "Retirada de sócio" for money and never "Retirada" alone in this feature | Options: "Retirada de sócio" / "Distribuição ao sócio" / the accountant's term.
- **Q-15: Is an aporte always through an account, and is it told apart from a cash settlement?** | Recommended: yes to both: kind "Aporte" vs "Acerto em dinheiro", both through an account, because the accountant books capital and loan repayment differently (A-1) | Options: two kinds / one kind "Entrada do sócio". Note 2026-12-11: Carlos's aporte is a loan the company owes him (E-4), so both kinds may be booked the same way; the two kinds still tell the history apart.

**Pending, with the user and the accountant (not decided; recorded as asked)**

- **P-1 (sócio): Valuing the company's corn delivered to a sócio is in practice a sale of corn from the company to him: does it need an NF, and how is it taxed, before anything is posted?** The accountant must confirm. Blocks AC-19 in production; S0 doesn't need it.
- **P-2: History.** Answered by the user on 2026-12-14 (F-3): yes, move Dr. Marco's marked bills into his ledger and settle the 23/09/2026 sale against that debt with no bank payment (AC-24a). How the sale's payable stands in production today is the dry run's first read-only check.
- **P-3: How Carlos's R$ 50.000,00 is recorded in production today.** Answered 2026-12-15 (H-4): as an aporte (AC-24b).

**For the accountant (through the user)**

- **A-1:** the aporte is a loan from the sócio (user, E-4): which form and booking (mútuo; not AFAC, which is future capital)? Retirada de sócio: distribution of profit, pró-labore, or loan to the sócio (waits, E-3)?
- **A-2:** Funrural and the producer's NF on a sócio's grain sale to the company (AC-29). The system follows the user's rule meanwhile (F-2: only with the producer's NF); the accountant confirms.
- **A-3:** IOF or interest on a debit balance of a sócio (a loan from the company to a natural person) under Lucro Real (Q-4: no interest until then).
- ~~A-4~~ (reclassifying the bills paid on a sócio's behalf): superseded by the user's F-3; the report part is Q-22. Telling the accountant before the S5 move is recommended.

Neither P-1 (sócio) nor A-1 to A-3 blocks the build of S0 to S4; S0 posts nothing and shows the purchase as registered (AC-28, AC-29).

## Contradictions

C-1 (#108) is settled by F-7 and C-4 (the naming) by Q-14 (F-1); C-5 (#71's name) is settled by the user's I-1 of 2026-12-14 (#71 "crédito do cliente" is the customer credit of ADR 0024); C-3 (ADR 0038 §3) and C-7 (CTR2610) are settled by E-7; C-8 (quirera) is settled by E-5, F-6 and G-3; C-9 (the #123 switch) by G-4 and H-3; C-12 is settled by F-3 and H-1; C-15 (opening quantity) by H-2: no opening entry, so #127's DF-8 stays dropped. Also open, not settled here:

| # | Between | What |
|---|---|---|
| C-6 | #127 AC-8, AC-15, Q-6 vs D-7 | #127 charges a grain debt as a `Sale` transfer from the company's own stock with an ordinary receivable, refused when own stock lacks the grain (its Q-6 (a), open); D-7 converts a sócio's debt into a ledger debit that closes the grain debt. For Dr. Marco (all real debt, E-11, H-2) #127's mechanism would be refused. The Architect makes them one mechanism. The user (H-5, 2026-12-15) keeps #127's refusal only if a simulation with Dr. Marco's real debt is not refused; if it is, the rule goes back to the user. |
| C-14 | G-4 vs #123 ([shareholder-withdrawals-fee-free](shareholder-withdrawals-fee-free.md)) | #123 waives a sócio's drying and cleaning only while the switch is on (off by default). G-4 makes it always and H-3 hides the switch; the module doc carries both ([purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md)), and #123's spec owner updates its ACs. Storage fees are not defined anywhere yet ([inventory Pending](../../../backend/crates/inventory/CLAUDE.md), item 1): the sócio exemption goes there when it is. |
| C-10 | #127 privacy note vs this spec | #127 names natural persons only by labels in the repository; this spec names the sócios. The non-sócio producers of E-8 are not named here. |
| C-11 | E-12 vs module docs | "Não cobrar" at launch exists nowhere: a withdrawal fee is created by `ApplyMovementUseCase` with no user launch and `withdrawal cancel` takes no reason ([purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase-and-sale), [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement) step 4); the waiver shortfall charge ([service contracts](../../../backend/crates/finance/docs/service-contracts.md)); the #98 fee table; a grain debt born from a ticket with no launch ([stock balances, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances), #127); a quirera charge is not defined anywhere. The user settled the automatic case on 2026-12-11 (E-12): "Não cobrar" is offered at launch where a person launches the charge, and always on the charge itself after it is created, so automatic charges can be waived; each needs a reason field, who and when, written into those docs once the owner of each spec agrees. |
| C-13 | F-2 (the user's A-7) vs [withholdings](../../../backend/crates/finance/docs/withholdings.md#entities) | withholdings.md says a producer's setting, or the tax's default, alone decides whether Funrural is withheld ("Nothing else decides it"); the user's A-7 (2026-12-14, [contract-reconciliation](contract-reconciliation.md), owned by another spec) withholds it only when the purchase has the producer's NF. The owner of A-7 writes it into withholdings.md; SA cites it. Until then AC-20a's "S/ Nota" case can't be built. |
