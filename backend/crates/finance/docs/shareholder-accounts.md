# Shareholder accounts (conta corrente de sócio, #128)

Decided by the user on 2026-12-10, 2026-12-11, 2026-12-14 and 2026-12-15; designed by **ADR 0047** (Revision 5, approved 2026-12-16; "ADR" below, sections D1 to D14), which holds the names, routes, tables, lock order, error codes and test invariants; **not built**. Question codes that repeat across specs carry their suffix: "(sócio)" here. Spec: `docs/product/features/partner-current-account.md` (at the repository root), whose ACs cite this file as "SA". The settlement without a bank account ("contra a conta corrente") is ADR 0042's no-bank settlement (`finance.offsets`, purpose `ledger`), shared with the encontro de contas (#126) and the intercompany balances (#131). Code only after #123 is in production. pt-BR texts marked "proposto" are the ADR's proposals, not yet approved by the user.

## What it is

One running ledger in R$ per sócio per company: what the company and the sócio owe each other. It is also how the accountant reads it. A **sócio** is a partner in `Settings.shareholder_ids` (Settings in `docs/board-price-and-settings.md`); nothing else makes a partner a sócio. There is no offset operation: the balance shows who owes whom, netting is implicit.

| Term (pt-BR) | Meaning |
|---|---|
| Conta corrente do sócio | the ledger: the set of his entries in the company, born with the first one; **no account table** (ADR D-A1). The list = current sócios + every partner with at least one entry |
| Lançamento | an entry (`ShareholderEntry`, table `finance.shareholder_ledger_entries`): kind, direction, amount, date, description, origin, who and when |
| Crédito / Débito | the company owes the sócio more / the sócio owes the company more |
| Saldo | Σ credits − Σ debits over every entry, reversals included, computed, never stored: "A favor de {sócio}: R$ x" (> 0), "A favor da empresa: R$ x" (< 0), "Zerado" |
| Posição do sócio | the read-only screen (S0) of Position below |
| Valor de referência | a grain debt in R$ at the owner's reference price: shown, never posted |
| Não cobrado | a charge or debt the company decided not to charge, with who, when and why |
| Lançamento do histórico | an entry of the S5 history move (kind `history`), linked to the past record it represents |
| A lançar | an item of the worklist "Conta corrente: a lançar" (A lançar below): outside every balance |
| Conta corrente de sócio (category) | system category (key `shareholder_ledger`) of the bank movements of cash entries; out of every report |
| Por conta de sócio (category) | system category (key `shareholder_on_behalf`) of a bill charged to a sócio; out of the category and expense reports |

## Entry kinds

