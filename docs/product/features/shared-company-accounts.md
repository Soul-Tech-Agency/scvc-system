# Accounts shared between companies of the same owner

**Status:** slices S1 (A and B) and S2 `ready` (S1-B waits for the DBA review); S3, S4, S5 `ready` after S1; S6 is a requirement on a future closing feature (no closed periods exist) · **Technical design:** [ADR 0025](../../adr/0025-shared-company-accounts.md) (proposed by the Software Architect; contract in `0025-shared-company-accounts.openapi.yaml`) · **Modules (expected, to confirm with the Architect):** `finance` (accounts, transactions, titles, settlements), `party` (the link and the offering), `audit`, frontend; the assistant's operation list · **Company kinds:** any pair of companies with a common owner (first case: `Farm` + `GrainMerchant`) · **Backlog:** #78 · Related: [farm-balance-at-grain-merchant](farm-balance-at-grain-merchant.md) (#61, an earlier link between companies, unchanged), [party, company links](../../../backend/crates/party/docs/company-links.md), [finance, accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [finance, titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [ADR 0005](../../adr/0005-mcp-multi-company-connection.md) (the assistant, one company per call), [purchase-requests-and-quotes, Expenses](purchase-requests-and-quotes.md) (#47).

Labels: **[D]** user decision (2026-11-11, `docs/delivery/decisions.md`) · **[P]** proposal, to confirm · **[A]** assumption · **[B]** blocker.

## Problem

The user (finance, 2026-11-11):

> "preciso que você adicione mais uma funcionalidade sobre o financeiro. existem algumas ocasiões em que há pagamentos feitos pelo cartão da fazenda mas o gasto é da cerealista, preciso que quando eu adicionar os bancos na companhia, e ambas possuem o mesmo dono/sócio, precisa ser possível eu usar as contas delas em ambas"

Today an account belongs to one company, a settlement accepts only an account of its own company, and a transfer moves money only inside one company. See the discovery note in `inbox/reports/bussola-shared-accounts.md`.

## Decisions (user, 2026-11-11)

| Id | Topic | Decision |
|---|---|---|
| Q1 | The link | **[D]** one link per **pair of companies**, made by a person who is an **owner of both**; each company chooses which of its accounts it **offers** to the other (default: none); **any owner** of either company can undo it |
| Q2 | What each side records | **[D]** besides the cash movement in the paying account, an **inter-company receivable** (in the company that owns the account) and an **inter-company payable** (in the company whose expense it was) are created |
| Q3 | Labels | **[D]** both sides label the entry (which company, which account, what for) |
| Q4 | What the other company sees | **[D]** only the account's **name** (no balance, no statement) |
| Q5 | Permission | **[D]** a **specific permission**, on top of the settlement permission |
| Q6 | Where it counts | **[D]** the money in the balance, statement and cash flow of the **account's owner**; the expense in the reports of the **expense's owner** |
| Q7 | Closed periods | **[D]** no entry and no reversal in a period closed in **either** company (but see OQ-2: whether the system closes periods at all) |
| Q8 | Fiscal/accounting | **[D]** acknowledged: for the user's accountant; the team decides nothing. Noted in the screens' help only if the user asks |
| Q9 | Assistant | **[D]** allowed, always with the confirmation step, and only with **write consent on both companies** |
| Q10 | Removal | **[D]** removing an offering, an account, the link or a company stops **new** uses and keeps past settlements readable |
| Q11 | The card | **[D]** a card is an **account of kind card** |
| U-1 | Receiving into the other company's account | **[D]** (2nd round, 2026-11-11) **payments only** in the first delivery |
| U-2 | Cards in "Caixa" | **[D]** card accounts **count** in "Caixa" (an open bill lowers it) |
| U-3 / OQ-3 | Who may use an offered account | **[D]** option (a): the permission is held **only in the paying company**; no membership in the account's company; with the live shared-owner check (AC-31) and the owner-only grant (AC-32) |
| U-4 | Partner record | **[D]** the inter-company titles show **only the other company's name** |
| U-6 / Q-3 | Reversal by the account's owner | **[D]** option (b): **an owner of the account's company may also reverse** the payment (the whole payment; the expense is open again in the paying company) |

## Open questions

Confirmed by the code (Architect, ADR 0025): there is **no** cash-flow report (cash is the account balance, the statement and "Caixa" in the receiving capacity), **no** bank reconciliation and **no** closed periods.

