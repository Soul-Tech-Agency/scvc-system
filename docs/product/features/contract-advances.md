# Advances on a grain contract ("Adiantamentos")

**Status:** specified; Q1 to Q3 decided by the user (2026-12-30); slices 1 to 5, the server of slices 7 and 8, and the screens of slices 6 (but the ticket's undo), 7 and 8 built, registering, linking, deducting and returning switched off by `CONTRACT_ADVANCE_ACTIVE` in the server and `CONTRACT_ADVANCES_OFFERED` on the screen; the server of slices 9 and 10 built too; next are the ticket's undo and the screens of slices 9 and 10 · **Track:** Full (money, migration) · **Modules:** `finance`, frontend; read by `mcp` · **Company kinds:** grain merchant (purchase and sale contracts) and farm (sale contracts only) · **Input:** user, 2026-12-29, CON-21 ("existe um adiantamento no pagamento do contrato, acho bom que isso seja explícito") and CON-P2 ("Ligar ao contrato e abater, com confirmação") · **Rules:** [Contracts](../../../backend/crates/finance/docs/contracts.md), [Titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [Purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [Period close](../../../backend/crates/finance/docs/period-close.md), [Brokerage](../../../backend/crates/finance/docs/brokerage.md) · Related: [barter](barter.md), [contract-short-close-charge](contract-short-close-charge.md)

All names and figures here are invented.

## Problem

A buyer pays part of a contract before the loads, or the company pays a producer before his grain is bought. Today that money is an ordinary entry, not tied to the contract, and each load's bill is born whole. With large quantities, above all "sobre rodas" (each load due on its own day), nobody sees how much was already paid, and a load can be paid twice.

An **advance** is money that already moved, on a contract, before the bill it pays exists.

| Contract | The money | It is deducted from | If something is left |
|---|---|---|---|
| Purchase | the company pays the producer | the bills to pay of the contract's purchases | the producer owes the company |
| Sale | the buyer pays the company | the bills to receive of the contract's loads or fixations | the company owes the buyer |

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Link and deduct | the advance belongs to the contract and is deducted from the loads' bills, always with the person's confirmation | 2026-12-29, CON-P2 |
| Visible | shown clearly on the contract | 2026-12-29, CON-21 |
| Record | date, amount, and the account the money moved in | 2026-11-10 (customer credit, #71) |
| More or less than the bill | more: the balance waits for the next bills; less: the bill stays open for the difference | 2026-11-10 |
| The deduction | an entry of its own; neither the advance nor the bill is edited; it shows which advance paid which bill | 2026-11-10 |
| Several branches | the advance belongs to the contract, not to a CNPJ, so it pays the bill of any buyer of that contract | 2026-11-10 |
| Permissions | the same as a baixa's | 2026-11-10 (CR-1) |
| Undo an advance | a reversal, kept in the history, only while no part of it is in use | 2026-11-10 (CR-2) |
| Cash and forecast | the money counts on the day it moved; the forecast takes the balance off what is to be received | 2026-11-10 (CR-4) |
| Give back the balance | "Devolução", with date, amount, and account | 2026-11-10 (CR-6) |
| Balance at the closing | it stays as a balance on the contract until it is returned, on purchase and sale contracts; it never disappears and never becomes a bill | 2026-12-30 (Q1, "fique como saldo"); 2026-11-10 (Q-B, CR-7) for the buyer |
| Advances recorded before this feature | each existing entry is linked to its contract, one by one, on the screen; the bank doesn't move again | 2026-12-30 (Q2) |
| Advance paid to a sócio | while not deducted, it counts as his debt in "Posição do sócio", on a separate line | 2026-12-30 (Q3) |
| Assistant | only reads | 2026-11-10 (CR-5) |
| No future date | no payment is dated after today | 2026-12-29, FIN-P1 |
| No editing | a wrong record is reversed with a reason and registered again | 2026-12-29, FIN-16, FIN-P6 |
| Undoing a paid load | the money received or paid on it is reversed first | 2026-12-29 |
| Broker | no new broker once the contract moved grain or money | 2026-12-29 |

The 2026-11-10 decisions were about a sale contract's customer credit (ADR 0024), never merged. This spec takes them for sale contracts and applies the same rules to purchase contracts, because CON-P2 answers a question about both. What belonged only to the "CNPJ a definir" receivable is not taken.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The proposed amount is the most that fits, oldest advance first; the person may lower it.
- A deduction is dated the day it is confirmed, so it never falls in a closed month.
- An advance above what the contract is still worth warns and asks for a confirmation, never refuses.
- Undoing a load gives its deduction back by itself, as the barter's does.
- No advance on a closed contract; the balance may still pay bills that contract already has.
- Linking an old entry is accepted when its month is closed, because no money, date, or category changes.

## User stories

- **US-1** As the owner, I want to record an advance on the contract, so that I know how much was already paid before the grain.
- **US-2** As who controls the accounts, I want the contract to show what was advanced, deducted, and is left, so that I don't get lost among many loads.
- **US-3** As who controls the accounts, I want the system to propose the deduction on each load, so that I never pay or charge the same money twice.
- **US-4** As who controls the accounts, I want to undo an advance or a deduction made by mistake, so that the history stays right and nothing is erased.
- **US-5** As the owner, I want to see what is left when the contract ends, so that the money is given back and not forgotten.
- **US-6** As who controls the accounts, I want to link an advance I had already recorded to its contract, so that contracts in progress are right without moving the bank again.
- **US-7** As the owner, I want an advance paid to a sócio to show in his position, so that the settlement with him is the real one.

## Acceptance criteria

Examples:

- **P** = purchase contract 012/2027, Produtor Exemplo, 1.000 sc of soja at R$ 120,00, a prazo.
- **S** = sale contract 031/2027, Comprador Exemplo, 2.000 sc of soja at R$ 130,00, sobre rodas.

### Register

Rules: [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [Transaction](../../../backend/crates/finance/docs/accounts-and-transactions.md#transaction).

- **AC-1** Given P, when R$ 20.000,00 is advanced on 05/02/2027 from "Banco Exemplo", then the bank goes down R$ 20.000,00 once, on 05/02/2027, and P shows "Adiantado R$ 20.000,00 · Abatido R$ 0,00 · Saldo a abater R$ 20.000,00". No bill is created.
- **AC-2** Given S, when the buyer advances R$ 60.000,00, then the bank goes up once and S shows the same figures, under "Recebido adiantado".
- **AC-3** Given P with R$ 20.000,00 advanced, when another R$ 15.000,00 is, then both are listed, each with its own balance, and the contract's balance is R$ 35.000,00.
- **AC-4** Given a date after today, or before the account's opening date, or an amount of zero or less, then 422 `invalid` on the field and nothing is saved.
- **AC-5** Given P with 400 sc delivered, R$ 28.000,00 open on its bills, and 600 sc missing (R$ 72.000,00), when R$ 110.000,00 is advanced, then the system answers that it passes by R$ 10.000,00 what the contract is still worth and saves only when confirmed. The limit is the open bills plus the missing sacas at the contract's price (by value: the missing value), less the balance already there. Given a contract a fixar with sacas still without a price, then there is no limit to compare and the dialog says "Contrato sem preço definido: confira o valor.".
- **AC-6** Given a closed contract, then a new advance is refused (`contract_closed`).
- **AC-7** Given the same request sent twice with the same key, then one advance is saved.
- **AC-8** Given only the company's own bank and cash accounts, then the dialog offers no card and no account of another company.

### Link an entry that already exists

- **AC-53** Given an entry of R$ 20.000,00 out of "Banco Exemplo" on 10/01/2027, typed by hand, when it is linked to P, then P shows an advance of R$ 20.000,00 dated 10/01/2027 with the mark "Lançamento já existente", and the entry, the bank's balance, and every report stay as they were.
- **AC-54** Given P, then only entries typed by hand, going out (S: coming in), not removed, and not linked to any advance are offered; a transfer, a baixa's entry, or one already linked is refused. The entry has no partner, so the dialog shows its date, description, account, and amount for the person to check. One entry per request; the whole amount is linked. AC-5 to AC-7 apply.
- **AC-55** Given a linked entry with nothing deducted or returned, when it is unlinked with a reason ("Desligar do contrato"), then the advance stays in the history as "Estornado", and the entry stays in the account, free to be linked again: AC-28's removal of the entry is only for an advance registered here. With a live deduction or devolução: refused, as in AC-28.
- **AC-56** Given an entry of a closed month, then it can be linked and unlinked; nothing of that month changes.

### See

- **AC-9** Given the contract's page, then the block "Adiantamentos" lists each advance (date, amount, account, who registered it, observação, balance) and, under it, each deduction (date, amount, the load, a link to the bill). Reversed ones are hidden by default and found by "Mostrar estornados".
- **AC-10** Given the contracts list, then a contract with a balance shows "Adiantamento a abater: R$ 20.000,00".
- **AC-11** Given the loads of the contract, then each one shows its bill's value, what was deducted, what was paid, and what is open.
- **AC-12** Given a member without both `contract:read` and `title:read`, then no advance figure is in the answer nor on the screen; the account's name needs `account:read`. The one exception is the sócio's position (AC-57): who has `shareholder_account:read` sees there what is left, since it is part of what he owes. Without both permissions it still shows one line per contract, with its amount and whether it is open or closed, never which contract. Another company's contract answers 404.

### Deduct

Rules: [Settlement](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement), [Withholding on a purchase](../../../backend/crates/finance/docs/withholdings.md#withholding-on-a-purchase).

- **AC-13** Given P with R$ 20.000,00 of balance, when a purchase of 400 sc is saved (bill of R$ 48.000,00), then the screen proposes "Abater R$ 20.000,00 do adiantamento? Ficam R$ 28.000,00 a pagar."; confirmed, the bill has R$ 28.000,00 open, the balance is R$ 0,00, and no bank account moves.
- **AC-14** Given the same proposal, when the person chooses "Agora não", then the bill stays at R$ 48.000,00, the balance stays at R$ 20.000,00, and both pages keep the button "Abater adiantamento".
- **AC-15** Given S with R$ 60.000,00 of balance, when a load of 300 sc gets its bill (R$ 39.000,00) and the deduction is confirmed, then that bill is "Quitada" and R$ 21.000,00 is left; when the next load of 500 sc (R$ 65.000,00) comes, then R$ 21.000,00 is proposed and R$ 44.000,00 stays open.
- **AC-16** Given a proposal of R$ 20.000,00, when the person types R$ 5.000,00, then R$ 5.000,00 is deducted; above the balance or above what the bill has open is refused, and nothing is saved.
- **AC-17** Given two advances, of R$ 20.000,00 and R$ 15.000,00, and a bill of R$ 30.000,00, then R$ 20.000,00 comes from the older and R$ 10.000,00 from the newer, as two deductions. A bill with several installments takes them by due date, earliest first.
- **AC-18** Given a purchase with a withheld tax (invented rate 1,50%: gross R$ 48.000,00, tax R$ 720,00, net R$ 47.280,00), then the R$ 20.000,00 comes off the net, R$ 27.280,00 is left to pay, and the tax and its guide don't change. The advance itself withholds nothing.
- **AC-19** Given a bill of R$ 48.000,00 with R$ 40.000,00 already paid, then at most R$ 8.000,00 is proposed and R$ 12.000,00 stays as balance.
- **AC-20** Given a load without a price, then it has no bill and nothing is proposed; the proposal appears when the price or the fixation makes the bill. Given a price set with no person present (the lousa, a job, the assistant, an integration key), then nothing is deducted and the button waits on the contract and on the bill.
- **AC-21** Given a bill of the contract still open and a balance, when somebody opens "Dar baixa" on it, then the dialog warns "Este contrato tem R$ 20.000,00 de adiantamento para abater." with the button "Abater adiantamento"; it never blocks the payment.
- **AC-22** Given S with several buyers, then the advance pays the bill of any of them. Given a bill of another contract, even of the same partner, then it is refused.
- **AC-23** Given a load split across contracts, then each part's bill takes only the advance of its own contract.
- **AC-24** Given two people deducting the same balance at once, then one is saved and the other answers 409 `conflict`; the balance is never below zero.
- **AC-25** Given a bill reversed, or marked to be paid back to somebody else, then no deduction is accepted on it.
- **AC-26** Given a fixation of 500 sc at R$ 140,00 whose loads made a bill of R$ 70.000,00, then the advance is deducted from the fixation's bill, as from any other. A later load that makes that bill grow brings a new proposal.

### Undo

- **AC-27** Given a deduction, when it is undone with a reason, then the bill opens again by it, the balance comes back, and the row stays as "Estornado", with who, when, and why.
- **AC-28** Given an advance with no deduction and no devolução live, when it is reversed with a reason, then its bank entry leaves the account and it stays in the history as "Estornado". With a live one: 422, "Desfaça os abatimentos e as devoluções deste adiantamento antes.".
- **AC-29** Given a purchase of R$ 48.000,00 with R$ 20.000,00 deducted and nothing paid, when it is undone, then its bill becomes "Estornada", the R$ 20.000,00 goes back to the balance by itself, and no proof is asked, because no money came back. The confirmation says "R$ 20.000,00 voltam para o adiantamento do contrato.".
- **AC-30** Given the same purchase with the other R$ 28.000,00 paid, then undoing it is refused (`title_has_settlements`) until that payment is reversed, as today; then AC-29.
- **AC-31** Given the fixation's bill of R$ 70.000,00 with R$ 60.000,00 deducted, when a load worth R$ 28.000,00 is undone, then it is refused, because R$ 42.000,00 would be left for R$ 60.000,00 already deducted: "Desfaça o abatimento do adiantamento antes.". With R$ 40.000,00 deducted it goes through.
- **AC-32** Given a load moved to another contract, or its price or buyer changed so that its bill is made again, then the change is refused while its bill has a live deduction, with the text of AC-31. The new bill never inherits it.
- **AC-33** Given the bank entry of an advance, then it can't be removed, nor its category changed, in the account's screen: "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.".
- **AC-34** Given a contract with a live advance, then it can't be removed (`contract_in_use`).

### Closed month

Rules: [The finance lock](../../../backend/crates/finance/docs/period-close.md#the-finance-lock-decision-1-q-31), [Offsets](../../../backend/crates/finance/docs/period-close.md#offsets).

- **AC-35** Given 02/2027 closed, in the account or in the company, then an advance or a devolução dated in it is neither registered nor reversed (`period_closed`). Linking an existing entry follows AC-56.
- **AC-36** Given a load of 02/2027 with its bill open and 02/2027 closed, when the advance is deducted on 10/03/2027, then it is accepted and dated 10/03/2027; nothing of February changes.
- **AC-37** Given a deduction dated in a closed month, then undoing it, or undoing its load, is refused until the owner reopens the month. If the month closes between the stock's undo and its event, the deduction goes back with the load, as the barter's does.

### Commission

Rules: [Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions).

- **AC-38** Given S with a broker at 0,50%, when R$ 60.000,00 is advanced, then no commission is earned; when a load of R$ 78.000,00 comes, then he earns R$ 390,00, on the whole value, with or without the deduction. Deducting, or undoing it, never changes a commission or the broker's bill.
- **AC-39** Given the warning on paying a broker before the buyer paid, then what was deducted counts as received; a balance not deducted doesn't.
- **AC-40** Given a contract without a broker and with a live advance, then adding one is refused, as after the first load; replacing the current one stays possible.

### Offset, barter, and "Não cobrar"

- **AC-41** Given S with a troca, then the barter is offset first, by itself as today, and the advance is proposed only on what is left open.
- **AC-42** Given a bill of R$ 48.000,00 with R$ 20.000,00 deducted, then an encontro de contas or a "Não cobrar" takes at most the other R$ 28.000,00. An advance is not a bill: it never enters an encontro de contas.
- **AC-43** Given a deduction, then the bill labels it "Abatido do adiantamento", apart from "Compensado na troca", "Encontro de contas", and "Não cobrado". It asks for no comprovante.

### Closing and what is left

- **AC-44** Given P with R$ 50.000,00 advanced and 350 sc delivered (R$ 42.000,00, all deducted), when it is closed, then the dialog says "Sobram R$ 8.000,00 de adiantamento." and closes without touching them; the closed contract keeps showing "Saldo do produtor: R$ 8.000,00" (S: "Saldo do comprador"), also in the list, until it is returned. It creates no bill, has no due date, and doesn't go to another contract.
- **AC-45** Given that balance, when "Registrar devolução" of R$ 3.000,00 is saved with date and account, then the bank goes up (S: down) by R$ 3.000,00, the balance is R$ 5.000,00, and the devolução is listed. Never above the balance, nor before the day of the advance it gives back; reversed only with a reason. It works on an open contract too.
- **AC-46** Given the charge of a contract closed short, then the charge and the balance are two separate things: neither reduces the other by itself, and the dialog shows both.
- **AC-47** Given a contract reopened, then its advances and their balance are as they were, and may be deducted again.

### Reports, export, and other callers

- **AC-48** Given P's R$ 20.000,00 of February and the R$ 28.000,00 paid in March, then "Compra de grão" has R$ 20.000,00 done in February and R$ 28.000,00 in March: the money counts once, on its day, and the deduction is never counted as paid again. A devolução takes from the same category on its own day. A linked entry keeps the category it had.
- **AC-49** Given the cash forecast, then a contract's balance is a line of its own, "Adiantamentos a abater", and lowers what is to be paid or received on that contract's open bills, earliest first, never below zero.
- **AC-50** Given the company's export, then advances, deductions, and devoluções are in it, reversed ones included; the company purge deletes them. Every act is audited; the observação and the reasons are personal data.
- **AC-51** Given the assistant, then it reads the advances and writes none. Given an integration key, then it can't register, deduct, return, or undo: a person confirms. The exception is a load undone: whoever may undo it, a key too, gives its deduction back with it (AC-29).
- **AC-52** Given the release, then no stored contract, bill, or entry changes, and no old entry is turned into an advance by the system: only a person links one (AC-53).

### The sócio's position

Rules: [What the position reads](../../../backend/crates/finance/docs/shareholder-position.md#what-the-position-reads).

- **AC-57** Given P's producer is a sócio of the Settings, with R$ 20.000,00 advanced and nothing deducted, then "O sócio deve à Cerealista" has the separate line "Adiantamentos a abater: R$ 20.000,00", in the total and in the net. With an open purchase bill of R$ 48.000,00 and nothing else, the net is R$ 28.000,00 in his favor, the same before and after the deduction.
- **AC-58** Given R$ 5.000,00 deducted or returned, then the line shows R$ 15.000,00; at zero it leaves. What is left on a closed contract still counts, and so does a linked entry.
- **AC-59** Given a producer who isn't a sócio, then nothing shows; the sócios are the Settings' of the moment of the read. The position stays read-only.

Permissions: register, link (with `transaction:read` too), deduct, and devolução, `settlement:create`; undo any of them, `settlement:delete`; each with `contract:read` and `title:read`. The owner has them all.

## Texts (pt-BR)

| Where | Text |
|---|---|
| Block | "Adiantamentos" · "Pago adiantado" (purchase) · "Recebido adiantado" (sale) · "Abatido" · "Devolvido" · "Saldo a abater" |
| Buttons | "Registrar adiantamento" · "Ligar lançamento que já existe" · "Desligar do contrato" · "Abater adiantamento" · "Registrar devolução" · "Estornar" |
| Empty | "Nenhum adiantamento neste contrato." |
| Proposal | "Abater R$ 20.000,00 do adiantamento? Ficam R$ 28.000,00 a pagar." (sale: "a receber") · "Abater" · "Agora não" |
| Above the contract | "Este adiantamento passa em R$ 10.000,00 o que falta do contrato. Confirme para registrar assim." |
| Above the balance | "O valor passa do saldo do adiantamento." |
| Above the bill | "O valor passa do que falta nesta conta." |

## Notes for the Architect

- **Reuse the offset** ([ADR 0003](../../adr/0003-barter-offset.md), [ADR 0042](../../adr/0042-shared-no-bank-settlement-and-waiver.md)): a deduction is one `finance.offsets` row, a new purpose (e.g. `contract_advance`) pointing to its advance, with `offset` settlements on the bill only, as "Não cobrar" has. No second way to settle.
- **The advance** is a new small record on the contract that points to one bank entry. An ordinary `Manual` entry in "Compra de grão" or "Venda de grão" serves: no new transaction origin, and AC-48 follows. The balance is computed, never stored. The record says whether the entry was created with it or linked, because undoing differs (AC-28, AC-55).
- **The purpose is a closed list** and an unknown text is an error, so a version that only reads it goes live **one release before** the one that writes it; every reader of offsets must be checked (statuses, `done`, export labels, receipts).
- **Two records (decided 2026-12-30):** the credit of a received sale that is undone (`finance.partner_credits`) and the advance (`finance.contract_advances`) are kept apart, each with its own name.
- **As built (slices 1 and 2):** `finance.contract_advances` and `finance.contract_advance_moves`; `POST /contracts/{id}/advances`, `POST /contract-advances/{id}/reverse`, and the figures and the list inside `GET /contracts/{id}` ([Contracts](../../../backend/crates/finance/docs/contracts.md#advances)). The `Observação` has at most 200 characters, as the other notes of a contract.
- **As built (slice 4, server):** `GET /contracts/{id}/advances/linkable-transactions` and `POST /contracts/{id}/advances/link`; unlinking is `POST /contract-advances/{id}/reverse`. A payroll entry is never offered. An old advance recorded as a paid bill is not linked for now.
- **As built (slice 5, first part, server):** `POST /titles/{id}/advance-deductions`, and `POST /offsets/{id}/reverse` for the deduction (`settlement:delete`, not only the owner). A fixation's bill was refused until slice 9.
- **As built (slice 9, server):** the same routes take a fixation's bill. `open_titles` and the deductions in `GET /contracts/{id}` say `fixation`, with the fixation's day in `load_on`; `GET /fixations` and `/fixations/{id}` answer what was settled, open, deducted and available.
- **As built (slice 5, second part, server):** undoing a load gives its deductions back (AC-29, AC-30, AC-37); changing its contract, buyer or price is refused with the text of AC-31 (AC-32). No route changed.
- **As built (slice 5, third part, server):** what the screens read (AC-11, AC-20, AC-21, AC-43): the amounts of each load's bill, `contract_advance` in `GET /titles/{id}`, and `open_titles`, `load_on` and `offset_id` in `GET /contracts/{id}`. No separate route proposes a deduction. Removing a contract says how each kind of advance leaves it.
- **As built (slice 7, server):** `shareholder_owes.advances` in `GET /shareholder-positions/{partner_id}`, in the total and the net there and in `GET /shareholder-positions`. The amount shows to who reads the position; the contract, only with `contract:read` and `title:read` (AC-12).
- **As built (slice 8, server):** `POST /contracts/{id}/advance-returns`, `POST /contract-advance-returns/{id}/reverse`, and `GET /contracts?advance_balance=true`. One return is of one advance, the oldest with a balance: the screen asks for the rest next. No proof is asked for now.
- **As built (slice 10, server):** `advances` in `GET /finance/cash-forecast`, and every figure already lowered ([The cash forecast](../../../backend/crates/finance/docs/cash-forecast.md)). Who has no `contract:read` sees the bills whole, without that line (AC-12).
- **The screen proposes after the load is saved**, with a second request: closing the dialog leaves everything right.
- Everything is additive; no column is dropped or narrowed.

## Slices

Each is at most one day. "Useful" says what the user has once it is live.

| # | What | AC | Needs | Useful |
|---|---|---|---|---|
| 1 | Migration (advances, the offset purpose), and every reader accepts the new purpose; nothing writes it | 52 | the Architect | — (goes one release before slice 5) |
| 2 | API: register and reverse an advance; the contract's answers; the guards on the entry, the contract, and the broker; export and purge | 1–8, 12, 28, 33–35, 40, 50, 51 | 1 | — |
| 3 | Screens: the block, "Registrar adiantamento", "Estornar", the list's mark | 1–6, 9, 10, 28 | 2, the designer | **the advance is visible on the contract** |
| 4 | Link and unlink an existing entry, API and screen | 53–56 | 3 | **contracts in progress show their advances** |
| 5 | API: deduct from the bills of purchases and of fixed-price or by-value loads; undo a deduction; undo a load; category report | 13–20, 22–25, 27, 29, 30, 32, 36–39, 41–43, 48 | 1 live, 2 | — |
| 6 | Screens: the proposal after a load, the button on the bill and the contract, the warning in "Dar baixa", the loads' columns | 11, 13–16, 20, 21, 27, 29, 43 | 5, the designer | **each load comes with its deduction** |
| 7 | The sócio's position, API and screen | 57–59 | 2 (reads the deductions from 5 and the devoluções from 8) | the settlement with a sócio is right |
| 8 | "Registrar devolução", its undo, and the closing's text, API and screen | 35, 44–47 | 3, 5 | what is left is settled |
| 9 | Fixations' bills (sale contracts a fixar), API and proposal | 26, 31 | 5, 6 | contracts a fixar too |
| 10 | Cash forecast | 49 | 5 | the forecast counts the advances |

Slices 2, 3, and 4 are plan item N9b; 5, 6, and 9 are N9c. Slice 7 may run beside 5. Until slice 9, a fixation's bill offers no deduction and the contract says "Abatimento em contrato a fixar ainda não está disponível.".

## Out of scope

- Deducting without a person's confirmation.
- Passing a balance to another contract, or turning it into a bill (user, 2026-12-30: it stays as a balance).
- Linking an old advance that was recorded as a paid bill (its entry belongs to a baixa), linking several entries at once, or linking part of an entry.
- The position of a sócio who, as a buyer, advanced money to the company: the user's answer is about advances paid to him.
- Interest, correction, or discount on an advance; an advance agreed in sacas instead of reais.
- An advance promised for a future date (a manual bill already foresees it in the forecast).
- Paying an advance with a card, another company's account, or money of a third person.
- The nota fiscal and the taxes of the advance itself: the accountant's subject.
- A comprovante attached to an advance or a devolução: documents are linked only to bills and baixas today. A later slice.
- Advances on input purchases, service contracts, partner contracts, and to employees (`Adiantamento (vale)` has its own rules).
- Writing by the assistant or an integration key.

## Open questions

None. Q1 to Q3 were answered by the user on 2026-12-30 (see Decisions).

## What must change in the docs when this is accepted

| Doc | Change |
|---|---|
| `contracts.md` | the advance (fields, figures, `remove`), and the list of what makes a contract "in use" for removal |
| `titles-and-settlements.md` | the new offset purpose, its label, and its undo |
| `purchases-sales-withdrawals.md` | "Undoing an operation with money": the deduction goes back by itself, as the barter's |
| `period-close.md` | Offsets and the writer catalog |
| `shareholder-position.md` | the line "Adiantamentos a abater" in what the sócio owes, in the total and the net |
| `accounts-and-transactions.md` | an entry of a live advance is neither removed nor given another category |
| `brokerage.md` | "No new broker once the contract started" gains the live advance |
| `contract-short-close-charge.md` | AC-14 says "Adiantamentos já pagos não são descontados aqui."; it stays true, and the dialog also shows the balance (AC-46) |
