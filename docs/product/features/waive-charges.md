# "Não cobrar": waive any charge or debt (Cerealista ↔ Fazenda first)

**Status:** specified (user request of 2026-12-14, **urgent** for Cerealista ↔ Fazenda); W-1 to W-9 open; S0 needs none of them · **Backlog:** #140 (number after #139 proposed by `agent/po-alloc`; the Maestro confirms) · **Track:** Full (money, two companies at once, permissions, a migration) · **Modules:** `finance` (titles, settlements, the no-bank settlement, inter-company titles, reports, export, audit), `inventory` (grain debts, through #127), `party`/`auth` (owners), `mcp`, frontend · **Company kinds:** both (`GrainMerchant` and `Farm`); the two-company case needs a common owner · **Design:** [ADR 0042](../../adr/0042-shared-no-bank-settlement-and-waiver.md) D1–D5 (proposed, DBA and QA [Security] approved the design 2026-12-11) already designs "Não cobrar"; this spec is the product view of all its entry points and the fast path for the urgent case.

**Rules linked, not copied:** [finance, Não cobrar](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140) (the user's decisions, written in this change), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [sócio's position](../../../backend/crates/finance/docs/shareholder-position.md), [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md). **Related specs (other branches):** [inventory-reality](inventory-reality.md) #127 (`agent/po-inventory`: grain debts, AC-6, AC-12, AC-13, Q-4, Q-5, Q-6), [partner-current-account](partner-current-account.md) #128 (`agent/po-socio`: E-12, C-11, AC-30), [intercompany-balances](intercompany-balances.md) #131 (`agent/po-socio`: AC-8 to AC-10, AC-11, Q-1, Q-6), [offset-settlement](offset-settlement.md) #126 (`agent/po-offset`), [shared-company-accounts](shared-company-accounts.md) #78.

Labels: **[decided]** the user said it · **[ADR]** ADR 0042's design, not a user decision · **[pending W-n]** recommended, waits for the user · **[proposal]** the PO's.

Privacy: the producers the user named are written here only as labels (P1, P2), as #127 does; names and balances stay in the conversation and in the read-only report, never in the repository.

## Problem

The user (2026-12-14): "toda cobrança ou dívida lançada (quirera, dívida de grão de produtor, conta que uma empresa paga pela outra) precisa ter a opção 'não cobrar'. A da Cerealista com a Fazenda é urgente."

