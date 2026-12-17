# "Não cobrar": waive any charge or debt (Cerealista ↔ Fazenda first)

**Status:** specified, revision 7 (2026-12-15: the user's answers W-4, W-10, W-12, D-1, D-2 and the production check folded; revision 6, the same night: Q-4 (não cobrar) of ADR 0048 as D-32 and AC-34a, K-14 as D-33 for #127; revision 7, 2026-12-16: D-34, a forgiven payable moved into the withheld-taxes category, AC-38 to AC-44; the same day, M-1 to M-3 (imposto retido) answered (a) as D-35 to D-37, payroll AC-45 to AC-47); revision 8 (2026-12-17: D-38, the commission refusal text (A) as AC-8c, the inter-company and dialog texts approved, "Estorno" provisional until R2, the accountant items out of the open list); revision 9 (2026-12-17, second round: D-39, the payable's menu item "Registrar dívida perdoada pelo credor" and the screen, toast, status, 403, 422 and estorno texts approved); no open question for the user; texts approved 2026-12-15 (night), AC-40's warning 2026-12-16, and D-38's and D-39's 2026-12-17; the texts of AC-17's reversal reason, AC-41, AC-43, AC-45, AC-46 and AC-47 are proposed · **Backlog:** #140 (number after #139 proposed by `agent/po-alloc`; the Maestro confirms) · **Track:** Full (money, two companies at once, permissions, a migration) · **Modules:** `finance` (titles, settlements, the no-bank settlement, inter-company payments and titles, reports, export, audit), `inventory` (grain debts and quirera balances, through #127), `party`/`auth` (owners), `mcp`, frontend · **Company kinds:** both (`GrainMerchant` and `Farm`); the two-company case needs a common owner · **Design:** [ADR 0042](../../adr/0042-shared-no-bank-settlement-and-waiver.md) D1–D5 and its **amendment #140** (`agent/arch-alloc` a022c633; approved by the Database Architect, the Code Reviewer and QA [Security]) design "Não cobrar"; this spec is the product view of every entry point and of the order the user chose. **Names (amendment #140; they replace "waiver" everywhere):** the offset purposes are `not_charged` (a receivable not charged), `creditor_forgave` (a payable the creditor forgave) and `intercompany_not_charged` (between the companies); the route is `POST /titles/{id}/not-charged`, with the reversal `POST /offsets/{id}/reverse`. In this spec "waiver" is only the English word for the act; #84's "isenção" of the withdrawal fee keeps its own names.

**Rules linked, not copied:** [finance, Waiving a charge or debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140) (the user's decisions, written in this change), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), [sharing links](../../../backend/crates/finance/docs/sharing-links.md), [input purchases](../../../backend/crates/finance/docs/input-purchases.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [sócio's position](../../../backend/crates/finance/docs/shareholder-position.md), [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md). **Related specs (other branches):** [inventory-reality](inventory-reality.md) #127 (`agent/po-inventory`: AC-6, AC-10, AC-12, AC-13, residue S5, Q-4 to Q-6), [partner-current-account](partner-current-account.md) #128 (`agent/po-socio`: E-12, C-11, AC-30, P-2), [intercompany-balances](intercompany-balances.md) #131 (`agent/po-socio`: AC-7 to AC-11, Q-1, Q-6, Q-7), [offset-settlement](offset-settlement.md) #126 (`agent/po-offset`: Q-17), [shared-company-accounts](shared-company-accounts.md) #78.

Labels: **[decided]** the user said it · **[ADR]** ADR 0042's design, not a user decision · **[pending W-n]** recommended, waits for the user · **[proposal]** the PO's.

Privacy: people are written here only as labels: **S1** is the sócio who owns the Fazenda (in his CPF), **P1, P2** are producers. Names, balances and the S0 output stay in the conversation, never in the repository. Slices are named **N0 to N7** so they never mix with the sócio's label.

## Problem

The user (2026-12-14): "toda cobrança ou dívida lançada (quirera, dívida de grão de produtor, conta que uma empresa paga pela outra) precisa ter a opção 'não cobrar'. A da Cerealista com a Fazenda é urgente."