| Kind (screen text) | `kind` | Direction | Account movement | When and how much |
|---|---|---|---|---|
| Aporte | `aporte` | crédito | `In` on a live account of the company | money the sócio puts in; a debt the company owes him (a loan, not capital, user 2026-12-11) |
| Retirada de sócio | `shareholder_draw` | débito | `Out` | money the sócio takes out. Always the full "Retirada de sócio", never "Retirada" alone, which is the grain `Withdrawal` (Q-14) |
| Acerto em dinheiro | `cash_settlement` | either | `In` (received from the sócio, crédito) or `Out` (paid to him, débito) | a cash settlement of the balance; never limited by the balance: one above it reverses who owes whom. Told apart from an Aporte, both through an account (Q-15) |
| Pagamento por conta do sócio | `on_behalf_payment` | débito | none of its own (the bill's payment moves the account) | a bill of the sócio the company pays: debited **when paid**, by the amount actually paid (interest included, discount deducted), linked to the payment (Q-2) |
| Baixa contra a conta corrente | `title_settlement` | crédito (payable) or débito (receivable) | none | an existing title of the sócio settled against the ledger (Existing titles below) |
| Venda de grão do sócio | `grain_sale` | crédito | none | the sócio's grain bought by the company (Grain sold by a sócio below) |
| Dívida de grão cobrada | `grain_debt_charge` | débito | none | the conversion of a grain debt (Grain debt below) |
| Lançamento do histórico | `history` | either | none new | the S5 move only (History below) |
| Estorno | `reversal` | opposite of the reversed one | a cash entry's reversal: its own opposite movement | see Rules, Reversal |

- An entry carries its kind, direction, amount (> 0, under the money cap of `CLAUDE.md`), date (≤ today, Brasília), description (optional, 1..200), who posted it (**always a member**) and when, and its origin (account transaction, settlement, the `ledger` settlement of a title, or the history source).
- **Cash entries in the books** (ADR D8.1): the bank movement (`finance.transactions`, origin `shareholder_ledger`) has a **fixed description without the sócio's name**: "Aporte de sócio", "Retirada de sócio", "Acerto em dinheiro com sócio", "Estorno de lançamento de sócio" (proposto). Its category is **"Conta corrente de sócio"**, which the category report, the expense report and every expense or revenue figure leave out with every amount, as the inter-company categories: a retirada de sócio is never an expense, an aporte never a revenue. Account balances and statements count the movement as any other. It obeys the account's rules (live, of the company, date not before its opening) and is created and reversed only through the entry: "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente." A transaction linked by a `history` entry is protected the same way.
- An entry for a partner who is not a sócio: 422 "Só um sócio cadastrado nas configurações tem conta corrente."

## Rules

- **No limit, no interest** (Q-4): the balance may go either way without a limit or a warning, and bears no interest or monetary correction. IOF or interest on a debit balance (a loan to a natural person, Lucro Real) is the accountant's A-3 (Pending).
- **Reversal only** (Q-5): an entry is never edited or deleted; it is corrected by a reversal (reason required, 10..200, same amount, opposite direction, linked, its own date, default today) plus a new entry. The original shows "Estornado"; an entry is reversed once ("Este lançamento já foi estornado."); a reversal is never reversed ("Um estorno não pode ser estornado.", proposto). A cash entry's reversal is a **new opposite movement** on the same account, never the removal of the original (ADR D-A2). A baixa contra a conta corrente or a history entry with a `ledger` settlement: its reversal removes that settlement in the same transaction and the title reopens; refused when that settlement's month is closed (Month lock). A pagamento por conta, a grain sale and a conversion are reversed **at their origin** (the payment's estorno, the purchase's undo, the conversion's reversal), never from the ledger: "Estorne pela operação de origem: {a baixa da conta | a compra | a cobrança da dívida de grão}." (proposto); the one exception is A lançar's undone grain sale. Reversing one entry of a history pair reverses both. Reversing a history entry is owner only.
- **Concurrency:** posting and reversing carry the number of entries the screen read; a different number writes nothing: 409 "A conta corrente mudou. Atualize e tente de novo." (proposto).
- **A former sócio** (Q-3): a partner removed from `shareholder_ids` keeps his ledger, history and balance visible; he takes only reversals and "Acerto em dinheiro", so his balance can be closed; no new aporte, retirada, pagamento por conta, conversion, grain credit or baixa contra a conta corrente.
- **No payroll** (ADR D3.1, D4.1): a bill whose payee is an employee, whose category is a payroll category, or a payroll title never enters a ledger, by mark, link, baixa or the S5 move: 422 "Pagamentos de pessoal não entram na conta corrente do sócio." (proposto). A title of origin `EmployeePayment` (salaries): "Salários não entram no acerto do sócio.". A statement or Position read by the assistant from which any entry was filtered as payroll answers no running, opening or closing balance.
- **Fees** (user 2026-12-11 and 2026-12-14): a sócio pays no armazenagem, limpeza or secagem, **always**, whatever `shareholder_withdrawals_fee_free` says; none of them is ever a débito or a Position line. Drying and cleaning on his withdrawals: Sócios fee-free in `docs/purchases-sales-withdrawals.md` (a rule forward: withdrawals and fee receivables created before the release never change). Storage: inventory Pending, item 1. The switch is hidden from the Settings screen and its stored value stays, nothing dropped (Q-24 (sócio), user 2026-12-15).
- **Quirera** (user 2026-12-14, night; 2026-12-15: residues are charged or not case by case): may be charged to a sócio, **in grain, never in money**: a negative balance of the corn residue product, shown as "Quirera devida: {sc} sc" with no value in R$, never converted into R$ ("A quirera é cobrada em grão, nunca em dinheiro."), never a débito; "Não cobrar" per balance with a reason; settled in grain as #127 defines.
- **Não cobrar** (user 2026-12-11): every charge or debt (quirera in grain, a fee, a grain debt, a pagamento por conta, a conversion) offers "Não cobrar" at launch where a person launches it, and always on the charge itself after it is created (automatic charges included), with a required reason (10..200), recorded with who, when, the reason and the amount not charged, audited, shown on the Position and the statement as "Não cobrado". Choosing it posts no débito; a pagamento por conta not charged stays a company expense with the category the user chose. "Não cobrar" on a bill is **owner only** (a non-owner: 403, nothing written, not even the bill). Undoing it is a new launch, never an edit; on a bill only while it has no payment ("Esta conta já foi paga sem cobrar do sócio; a decisão fica como está.", proposto). "Deixar de cobrar" a sócio's open grain debt follows #127's waiver (the company's loss, the day's lousa as reference).
- **Company kind:** grain merchant only (Q-8); a farm gets nothing (the `shareholder` field on a bill: "Conta corrente de sócio é só da cerealista.", proposto).

## Month lock

User rule: a closed month locks the account. **Maestro's decision D-A4 (ADR D5), pending the user's confirmation:** the ledger is locked **per month**, as every other module under the period close (`docs/period-close.md`):

| Case | Rule |
|---|---|
| A member posts or reverses an entry, a baixa, a pagamento por conta dated in a closed month | refused: 422 `period_closed`, "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto." (proposto) |
| A month reopened alone ("Reabrir mês") while a later month is closed | open for the ledger (difference 2 from the user's wording); a cash entry there is still refused by its account, locked up to its last closed month (ADR 0045) |
| A month before the first close | open for the ledger (difference 1 from the user's wording) |
| An automatic event (purchase priced or undone, conversion or its reversal) dated in a closed month | never refused, never changes the closed month: the entry is dated the first day of the first open month, the reason noted " (mês fechado: lançado em dd/mm/aaaa)"; an undo whose `ledger` settlement is in the closed month leaves it as it is and opens an A lançar item |

Overturning D-A4 means the horizon reading: every month up to the last closed one locked for the ledger.

## A lançar

An operation that should reach a ledger but carries no member (an automatic event), or an event undo whose `ledger` settlement is in a closed month, writes no ledger row and opens an item in **`finance.shareholder_ledger_pending`** (ADR D4.5): sócio, cause, title, amount, entry and settlement concerned, the event. Unresolved items show on the statement and on the Position as **"A lançar"** lines, **outside the balance and every total**, and are flagged in the conversion preview.

| Cause | Created when | Resolutions |
|---|---|---|
| `grain_sale` | a sócio's purchase priced by an event with no member: the payable is created **open**, as for any producer, no credit | post it as a baixa contra a conta corrente of the whole open amount; or **"Quitado por outra baixa"** (reason required, no entry), only when the payable has no open amount ("Esta conta ainda tem valor em aberto: lance na conta corrente.", proposto) |
| `grain_sale_undo` | the undo event, with no member, of a purchase whose credit exists: purchase reverted, payable kept settled, credit stands | the member reverses the credit from the ledger (open month: the settlement removed, the payable follows the ordinary undo; closed month: the item becomes `closed_month_offset`) |
| `closed_month_offset` | an event undo whose `ledger` settlement is in a closed month; the reversal entry already posted in the first open month | once the month is open again: the settlement removed with no new entry, the title follows its ordinary undo |

Who: the owner, or "Ver" + "Lançar na conta corrente de sócios" (posting also needs the permission to settle titles). Each item resolves once, audited (resolution, reason, entry).

## Pagamento por conta do sócio

- **Registration:** a manual payable marked "Por conta do sócio: {sócio}" (needs "Lançar na conta corrente de sócios" besides the right to register bills; a current sócio only) takes the system category **"Por conta de sócio"** (Q-9): left out of the report by category and of the expense report (`docs/categories-and-report.md`, `docs/expense-report.md`), with every amount of its titles, as the inter-company categories are. Another category: "Uma conta por conta do sócio usa a categoria “Por conta de sócio”." (proposto); a talhão: "Uma conta por conta do sócio não é custo de talhão." (proposto). Bills from a fiscal note and the assistant refuse the mark for now: "Lance a conta por conta do sócio na tela." (proposto). Stored as a link (`finance.shareholder_bill_links`), one live link per title.
- **Payment:** each payment of a charged bill posts the débito in the same transaction; "Não cobrado" and "Perdoado pelo credor" settlements debit nothing.
- **Undo and edits:** the payment's estorno posts the reversal, dated the estorno's day; that estorno, and removing a charged bill, need "Lançar na conta corrente de sócios" (owner always). A correction in place of that payment: "Esta baixa lançou na conta corrente do sócio: estorne a baixa e lance de novo." (proposto). The category and talhão don't change while linked ("A categoria de uma conta por conta do sócio não muda.", proposto); the category can't be picked by hand on another title.
- **Mark vs link:** a bill marked "Pago em nome do sócio" (S0) can't take the link and the reverse ("Esta conta já está na conta corrente do sócio.", proposto); only the S5 move turns a mark into a link.

## Grain debt converted into R$

- A sócio's grain debt is his negative balance in `inventory` (Negative balances in `crates/inventory/docs/stock-balances.md`; its charge and waiver: #127). The conversion **is** #127's charge for a sócio (ADR D6): the whole open quantity moves from the company's own stock to him, `finance` creates the sale and its receivable at the typed price and, in the same transaction, settles it against the ledger with the débito.
- **Conversion** (owner only): one product and harvest at a time, the **whole** balance confirmed at that moment (Q-1); a later debt is a new conversion. The preview shows the sacas, the price (the reference price prefilled), the value `quantity_grams × price_per_sack / 60_000` (half up to the cent), the own stock before and after, the resulting balance, any A lançar item, and offers "Não cobrar". On confirm, in one transaction the grain debt becomes `charged` and the ledger takes the débito, with the sacas, price, date and who; a grain debt changed since the preview writes nothing: 409 "A dívida de grão mudou desde a prévia. Confira e confirme de novo."; other values changed: 409 "Os valores mudaram desde a prévia. Gere a prévia de novo.".
- A conversion is never edited; its reversal (owner, reason) reverses the débito and reopens the grain debt; in a closed month, Month lock. A new price is a new conversion.
- **Production:** the register answers "A cobrança da dívida de sócio em R$ ainda não está liberada." (proposto) until Pending P-1 (sócio) is answered and the user gives the go. Dr. Marco's corn debt is priced at **R$ 60,00 per saca** (user, 2026-12-10, 2026-12-11, 2026-12-14), typed by the owner as the reference price, never in code or seed. **Opening quantity: 0 sc** (Q-23 (sócio), user 2026-12-15): no opening entry; his whole negative corn balance is debt (3.006,35 sc in the production check of 2026-12-15).
- **Own stock lacking the corn** (user 2026-12-15, conditional): the conversion is refused when the Cerealista's own stock lacks the grain. Before that rule is kept for a sócio, the owner runs the preview with Dr. Marco's real debt (it writes nothing); if it would be refused because the corn already left physically, the rule goes back to the user (Q-26 (sócio), Pending), and nothing is posted.

## Grain sold by a sócio to the company

- The company's purchase of a sócio's grain credits his ledger and no cash payment to him is due for it: the payable is created as for any producer and, in the same transaction, settled against the ledger ("Quitado", no bank movement); the stock, the harvest position and the purchase's own figures stay as for any purchase.
- **Value** (Q-10): the purchase's own price (the lousa in effect plus premium, or his purchase contract).
- **When** (Q-11): when the purchase is priced (at the movement, a repricing, a fixation, a contract pricing), if the producer is a sócio at that moment; an unpriced purchase credits nothing. Dated the payable's date, or per Month lock. With no member behind the pricing: A lançar.
- **Amount** (Q-12 with the user's change of 2026-12-14): the purchase's **net** (`net_value`). Funrural (and every withheld tax) is withheld **only when the purchase has the producer's NF** (nota do produtor); a purchase "S/ Nota" has no Funrural, so its net is its gross. Same rule as for every producer (user's A-7 of 2026-12-14, `docs/product/features/contract-reconciliation.md`; `docs/withholdings.md` still says the producer's setting alone decides, until its owner writes A-7). The accountant's view is A-2 (Pending).
- Undoing the purchase reverses the credit first, then proceeds as for an unsettled payable; in a closed month or with no member, Month lock and A lançar.
- A purchase priced before this ships keeps its payable as is: moved only by hand (Existing titles) or by S5.

## Existing titles of a sócio

A title the company has with a sócio as its partner (a payable for his grain, a receivable for grain sold to him, any other) is settled against his ledger **by hand, one title and installment at a time** (Q-13): a settlement of the title with no account and no transaction (ADR 0042's `ledger` settlement), and, in the same transaction, the ledger entry: a payable settled against the ledger is a **crédito** of the amount settled, a receivable a **débito**; the amount at most the installment's open amount. Its reversal, from the ledger only, reverses both and reopens the title; the title's own estorno answers "Esta baixa é da conta corrente de um sócio: estorne pela conta corrente." (proposto), and undoing the title's operation first needs "Estorne a baixa contra a conta corrente antes." (proposto). Never enter: `EmployeePayment` ("Salários não entram no acerto do sócio."), payroll titles, monthly withholding titles, inter-company titles, a retired title. The encontro de contas never takes a sócio's title (Q-17 of #126).

## Position (S0)

Read-only, no ledger needed: what the company owes the sócio, what he owes it in R$ and in sacas, and the net, from existing records.

- **"A Cerealista deve ao sócio":** his open payables (a purchase's at its open net amount), and, once the ledger exists, its balance when in his favour.
- **"O sócio deve à Cerealista":** the bills marked "Pago em nome do sócio" by their paid amount; his open receivables except drying, cleaning and storage fees; the ledger's balance when in the company's favour (its absolute value); quirera owed, in sacas only, outside the R$ sums; each negative grain balance as "Grão devido: {produto} {safra}: {sc} sc", valued at the reference price as "Valor de referência: R$ {valor} (R$ {preço}/sc)", or "Sem preço de referência" (the net then says "Saldo sem o valor do grão").
- Nothing counts twice: a title settled against the ledger leaves the open titles, a bill moved by S5 is no longer a mark, a converted grain debt leaves the grain debts. A lançar items show apart, outside every sum.
- **"Saldo após o encontro"** = the first − the second. Salaries, anything already paid to him, and what is "Não cobrado" never count; "Não cobrado" lines show below with who and the reason. "Posição para conferência: nada foi lançado."
- **Reference price:** per sócio and product, typed by the owner (> 0, money cap), stored with who and when, audited; a new one replaces it on screen and keeps the old in the history. It posts nothing.
- **"Pago em nome do sócio":** a member with the write permission marks an existing company payable with at least one settlement as paid on a sócio's behalf: a link (title, sócio, who, when), audited; the title and every report stay as they are until the history move below. One sócio per title ("Esta conta já está marcada para {sócio}."); `EmployeePayment` refused ("Salários não entram no acerto do sócio."); unmarking needs a reason and keeps the history. The office finds candidates through the payables list; the Position never guesses.
- It stores only the reference prices, the marks and the "Não cobrar" decisions.

## History (S5)

Decided by the user on 2026-12-14 (P-2, and the night's reading (b)) and 2026-12-15 (H-1 to H-4); designed by ADR D9. **Dr. Marco's** ledger takes:

| Item | Entry | How it stands today (read by the dry run) |
|---|---|---|
| corn purchase of 23/09/2026, **R$ 120.011,40** | **open part:** a history crédito settling the payable against the ledger, no bank payment. **Part already paid from an account** (D-A16, Maestro, pending the user): the past payment and its bank movement are **never reversed or removed** (no estorno da baixa, no bank row); two paired history entries, a crédito for the purchase and a débito for the cash paid ("Pago em dinheiro em dd/mm/aaaa"), same amount (Σ paid + interest − discount), netting to zero; reversing one reverses both. If he really returns the money: an "Acerto em dinheiro" on the day it arrives | open, or paid (by which payment and account) |
| the loan, **R$ 170.570,45** | a history débito per record of the Cerealista, each linked to its record; records in another company (the Fazenda) listed and not posted until Q-27 (sócio) | which company, titles, payments, transactions, inter-company payments |
| their net | "A favor da empresa: R$ 50.559,05", stays in his account; no cash settlement posted | — |
| other bills marked "Pago em nome do sócio" | a débito (`on_behalf_payment`) per live payment of each; the mark ends ("Lançado na conta corrente") and the bill becomes "Por conta do sócio" (link of source `history`); payroll listed as excluded, never posted | the marks; per month, open or closed |
| corn grain debt (3.006,35 sc on 2026-12-15) | **not posted by S5**: "Saldo inicial: 0 sc, nada a lançar"; a conversion at R$ 60,00/saca only after P-1 (sócio) and the simulation above | his negative balance in `inventory` |
| quirera, 192 sc of corn residue | owed in grain, never in R$ | his negative balance of the residue product |

**No encontro de contas between the Cerealista and the Fazenda** (the Fazenda is his) for the purchase and the loan: they are entries in his ledger only. **Carlos's** R$ 50.000,00 is an **Aporte** (a debt of the company to him; P-3, user 2026-12-15: recorded in production as an aporte): a history crédito **linked to the record** the dry run finds (a bank entry or a title) and the user confirms (Q-25 (sócio)), never a second `In`. Past retiradas de sócio stay out (user, 2026-12-11); salaries and Marco Filho's stored corn already paid stay out; the Hiperagro and Cevamix CTR2610 deals never enter (user, 2026-12-11); no opening stock entry.

- **Nothing existing is deleted, and nothing existing is edited except the moved bills' category** (H-1). Past records move by **new rows** (history entries, links, `ledger` settlements) through a **dry run listed to the user first** (read-only, run on production under the read-only role, output kept private), applied only after the user's "pode aplicar" on that named run, audited.
- **Dates:** every entry of the move is dated **the apply day** (Brasília), the original date in its description ("Compra de 23/09/2026") (ADR D-A10); no past month's bank balance moves.
- **The moved bills leave the expense reports** of the months they were paid in (Q-22 (sócio), user 2026-12-15): the dry run lists per month each bill to be re-categorized "Por conta de sócio" and the expense and category report totals before and after. Because this **updates existing titles** (`backend/docs/production-data.md`), the category of each bill changes **only with the user's explicit "pode aplicar" naming that title** on the listed re-categorization; without it, the ledger entries are posted and every category stays as it is. A bill paid in a closed month (or under a closed bank account month) is listed, its category unchanged; whether its débito is posted is Q-28 (sócio).
- **No double counting:** a record enters a ledger at most once across every kind (a payment counts once whether reached as a payment, its bank movement or a paid title); the dry run checks it and the apply checks it again under its locks; any difference from the approved list refuses the whole sócio, nothing written. Before and after fingerprints (account balances, report totals, counts) must match except for the listed rows.
- **Who runs it:** an operations command run with a **current owner** as the member, bound to the approved run and file; never raw SQL.
- **Deadline:** it runs before the affected months are closed (`docs/product/features/period-close.md`), or the user accepts the closed-month lines.

## Permissions, kinds, export, audit

- "Ver conta corrente de sócios" (`shareholder_account:read`) and "Lançar na conta corrente de sócios" (`shareholder_account:post`), granted only by an owner (`OWNER_GRANTED_PERMISSIONS`, like `shared_account:use`; never granted to the assistant's scope by itself). A cash entry also needs the right to create bank movements; a baixa contra a conta corrente the right to settle titles. Owner only: a conversion and its reversal, the reference price, "Não cobrar" on a bill, ending or re-creating a bill's link, reversing a history entry, the S5 apply. Without the read one the menu entry is hidden and the routes answer 403.
- The assistant reads with the read permission and writes only through preview and the member's confirmation, with the write permission (cash entries, reversals except history ones, baixas); owner-only stays owner only. It can't change the sócios in Settings ("Altere os sócios na tela.", proposto).
- **Company kinds** (Q-8): the screens show the feature only to a grain merchant, as the Settings sócios; a farm later if asked (`docs/company-kinds.md`).
- **Statement** (Q-7): per sócio and period, opening balance, each entry with its running balance (reversed ones shown "Estornado"), A lançar lines apart, closing balance; on screen and in CSV and PDF built on screen, for the office. A sócio has no access of his own for now. The company export carries every entry (reversed ones and reversals included) and every bill link.
- **Audit:** every write (entry, reversal, conversion, mark, unmark, bill link, baixa, history apply, A lançar item and its resolution, reference price, Não cobrar) with the sócio as subject; amounts, descriptions, reasons and names as personal fields; the read permission as `read_permission`. A change of `shareholder_ids` in Settings is audited with the list before and after. The audit records of a bill, a payment and an estorno carry only the ids of the ledger rows, never the sócio's name, amount or reason. No ledger text goes to logs.
- **LGPD:** entries keep the partner id (money history); the ledger's and links' texts can't be anonymized in place and join the partner purge's name review (#91).

## Pending (do not implement until defined)

| # | Question | Blocks |
|---|---|---|
| D-A4 (Maestro) | the per-month lock (Month lock) instead of the user's literal "locked up to its last closed month": the user confirms or overturns | nothing (built as D-A4; overturning changes the lock) |
| D-A16 (Maestro) | the paid part of Dr. Marco's 23/09/2026 purchase shown as two history entries, never reversed, no bank row: the user confirms or overturns | S5 apply of that item |
| Q-25 (sócio) | which production record Carlos's aporte is (a bank entry or a title); the dry run shows it, the user confirms | S5 apply of his aporte |
| Q-26 (sócio) | only if the simulation refuses: own stock lacking Dr. Marco's corn: (a) register the missing stock first, (b) allow own stock negative in this case with a reason, (c) postpone and keep the reference value | keeping the own-stock refusal for sócios; S3-R |
| Q-27 (sócio) | part of the loan recorded in the Fazenda: (a) only the Cerealista's records enter, the rest listed / (b) the whole amount as one history entry with no link | S5 apply of the loan |
| Q-28 (sócio) | a bill paid in a month already closed when the move runs: (a) débito on the apply day, the closed month's expense unchanged / (b) left out of his ledger | S5 apply of those bills |
| P-1 (sócio) | NF and taxation of the company's corn delivered to a sócio, valued as a sale to him (the user and the accountant) | posting any conversion in production |
| Simulation (user 2026-12-15) | whether a sócio's conversion keeps #127's refusal when the Cerealista's own stock lacks the corn: decided only after the simulation with Dr. Marco's real debt; if refused, Q-26 (sócio) | keeping that refusal for sócios |
| A-1 | the accountant: the aporte as a loan (mútuo) and its booking; retirada de sócio as profit, pró-labore or loan | nothing built; the kinds hold |
| A-2 | the accountant: Funrural and the producer's NF on a sócio's grain sale (the user's rule above holds meanwhile) | nothing |
| A-3 | the accountant: IOF or interest on a sócio's debit balance under Lucro Real | nothing (no interest until then) |