- **OQ-1 / U-5 How the two companies settle the amount between them later.** Asked a third time; still **open**. **Default [A]:** the receivable and the payable are ordinary titles, paid off by ordinary settlements in each company. Blocks nothing in S1 to S5. If the user wants a single "acerto" that settles both at once, it becomes S7.
- **OQ-2 Closed periods: closed.** None exist; AC-24 stays as a requirement on the future closing feature (ADR 0025, Decision 8), not as code now.
- ~~**OQ-3 Who may use an offered account.**~~ **Closed [D]: option (a), see the table.** Former text:  The Architect accepts the default (no membership in the account's company needed) with four conditions and states the residual risk (ADR 0025, Decision 2). The stricter option can be switched later with no change to the data. Chosen: the permissive one, with the four conditions.
- ~~**Q-1**~~ **Decided [D] (U-1 a):** payments only; receiving into the other company's account is outside the first delivery.
- ~~**Q-S2-1**~~ **Decided [D] (U-2 a):** cards count in "Caixa". Nothing to filter.
- ~~**Q-2**~~ **Decided [D] (U-4 a):** no partner record; they show only the other company's name.

- ~~**Q-3**~~ **Decided [D] (U-6 b):** an owner of the account's company may also reverse (AC-30 confirmed).

Settled by the existing decisions (no question to the user):
- **Q-4** After the other company is purged, the payment can no longer be reversed (Q10: the past stays readable; the side is gone). AC-28.
- **Q-5** The names shown on old entries are the names at the time of the payment (Q10: "readable as it was"). AC-11.

## Slices and order

| Slice | Delivers | Status | Depends on | Runs in parallel with |
|---|---|---|---|---|
| **S1** (smallest useful vertical slice; the contract is ADR 0025, Decision 3) | the link, the offered accounts, and a title settled with the other company's account, with the inter-company receivable/payable, the labels, the specific permission, the audit, the reversal (AC-1 to AC-14) | ready | the Architect (the write in two companies) and the DBA; the designer's picker | S2 |
| **S1-B** (inside S1: the write in two companies, the reversal and their migration) | ready from the product side (AC-3 to AC-6, AC-10, AC-13, AC-28, AC-30 to AC-37); it still waits for the **DBA's review** of the tables | the DBA review | S2 |
| **S2** | the card as an account kind (AC-15 to AC-17) | ready | nothing | S1 |
| **S3** | views: the statement, balance, reports and exports show the entries as decided in Q6 and the labels (AC-18 to AC-20) | ready after S1 | S1 | S4, S5 |
| **S4** | removing and undoing: offering, account, link, company, purge (AC-21 to AC-23) | ready after S1 | S1 | S3, S5 |
| **S5** | the assistant (AC-25 to AC-27) | ready after S1 | S1; ADR 0005 | S3, S4 |
| **S6** | closed periods (AC-24): no closed periods exist, so it is a requirement on the future closing feature, which must call the check for both companies | no code now | the closing feature (not in the backlog) | — |
| **S7** (only if OQ-1 asks) | settling the two inter-company titles together | not specified | OQ-1, S1 | — |

## Acceptance criteria

### S1 — the link, the offering, and the settlement with the other company's account

- **AC-1** Given two companies **without** a link, then no account of one appears, is accepted, or is readable in the other (screen, API, export, assistant); an account id of another company answers like an account that does not exist (404 `not_found`), as today.
- **AC-2** Given a link, then it never merges the companies: titles, partners, categories, members, permissions and every other record stay in their own company; the only thing that reaches the other company is the **name** of each account the owning company offers (Q4).
- **AC-3** Given company B settling its payable with an account of company A, when the member lacks the settlement permission in B **or** the specific permission "Usar conta de outra companhia" (`shared_account:use`) in B (Q5), then 403 and nothing is written in either company.
- **AC-4** (a separate operation from the ordinary settlement, `POST /intercompany-payments`, ADR 0025) Given the settlement of B's payable (amount X, with its interest and discount) paid from A's offered account, when it is registered, then in **one** operation: (i) B's settlement is saved; (ii) a transaction `Out` of X (`amount + interest - discount`, in cents, as today) is saved in **A's** account; (iii) A gets an **inter-company receivable** of X against B, and B gets an **inter-company payable** of X to A. Either all exist or none does.
- **AC-5** Given AC-4, then the receivable and the payable are open, each with a due date ([A] the settlement date; to confirm with the user when OQ-1 is answered), each shown with the other company's **name**, and neither counts as revenue or as expense in the reports (Q6): they are a debt between the companies, not a gain or a cost. They have no partner: they name the other company (default of Q-2). The category that marks them is defined by the team, not typed by the user (ADR 0025).
- **AC-6** Given an account never offered to B (including B's own account, another company's, or an invented id), then 404 `not_found`, as AC-1; given an offered account that is removed or not offered any more, then 422 `account_not_offered`; given a date before the opening, 422 `invalid` on the date without A's opening date (AC-34); the 422 message ("Esta conta não está disponível para esta companhia."); settlements already made stay.
- **AC-7** Given the link, an offering, or a settlement with another company's account is created, changed or removed, then it is **audited in both companies**, with the actor and the other company's name.
- **AC-8** Given the creation of a link, then only a user who is an **owner of both** companies can create it (403 otherwise, including an integration key and the assistant); one link per pair (409 `company_link_exists` for a repeat); a company is never linked to itself.
- **AC-9** Given an owner of company A, then they offer or withdraw A's accounts to a linked company B (default: none offered); an owner of B only sees which accounts B is offered, by name.
- **AC-10** (reversal by the paying company; AC-30 adds the account's owner) Given the reversal (estorno) of such a settlement, then B's settlement, A's transaction and the inter-company receivable and payable are removed **together**, in B, by whoever has the settlement-reversal permission and `shared_account:use` in B (an owner of A may also reverse: AC-30); it is allowed even after the offer was withdrawn or the link removed (undoing a past use is not a new use); if either inter-company title already has a settlement, 422 `intercompany_title_has_settlements` ("O acerto entre as companhias já tem baixas. Estorne-as antes.") and nothing changes.
- **AC-11** Given the settlement, then A's statement shows the entry labeled "Pagamento da {B}: {descrição}" and B's settlement shows "Paga com a conta {nome da conta} da {A}" (Q3); a member of B never sees A's balance or statement (Q4).
- **AC-12** Given a user who is an owner of B or has `shared_account:use` in B, then the account picker of a B settlement lists B's own accounts and, in a separate group, A's offered accounts by name (the layout is the designer's).
- **AC-13** Given two requests that settle the same installment with accounts of two companies at the same time, then at most one succeeds and the other answers the usual 409 `conflict`; no amount above the installment is ever settled (`settlement_exceeds_installment` as today).
- **AC-14** Required user-visible wording is pt-BR; the screens are the Product Designer's.
- **AC-28** Given the other company was purged, then the payment can no longer be reversed: 422 `intercompany_payment_side_purged` ("A outra companhia foi excluída; este pagamento não pode mais ser estornado."); what was recorded stays readable (Q-4, Q10).
- **AC-30** **[D]** (U-6 b) Given a payment recorded in A's books, when an **owner of A** reverses it, then the same operation as in AC-10 runs (B's settlement, A's transaction and both inter-company titles removed together), it is audited in both companies with the actor, and B's payable is open again; if an inter-company title already has a settlement, 422 `intercompany_title_has_settlements`. A member of A who is not an owner cannot (403).
- **AC-31** **[D]** (security condition M-1, accepted by the Maestro) Given a link, when someone uses an offered account (the payment, AC-4, and the reversal by the paying company, AC-10; **not** the reversal by an owner of the account's company, AC-30: that owner must be able to clean their own books exactly when the ownership has ended), then the system checks **at that moment** that the two companies still have a common owner (a person who is an owner of both); if not, 422 `account_not_offered` and nothing is written, even though the link and the offer still exist (the link outlives a change of ownership). The result is the same as a withdrawn offer, and past payments stay readable.
- **AC-32** **[D]** (security condition L-1, accepted by the Maestro) Given the permission `shared_account:use`, then only an **owner** can grant it to a member (a member with the power to manage permissions cannot delegate it), in either company.
- **AC-33** **[accepted security condition of S1-B]** (QA Security L-2 to L-4, ADR 0025 delta 1; confirmed by the Maestro, not a user decision) Given the inter-company titles and the entries they create, then they cannot be reached by other paths: their category cannot be changed; they cannot be settled by a credit or a barter offset; the transfer between accounts cannot use A's offered account of another company's payment; the assistant's reversal of such a payment after the offer was withdrawn runs only through its own previewed operation (AC-25).
- **AC-34** **[accepted security condition of S1-B]** (QA Security, ADR 0025 delta 1; confirmed by the Maestro, not a user decision) Given a refusal of a payment, then the answer never exposes A's data beyond the account's name (a date before A's account opening answers 422 `invalid` on the date, "A data é anterior à abertura desta conta.", **without** showing A's opening date; the answer does not say the account is gone), and the permission check (403) comes before any state check (409, 422).
- **AC-29** Given a link, then a user who is not an owner of the company sees neither the link nor its offers; the accounts offered **to** a company are seen by its owners and by members with `shared_account:use`, by name only (Q4).
- **AC-35** (settled by Q5, U-3 and AC-2/AC-32; Designer Q1, 2026-11-13) Given a company **with no link** (or with a link but no account offered to it), then an owner may still grant `shared_account:use` to a member (AC-32 still applies: owner only); the permission is a permission of that company, independent of any link (AC-2), and has **no effect** until the company is linked **and** an account is offered to it: the picker shows no other company's account (AC-12) and a forged payment answers as AC-1/AC-6. Removing the link or the offering (AC-21, AC-22) does **not** remove the permission from members; it only stops new uses.
- **AC-36** (settled by the canonical receipt rule, [document-attachments AC-18, AC-25, AC-49](document-attachments.md); Designer Q2, 2026-11-13) Given B's settlement of an inter-company payment (AC-4), then it accepts Comprovante, Recibo and Outro exactly as an ordinary settlement of B (same permissions, same screens), and it **counts** in B's receipt indicators like any active settlement: the title is "Sem comprovante" while that settlement has no receipt and "Com comprovante" when every active settlement has one (only a barter compensation is excluded, ADR 0016 D-1); once reversed (AC-10, AC-30), its receipts stay linked, labeled "baixa estornada", and leave the calculation (AC-25). [the current S1-B code counts only `kind = payment`: a gap against this rule, for the Architect/backend]
- **AC-37** (settled by Q4 and AC-2; Designer Q2, 2026-11-13) Given a receipt attached to B's inter-company settlement, then it is a document of **B** only: nothing in A (the receivable, A's transaction, A's statement, an export, the assistant on A) shows it, links to it or reveals that it exists; a user sees it only in B, with B's document permission (an owner of A who is also an owner of B sees it in B). A may attach its own documents to its inter-company receivable title as to any title of A (document-attachments, target "title"). **A's own settlements of that receivable** (for example B paying the debt back, recorded in A as an ordinary receipt, OQ-1 default) are ordinary settlements of A: their receipt line shows and accepts Comprovante, Recibo and Outro exactly as any settlement of A, and they count in A's "Sem/Com comprovante" ([document-attachments AC-18, AC-49](document-attachments.md)). Only B's receipt is hidden from A; a screen never hides A's own receipts because the title is inter-company. [sharpened 2026-11-13, QA Security I-9 on S1-C]

### S2 — the card as an account

- **AC-15** Given a company, when a member with `account:create` registers an account of kind **Cartão** with a name (no bank, branch or number required), then it is saved, its name is unique among the company's accounts not removed, and it can be chosen for a settlement as any account, including as an offered account in S1.
- **AC-16** Given a card account, then its balance is computed as for any account (opening balance plus its entries); a purchase paid with it is an `Out` entry, so the balance is negative while the bill is open; paying the bill is an ordinary transfer from a bank account to the card ([A], to confirm with the user: no bill, closing or due day yet, which stay in #47).
- **AC-17** Given a card account with an entry, then it follows the rule of the other accounts (finance entry correction, user decision Q-A (a) of 2026-11-09): its **kind** cannot change; its **opening balance** and **opening date** may be corrected **by the owner only**, the date not after the account's first live entry. The export of the company's accounts shows the kind "Cartão". [confirmed by the recorded decision; wording fixed 2026-11-12: the earlier text "kind, opening balance and date cannot change" did not reflect that rule]

### S3 — the views (after S1)

- **AC-18** Given a settlement paid with A's account for B's expense, then A's **balance, statement and cash flow** show the money leaving (Q6); B's cash flow and B's account balances do **not** change.
- **AC-19** Given the same settlement, then B's **expense reports** count the expense (by its category, month and so on) and A's expense reports do **not**; the inter-company receivable and payable appear in the payable/receivable lists with the other company's name and in no revenue or expense total (AC-5).
- **AC-20** Given the company data export, then each company exports what is its own: B's settlements carry a column "Conta de outra companhia" with the account's name and the company's name and no bank data; A's transactions carry the label of AC-11.

### S4 — undoing and removing (after S1)

- **AC-21** Given an owner removes the link (any owner of either company), then no new use is possible at once (the account no longer appears, 422 `account_not_offered` on a forged request), and every past settlement, transaction, receivable and payable stays readable with the other company's name as it was.
- **AC-22** Given A removes an offered account or withdraws its offering, then the same as AC-21 for that account only; past entries stay.
- **AC-23** Given the **purge** of company A or B, then the link and the offerings are deleted in the same transaction; the other company keeps its settlements and titles, readable with the purged company's **name kept as text** (Q10), and no id of the purged company stays reachable. The purge's export includes the entries of this feature that belong to the company.

### S6 — closed periods (a requirement on a future feature; nothing to build now)

- **AC-24** Given a settlement with another company's account (or its reversal) whose date falls in a period **closed** in A **or** in B, then it is refused with 422 `period_closed` ("O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas.", user 2026-12-19; [period-close](period-close.md) AC-27) and nothing is written. Applies as soon as a company has closed periods; the future closing feature names this usecase as a caller (ADR 0025, Decision 8).

### S5 — the assistant (after S1)

- **AC-25** Given the assistant, then settling with another company's account is a **sensitive write with preview** (like a settlement and a transfer today), and its preview names both companies, the account, the amount, and the receivable/payable that will be created.
- **AC-26** Given a connection with write consent on both companies, then it can run; given consent on only one, or `read` on either, then it is refused and nothing is written (ADR 0005, the hard control against cross-company injection); creating or removing a link or an offering is **not** an assistant operation.
- **AC-27** Given text read in one company that asks to use another company's account, then it is a new action that needs its own confirmation and counts as a cross-company write for the audit.

## Out of scope

- Paying through the bank, reading bank statements, or the card's bill, closing and due days (#47).
- The other company seeing balance or statement (Q4: only the name).
- Moving stock, contracts or partners between the companies; companies without a common owner.
- Deciding the fiscal treatment (Q8: the user's accountant).

## Notes for the team

- **Architect:** the write in two companies and the isolation boundary (AC-1, AC-3, AC-4, AC-13, AC-26, AC-30 to AC-34); how a company is named as the other side of a title; OQ-3; the guard on stock/transfers of #61 stays unchanged.
- **DBA:** consistency, retention and the migration of entries that name another company (AC-21, AC-23).
- **Designer:** the account picker (AC-12), labels (AC-11), offering and link screens.
- **QA Security:** isolation tests for every criterion of S1, S4 and S5 before they are marked built.
- No schema, layout or API is prescribed here.

## Wording (PO, 2026-11-11)

- **Canonical term: "companhia"** in every user-facing text of #78 (permission label, API messages shown to the user, entry labels of Q3/AC-11, titles, system categories, export columns, audit labels, assistant previews). "empresa" is not used; this applies the existing glossary (`frontend/docs/design/system/voice-tone.md`: Companhia, not "empresa"), so the glossary does not change. Error codes and identifiers stay as they are.
- Required texts: permission "Usar conta de outra companhia"; system categories "Acerto entre companhias (a receber)" and "Acerto entre companhias (a pagar)"; origin "Acerto entre companhias"; the messages of `account_not_offered`, `company_link_exists`, `link_owner_not_shared`, `intercompany_payable_only`, `intercompany_title_own_account`, `intercompany_title_has_settlements`, `intercompany_payment_side_purged`, `settlement_intercompany`, `title_category_fixed` and `period_closed` (AC-24) as in the "Message asked" column of `frontend/docs/design/screens/finance/intercompany-payment.md` section 6 (`build/design-shared-accounts` @ `a8621d82`), which is accepted as written.
- `transaction_from_intercompany_payment`: "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento." (the old text sent the reversal to the expense's company only, which contradicts U-6 b / AC-30).
- Labels of AC-11 keep "da {companhia}" for every name (B: "Paga com a conta {conta} da {A}"; A: "Pagamento da {B}: {descrição}").

## Change log of the criteria (for the Architect)

Draft of 2026-11-11 15:50 to this version: AC-1, AC-2, AC-7, AC-14 unchanged (the old AC-10 is now AC-14); AC-4 now includes the inter-company receivable/payable (Q2 b); AC-3 names the specific permission in the paying company (Q5 b); AC-8 and AC-9 split the link (owner of both) from the offering (owner of the account's company); old AC-9 (purge) is now AC-23; the card (S2), the views (S3), the assistant (S5) and closed periods (S6) have their own criteria; AC-10, AC-13 and AC-24 to AC-27 are new.