Today nothing can be closed without money: a receivable closes only with a settlement that moves an account (or a barter offset), a grain debt (a negative balance) only with a sale or a correction transfer, and an inter-company balance (#78) only with an ordinary settlement in each company. So a debt the owner decided not to charge stays open forever, inflating "A receber", the receiving capacity and the positions, or someone records a fake bank payment, which falsifies "Caixa" and the bank reconciliation.

Who has it: the owner (decides what to forgive), the office and finance (see debts that will never be paid), the accountant (Lucro Real at the Cerealista: how a forgiven debt is booked).

## What exists and what is reused

| Kind of charge or debt (user's words) | Where it lives today | How it is waived | Spec / design |
|---|---|---|---|
| A "conta que uma empresa paga pela outra" | (a) #78 inter-company titles ("Acerto entre companhias", a receivable in the payer, a payable in the other), or (b) manual titles naming the other company's partner record, or (c) only an expense in the company that paid (no title) | (a) one "Não cobrar" writing both companies (`intercompany_waiver`); (b) a waiver in each company (W-2); (c) nothing to waive (W-1) | ADR 0042 D5; #131 AC-8 |
| Quirera, fees, services (money) | a manual receivable (quirera today), the withdrawal's drying and cleaning fee, a service statement, a shortfall charge | "Não cobrar" on the existing receivable; for a charge a person launches, also "Não cobrar" in the launch dialog | ADR 0042 D4.1, D4.2 |
| Grain debt of a producer (P1, P2) or a sócio | a negative balance in `inventory` (ADR 0013/0031) | "Deixar de cobrar": a "Dívida perdoada" transfer from the company's own stock | #127 S3 (AC-12, AC-13); ADR 0042 D4.3 |
| Quirera as grain | possibly a negative balance of the residue product (#127 F7) | as a grain debt, if the residue product joins the list (W-6) | #127 S5 |

## Decisions that apply (user)

| # | Decision | Source |
|---|---|---|
| D-1 | Every charge or debt recorded may be waived ("não cobrar"): quirera, producers' grain debts, a bill one company pays for another. The Cerealista ↔ Fazenda case is urgent. | 2026-12-14 evening, group G "New" |
| D-2 | Only the owner forgives, with a reason. | #127 Q-4 (a), accepted 2026-12-14 |
| D-3 | A waived grain debt is recorded as a quantity, with the day's lousa as its reference value, in a report; no money title. | #127 Q-5 (a), accepted 2026-12-14 |
| D-4 | A grain-debt charge or waiver is refused when the company's own stock lacks the grain. | #127 Q-6 (a), accepted 2026-12-14 (group G "as recommended") |
| D-5 | Money rows are append-only: a correction is a reversal plus new entries; reversals are shown, never deleted. | 2026-12-12 |
| D-6 | Sócios pay no storage, cleaning or drying fees; quirera may be charged to them. | 2026-12-14, group E |
| D-7 | Partial: settle part, waive part, leave the rest open (between companies). | #131 I-4, 2026-12-11 |
| D-8 | The expense stays in the company that used it, whatever happens to the balance. | #131 I-1, I-3 (c), 2026-12-11 |
| D-9 | Existing data: nothing changes at release; the Cerealista ↔ Fazenda case is applied only after the user's "pode aplicar" on a read-only report. | Maestro's task, 2026-12-14 |

## User stories

- **US-1** As the owner, I want to mark what the Cerealista paid for the Fazenda (or the other way round) as "não cobrar", wholly or in part, with my reason, so that the balance between my two companies shows what we really agreed and no fake payment is needed.
- **US-2** As the owner, I want "Não cobrar" on any open receivable (quirera, a fee, a service, a manual charge), so that a charge I gave up on stops counting as money to receive.
- **US-3** As the owner, I want to launch a charge already marked "Não cobrar", so that the history shows what was due and that I chose not to charge it.
- **US-4** As the owner, I want to stop charging a producer's grain debt with a reason, so that the stock adds up and the loss is traceable.
- **US-5** As the owner or the accountant, I want every waiver shown apart in the titles, the reports and the positions, with who, when and why, and undone only by a visible reversal, so that nothing is hidden or lost.

## Acceptance criteria

Texts users read are pt-BR; texts marked (proposed) wait for the user's or the designer's wording. Money in cents in the API, quantities in grams.

### 1. The contract, the same for every kind

- **AC-1** [decided D-1; ADR D4] Given any waiver, then the charge or debt shows "Não cobrado: {valor ou sc} · {motivo} · {quem}, {data}" in its detail and history; nothing of the original charge is edited or deleted ([finance, Waiving a charge or debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140)).
- **AC-2** [decided D-2] Given a member who is not an owner of the company, then the "Não cobrar" action and its reversal are hidden; through the API they answer 403 `forbidden` and write nothing; an integration key gets 403. No permission grants it ([ADR D4.4](../../adr/0042-shared-no-bank-settlement-and-waiver.md)).
- **AC-3** [ADR D2.2–D2.4] Given the dialog, then: the amount (or quantity) is above 0 and at most what is open ("O valor passa do que está em aberto."); the date is typed, today or earlier ("A data não pode ser depois de hoje."), never prefilled from a due date; the reason is required, 1 to 200 characters ("Informe o motivo para não cobrar."). Each failure writes nothing.
- **AC-4** [decided D-5; ADR D2.5, D2.6] Given a waiver, then it is never edited (`PATCH /settlements/{id}` answers 422 "Esta baixa é um Não cobrar e não pode ser editada. Estorne o Não cobrar para refazê-lo." (proposed)), and "Estornar" asks a reason ("Informe o motivo do estorno.", proposed), reverses the whole waiver in one operation, opens the amount again, and keeps both the waiver and its reversal in the history: "Não cobrado: R$ {valor} · {motivo} · {quem}, {data} — Estornado por {quem} em {data}: {motivo}" (proposed).
- **AC-5** [ADR D2.7] Given a receivable with a live waiver, when someone cancels or reverts its origin through `finance` (a manual title's removal, a withdrawal's cancel), then it is refused: "Estorne o Não cobrar primeiro." (proposed).
- **AC-6** [ADR D2.1] Given any waiver, then no account moves: no transaction, the accounts' balances and statements and the receiving capacity's "Caixa" are unchanged, and no receipt (comprovante) is asked for.

### 2. A receivable of one company: quirera, fees, services, manual charges (S1)

- **AC-7** Given an open manual receivable "Quirera" of R$ 1.200,00 of producer P1 [illustrative], when the owner chooses "Não cobrar", types R$ 1.200,00, the date and "Acordo na entrega da safra", and confirms, then the receivable has nothing open and shows status "Não cobrado" [pending W-8]; "A receber" and the receiving capacity's "A receber" fall by R$ 1.200,00. With R$ 200,00 instead, R$ 1.000,00 stays "Em aberto" and the title shows the waived part.
- **AC-8** [ADR D2.2] Given a receivable with several installments, then the waiver covers the open installments oldest due date first.
- **AC-9** [ADR D4.1; user 2026-12-11, #127 rule 2] Given a receivable created by the system with no one launching it (the withdrawal's drying and cleaning fee, a service statement, an approved shortfall charge), then "Não cobrar" is available on the existing receivable; the withdrawal or statement itself is unchanged (its fee and its service-contract exemption stay as history).
- **AC-10** [decided D-6] Given a sócio, then a quirera receivable to him is charged and waived as any receivable; his withdrawals create no fee (#123); a fee receivable created before #123 is waived one by one, each with its reason.
- **AC-11** [ADR D2.8] Given a title of origin `employee_payment` or `monthly_withholding` (salaries, the month's withheld tax), then "Não cobrar" is not offered and the API answers 422 (text proposed by the Architect at build).

### 3. At launch (S3)

- **AC-12** [ADR D4.2] Given the owner launching a manual receivable (a quirera charge), when they tick "Não cobrar" and type the reason, then the receivable and its full waiver are recorded in **one** operation; the history shows the charge and that it was not charged. A non-owner who sends the waiver gets 403 and **nothing** is written, not even the charge. Each later launching dialog (#127 S6 per-ticket charge, #84 shortfall approval, #98) adds the same option with the same rule.

### 4. The debtor's side of one company [pending W-2] (S1, only if W-2 (a))

- **AC-13** [pending W-2 (a)] Given the Fazenda holding a manual payable to the Cerealista's partner record (shape (b) of the table above), when the Fazenda's owner chooses "Dívida perdoada pelo credor" (proposed) on that payable, with amount, date and reason, then it is closed for that amount with no account moving, shown "Perdoado pelo credor: R$ {valor} · {motivo} · {quem}, {data}" (proposed), with the same rules as AC-1 to AC-6. The Fazenda's expense, its category and its plantio don't change (D-8).

### 5. Between two companies of the same owner (#78 inter-company titles) (S2)

- **AC-14** [decided D-1, D-8; ADR D5] Given the Cerealista paid R$ 8.000,00 of the Fazenda's diesel with the Cerealista's offered account (#78: the Cerealista's receivable and the Fazenda's payable "Acerto entre companhias", linked) [illustrative], when an owner of both companies [pending W-3] chooses "Não cobrar" on either of the two titles, types R$ 8.000,00, the date and the reason, and confirms, then in **one** operation, with no account moving, the Cerealista's receivable and the Fazenda's payable each get a waiver of R$ 8.000,00, linked; both titles show "Não cobrado: R$ 8.000,00 · {motivo} · {quem}, {data}"; the diesel stays the Fazenda's expense, in its reports and its plantio cost; the Cerealista's reports and accounts don't change.
- **AC-15** [decided D-7] Given that R$ 8.000,00, then R$ 3.000,00 not charged and R$ 5.000,00 left open (or paid later) is valid; a waiver above what is open on **either** side is refused, saying which side ("O valor passa do que está em aberto nesta companhia." / "... na outra companhia.", proposed), never the other company's figure.
- **AC-16** [pending W-3 (a)] Given a person who is an owner of only one of the two companies, then the action is hidden and the API answers 403 with the same answer as a non-owner (no hint about the other company).
- **AC-17** [ADR D5.5; pending W-3] Given a waiver between the companies, when an owner of both reverses it with a reason, from either company, then both sides are reversed together and both titles open again. After the two companies stop sharing an owner, nobody can reverse it (ADR D5.5, consequence to know).
- **AC-18** [ADR D5.6] Given an inter-company title, then every single-company path (the AC-7 "Não cobrar", an encontro, a barter, a settlement correction) refuses it with nothing written: "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas." (proposed); only AC-14 waives them.

### 6. Grain debts (S4, = #127 S3)

- **AC-19** [decided D-2, D-3, D-4; #127 AC-12, AC-13] Given an open grain debt of producer P2 [illustrative: 50,00 sc of corn, harvest 2025/26], when the owner chooses "Deixar de cobrar", types the quantity (at most the open debt) and the reason (1 to 200 characters, ADR N-3), and confirms, then one "Dívida perdoada" transfer of that quantity from the company's own stock to P2 in the debt's harvest is recorded, with no sale and no title; the debt list ("Dívidas de grão") shows the waiver with who, when, the reason and the reference value at the lousa of the day; the company's own stock falls by that quantity (the company's loss). When the company's own stock of that product and harvest lacks the quantity, it is refused and nothing is written (#127 AC-10 text).
- **AC-20** [#127 AC-13] Given a grain-debt waiver, then it is undone only by reversing its transfer, by an owner, with the reversal kept in the history.
- **AC-21** [pending W-6] Given a negative balance of the residue product (quirera in grain), then it is listed and waived as AC-19.

### 7. Reports, balances and positions

- **AC-22** [ADR D3] Given waivers in a period, then the category report shows them apart as "Não cobrado" (`waived`), never inside "Recebido"/"Pago"; the expense report never counts a waiver; inter-company titles stay out of both reports, as today (#78).
- **AC-23** Given the titles list, then a filter "Não cobrado" [pending W-8] lists titles with a live waiver; the totals "Em aberto" and "Vencido" exclude waived amounts; each title's detail lists its waivers and reversals (AC-4).
- **AC-24** [#128 S0 `not_charged`] Given a sócio's position, then his waived receivables and grain debts appear under "Não cobrado", each with amount or quantity, reason, who and when, never in any sum.
- **AC-25** [#131 AC-11] Given the position between the companies ("Acerto entre companhias", #131 S2), then its "Não cobrado" list shows each waiver (amount, who, when, reason), and the net position excludes it.
- **AC-26** [decided D-3] Given grain-debt waivers in a period, then a report "Dívidas de grão perdoadas" lists partner, product, harvest, quantity (kg and sc), the lousa of the day and the reference value, who and the reason, with totals per product (proposed layout: the designer).
- **AC-27** [ADR D2.10] Given the company export, then `baixas.csv` types waivers "Não cobrado" and "Não cobrado entre companhias", and the offsets file carries the reason, who, the reversal and its reason.

### 8. Audit and assistant

- **AC-28** [ADR D2.9, D5.7] Given a waiver or its reversal, then it is audited with who, when, the title or debt, the amount or quantity, the date, and the reason and reversal reason as personal fields; the partner is the subject; between companies, one record in each company, each with its own ids and only the other company's name.
- **AC-29** [pending W-5] Given the AI assistant, then it reads the "Não cobrado" data of titles and positions within its read permissions; it never applies a waiver: a launch preview carrying a waiver is refused (ADR D4.2), and the waiver routes are `closed` until W-5 is answered.

### 9. Data in production

- **AC-30** [decided D-9] Given the release, then no existing title, settlement, offset, transaction, stock movement or balance changes; existing barter offsets read as barter.
- **AC-31** [decided D-9] Given the Cerealista ↔ Fazenda case, then before any waiver a **read-only** report lists, per direction ("A Cerealista deve à Fazenda" / "A Fazenda deve à Cerealista"), every open item with its shape ((a) inter-company title, (b) manual title naming the other company's partner record, (c) an expense with no title), date, description, amount and open amount, with totals; nothing is applied until the user says "pode aplicar" on that report. After applying, the open totals fall by exactly the waived total, and "Caixa", the accounts, the expense and category reports and the plantio costs are the same as before (a second read-only run proves it).

## Slices (thin, each usable end to end)

| # | Slice | ACs | Size | Depends on | State |
|---|---|---|---|---|---|
| **S0** | **Read-only report Cerealista ↔ Fazenda** (no code: a read-only query run by the Maestro, the result to the user in the conversation, never in the repository) | AC-31 (report part) | 2 to 3 h | nothing | ready |
| **S1** | **"Não cobrar" on a title of one company** (urgent path when S0 finds shape (b)): ADR 0042 M1 schema (`generalize_offsets`, `validate_offsets`, already approved Q-A), purpose `waiver`, `POST /waivers`, the reversal, the guards, the labels, the report split; the title's "Não cobrar" dialog, badge and "Estornar" | AC-1 to AC-11, AC-22, AC-23, AC-27, AC-28, AC-29 (closed), AC-30; AC-13 if W-2 (a) | backend 1 day; frontend 1 day in parallel (MSW); designer ½ day before | ADR 0042 M1 (without M1a's encontro); `finance` free; W-2, W-8 | specified |
| **S2** | **"Não cobrar" between the two companies** (urgent path when S0 finds shape (a)): the pair waiver only (`intercompany_waiver`, ADR 0042 D5 without the encontro and without the position) | AC-14 to AC-18, AC-28 | backend 1 day after S1's schema; frontend ½ day | S1's migration; W-3; QA [Security] on D5 | specified |
| S3 | "Não cobrar" at launch on a manual receivable | AC-12 | ½ day backend, ½ day frontend | S1 | specified |
| S4 | Grain-debt waiver | AC-19 to AC-21, AC-26 | per #127 | #127 S2 (the debt list), its ADR (M-3) | = #127 S3 |
| S5 | Positions show "Não cobrado" | AC-24, AC-25 | small | S1/S2; #131 S2 | specified |
| S6 | The assistant (per W-5) | AC-29 | small | S1, S2 | specified |
| APPLY | Apply the urgent case | AC-31 (apply part) | minutes to 1 h | S0's "pode aplicar"; S1 or S2 in production; W-7 | blocked by D-9 |

**The fastest path for the urgent case:** S0 today, then **S1** if the balances are manual titles (shape (b)), **S1's migration + S2** if they are #78 inter-company titles (shape (a); about 1½ days of backend, not 1); nothing to build if they are only expenses with no title (shape (c), W-1). S1 and S2 are the only new code; S3 to S6 follow.

## Out of scope

- Moving past expenses booked in the company that paid to the company that used them (#131 Q-7: no change now).
- The accountant's booking of a waiver (A-1): a later rule on the reports, never a change of these rows.
- Waiving a company's own debt to a third party (a supplier, an employee, the government), except AC-13 if W-2 (a).
- Encontro de contas (#126) and the encontro between companies (#131 AC-7): same mechanism, own specs.
- A batch "Não cobrar" of many titles at once (W-7 option (c)).

## Open questions (for the user, in pt-BR)

1. **W-1 — Como estão lançadas hoje as contas que a Cerealista pagou pela Fazenda (e vice-versa)?** | Opções: (a) pelo "Pagar com conta de outra companhia" (gera "Acerto entre companhias" nas duas); (b) como conta a receber/a pagar manual, com a outra empresa cadastrada como parceiro; (c) só como despesa na empresa que pagou, sem conta a receber; (d) misturado. | **Recomendação:** não precisa responder de cabeça: o relatório somente-leitura (S0) mostra exatamente quais existem; você só confirma. Se for (c), não há o que "não cobrar": a despesa já ficou com quem pagou.
2. **W-2 — No caso (b), a Fazenda (devedora) também precisa fechar a conta a pagar dela sem pagamento?** | Opções: (a) sim: o dono marca "Dívida perdoada pelo credor" na conta a pagar, com motivo, sem mexer em banco (nova regra, só dono); (b) não: só a Cerealista deixa de cobrar e a conta a pagar da Fazenda fica em aberto; (c) converter esses lançamentos em "Acerto entre companhias" e usar o caminho entre empresas. | **Recomendação: (a)**, só para o dono e com motivo: fecha os dois lados sem pagamento falso. (b) deixa a Fazenda com uma dívida que ninguém vai cobrar; (c) mexe em lançamentos existentes (reverter e relançar), mais lento e mais arriscado.
3. **W-3 — Entre as duas empresas, quem pode "não cobrar" e estornar?** | Opções: (a) só quem é dono das duas; (b) o dono da empresa credora; (c) uma permissão que o dono concede. | **Recomendação: (a)**: muda os livros das duas empresas ao mesmo tempo. Consequência: se um dia as empresas deixarem de ter um dono em comum, ninguém consegue estornar esses "não cobrar" (ficam como histórico).
4. **W-4 — Para dívidas de grão (P1, P2): confirma que "deixar de cobrar" é recusado quando o estoque próprio da Cerealista não tem o grão (decisão de 14/12, #127 Q-6 (a))?** | Opções: (a) confirma: primeiro registrar as entradas que faltam (o milho está −94,8 t no total); (b) permitir o estoque próprio ficar negativo só para o "deixar de cobrar". | **Recomendação: (a)**. Aviso: enquanto as entradas de milho que faltam não forem lançadas, o "deixar de cobrar" de milho pode ser recusado.
5. **W-5 — O assistente (IA) pode "não cobrar"?** | Opções: (a) não: só lê o que foi não cobrado; (b) prepara a prévia e o dono confirma na tela (como a fusão de parceiros decidida em 14/12); (c) faz com confirmação, só para o dono. | **Recomendação: (a) agora (S1 e S2 saem mais rápido), (b) depois.** (c) não: é dar dinheiro, decisão do dono na tela.
6. **W-6 — A quirera é cobrada em dinheiro ou em grão?** | Opções: (a) em dinheiro: uma conta a receber (é o que existe hoje); (b) em grão: o saldo negativo do produto "quirera/resíduo" do produtor; (c) os dois casos existem. | **Recomendação:** o relatório S0 mostra quais existem; se (b) ou (c), a lista "Dívidas de grão" passa a incluir o produto do resíduo, e "deixar de cobrar" vale igual.
7. **W-7 — Como aplicar o caso Cerealista ↔ Fazenda depois do "pode aplicar"?** | Opções: (a) você (dono) clica "Não cobrar" em cada item na tela, já com o sistema novo; (b) um script auditado aplica a lista aprovada de uma vez, em seu nome, com o motivo que você der (como a conta de teste do ticket 658); (c) um botão "Não cobrar em lote" na tela. | **Recomendação: (a)** se forem até uns 20 itens; (b) se forem muitos. (c) é mais trabalho de tela e fica para depois.
8. **W-8 — Como uma conta não cobrada aparece na lista?** | Opções: (a) um status próprio "Não cobrado" (e filtro), e "Recebido" só quando entrou dinheiro; (b) "Quitado" com um selo "Não cobrado: R$ x". | **Recomendação: (a)** quando a conta foi fechada só por "não cobrar"; se parte foi paga e parte não cobrada, "Quitado" com o selo. Assim ninguém confunde perdão com recebimento.
9. **W-9 — Texto do motivo obrigatório:** "Informe o motivo para não cobrar." e o selo "Não cobrado: {valor} · {motivo} · {quem}, {data}". | Opções: aprovar / ajustar. | **Recomendação:** aprovar (são os mesmos do #131 e do #128).

**For the accountant (through the user; doesn't block building):** A-1 of #131: how a waived balance between the two companies is booked (creditor: loss or donation; debtor: revenue from debt forgiveness, PIS/COFINS, IRPJ/CSLL), and the same for a waived receivable of a producer.

## Conflicts with module docs, ADRs and specs (reported, not settled here)

| # | Where | Today | This request |
|---|---|---|---|
| K-1 | [ADR 0042 D4.1](../../adr/0042-shared-no-bank-settlement-and-waiver.md) | single-company "Não cobrar" only on a **receivable** | the debtor's payable (W-2 (a), AC-13) needs `waiver` on a payable too: the Architect |
| K-2 | [finance glossary](../../../backend/crates/finance/docs/glossary.md), [service contracts](../../../backend/crates/finance/docs/service-contracts.md) | "waiver" already names #84's withdrawal-fee exemption (`WithdrawalWaiverAllocation`, `WaiverShortfallCharge`, `waived_quantity`) | ADR 0042 names "Não cobrar" `waiver` (`POST /waivers`, purpose `waiver`): two meanings of one word in one module; the Architect may rename one (e.g. `not_charged`) before M1 is built |
| K-3 | #131 Q-1, Q-6 (`agent/po-socio`) | open in the spec; not found in `docs/delivery/decisions.md` | ADR 0042 builds on their recommendations as defaults; asked again as W-3 in case the 12-14 "as recommended" did not cover them |
| K-4 | #127 AC-12 (`agent/po-inventory`) | reason 1 to 500 characters | 200 (ADR N-3); the #127 PO aligns it |
| K-5 | ADR 0042 status | proposed; M1 "nowhere yet" (board: B3/R2 also needs M1's schema) | S1 builds M1's schema without M1a's encontro and author columns: the Maestro sequences it in `finance` with ADR 0041/R2, the Architect confirms the split |
| K-6 | #78 in production | the docs describe it as built; production runs `build/first-round` 53779c41 | whether shape (a) can exist in production at all: S0 answers it |
| K-7 | #127 D-4 (Q-6 (a)) vs D-1 | waiving a grain debt needs own stock | corn's own stock is short in the system (#127 F1): some grain-debt waivers will be refused until the missing entries exist (W-4) |

## Ready for

S0 now (the Maestro, read-only). After W-1 to W-3, W-8: the Software Architect (K-1, K-2, K-5: the S1/S2 split of ADR 0042 M1 and D5), `ux-ui-designer` (the "Não cobrar" and "Estornar" dialogs, the badge and status, the history lines), then `backend-dev` (`Owns: finance`) for S1 and S2.