Today nothing can be closed without money:
- a receivable closes only with a settlement that moves an account, or with a barter offset;
- a grain debt (a negative balance) closes only with a sale or a correction transfer;
- an inter-company balance (#78) closes only with an ordinary settlement in each company.

So a debt the owner decided not to charge stays open forever. It inflates "A receber", the receiving capacity and the positions. Or someone records a fake bank payment, which falsifies "Caixa" and the bank reconciliation.

Who has it: the owner (decides what to forgive), the office and finance (they see debts that will never be paid), the accountant (Lucro Real at the Cerealista: how a forgiven debt is booked).

## What the S0 report found (2026-12-14)

The read-only report (`docs/ops/checks/waive-s0-intercompany.sql`, `agent/waive-s0` 8ad81e2b) found every shape, mixed, which answers W-1. Its output stays out of the repository; the figures below are only the user's own examples.

| Shape | What it is | The user's examples | Here |
|---|---|---|---|
| (a) #78 inter-company titles | "Acerto entre companhias": a receivable in the paying company, a payable in the other | — | waived in both companies at once (N2) |
| (b) manual titles between the companies | a receivable or payable naming the other side's partner record. The Cerealista's record of S1 is linked to the Fazenda; the user confirmed the link stays (D-15) | the L200 maintenance (R$ 1.405,00) and the São Luiz item (R$ 133,00): may be waived | waived per item where recorded (N1) |
| (c) expenses one company paid for the other | four Fazenda payables described "pago pela Cerealista" (R$ 533,50 in total), open in the Fazenda: the Fazenda's debts to the Cerealista, not the other way round (D-16) | — | converted into #78 inter-company payments after a preview, then waived or charged per item (N3) |
| — | the loan (R$ 170.570,45) and the corn purchase of 2026-09-23 (R$ 120.011,40) | stay **charged**; both become entries in S1's sócio current account, which holds the R$ 50.559,05 balance (D-18) | not a waiver and not an encontro; outside #140 (see "The loan and the corn purchase") |
| — | input-purchase title `01a26515-…` (R$ 2.212,20, "NF … Ticket 1096"), apparently on the wrong partner | check it and preview a correction; apply nothing | see "The input purchase on the wrong partner" |
| quirera | charged **in grain only**, never in money: 299 sc in 7 negative balances of the corn residue product, 192 sc of them S1's (D-17) | — | the other partners' balances (about 107 sc) may be waived per balance with a reason (N5), after the items between the companies; S1's 192 sc go to his sócio account (D-21), outside #140 |

The search term "Bandeirantes" leaves S0: it is the city in the bank statements, not the Fazenda.

**Production check (2026-12-15):** the inter-company records in production are only three:
- São Luiz, R$ 133,00;
- L200, R$ 1.405,00;
- an NFS-e of R$ 2.000,00, already reversed, so there is nothing to waive.

The four "pago pela Cerealista" bills of W-10 are **not** among them: they exist only as manual Fazenda payables, so their conversion (N3) creates their inter-company records. Whether São Luiz and L200 are #78 titles (AC-11) or manual titles (AC-9, AC-10) is in the check's shape column; the screens follow that, and the owner waives each one on screen.

## Decisions that apply (user)

| # | Decision | Source |
|---|---|---|
| D-1 | Every charge or debt recorded may be waived ("não cobrar"): quirera, producers' grain debts, a bill one company pays for another. | 2026-12-14 evening |
| D-2 | Only the owner forgives, with a reason. | #127 Q-4 (a), accepted 2026-12-14 |
| D-3 | A waived grain debt is recorded as a quantity, with the day's lousa as its reference value, in a report; no money title. | #127 Q-5 (a), accepted 2026-12-14 |
| D-4 | A grain-debt charge or waiver is refused when the company's own stock lacks the grain. | #127 Q-6 (a), accepted 2026-12-14 |
| D-5 | Money rows are append-only: a correction is a reversal plus new entries; reversals are shown, never deleted. | 2026-12-12 |
| D-6 | Sócios pay no storage, cleaning or drying fees; quirera may be charged to them. | 2026-12-14 evening |
| D-7 | Partial: settle part, waive part, leave the rest open (between companies). | #131 I-4, 2026-12-11 |
| D-8 | The expense stays in the company that used it. | #131 I-1, I-3 (c), 2026-12-11 |
| D-9 | Existing data: nothing changes at release; every data change waits for the user's "pode aplicar" on a read-only preview. | 2026-12-14 |
| D-10 | "Não cobrar" is the **owner's choice, item by item**: nothing is waived automatically or by kind of item. | 2026-12-14 night |
| D-11 | The reason is **mandatory, written by the user, at least 10 characters**, shown on the title, on the statement and in the audit. | 2026-12-14 night |
| D-12 | A waiver is undone by a reversal with a reason; nothing is deleted. | 2026-12-14 night |
| D-13 | No limit by amount: the system never blocks a large waiver and never decides for the user; it shows a **preview with the amount** before the confirmation. | 2026-12-14 night |
| D-14 | Priority: first "Não cobrar" per item for the items between the companies (#78 inter-company titles, manual titles, expenses one company paid for the other); then quirera in grain. | 2026-12-14 night |
| D-15 | The Fazenda belongs to S1 (his CPF); the link between S1's partner record and the Fazenda is correct and stays. | 2026-12-14 night |
| D-16 | The direction of an item between the companies is never inferred only from the company where it is recorded. | 2026-12-14 night |
| D-17 | Quirera is charged in grain, never in money; "Não cobrar" applies per balance, with a reason. | 2026-12-14 night (W-6 answered) |
| D-18 | The corn purchase of 2026-09-23 (R$ 120.011,40) and the loan (R$ 170.570,45) are entries in S1's sócio current account (#128); the balance of R$ 50.559,05 stays in his account. There is **no** encontro de contas between the Cerealista and the Fazenda for this. (Replaces the first night's wording "offset in an encontro de contas".) | 2026-12-14 night, 2 |
| D-19 | "Não cobrar" between the companies is only for the Fazenda ↔ Cerealista items (L200, São Luiz and others), chosen item by item with a reason. | 2026-12-14 night, 2 |
| D-20 | Sócios never pay storage, cleaning or drying, whatever the #123 switch says; quirera may be charged to them. | 2026-12-14 night, 2 |
| D-22 | Z-1: the Fazenda closes its mirror payable as "Perdoado pelo credor" (W-2 (a)). Z-2: only someone who owns both companies waives and reverses between them (W-3 (a)). Z-3: a fully waived title has its own status "Não cobrado" (W-8 (a)); the reason is 10 to 200 characters (W-9). | 2026-12-14 night, 4 |
| D-23 | Z-4: the reason is visible to whoever can see the title, on screens and in the audit. Aligned 2026-12-15 (night) with the #140 amendment A12.3 and [gateways and audit](../../../backend/docs/gateways-and-audit.md) (every free text a user types is personal data): the reason and the reversal reason **are** personal fields of the audit, readable by whoever has `title:read` (their `read_permission`), with the partner as subject, so they are anonymized on his purge (D-32). The user's intent, no extra permission beyond seeing the title, is kept. | 2026-12-14 night, 4; aligned 2026-12-15 night |
| D-24 | Z-4: the assistant reads the waivers (reason included) and may build the "Não cobrar" preview; it never applies or reverses one. Only the owner applies, on screen, item by item (W-5, W-7 (a)). | 2026-12-14 night, 4 |
| D-25 | Item 6: the amount comes prefilled with what is open, with a "Tudo" button; the date starts empty, with a "Hoje" button. | 2026-12-14 night, 4 |
| D-26 | Z-5: when the title has a commission, the dialog asks "Estornar a comissão também?" each time, with "Não" preselected; with "Sim" and the commission already paid, the system proposes the broker debit, with a preview. | 2026-12-14 night, 4 |
| D-27 | W-4 (a): quirera first enters the company's own stock (#127 S5), and only then can a partner's quirera be waived. Option (c), "zerar como perda", is used only on the user's explicit request (**confirmed** by the user, 2026-12-15). | 2026-12-15 (questions-2026-12-15 §3; reading confirmed the same day) |
| D-28 | W-10: the four "pago pela Cerealista" bills are converted with the existing tools, item by item, guided by the Maestro; no new action is built. | 2026-12-15 |
| D-29 | W-12: reversing a "Não cobrado" never restores a commission reversed with it. | 2026-12-15 |
| D-30 | D-1: a preview the assistant prepared is redone when the owner opens the screen; only that fresh preview can be confirmed. D-2: the broker debit appears in the waiver's own preview, with no box to uncheck; confirming the "Não cobrar" preview is the user's confirmation of the debit (**confirmed** by the user, 2026-12-15). | 2026-12-15 |
| D-31 | Residues (quirera) may or may not be charged, case by case: nothing charges them automatically. | 2026-12-15 |
| D-32 | Q-4 (não cobrar), [ADR 0048](../../adr/0048-encontro-de-contas.md): on a partner's data-deletion request (LGPD), the reasons of his "Não cobrado" (and "Perdoado pelo credor") and their reversal reasons become "Removido a pedido do titular", as decided for the encontro de contas (#126 Q-3 (encontro)); amounts, dates and who did it are kept (legal retention). Rejected: keep the reasons as the titles' descriptions are kept. | 2026-12-15 night |
| D-33 | K-14 (não cobrar): on a partner's purge, the reason of a grain or quirera "Deixar de cobrar" (AC-24 to AC-26) also becomes "Removido a pedido do titular"; built in `inventory` by #127 ([inventory-reality](inventory-reality.md), ADR 0046), never through `finance`'s bypass. | 2026-12-15 night |
| D-34 | A payable in the withheld-taxes category ("Impostos retidos", system key `withheld_tax`) never gets a "Não cobrar" (`not_charged_origin_excluded`). Moving into that category a payable that already has a live "Perdoado pelo credor" (whether its status reads "Não cobrado"/"Perdoado pelo credor" or it carries the seal) is **not blocked**: the move shows a warning, and in the expense report the row "Impostos retidos repassados" of the "Perdoado pelo credor" block's "Fora do total" (drawn only when not zero) is marked. | 2026-12-16 |
| D-35 | M-1 (imposto retido) (a): the move needs no extra confirmation; the warning shows before saving and "Salvar" confirms. The warning's wording is the user's: "Esta conta tem R$ X perdoados pelo credor, e impostos retidos não podem ser perdoados. A mudança é permitida, mas o valor perdoado vai aparecer marcado no relatório de gastos." | 2026-12-16 |
| D-36 | M-2 (imposto retido) (a): for now the assistant warns only after the change, repeating the warning of the update's answer. | 2026-12-16 |
| D-37 | M-3 (imposto retido) (a): payroll categories follow D-34's rule. A forgiven payable moved into a payroll category, or a category holding forgiven payables turned into payroll by the owner, is allowed, warned and marked; the "Pessoal" row of the "Perdoado pelo credor" block carries the mark. | 2026-12-16 |
| D-38 | Texts (user, 2026-12-17): a conta with a live broker's commission is refused until the commission reversal exists, with version (A) "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada." Approved as shown by the designer: the "Perdoado pelo credor" filter texts, the empty-list texts, the commission reversal's system reason "Não cobrado na conta {número}", the dialog texts (the closed-at-this-value notice, "R$ 0,00 (a conta fica fechada)", the commission choice, the paid-commission debit proposal, "A comissão não muda."), and the inter-company texts with "Nenhum saldo bancário muda." in place of "Nenhuma conta do banco é mexida.". The export label "Estorno" in `baixas.csv`/`compensacoes.csv` stays provisional until R2. The accountant items leave the open list. | 2026-12-17 |
| D-39 | Texts (user, 2026-12-17, second round): the payable's menu item is "Registrar dívida perdoada pelo credor" on the conta's page and "Registrar dívida perdoada pelo credor na conta {descrição}" on a list row (rejected: the item named "Perdoado pelo credor"); the receivable's "Não cobrar" items approved. Approved as shown by the designer: the step titles "Não cobrar esta conta" / "Confira antes de confirmar", the toasts "Não cobrado registrado." / "Dívida perdoada pelo credor registrada.", the per-parcela status "Não cobrado" / "Perdoado pelo credor", "(não é mais membro)", the inter-company 422 "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.", the payable 403 "Só o dono da companhia pode registrar dívida perdoada pelo credor.", the whole estorno text table (receivable and payable), and "Estornar a comissão também?". | 2026-12-17 |
| D-21 | S1's current account also receives his grain debt (about 3.006 sc of corn at R$ 60,00/saca, less the opening quantity the user will give, #127 Q-23) and his 192 sc of corn residue (quirera). | 2026-12-14 night, 2 |

## User stories

- **US-1** As the owner, I want to choose, item by item and with a preview of the amount, what one of my companies paid for the other that I won't charge, so that the balance between them shows what we agreed and no fake payment is needed.
- **US-2** As the owner, I want the Fazenda's bills that the Cerealista paid to become an inter-company balance after I see a preview, so that each company's books show who paid and who owes.
- **US-3** As the owner, I want "Não cobrar" on any open receivable, so that a charge I gave up on stops counting as money to receive.
- **US-4** As the owner, I want to stop charging a quirera or grain balance with a reason, so that the stock adds up and the loss is traceable.
- **US-5** As the owner or the accountant, I want every waiver shown apart in the titles, the statements, the reports and the audit, with who, when and why, and undone only by a visible reversal, so that nothing is hidden or lost.

## Acceptance criteria

Texts users read are pt-BR; texts marked (proposed) wait for the user's or the designer's wording. Money in cents in the API, quantities in grams.

### 1. The contract, the same for every kind

- **AC-1** [decided D-1, D-11; ADR D4] Given any waiver, then the charge or debt shows "Não cobrado: {valor ou sc} · {motivo} · {quem}, {data}". It appears:
  - in the title's detail and history;
  - on the statement where the item appears (the position between the companies, the sócio's position, "Dívidas de grão");
  - in the audit.

  When `{quem}` (who recorded or reversed it) is no longer a member, the name is followed by "(não é mais membro)" (approved 2026-12-17, D-39). Nothing of the original charge is edited or deleted ([finance, Waiving a charge or debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140)).
- **AC-2** [decided D-2] Given a member who is not an owner of the company, then the "Não cobrar" action and its reversal are hidden. Through the API they answer 403 `forbidden` and write nothing; an integration key gets 403 too. No permission grants them ([ADR D4.4](../../adr/0042-shared-no-bank-settlement-and-waiver.md)). On a payable the 403 reads "Só o dono da companhia pode registrar dívida perdoada pelo credor." (approved 2026-12-17, D-39).
- **AC-3** [decided D-10] Given any list of charges or debts, then "Não cobrar" acts on **one** item at a time. There is no batch, no "select all", no rule by kind, origin or amount, and no job or event that waives anything.
- **AC-4** [decided D-11, D-22, D-25] Given the dialog, then:
  - the reason is required, written by the user, 10 to 200 characters, with no control character: "Escreva o motivo para Não cobrar (pelo menos 10 caracteres)." (approved 2026-12-15);
  - the amount (or quantity) comes **prefilled with what is open** in that item, with a "Tudo" button that puts it back; it may be lowered; it must be above 0 and at most what is open ("O valor passa do que está em aberto.");
  - the date starts **empty**, with a "Hoje" button; it is typed or set by the button, today or earlier ("A data não pode ser depois de hoje."), never prefilled from a due date.

  Each failure writes nothing.
- **AC-5** [decided D-13] Given the dialog filled in, then before anything is written a preview shows:
  - the item (description, partner or company, date), its amount and what is open now;
  - the amount not charged and what stays open;
  - between companies, both companies' sides;
  - the reason.

  Only "Confirmar" writes. No amount, however large, is refused or needs anything beyond this preview. On a receivable the dialog's two steps are titled "Não cobrar esta conta" (the form) and "Confira antes de confirmar" (the preview) (approved 2026-12-17, D-39; the payable's step titles are the designer's, in the same approval).
- **AC-6** [decided D-5, D-12; ADR D2.5, D2.6] Given a waiver, then:
  - it is never edited: `PATCH /settlements/{id}` answers 422 "Este Não cobrado não pode ser editado. Estorne-o e registre de novo." (approved 2026-12-15, NC-20);
  - "Estornar" asks a reason under AC-4's rule ("Escreva o motivo do estorno (pelo menos 10 caracteres)."), reverses the whole waiver in one operation, and opens the amount again; the estorno's texts, for a receivable and for a payable, are the designer's estorno table, approved whole (2026-12-17, D-39), which is canonical where it differs from this line;
  - both the waiver and its reversal stay in the history, the reversal as a **second line** under the first (never joined with "—"): "Não cobrado: R$ {valor} · {motivo} · {quem}, {data}", then "Estornado por {quem} em {data}: {motivo do estorno}" (approved 2026-12-15, NC-16).
- **AC-7** [ADR 0042 D2.7, amendment A2.5 and A11.2] Given a receivable or payable with a live waiver, when someone cancels, reverts or removes its origin, or changes its amount, carrier or partner, then it is refused with "Estorne o Não cobrado antes." (approved 2026-12-15, NC-19) and nothing is written. The paths covered:
  - its origin cancelled or reverted through `finance`;
  - a freight updated (amount, carrier or partner) or removed;
  - the brokerage paths that already refuse on settlements: a contract removed, a pending sale moved off a brokered contract, an allocation ended or changed, and the date of a Fixed commission changed.

  When the title has both a money settlement and a live Não cobrado, NC-19 is the message shown.
- **AC-8** [ADR D2.1] Given any waiver, then no account moves: there is no transaction, and the accounts' balances and statements and the receiving capacity's "Caixa" are unchanged. No receipt (comprovante) is asked for. The preview says so in a fixed line: "Nenhum saldo bancário muda. Só um dono pode estornar, com um motivo." (approved 2026-12-17, D-38; "Nenhum saldo bancário muda." replaces "Nenhuma conta do banco é mexida.").
- **AC-8a** [decided D-23] Given a member who may see the title, then they see the reason and the reversal reason on every screen where the waiver appears (AC-1). No extra permission is needed beyond seeing the title (D-23).
- **AC-8b** [decided D-26 (Z-5)] Given a receivable whose operation carries a broker's commission (a sale, a fixation, or a sale allocation of #121), then the dialog also asks "Estornar a comissão também?", with "Não" preselected. The choice is made each time, and the preview (AC-5) shows it.
  - **"Não":** the commission and the broker's payable are unchanged.
  - **"Sim", commission not yet paid:** the commission is reversed in the same operation, following the commission reversal rules (ADR 0037 R2 §13.1: the broker's payable shrinks in place, audited, never below its settled amount).
  - **"Sim", commission already paid (in whole or in part):** the waiver's preview also shows the broker debit for the paid part (broker, amount, the payment it offsets), with no box to uncheck (D-30). "Confirmar" records the waiver, the commission's reversal and the debit together; "Cancelar" writes nothing. Nothing is applied without that confirmation (user, 2026-12-12).
  - **The waiver's reversal** (AC-6) reopens only the receivable. It never restores the commission or cancels the broker debit (D-29); the owner records them again if wanted. The reversal dialog says so: "A comissão estornada junto com o Não cobrado continua estornada." (approved 2026-12-15, NC-24).
  - **The commission reversal's reason** is a system text, never the user's reason: "Não cobrado na conta {número}" (approved 2026-12-17, D-38; [ADR 0042 amendment #140](../../adr/0042-amendment-140-not-charged.md) A12.7). It is what the commission's own history and audit show as the reason of its reversal.
- **AC-8c** [decided D-38; ADR amendment #140 A12.2, A12.7] Given a title with a live broker's commission (a sale or sale-allocation receivable, a purchase payable whose purchase has a commission, a fixation receivable that feeds parts with commissions), when the owner tries "Não cobrar" or "Registrar dívida perdoada pelo credor" before AC-8b's commission choice is built (slice N1d), then it is refused, nothing is written, with exactly: "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada." (approved 2026-12-17, version (A)). After N1d, sale and sale-allocation receivables follow AC-8b; purchase payables and fixation receivables keep this refusal until a later design covers them.

### 2. Between the companies, one item at a time (N1, N2: first priority, D-14)

- **AC-9** [decided D-10, D-13] Given the Cerealista holding an open manual receivable "Manutenção L200" of R$ 1.405,00 on S1's partner record (the record linked to the Fazenda), when the owner chooses "Não cobrar", types R$ 1.405,00, the date and a reason, sees the preview and confirms, then:
  - nothing stays open on the receivable;
  - it shows its own status "Não cobrado" (D-22); a title paid in part and not charged for the rest shows "Quitado" with the seal "Não cobrado: R$ x";
  - "A receber" falls by R$ 1.405,00;
  - the toast reads "Não cobrado registrado." and each parcela it reached shows the status "Não cobrado" (approved 2026-12-17, D-39).

  The action is the receivable's "Não cobrar" menu item (on the conta's page and on a list row, approved 2026-12-17, D-39). The same applies to the São Luiz item (R$ 133,00). With a part only, the rest stays "Em aberto" and the title shows the waived part. If the production check shows these two as #78 titles, AC-11 applies to them instead.
- **AC-10** [decided D-22 (Z-1)] Given the Fazenda holding the mirror manual payable to the Cerealista's partner record, when the Fazenda's owner chooses "Registrar dívida perdoada pelo credor" on it (the menu item on the conta's page; on a list row "Registrar dívida perdoada pelo credor na conta {descrição}"; approved 2026-12-17, D-39) (purpose `creditor_forgave`), with amount, date and reason, then it is closed for that amount with no account moving, the toast reads "Dívida perdoada pelo credor registrada." and each parcela it reached shows the status "Perdoado pelo credor" (approved 2026-12-17, D-39). It shows "Perdoado pelo credor: R$ {valor} · {motivo} · {quem}, {data}" (approved 2026-12-15, W-13), and AC-1 to AC-8b apply. The Fazenda's expense, category and plantio don't change (D-8).
- **AC-11** [decided D-1, D-8; ADR D5] Given a #78 payment, for example the Cerealista paid R$ 8.000,00 of the Fazenda's diesel with its offered account, which created the Cerealista's receivable and the Fazenda's payable "Acerto entre companhias", linked [illustrative]. When an owner of both companies (D-22, Z-2) chooses "Não cobrar" on either title, types the amount, the date and the reason, sees the preview of both sides and confirms, then:
  - in **one** operation, with no account moving, both titles get a waiver of that amount (purpose `intercompany_not_charged`), linked;
  - both titles show the "Não cobrado" line;
  - the dialog said beforehand: "Vale para as duas companhias ao mesmo tempo. A conta aqui e a conta da {outra companhia} deixam de ser cobradas. Nenhum saldo bancário muda." (approved 2026-12-17, D-38);
  - the diesel stays the Fazenda's expense, in its reports and its plantio cost;
  - the Cerealista's reports and accounts don't change.
- **AC-12** [decided D-7] Given that balance, then waiving a part and leaving the rest open (or paying it later) is valid. An amount above what is open on **either** side is refused, saying which side and never the other company's figure: "O valor passa do que está em aberto nesta companhia." / "O valor passa do que está em aberto na outra companhia." (approved 2026-12-17, D-38).
- **AC-13** [decided D-22 (Z-2)] Given a person who owns only one of the two companies, then the AC-11 action is hidden, and the API answers 403 with the same answer as for a non-owner.
- **AC-14** [decided D-22 (Z-2); ADR D5.5] Given a waiver between the companies, when an owner of both reverses it with a reason, from either company, then both sides are reversed together and both titles open again. Once the two companies stop sharing an owner, nobody can reverse it (a consequence the user should know).
- **AC-15** [ADR D5.6] Given an inter-company title, then every single-company path refuses it and writes nothing: the AC-9 "Não cobrar", an encontro, a barter, a settlement correction. Text (422): "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas." (approved 2026-12-17, D-39). Only AC-11 waives them.

### 3. An expense one company paid for the other becomes an inter-company balance (N3)

For the four Fazenda payables described "pago pela Cerealista" (R$ 533,50, D-16) and any other item the user confirms of this kind, in either direction.

- **AC-16** [decided D-9, D-16] Given such an item, then a **read-only preview** shows, before any change:
  - the open payable (company, description, date, amount);
  - the direction, as the user confirms it ("A Fazenda deve à Cerealista"), never inferred only from where the item is recorded;
  - the paying company's matching outflow, if one is recorded there (account, date, amount, lançamento or settled payable);
  - whether that account is offered to the other company (#78, [sharing links](../../../backend/crates/finance/docs/sharing-links.md));
  - the result after the conversion.

  Nothing changes until the user's "pode aplicar" on that preview.
- **AC-17** [decided D-5, D-8; #78] Given "pode aplicar" on an item, then the conversion is the #78 payment of that payable, as `POST /intercompany-payments` already does ([intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), "What one commit writes"):
  - the Fazenda's payable is settled with kind `intercompany` on the real payment date;
  - the Cerealista's account gets the `Out`;
  - the Cerealista gets an inter-company receivable and the Fazenda an inter-company payable, linked.

  When the Cerealista had already recorded that outflow as its own expense, that record is **reversed first**, with a reason ("Convertido em acerto entre companhias", proposed). So the account is never debited twice, and the expense leaves the Cerealista's reports and stays the Fazenda's (D-8).

  The two steps use the existing tools, item by item, guided by the Maestro, with the owner confirming each step (D-28):
  1. in the Cerealista, reverse its own outflow, if it exists;
  2. in the Fazenda, "Pagar com conta de outra companhia" on the payable, on the real date.

  Between the two steps, the preview's second read shows the expected state. No conversion action is built.
- **AC-18** Given a converted item, then the user decides per item whether to waive it (AC-11) or leave it to charge; the conversion itself waives nothing.
- **AC-19** Given the conversion done, then:
  - the Cerealista's account balance is what it was (when its outflow existed) or now matches the bank (when it didn't);
  - the Fazenda's expense and plantio costs are unchanged;
  - a second read-only run shows exactly the expected rows and nothing else.

### 4. Receivables of one company: fees, services, manual charges (N1, N4)

- **AC-20** [ADR D4.1, D2.2] Given any open receivable (manual, the withdrawal's drying and cleaning fee, a service statement, an approved shortfall charge, a sale, a fixation), then "Não cobrar" works as AC-9, over the open installments oldest due date first. The origin operation itself is unchanged: a withdrawal's fee and its service-contract exemption stay as history.
- **AC-21** [decided D-6, D-20] Given a sócio, then none of his withdrawals creates a storage, cleaning or drying fee, whether or not the #123 switch is on. This is the user's rule; whether #123's per-company switch stays is the #123 PO's to align. A fee receivable created for a sócio before that is waived one by one, each with its reason.
- **AC-22** [ADR D2.8] Given a title of origin `employee_payment` or `monthly_withholding`, then "Não cobrar" is not offered, and the API answers 422 (text proposed by the Architect at build).
- **AC-23** [ADR D4.2] Given the owner launching a manual receivable, when they tick "Não cobrar" and write the reason, then the receivable and its full waiver are recorded in **one** operation, after the AC-5 preview. A non-owner who sends the waiver gets 403, and **nothing** is written, not even the receivable.

### 5. Quirera in grain and grain debts (N5: second priority, D-14)

- **AC-24** [decided D-2, D-3, D-10, D-17; #127 AC-12, AC-13] Given an open negative balance of a partner (quirera, the corn residue product, or a grain product), when the owner chooses "Deixar de cobrar" on **that** balance, types the quantity (at most the balance) and a reason (AC-4), sees the preview and confirms, then:
  - the preview showed the partner, product, harvest, quantity in kg and sc, the lousa of the day and the reference value;
  - one "Dívida perdoada" transfer of that quantity, from the company's own stock to the partner in the balance's harvest, is recorded, with no sale and no title;
  - "Dívidas de grão" shows it with who, when, the reason and the reference value;
  - the company's own stock falls by that quantity.
- **AC-25** [decided D-4, D-27] Given the company's own stock of that product and harvest below the quantity, then the waiver is refused and nothing is written (#127 AC-10). For quirera, the residue of cleaning first enters the company's own stock (#127 S5). Until then the company's own quirera balance is about 0, so a quirera waiver is refused with the #127 AC-10 text. N5's quirera part therefore starts after #127 S5.
- **AC-25a** [decided D-31] Given a partner's quirera balance, then nothing charges it automatically. Whether to charge it (the user's choice, as #127 decides) or not to charge it (AC-24) is the owner's decision, case by case.
- **AC-26** [#127 AC-13] Given a grain or quirera waiver, then only an owner undoes it, by reversing its transfer with a reason, and the reversal stays in the history.
- **AC-27** [decided D-17] Given "Dívidas de grão", then the list includes the residue product's negative balances.
- **AC-27a** [decided D-21] Given S1's quirera (192 sc) and grain debt, then they are not waived through #140: they become entries in his sócio current account (#128). Their "Deixar de cobrar" stays available to the owner as for any balance (#128 AC-30), but the user's decision is to charge them into the account.

### 6. Reports, balances and positions (N6)

- **AC-28** [ADR D3] Given waivers in a period, then:
  - the category report shows them apart as "Não cobrado", never inside "Recebido" or "Pago";
  - the expense report never counts a waiver;
  - inter-company titles stay out of both reports, as today (#78).
- **AC-29** [decided D-22 (Z-3)] Given the titles list, then the status "Não cobrado" and the filter "Só com Não cobrado" list the titles with a live waiver; with none, the list says "Nenhuma conta com Não cobrado" (approved 2026-12-15, NC-21). On payables the filter reads "Perdoado pelo credor: Todas" (approved 2026-12-17, D-38; the filter and empty-list texts are canonical in the designer's `screens/finance/titles.md`). The totals "Em aberto" and "Vencido" exclude waived amounts.
- **AC-29a** [approved as temporary 2026-12-15, NC-17] Given a title or report figure "Pago" or "Recebido" that, until the follow-up below, still includes amounts not charged (an installment's settled amount counts its Não cobrado), then the screen shows the temporary notice NC-17 ("Pago e Recebido incluem R$ {x} não cobrados…", full text in the designer's spec). The notice is removed when the API answers Não cobrado apart from paid and received per installment (backlog follow-up of #140).
- **AC-30** [#128 S0 `not_charged`] Given S1's position (sócio), then his waived receivables and quirera or grain balances appear under "Não cobrado", each with amount or quantity, reason, who and when, never in any sum.
- **AC-31** [#131 AC-11] Given the position between the companies ("Acerto entre companhias", #131 S2), then its "Não cobrado" list shows each waiver, and the net excludes it.
- **AC-32** [decided D-3] Given grain or quirera waivers in a period, then a report "Dívidas perdoadas" lists partner, product, harvest, quantity (kg and sc), the lousa of the day, the reference value, who and the reason, with totals per product.
- **AC-33** [ADR D2.10] Given the company export, then `baixas.csv` types waivers "Não cobrado", "Perdoado pelo credor" and "Não cobrado entre companhias", with the reason, who, the reversal and its reason. The label "Estorno" (purpose `reversal`) in `baixas.csv` and `compensacoes.csv` is provisional until R2 (user, 2026-12-17, D-38; amendment A14.8).

### 7. Audit and assistant

- **AC-34** [decided D-11, D-23 (Z-4); ADR D2.9, D5.7] Given a waiver, a conversion, a commission choice (AC-8b) or a reversal, then it is audited with who, when, the title or balance, the amount or quantity, the date, the reason and the reversal reason. The partner is the subject. The reason and the reversal reason **are** personal fields of the record (`/reason`, `/reversal_reason`, with `read_permission` `title:read`; amendment #140 A12.3): whoever has `title:read` sees them in the audit too, and they are anonymized when the partner is purged (D-32, AC-34a). Between companies, each company gets its own record, with its own ids and only the other company's name.
- **AC-35** [decided D-24 (Z-4)] Given the AI assistant, then:
  - it reads the "Não cobrado" data, the reason included, within its read permissions;
  - it may build the "Não cobrar" preview of one item (AC-5, AC-8b). When the owner opens the title's screen from it, the preview is **redone** from the current data (D-30), so an amount, an open balance or a commission that changed meanwhile shows as it is now; only that fresh preview can be confirmed;
  - it never applies or reverses a waiver, a conversion or a commission choice. `POST /titles/{id}/not-charged`, the reversal and the conversion are refused to the assistant, and a launch preview carrying a waiver is refused (ADR D4.2);
  - its answer sends the owner to the title on screen to confirm: "Para Não cobrar, confirme na tela da conta." (approved 2026-12-15).
- **AC-34a** [decided D-32; ADR 0048 D9.1] Given a partner P1 with a live "Não cobrado" on one of his receivables and a reversed one on another, and a "Perdoado pelo credor" on a payable to him, when the company deletes his personal data at his request (`party` publishes `PartnerPurged`), then on each of those offsets the reason, and the reversal reason when there is one, become exactly "Removido a pedido do titular"; the amounts, the dates, the titles and installments, the live or reversed state, and who recorded and who reversed each one and when stay unchanged (legal retention). No title status, "Em aberto", report figure or account changes, and a closed month doesn't block it. Other partners' waivers, the titles and their descriptions, and the barter offsets keep today's rule (`crates/finance/docs/integration.md`, "Personal data on a partner's purge"). A second delivery of the same event changes nothing. One audit record tells the company, the partner as subject, and how many records were changed, with no reason text. It is the same subscriber and guarded path as the encontro's (#126 AC-28). A waiver between the companies (`intercompany_not_charged`) carries no partner and is not touched. The audit's copies of these reasons are anonymized too, as personal fields (AC-34, K-13). A grain or quirera waiver's reason follows the same rule in `inventory` (D-33, #127).

### 8. Data in production

- **AC-36** [decided D-9] Given the release, then no existing title, settlement, offset, transaction, stock movement or balance changes, and existing barter offsets read as barter.
- **AC-37** [decided D-9, D-10] Given an item of the S0 report, then it is waived or converted only by the owner's own action on that item, on screen, with its own reason, after "pode aplicar" (D-24, W-7 (a)); no script applies a list. Afterwards the open totals fall by exactly what was waived. "Caixa", the accounts and the reports change only as AC-8, AC-17 and AC-19 say, and a second read-only run proves it.

### 9. A forgiven payable moved into the withheld-taxes or a payroll category (D-34 to D-37, slice N1c-W)

Why only a move: a payable already in the withheld-taxes category never gets a "Não cobrar" (`not_charged_origin_excluded`), and a receivable can never be in it (an expense category: `category_kind_mismatch`), so a receivable's "Não cobrado" never reaches it. The only way a forgiven amount lands there is a payable forgiven in another category and moved afterwards. "The withheld-taxes category" always means the company's category with system key `withheld_tax`, whatever its name ([categories and report](../../../backend/crates/finance/docs/categories-and-report.md)); rules in [finance, Waiving a charge or debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140) and [expense report](../../../backend/crates/finance/docs/expense-report.md#forgiven-amounts-in-withheld-taxes-and-payroll-140).

**Paths that change a title's category** (checked against the finance docs): only the title `update` (`PATCH /titles/{id}`), reached from
- the title's "Editar" on screen, for a manual payable and for a generated one (an input purchase's payable changes its category only here, [input purchases](../../../backend/crates/finance/docs/input-purchases.md));
- the assistant's `finance_title_update` (`write_pt`, confirmed by the user through the confirmation gate);
- any other API client with `title:update`.

No other path moves a title: a category's `update` changes only its name (and the owner's payroll toggle), a category in use can't be removed, new titles (register, from a fiscal note, a generated title) have no "Perdoado pelo credor" yet, and an inter-company title's category is fixed (`title_category_fixed`). One path changes the category **under** a title without a move: a company's own category named "Impostos retidos" becomes the system one when the system category is added later ([categories and report](../../../backend/crates/finance/docs/categories-and-report.md)). Every existing company already has the system category, so this is theoretical; no warning is possible there, and AC-43's mark still covers it.

- **AC-38** [decided D-34] Given a payable with a live "Perdoado pelo credor" in a category other than the withheld-taxes one, when a member with `title:update` changes its category to the withheld-taxes category, then the change is saved as any category change: no refusal, and the "Perdoado pelo credor" stays live with its amount, date, reason and author; the title's status, "Em aberto" and every money figure stay as they were. A payable whose "Perdoado pelo credor" is all reversed moves with no warning.
- **AC-39** [decided D-34] Given that payable in the withheld-taxes category, then:
  - a new "Não cobrar" on what is still open is refused as for any title there (422 `not_charged_origin_excluded`; the action is hidden, `can_not_charge` false);
  - the live "Perdoado pelo credor" can still be reversed as any other (AC-6): the category doesn't block the reversal [ADR A2.4, unchanged].
- **AC-40** [decided D-34, D-35; text approved] Given the title's edit on screen, when the member picks the withheld-taxes category for a payable with `not_charged_amount` above 0 (a live "Perdoado pelo credor"), then, **before saving**, a warning (not an error) appears under the Categoria field, exactly:
  > "Esta conta tem R$ X perdoados pelo credor, e impostos retidos não podem ser perdoados. A mudança é permitida, mas o valor perdoado vai aparecer marcado no relatório de gastos."

  `X` is the live forgiven amount, formatted (`R$ 1.405,00`). Picking another category removes the warning. The screen decides it from the title's `not_charged_amount` and the chosen category's system key, which it already reads (`category_system_key`).
- **AC-41** [decided D-35; after-save text proposed] Given that warning, then the move needs **no extra confirmation**: "Salvar" saves it, as any edit. After saving, the confirmation message adds: "Categoria alterada. O valor perdoado pelo credor aparece marcado no relatório de gastos." (proposed).
- **AC-42** [decided D-34, D-36; contract for the Architect] Given an update that moved a payable with a live "Perdoado pelo credor" into the withheld-taxes category, then the success answer (200) tells it, so every client, the assistant included, can show the warning: either a warning entry in the answer (a code such as `forgiven_moved_to_withheld_tax` with the forgiven amount) or a field on the title. The exact name and shape are the Architect's. The API never refuses the update and never asks for an acknowledgement field. An update that doesn't move the category (already there, or another field only) carries no warning. The update's audit stays as today. The assistant warns only after the change, repeating the warning of the update's answer (D-36); what the user confirms beforehand carries no warning, for now.
- **AC-43** [decided D-34; mark and note proposed] Given the expense report with `forgiven.outside.withheld_taxes` not `null`, then its row "Impostos retidos repassados" in "Fora do total" of the "Perdoado pelo credor, por categoria" table carries a mark, and a note goes under the sub-block's sentence:
  - mark beside the row's name: "Movido depois do perdão" (proposed);
  - note: "Impostos retidos não podem ser perdoados. Este valor é de contas perdoadas em outra categoria e movidas depois para {categoria}. Confira a categoria dessas contas." (proposed).

  Since a payable already in the category is never forgiven (AC-39), every amount in this row comes from a move after the forgiveness (or the theoretical adoption above), so the mark is drawn **whenever the row is drawn**, in the period or only in a comparison: the screen needs no new field [proposal; the Architect confirms]. When the row is `null` (zero in the three periods) nothing is drawn, as approved. The row stays out of every total, and the "Fora dos gastos" withheld-taxes row (what was paid) is unchanged. The printed report (`expense-report-print`) carries the same mark and note.
- **AC-44** [decided D-34] Given the payable moved back out of the withheld-taxes category, then the report follows its category of the moment, as every report does: the forgiven amount leaves the "Impostos retidos repassados" row and its mark, and goes to the new category's bucket. No warning is shown for a move out.

**Payroll categories (D-37).** A payroll title (`finance.payroll_titles`: an employee's pay, or a title in a category the owner marked payroll, `is_payroll`) never gets a "Não cobrar" either (`not_charged_origin_excluded`). Two paths put a forgiven amount there: the title's category changed to a payroll one (the same title `update` paths as above), and the owner's payroll toggle on a category (`PATCH /categories/{id}`, owner only, expense categories, [documents](../../../backend/crates/finance/docs/documents.md)) turned on while the category holds payables with a live "Perdoado pelo credor". In the report the amount goes to the block's "Pessoal" row, shown only to whoever may see payroll, as the report's own "Pessoal".

- **AC-45** [decided D-37] Given a payable with a live "Perdoado pelo credor" in a category that is not payroll, when a member with `title:update` changes its category to a payroll category, then it is saved as AC-38 says (no refusal, the forgiveness unchanged and still reversible, a new "Não cobrar" refused as AC-39). Before saving, under the Categoria field, the warning (proposed, built on D-35's approved wording):
  > "Esta conta tem R$ X perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, mas o valor perdoado vai aparecer marcado no relatório de gastos." (proposed)

  No extra confirmation; "Salvar" confirms (D-35), with AC-41's after-save message. The update's answer carries the warning as AC-42 (its own code, such as `forgiven_moved_to_payroll`; shape the Architect's), and the assistant repeats it after the change (D-36). The screen decides it from `not_charged_amount` and the chosen category's payroll mark (`is_payroll`; the Architect confirms the category answer carries it).
- **AC-46** [decided D-37; texts proposed] Given an expense category that holds payables with a live "Perdoado pelo credor", when the owner turns on its payroll toggle, then the change is saved, never refused. Before saving, the toggle shows:
  > "Esta categoria tem {n} conta(s) com R$ X perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, mas o valor perdoado vai aparecer marcado no relatório de gastos." (proposed)

  `{n}` is the count of those payables and `X` the sum of their live forgiven amounts; the screen needs both before saving, so a read of them (or a field on the category) is the Architect's. No extra confirmation (D-35): the toggle's own save confirms. The toggle's answer carries the warning as AC-42, and the assistant repeats it after the change if it reaches the toggle (D-36). Turning the toggle off, or a category with no live forgiveness, shows no warning.
- **AC-47** [decided D-37; mark and note proposed] Given the expense report with `forgiven.personnel` not `null` and any of its three figures above 0, then the "Pessoal" row of the "Perdoado pelo credor, por categoria" table carries the same mark as AC-43, and a note under the table:
  - mark: "Movido depois do perdão" (proposed);
  - note: "Contas de folha de pagamento não podem ser perdoadas. Este valor é de contas perdoadas fora da folha e que depois passaram para uma categoria de folha. Confira a categoria dessas contas." (proposed).

  As with AC-43, every forgiven amount in "Pessoal" came from a move or a toggle, so the mark follows the row's figures with no new field [proposal; the Architect confirms]. Without the payroll permission there is no "Pessoal" row, no mark and no note (the report's own rule). The print carries the same. A title moved out of payroll, or a toggle turned off, takes the amount out of "Pessoal" (AC-44's rule).

## The loan and the corn purchase (D-18): decided, outside #140

The user first spoke of an "encontro de contas" between the loan (R$ 170.570,45) and the corn purchase of 2026-09-23 (R$ 120.011,40). That wording met #126 Q-17 (a sócio's encontro only in his current account) and #128 P-2 (that purchase goes to his current account). On the second round the user chose the current-account reading (D-18), so the contradiction is gone:
- both become entries in S1's sócio current account (#128; ADR 0042 D7 `ledger`, with no bank payment);
- his account holds the R$ 50.559,05 balance, still charged;
- there is no encontro between the Cerealista and the Fazenda, no #126 encontro, and no waiver;
- the same account receives his grain debt (about 3.006 sc at R$ 60,00/saca, less the opening quantity the user will give) and his 192 sc of quirera (D-21).

So this item leaves #140. The #128 PO writes it into the current account's spec (P-2 confirmed, the loan as a debit, the quirera as an entry: its price per saca is open for #128). It waits for #128 S1+ and, in production, for the user's "pode aplicar". To confirm from S0 for #128: that both titles are the Cerealista's, on S1's partner record.

## The input purchase on the wrong partner (preview only)

Title `01a26515-…` (R$ 2.212,20, "NF … Ticket 1096") looks attached to the wrong partner. The Maestro is writing a separate read-only query that shows:
- the purchase, its items, its payable and its settlements;
- the note and the ticket;
- the partner it should have.

The current rules allow only one correction path ([input purchases](../../../backend/crates/finance/docs/input-purchases.md); a generated title never changes its partner, [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md)):
1. reverse the purchase's entries in `inventory`, only while the stock still has them;
2. `finance` cancels the purchase and removes its unsettled payable, or keeps both marked `Reverted` when the payable has settlements (those are reversed first);
3. register the purchase again with the right supplier.

The preview shows these steps and their effects. **Nothing is applied** without the user's "pode aplicar". This is not a waiver and is not part of #140's build.

## Slices (each usable end to end, in the user's order, D-14)

| # | Slice | ACs | Size | Depends on | State |
|---|---|---|---|---|---|
| N0 | The S0 report | — | — | — | done (2026-12-14) |
| **N1** | **"Não cobrar" per item on a title of one company** (manual titles between the companies first, then any receivable; the debtor's "Perdoado pelo credor"). Backend: ADR 0042 M1's schema (`generalize_offsets`, `validate_offsets`, approved as Q-A and covering the renamed values), purposes `not_charged` and `creditor_forgave`, `POST /titles/{id}/not-charged` with the AC-5 preview, the reversal, the guards, the labels, the status "Não cobrado", the report split. Screens: the dialog ("Tudo", "Hoje"), the preview, the badge and status, "Estornar" | AC-1 to AC-8a, AC-8c, AC-9, AC-10, AC-20 to AC-22, AC-28, AC-29, AC-33, AC-34, AC-35, AC-36 (AC-34a with ADR 0048's E8) | backend 1 day; frontend 1 day in parallel (MSW); designer ½ day first | ADR 0042 M1 + amendment #140, without M1a's encontro; `finance` free | ready |
| N1d | The commission choice on a receivable with a commission (named N1d in the ADR amendment A12.2 and the designer's specs; this spec called it N1c); lifts AC-8c's refusal for sale and sale-allocation receivables | AC-8b | ½ day backend, ½ day frontend | N1; ADR 0037 R2 commission reversal and broker debit (B3/R2 steps) | ready (W-12, D-2 decided); built after R2's commission steps |
| N1c-W | A forgiven payable moved into the withheld-taxes or a payroll category, or a category turned payroll: the warnings on the edit and the toggle, the API's warning on both answers, the report's marks (D-34 to D-37) | AC-38 to AC-47 | ½ to 1 day backend (the warnings; the toggle's count and sum); ½ to 1 day frontend (edit and toggle warnings, the two report marks, print); designer first for the proposed texts | N1c-F (the `forgiven` block, ADR 0042 amendment A14); the Architect's contract for AC-42, AC-45 to AC-47 | specified (decided; texts of AC-41, AC-43, AC-45 to AC-47 proposed) |
| **N2** | **"Não cobrar" between the two companies** (#78 inter-company titles): the pair only (`intercompany_not_charged`, ADR 0042 D5 without the encontro and the position) | AC-11 to AC-15, AC-34 | backend 1 day after N1's schema; frontend ½ day | N1's migration; QA [Security] on D5 | ready |
| **N3** | **An expense paid for the other company becomes an inter-company balance**: the read-only preview, then the conversion of the items the user approves | AC-16 to AC-19, AC-37 | preview 2–3 h (read-only); the apply guided, item by item, with existing tools (D-28) | #78 in production; the Cerealista's account offered to the Fazenda; "pode aplicar" | ready (no code) |
| N4 | "Não cobrar" at launch on a manual receivable | AC-23 | ½ day backend, ½ day frontend | N1 | specified |
| N5 | Quirera in grain and grain debts | AC-24 to AC-27, AC-32 | per #127 | #127 S2 (the list) and its ADR (M-3); quirera after #127 S5 (D-27) | = #127 S3, plus the residue product |
| N6 | The positions show "Não cobrado" | AC-30, AC-31 | small | N1/N2; #131 S2 | specified |
| N7 | The assistant: reads (reason included) and builds the preview; never applies | AC-35 | small | N1, N2 | ready |
| APPLY | The user's items, one by one, by the owner on screen | AC-37 | minutes per item | N1/N2/N3 in production; "pode aplicar" | blocked by D-9 |
| — | Loan, corn purchase, S1's grain debt and quirera into his current account (D-18, D-21) | — | — | #128 S1+ | outside #140 (#128) |
| — | Input purchase on the wrong partner | — | — | the Maestro's read-only query; "pode aplicar" | outside #140 |

## Out of scope

- Moving other past expenses that were booked in the company that paid (#131 Q-7: no change now). Only the items the user approves in N3 move.
- The accountant's booking of a waiver (#131 A-1).
- Waiving a company's own debt to a third party (a supplier, an employee, the government), except AC-10.
- Encontro de contas (#126), the encontro between companies (#131 AC-7), and the sócio's current account (#128 S1+).
- Any batch or automatic waiver (D-10).

## Open questions (for the user, in pt-BR)

Answered (2026-12-14 night, 2 to 4):
- W-1: os itens estão lançados de forma mista;
- W-2 (a), Z-1: "Perdoado pelo credor";
- W-3 (a), Z-2: dono das duas;
- W-5, Z-4: o assistente lê e monta a prévia, nunca aplica;
- W-6: quirera em grão;
- W-7 (a): item por item na tela;
- W-8 (a), Z-3: status próprio;
- W-9: 10 a 200 caracteres;
- W-11: conta corrente de S1;
- Z-5: comissão escolhida a cada vez.

Answered 2026-12-15 (questions-2026-12-15 §3):
- W-4 (a): a quirera entra primeiro no estoque próprio (#127 S5);
- W-10: converter com o que existe, item por item, guiado;
- W-12: o estorno não devolve a comissão;
- D-1: a prévia do assistente é refeita na tela;
- D-2: o débito do corretor só aparece na prévia, sem caixa para desmarcar;
- resíduos cobrados ou não, caso a caso.

- W-13: textos aprovados em 2026-12-15 (noite), com as mudanças NC-16, NC-19, NC-20, NC-21 e NC-24 e as regras gerais: "Não cobrado" é o registro e o status, "Não cobrar" é a ação, sempre com maiúscula; "antes", não "primeiro"; aspas curvas “ ” na tela. Os textos canônicos estão nas specs do designer (`screens/finance/not-charged-*.md` em `agent/ux-waive`); os desta spec seguem os aprovados:
   - "Escreva o motivo para Não cobrar (pelo menos 10 caracteres).";
   - o selo "Não cobrado: {valor} · {motivo} · {quem}, {data}", com o estorno na linha de baixo: "Estornado por {quem} em {data}: {motivo do estorno}" (NC-16);
   - "Perdoado pelo credor: {valor} · {motivo} · {quem}, {data}";
   - "Estornar a comissão também?";
   - "Para Não cobrar, confirme na tela da conta." (resposta do assistente);
   - "A comissão estornada junto com o Não cobrado continua estornada." (diálogo de estorno, NC-24);
   - "Estorne o Não cobrado antes." (NC-19);
   - "Este Não cobrado não pode ser editado. Estorne-o e registre de novo." (NC-20);
   - filtro "Só com Não cobrado" e lista vazia "Nenhuma conta com Não cobrado" (NC-21);
   - o aviso temporário NC-17 (AC-29a).

Answered 2026-12-15 (night): Q-4 (não cobrar) of ADR 0048, sim (D-32).

Answered 2026-12-15 (night): K-14 (não cobrar), sim (D-33; feito no estoque pelo #127). K-13 was closed as an alignment, not a question.

Answered 2026-12-16, all (a): M-1 (imposto retido), sem confirmação a mais, com o aviso na redação do usuário (D-35); M-2 (imposto retido), o assistente avisa só depois da mudança, por enquanto (D-36); M-3 (imposto retido), as categorias de folha seguem a mesma regra, pela edição e pela opção "de folha" da categoria (D-37).

Answered 2026-12-17 (D-38): o texto da recusa por comissão de corretor, versão (A); os textos do filtro "Perdoado pelo credor", das listas vazias, "Não cobrado na conta {número}", do diálogo e entre companhias (com "Nenhum saldo bancário muda."); "Estorno" nas exportações fica provisório até o R2.

Answered 2026-12-17, second round (D-39): o item do menu da conta a pagar passa a "Registrar dívida perdoada pelo credor" (na página da conta) e "Registrar dívida perdoada pelo credor na conta {descrição}" (na linha da lista); aprovados os itens "Não cobrar" da conta a receber, os títulos das etapas, os avisos de sucesso, o status por parcela, "(não é mais membro)", o 422 entre companhias, o 403 da conta a pagar, a tabela inteira de textos do estorno e "Estornar a comissão também?".

No open question. Texts still proposed (for the designer's spec and the user's approval): AC-17's reversal reason "Convertido em acerto entre companhias", AC-41's after-save message, AC-43's and AC-47's mark and notes, AC-45's and AC-46's payroll warnings.

The accountant's items (how a waiver is booked, and the tax effect of the loan to S1) left the open list (user, 2026-12-17): the system records the waiver; its booking stays out of scope.

## Conflicts with module docs, ADRs and specs (reported, not settled here)

| # | Where | Today | This request |
|---|---|---|---|
| K-1 | ADR 0042 D4.1 | "Não cobrar" in one company only on a **receivable** | **resolved** by the ADR 0042 amendment #140 (`creditor_forgave` on a payable) and Z-1 |
| K-2 | [finance glossary](../../../backend/crates/finance/docs/glossary.md), [service contracts](../../../backend/crates/finance/docs/service-contracts.md) | "waiver" already names #84's withdrawal-fee exemption | **resolved**: the amendment #140 renames the purposes `not_charged`, `creditor_forgave`, `intercompany_not_charged` and the route `POST /titles/{id}/not-charged` |
| K-3 | #131 Q-1, Q-6 | open in the #131 spec | **resolved** by Z-2 (owner of both); the #131 PO records it |
| K-4 | #127 AC-12 and ADR 0042 D2.4 | reason 1 to 500 characters (#127), 1 to 200 (ADR) | the user: 10 to 200 (Z-3). The #127 PO aligns AC-12; the Architect raises the minimum from 1 to 10 in the CHECKs and the validation (a narrowing only of the new columns, which hold no rows yet) |
| K-5 | ADR 0042 status | proposed; M1 not built (#121 R2/B3 also needs M1's schema) | N1 builds M1's schema without M1a: the Maestro sequences `finance`, the Architect confirms the split |
| K-6 | #126 Q-17 and #128 P-2 vs the first night's "encontro de contas" wording | a sócio's encontro only in his current account; the 2026-09-23 purchase goes there | **resolved** by D-18 (night, 2): both go into S1's current account, with no encontro. The #128 PO records it; the quirera's price per saca in that account is open for #128 |
| K-10 | #123 (`shareholder-withdrawals-fee-free.md`): a per-company switch, off by default | the sócio fee-free rule applies only when the switch is on | D-20: sócios never pay storage, cleaning or drying, whatever the switch says. The #123 PO aligns it (keep the switch on everywhere, or remove it) |
| K-7 | #127 Q-6 (a) (D-4) vs D-17 | a grain waiver needs the company's own stock | **resolved** by D-27: quirera enters own stock first (#127 S5); the #127 PO orders S5 before the quirera part of its S3 |
| K-8 | ADR 0042 D8.6 `find_negative_grain_balances` | `Grain` products only | quirera is a residue product: "Dívidas de grão" must include it (AC-27), and the sócio's position too if S1's 192 sc are to show there: the Architect |
| K-9 | ADR 0042 D2.4, D2.9, the audit's personal fields | the reason is a personal field, hidden from a reader who has only `change_record:read` | **settled** by Z-4 and the amendment #140 A12.3: the reason stays a personal field, with `read_permission` `title:read`, so whoever may see the title sees it on screen and in the audit, and the purge anonymizes it (aligned 2026-12-15 night; the earlier "drops it from `personal_fields`" is withdrawn) |
| K-11 | ADR 0037 R2 Q-19 (a) (user, 2026-12-12): a commission follows its part's receivable; a part that loses its receivable has its commission undone | applies to a reversed receivable | a waiver keeps the receivable, closed "Não cobrado", so Q-19 does not apply; Z-5 decides it per action, with "Não" preselected (AC-8b); a waiver's reversal never restores it (D-29) |
| K-13 | D-32 vs the audit copy of the reasons | the purge anonymizes the audit through `personal_fields` | **closed, an alignment** (not a user question): the amendment #140 A12.3 already keeps `/reason` and `/reversal_reason` in `personal_fields` (`read_permission` `title:read`, the partner as subject), and N1b1 writes exactly that, so the audit copy is anonymized on `PartnerPurged`. D-23, AC-34 and K-9 now say so; keeping them out would break [gateways and audit](../../../backend/docs/gateways-and-audit.md) (every free text a user types is personal data) |
| K-14 | D-32 vs a grain or quirera waiver (AC-24 to AC-26, #127) | that waiver is an `inventory` transfer with its own reason, outside `finance.offsets` and ADR 0048 D9.1 | **decided** by the user, 2026-12-15 night (D-33): yes, those reasons also become "Removido a pedido do titular". Built in `inventory` by #127 ([inventory-reality](inventory-reality.md), ADR 0046) with its own guarded purge path, never through `finance`'s bypass (`finance.authorize_partner_anonymization` stays limited to `finance.offsets`). The #127 PO writes the AC |
| K-15 | [ADR 0042 amendment #140](../../adr/0042-amendment-140-not-charged.md) A2.1 (on `agent/arch-alloc`) | "Não cobrar" is refused by **origin** (`employee_payment`, `monthly_withholding`, inter-company) and on payroll titles; nothing on the withheld-taxes **category** | the user's rule of 2026-12-16, built on `agent/n1b2` (`not_charged/mod.rs` `excluded`): a manual payable in the `withheld_tax` category is refused too (`not_charged_origin_excluded`), and D-34 depends on it. **resolved** by A2.1 changed in place and A16.1 (confirmed in A16.9, `agent/arch-alloc` 9e9658ed): any title in the `withheld_tax` category, manual ones included, is refused with 422 `not_charged_origin_excluded`; the finance doc says it |
| K-16 | [categories and report](../../../backend/crates/finance/docs/categories-and-report.md) vs [documents](../../../backend/crates/finance/docs/documents.md) | the category `update` changes "only the name"; documents.md has an owner-only payroll toggle (`is_payroll`) on `PATCH /categories/{id}` | **resolved** by ADR 0042 amendment #140 A16.9 (`agent/arch-alloc` 9e9658ed): the update changes the name and, owner only, `is_payroll` on an expense category; `categories-and-report.md`'s `update` row now says so (pointing to A16.7), and `documents.md` links to it |
| K-12 | the 2026-12-12 rule "Broker debit: always proposed for the user's confirmation, never applied automatically" | the debit is a separate proposal the user confirms | **resolved**, confirmed by the user 2026-12-15: confirming the "Não cobrar" preview, which shows the debit, is the user's confirmation of the broker debit; there is no separate confirmation (D-30) |

## Ready for

1. **The Maestro, now:** N3's read-only preview and the input-purchase preview.
2. **The Software Architect:** K-4 (the minimum of 10), K-5, K-8, K-9 (the reason stays personal, readable with `title:read`; aligned), and N1c's tie to R2's commission steps. The `#128` PO: D-18 and D-21. The `#131` PO: Z-2. The `#127` PO: K-4.
3. **`ux-ui-designer`:** the dialog ("Tudo", "Hoje", the commission question), its preview, the badge and status "Não cobrado", "Perdoado pelo credor", "Estornar", and the history lines.
4. **`backend-dev` (`Owns: finance`):** N1, then N2, now; N1c after R2's commission steps.
5. **The Maestro:** N3, guided, item by item, after "pode aplicar" (no code).
6. **N5:** grain debts after #127 S2; quirera after #127 S5.
7. **N1c-W (D-34 to D-37):** the contract is in ADR 0042 amendment #140 A16 (`agent/arch-alloc` 9e9658ed: the title and category warnings, `forgiven_payables` on the category detail, no new report field; K-15 and K-16 resolved); next `ux-ui-designer` (the edit and toggle warnings, the two report marks and notes, the print); then `backend-dev` and `frontend-dev` (`Owns: finance`), after N1c-F.
