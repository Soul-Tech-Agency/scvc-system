# Shareholder accounts (conta corrente de sócio, #128)

Decided by the user on 2026-12-10, 2026-12-11, 2026-12-14 and 2026-12-15; **not built**. Question codes that repeat across specs carry their suffix: "(sócio)" here. Spec: `docs/product/features/partner-current-account.md` (at the repository root), whose ACs cite this file as "SA". Design: one ADR with the encontro de contas (#126, Encontro de contas in `docs/titles-and-settlements.md`) and the intercompany balances (#131): the settlement without a bank account ("contra a conta corrente") and "Não cobrar" are **one mechanism**, designed once by the Architect. Entity, field, kind and permission names below are proposals; the Architect names them. Code only after the ADR and after #123 is in production.

## What it is

One running ledger in R$ per sócio per company: what the company and the sócio owe each other. It is also how the accountant reads it. A **sócio** is a partner in `Settings.shareholder_ids` (Settings in `docs/board-price-and-settings.md`); nothing else makes a partner a sócio. There is no offset operation: the balance shows who owes whom, netting is implicit.

| Term (pt-BR) | Meaning |
|---|---|
| Conta corrente do sócio | the ledger (`ShareholderAccount`): one per sócio per company, born with its first entry |
| Lançamento | an entry (`ShareholderEntry`): kind, direction, amount, date, description, origin, who and when |
| Crédito / Débito | the company owes the sócio more / the sócio owes the company more |
| Saldo | credits − debits not reversed, computed, never stored by hand: "A favor de {sócio}: R$ x" (> 0), "A favor da empresa: R$ x" (< 0), "Zerado" |
| Posição do sócio | the read-only screen (S0) of Position below |
| Valor de referência | a grain debt in R$ at the owner's reference price: shown, never posted |
| Não cobrado | a charge or debt the company decided not to charge, with who, when and why |

## Entry kinds

| Kind (screen text) | Direction | Account movement | When and how much |
|---|---|---|---|
| Aporte | crédito | `In` on a live account of the company | money the sócio puts in; a debt the company owes him (a loan, not capital, user 2026-12-11) |
| Retirada de sócio | débito | `Out` | money the sócio takes out. Always the full "Retirada de sócio", never "Retirada" alone, which is the grain `Withdrawal` (Q-14) |
| Acerto em dinheiro | either | `In` (received from the sócio, crédito) or `Out` (paid to him, débito) | a cash settlement of the balance; never limited by the balance: one above it reverses who owes whom. Told apart from an Aporte, both through an account (Q-15) |
| Pagamento por conta do sócio | débito | none of its own (the bill's payment moves the account) | a bill of the sócio the company pays: debited **when paid**, by the amount actually paid (interest included, discount deducted), linked to the bill (Q-2); its estorno da baixa reverses the debit |
| Dívida de grão cobrada | débito | none | the conversion of a grain debt (Grain debt below) |
| Venda de grão do sócio | crédito | none | the sócio's grain bought by the company (Grain sold by a sócio below) |
| Baixa contra a conta corrente | either | none | an existing title of the sócio settled against the ledger (Existing titles below) |
| Estorno | opposite of the reversed one | reverses the reversed entry's movement | see Reversal |

- An entry carries its kind, direction, amount (> 0, under the money cap of `CLAUDE.md`), date, description, who posted it and when, and its origin (account transaction, title, settlement, purchase or grain debt).
- An entry that moves an account obeys the account's rules (live, of the company, date not before its opening); its transaction is created and reversed only through the entry: "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente."
- An entry for a partner who is not a sócio: 422 "Só um sócio cadastrado nas configurações tem conta corrente."

## Rules

- **No limit, no interest** (Q-4): the balance may go either way without a limit or a warning, and bears no interest or monetary correction. IOF or interest on a debit balance (a loan to a natural person, Lucro Real) is the accountant's A-3 (Pending).
- **Reversal only** (Q-5): an entry is never edited or deleted; it is corrected by a reversal (reason required, same amount, opposite direction, linked, its own date, the account movement reversed in the same transaction) plus a new entry. The original shows "Estornado"; an entry is reversed once ("Este lançamento já foi estornado.").
- **A former sócio** (Q-3): a partner removed from `shareholder_ids` keeps his ledger, history and balance visible; he takes only reversals and "Acerto em dinheiro", so his balance can be closed; no new aporte, retirada, pagamento por conta, conversion, grain credit or baixa contra a conta corrente.
- **Fees** (user 2026-12-11 and 2026-12-14): a sócio pays no armazenagem, limpeza or secagem, **always**, whatever `shareholder_withdrawals_fee_free` says; none of them is ever a débito or a Position line. Drying and cleaning on his withdrawals: Sócios fee-free in `docs/purchases-sales-withdrawals.md`; storage: inventory Pending, item 1. The switch is hidden from the Settings screen and its stored value stays, nothing dropped (Q-24 (sócio), user 2026-12-15).
- **Quirera** (user 2026-12-14, night; 2026-12-15: residues are charged or not case by case): may be charged to a sócio, **in grain, never in money**: a negative balance of the corn residue product, shown as "Quirera devida: {sc} sc" with no value in R$, never converted into R$, never a débito; "Não cobrar" per balance with a reason; settled in grain as #127 defines.
- **Não cobrar** (user 2026-12-11): every charge or debt (quirera in grain, a fee, a grain debt, a pagamento por conta, a conversion) offers "Não cobrar" at launch where a person launches it, and always on the charge itself after it is created (automatic charges included), with a required reason ("Informe o motivo para não cobrar."), recorded with who, when, the reason and the amount not charged, audited, shown on the Position and the statement as "Não cobrado". Choosing it posts no débito; a pagamento por conta not charged stays a company expense. Undoing it is a new launch, never an edit. "Deixar de cobrar" a sócio's open grain debt follows #127's waiver (the company's loss, the day's lousa as reference).

## Pagamento por conta do sócio: classification

A bill marked "Por conta do sócio: {sócio}" at registration takes the system category **"Por conta de sócio"** (Q-9): left out of the report by category and of the expense report (`docs/categories-and-report.md`, `docs/expense-report.md`), with every amount of its titles, as the inter-company categories are. Every title keeps a category.

## Grain debt converted into R$

- A sócio's grain debt is his negative balance in `inventory` (Negative balances in `crates/inventory/docs/stock-balances.md`; its charge and waiver: #127).
- **Conversion** (owner only): one product and harvest at a time, the **whole** balance confirmed at that moment (Q-1); a later debt is a new conversion. The preview shows the sacas, the price (the reference price prefilled), the value `quantity_grams × price_per_sack / 60_000` (half up to the cent) and the resulting balance, and offers "Não cobrar". On confirm, in one transaction the grain debt becomes `charged` and the ledger takes the débito, with the sacas, price, date and who; a grain debt changed since the preview writes nothing: 409 "A dívida de grão mudou desde a prévia. Confira e confirme de novo."
- A conversion is never edited; its reversal reverses the débito and reopens the grain debt (#127 defines how); a new price is a new conversion.
- **Production:** no conversion is posted until Pending P-1 (sócio) is answered (NF and tax of the company's corn delivered to the sócio). Dr. Marco's corn debt is priced at **R$ 60,00 per saca** (user, 2026-12-10, 2026-12-11, 2026-12-14), typed by the owner as the reference price, never in code or seed. **Opening quantity: 0 sc** (Q-23 (sócio), user 2026-12-15): no opening entry; his whole negative corn balance is debt (3.006,35 sc in the production check of 2026-12-15).
- **Own stock lacking the corn** (user 2026-12-15, conditional): #127 refuses a charge when the Cerealista's own stock lacks the grain. Before that rule is kept for a sócio's conversion, the conversion is simulated with Dr. Marco's real debt; if it would be refused because the corn already left physically, the rule goes back to the user (Pending), and nothing is posted.

## Grain sold by a sócio to the company

- The company's purchase of a sócio's grain credits his ledger and no cash payment to him is due for it; the stock, the harvest position and the purchase's own figures stay as for any purchase.
- **Value** (Q-10): the purchase's own price (the lousa in effect plus premium, or his purchase contract).
- **When** (Q-11): when the purchase is priced; an unpriced purchase credits nothing.
- **Amount** (Q-12 with the user's change of 2026-12-14): the purchase's **net** (`net_value`). Funrural (and every withheld tax) is withheld **only when the purchase has the producer's NF** (nota do produtor); a purchase "S/ Nota" has no Funrural, so its net is its gross. Same rule as for every producer (user's A-7 of 2026-12-14, `docs/product/features/contract-reconciliation.md`; `docs/withholdings.md` still says the producer's setting alone decides, until its owner writes A-7). The accountant's view is A-2 (Pending).
- Undoing the purchase reverses the credit.

## Existing titles of a sócio

A title the company has with a sócio as partner (a payable for his grain, a receivable for grain sold to him, any other) is settled against his ledger **by hand, one at a time** (Q-13): a settlement of the title with no account and no transaction (the mechanism shared with #126 and #131), and, in the same transaction, the ledger entry: a payable settled against the ledger is a **crédito** of the amount settled, a receivable a **débito**. Its reversal reverses both. A title of origin `EmployeePayment` (salaries) never enters ("Salários não entram no acerto do sócio."). The encontro de contas never takes a sócio's title (Q-17 of #126).

## Position (S0)

Read-only, no ledger needed: what the company owes the sócio, what he owes it in R$ and in sacas, and the net, from existing records.

- **"A Cerealista deve ao sócio":** his open payables (a purchase's at its open net amount), and, once the ledger exists, its credit balance.
- **"O sócio deve à Cerealista":** the bills marked "Pago em nome do sócio" by their paid amount; his open receivables except drying, cleaning and storage fees; quirera owed, in sacas only, outside the R$ sums; each negative grain balance as "Grão devido: {produto} {safra}: {sc} sc", valued at the reference price as "Valor de referência: R$ {valor} (R$ {preço}/sc)", or "Sem preço de referência" (the net then says "Saldo sem o valor do grão").
- **"Saldo após o encontro"** = the first − the second. Salaries, anything already paid to him, and what is "Não cobrado" never count; "Não cobrado" lines show below with who and the reason. "Posição para conferência: nada foi lançado."
- **Reference price:** per sócio and product, typed by the owner (> 0, money cap), stored with who and when, audited; a new one replaces it on screen and keeps the old in the history. It posts nothing.
- **"Pago em nome do sócio":** a member with the write permission marks an existing company payable with at least one settlement as paid on a sócio's behalf: a link (title, sócio, who, when), audited; the title and every report stay as they are until the history move below. One sócio per title ("Esta conta já está marcada para {sócio}."); `EmployeePayment` refused ("Salários não entram no acerto do sócio."); unmarking needs a reason and keeps the history. The office finds candidates through the payables list; the Position never guesses.
- It stores only the reference prices, the marks and the "Não cobrar" decisions.

## History (S5)

Decided by the user on 2026-12-14 (P-2, and the night's reading (b)): **Dr. Marco's** ledger takes:

| Item | Entry | How it stands today |
|---|---|---|
| corn purchase of 23/09/2026 | crédito **R$ 120.011,40**: its payable settled against the ledger, no bank payment | read by the dry run (open, or settled on an account) |
| the loan | débito **R$ 170.570,45** | read by the dry run (which company, titles, transactions, inter-company payments) |
| their net | "A favor da empresa: R$ 50.559,05", stays in his account; no cash settlement posted | — |
| other bills marked "Pago em nome do sócio" | débito of each paid amount, checked against the loan so nothing counts twice | the marks |
| corn grain debt (3.006,35 sc on 2026-12-15) | all of it (opening 0 sc), at R$ 60,00/saca, posted as a conversion only after P-1 (sócio) and the simulation above | his negative balance in `inventory` |
| quirera, 192 sc of corn residue | owed in grain, never in R$ | his negative balance of the residue product |

**No encontro de contas between the Cerealista and the Fazenda** (the Fazenda is his) for the purchase and the loan: they are entries in his ledger only. **Carlos's** R$ 50.000,00 is an **Aporte** in his ledger (a debt of the company to him). Past retiradas de sócio stay out (user, 2026-12-11); salaries and Marco Filho's stored corn already paid stay out; the Hiperagro and Cevamix CTR2610 deals never enter (user, 2026-12-11).

- Nothing existing is edited or deleted: past records move only by reversal plus new entry, through a **dry run listed to the user first**, applied only after the user's "pode aplicar", audited, and before the affected months are closed (`docs/product/features/period-close.md`). The marks are the list of bills the dry run starts from.
- The dry run first reads, read-only, how the 23/09/2026 purchase's payable stands in production (open, or settled on an account).
- **Carlos** (P-3, user 2026-12-15): his R$ 50.000,00 is recorded in production as an aporte; the dry run lists that record and the Aporte crédito linked to it, never a second `In`.
- **The moved bills leave the expense reports** of the months they were paid in (Q-22 (sócio), user 2026-12-15): each is re-categorized "Por conta de sócio" in the dry run, which lists per month the bills and the expense total before and after; only months not closed; a bill in a closed month is listed and left as it is.

## Permissions, kinds, export, audit

- "Ver conta corrente de sócios" (read) and "Lançar na conta corrente de sócios" (write), granted only by an owner (`OWNER_GRANTED_PERMISSIONS`, like `shared_account:use`); a conversion and the reference price are owner only. Without the read one the menu entry is hidden and the routes answer 403.
- The assistant reads with the read permission and writes only through preview and the member's confirmation, with the write permission; owner-only stays owner only.
- **Company kinds** (Q-8): the screens show the feature only to a grain merchant, as the Settings sócios; a farm later if asked (`docs/company-kinds.md`).
- **Statement** (Q-7): per sócio and period, opening balance, each entry with its running balance, closing balance; on screen and in CSV and PDF, for the office. A sócio has no access of his own for now. The company export carries every entry, reversed ones included.
- **Audit:** every write (entry, reversal, conversion, mark, unmark, reference price, Não cobrar) with the sócio as subject; amounts, descriptions and reasons as personal fields; the read permission as `read_permission`.

## Pending (do not implement until defined)

| # | Question | Blocks |
|---|---|---|
| P-1 (sócio) | NF and taxation of the company's corn delivered to a sócio, valued as a sale to him (the user and the accountant) | posting any conversion in production |
| Simulation (user 2026-12-15) | whether a sócio's conversion keeps #127's refusal when the Cerealista's own stock lacks the corn: decided only after the simulation with Dr. Marco's real debt; if refused, back to the user | keeping that refusal for sócios |
| A-1 | the accountant: the aporte as a loan (mútuo) and its booking; retirada de sócio as profit, pró-labore or loan | nothing built; the kinds hold |
| A-2 | the accountant: Funrural and the producer's NF on a sócio's grain sale (the user's rule above holds meanwhile) | nothing |
| A-3 | the accountant: IOF or interest on a sócio's debit balance under Lucro Real | nothing (no interest until then) |
