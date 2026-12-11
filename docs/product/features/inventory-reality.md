# Inventory matches reality (owner vs destination, grain debts, cleaning residue, split loads, per-branch invoicing, service price tables)

**Status:** specified, revision 1 (2026-12-10, America/Sao_Paulo); blocked by the questions below (only rule 2's existence, its charge price and the lousa suggestion are decided) · **Backlog:** #127 · **Track:** Full (money, stock ledger, events, production data) · **Modules:** `inventory` (owners, grain debts, residue, corrections), `weighing` (owner of an outbound ticket, the impurity mark, the residue line of a ticket), `finance` (the debt's charge and waiver, service charges per ticket, a payment spread over open charges, over-delivery), `party` (only through #124), frontend · **Company kinds:** `GrainMerchant` for the service price table and the residue; both kinds for grain debts and owner vs destination (any company that stores partners' grain) · **Input:** the read-only comparison of production with the user's control spreadsheet (2026-12-10) and the user's target model of the same day, relayed by the Maestro.

**Rules linked, not copied:** [inventory index](../../../backend/crates/inventory/CLAUDE.md) (Stock and owners), [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (Negative balances), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [weighing, tickets](../../../backend/crates/weighing/docs/tickets.md) (Discount), [weighing, linking](../../../backend/crates/weighing/docs/linking.md) (DiscountAlias), [weighing, corrections](../../../backend/crates/weighing/docs/corrections.md), [finance, stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [finance, titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md), [finance, withdrawal and the fee table](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal). Related specs: [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013), [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md) (#99), [sale-allocations](sale-allocations.md) (#121), [service-contracts](service-contracts.md) (#84), [drying-cleaning-fee-table](drying-cleaning-fee-table.md) (#98), partner establishments (#124, spec in progress), the period close (spec in progress in parallel).

Labels: **[decided]** the user said it · **[pending Q-n]** recommended, waits for the user · **[proposal]** the PO's, to confirm · **[existing]** already the rule.

Privacy: natural persons are named here only by a label (P1 to P5, S1); the mapping to names and their balances stays in the user's conversation, never in the repository (as #84 AC-28 does for production reads). Companies (Porto Cereais, Modo Agrologística, Granosul, Induspar, Frangos Pioneiro) keep their names.

## Problem

The system's stock does not match the warehouse. The comparison of 2026-12-10 found:

| # | Finding | Cause |
|---|---|---|
| F1 | Corn, all owners summed: −94,8 t, physically impossible; most of it is the sócio S1 at −180.380,98 kg (−3.006 sc) | missing history (stock before 29/07, grain from the farm) or a grain debt shown as negative stock |
| F2 | The company's own corn: system 79.738,31 kg, spreadsheet 112.685,66 kg; the ~549 sc difference sits with producer P1 (system +4.027,56 kg, spreadsheet −28.912,20 kg) | a ticket or purchase under the wrong owner; the user will say who owns them |
| F3 | Producer P2: 2,85 sc difference | the user is checking |
| F4 | Producer P3: −3 sc of soy in the system | a sale of soybean seed for planting to him, recorded as his withdrawal (the spreadsheet's −6 sc of corn is wrong and is ignored) |
| F5 | Small leftovers of 0,1 to 10 kg on several producers | purchases typed in round sacas |
| F6 | Porto Cereais soy (cleaning service): inbound under Porto, split between "sem safra" and "Soja verão 2026/27"; outbound loads recorded with Modo Agrologística LTDA as the **owner** (−1.280.300 kg), so Porto's balance never goes down. Real totals: 27.490 sc in, 24.694 sc out, 2.796 sc balance | the scale's `Producer` participant was the carrier, and the owner is always the `Producer` participant ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock)) |
| F7 | Corn and soy residue (quirera): several owners negative | residue leaves the stock without ever entering it: the cleaning that produces it is not recorded |

Who has it: the owner (a stock that can't be trusted, debts never charged), the office (reconciling with the spreadsheet by hand), the scale clerk (who picks the owner), finance (cleaning charges and partial payments).

## What exists today

| Subject | Today | Source |
|---|---|---|
| Owner of a ticket | always the partner linked to the `Producer` participant, both directions; `own_stock` alias → the company's own stock | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock) |
| Destination of an outbound ticket | `counterparty_id` = the partner of the `Customer` participant; the carrier is a participant of the ticket, never sent to the stock | same |
| Negative balance | a partner's balance may go negative (ADR 0013, ADR 0031); the company's own stock never | [inventory index](../../../backend/crates/inventory/CLAUDE.md) |
| Covering a negative | a `Sale` transfer from the company's own stock (priced automatically at the lousa plus `withdrawal_markup_per_sack`, or a typed price) or a `Correction` from another partner | [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 3 and Pricing |
| Discounts | stored as the scale sent them; the stock takes the final weight (net minus discounts); only a `moisture` mark exists on a discount code | [weighing, tickets](../../../backend/crates/weighing/docs/tickets.md), [linking](../../../backend/crates/weighing/docs/linking.md) |
| Cleaning residue | never enters the stock | — |
| Ticket split across contracts | #121, ready, not built (one company sale across sale contracts) | [sale-allocations](sale-allocations.md) |
| Cleaning service | #84, built: a service contract per client with per-saca lines, billed by statements (medições) the clerk chooses; withdrawals waived up to the measured quantity (W1) | [service-contracts](service-contracts.md) |
| Paying several titles at once | none: each settlement is one installment of one title | [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md) |

## Target model (user, 2026-12-10)

| # | Rule | State |
|---|---|---|
| 1 | Owner vs destination: an outbound load of third-party grain leaves the **depositor's** balance; the buyer and the carrier (Granosul, Induspar, Modo) are its destination and carrier, never its owner. A sale leaves the company's stock with the buyer as destination | [pending Q-1] |
| 2 | A negative balance is acceptable: it is a **grain debt** not yet charged, with status open, charged or waived ("deixar de cobrar"). Waiving turns the difference into a company loss, with a mandatory reason and who authorized it. Physical stock must still add up. When charging, the user sets the price per saca (S1: R$ 60,00/sc); the day's lousa may be shown as a suggestion. **"Não cobrar" at launch** (user, 2026-12-11): every charge or debt (quirera, fees, grain debt) offers "Não cobrar" when it is launched, recorded with who decided and the reason, the same mechanism as "Deixar de cobrar" ([partner-current-account](partner-current-account.md) E-12 and C-11, on `agent/po-socio`). **And on the charge itself after it is created** (user, 2026-12-11, note for the Architect): the withdrawal fee and the grain debt are created automatically, so "Não cobrar" is always available on the existing charge or debt, otherwise an automatic charge could never be waived | [decided]; (b) offset from the next delivery [pending Q-3]; (c) who waives [pending Q-4]; (d) the sócio S1 under the same rule, settled through a sócio current account [Q-7 answered by #128 D-7, see AC-15] |
| 3 | Cleaning generates product: the impurity discount at intake becomes residue in the company's stock; residue sales leave from that balance | [pending Q-9] |
| 4 | One ticket split across contracts or owners without repeating the ticket: #121 part 2 (queued), the purchase side #130 ([purchase-split](purchase-split.md), on `agent/po-socio`). Over-delivery (CTR1251 at 117%): allowed with confirmation, "Acima do contrato", the excess suggested to the next contract | [decided 2026-12-11: Q-14 (b), Q-15 (b)] |
| 5 | Contract per partner; invoice and payment per branch (Frangos Pioneiro: Ribeirão do Pinhal, Joaquim Távora, Cambará) | #124; [pending Q-16] |
| 6 | Service without contract: a price table per partner (Porto Cereais R$ 3,00 per saca, soy cleaning); each ticket generates its charge; partial payments settle the oldest open charges first | [pending Q-17 to Q-21] |

## User stories

- **US-1** As the scale clerk, I want an outbound load of a depositor's grain to leave the depositor's balance, with the buyer and the carrier recorded as destination and carrier, so that the depositor's balance goes down when his grain leaves.
- **US-2** As the owner, I want every negative balance listed as a grain debt with its status, so that I know who owes grain and whether I charged it.
- **US-3** As the owner, I want to charge a grain debt at a price per saca I choose, with the day's lousa as a suggestion, so that the producer gets a receivable for what he took.
- **US-4** As the owner, I want to waive a grain debt with a reason, recorded as the company's loss, so that the stock adds up and the decision is traceable.
- **US-5** As the office, I want a producer's next delivery to pay his grain debt when he agrees, so that the debt is settled in grain.
- **US-6** As the owner, I want the impurity removed by cleaning to enter the company's stock as residue, so that residue sales leave a real balance instead of making owners negative.
- **US-7** As the office, I want a cleaning client's tickets charged at its price per saca automatically, so that no load is left unbilled.
- **US-8** As finance, I want a partial payment from a client to settle its oldest open charges first, so that I don't split it by hand.
- **US-9** As the owner, I want the wrong entries already in production fixed only after I see a preview and say OK, never deleted, so that history stays intact.

## Slices (thin, each usable end to end)

| # | Slice | ACs | Depends on | State |
|---|---|---|---|---|
| S1 | **Owner vs destination**: destination and carrier shown on outbound tickets and withdrawals; the guard against a carrier or buyer as owner | AC-1 to AC-5 | Q-1, Q-2 | specified |
| S2 | **Grain debts: list and charge** at a typed price | AC-6 to AC-11 | Q-6, Q-8 (the rest decided) | specified; the first to build after the answers |
| S3 | **Waive a grain debt** | AC-12, AC-13 | S2; Q-4, Q-5 | specified |
| S4 | **Pay a debt with a delivery** | AC-14, AC-15 | S2; Q-3, Q-7 | specified |
| S5 | **Residue from cleaning** | AC-16 to AC-23 | Q-9 to Q-13 | specified |
| S6 | **Service price table and a charge per ticket** | AC-26 to AC-29 | Q-17 to Q-19, Q-21 | specified |
| S7 | **A payment spread over open charges, oldest first** | AC-30, AC-31 | S6; Q-20 | specified |
| — | Split loads and over-delivery | AC-24, AC-25 | #121 (part 2), #130 | referenced (Q-14, Q-15 decided 2026-12-11) |
| — | Per-branch invoicing and payment | AC-25a | #124; Q-16 | referenced |
| DF | **Data fixes** (operational) | AC-32 to AC-35, DF-1 to DF-8 | the scale import fixed; the user's answers; per fix, a preview and the user's OK | specified, **[blocker]** never run without the user's OK |

## Acceptance criteria

Quantities in the API are grams; screens show kg with the sacas of 60 kg beside. Texts users read are pt-BR.

### 1. Owner vs destination (S1)

- **AC-1** [pending Q-1] Given an outbound ticket of soy whose `Producer` participant is linked to Porto Cereais, whose `Customer` is Granosul and whose `Carrier` is Modo Agrologística, when it is posted, then Porto's balance goes down by the final weight, and Granosul's and Modo's balances don't change; the ticket and Porto's withdrawal show "Destino: Granosul" and "Transportadora: Modo Agrologística". ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock): `owner_id`, `counterparty_id`)
- **AC-2** [existing] Given an outbound ticket whose `Producer` alias is `own_stock` and whose `Customer` is a buyer, then it leaves the company's own stock and `finance` records a sale to that buyer ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 3). The same for an outbound ticket without a producer and with a buyer once #100 is built.
- **AC-3** [pending Q-2, option (a)] Given a participant alias marked "Não é depositante" (a carrier's or buyer's code) by a member with `participant_alias:update`, when an outbound ticket arrives with that alias as its `Producer`, then it does not go to the stock: it waits in `AwaitingLinks` with the reason "Dono a confirmar" and the text "O produtor desta carga ({nome}) está marcado como transportadora ou comprador, não como dono do grão. Corrija o produtor do ticket para o depositante." until a person corrects the `Producer` participant ([weighing, corrections](../../../backend/crates/weighing/docs/corrections.md)). An inbound ticket is not affected.
- **AC-4** [existing] Given a posted outbound ticket with the wrong owner, when the clerk reverts it, corrects its `Producer` participant to the depositor, and reposts it, then the exit moves to the depositor; `finance` cancels the wrong owner's withdrawal (or marks it `Reverted` when its title has settlements) and creates the depositor's, with the service-contract waiver (#84 W1) or the fee as for any withdrawal. ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock); [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), steps 4 and 5)
- **AC-5** Given the depositor's withdrawals list and the movement's detail, then each shows its destination (the `Customer`'s name) and carrier; a withdrawal with no buyer shows "Destino: —". [proposal]

### 2. Grain debts (S2 to S4)

A grain debt is a partner's balance below zero (owner × product × harvest). Its **open quantity** is the negative quantity; each charge or waiver of part of it is recorded with its status. ([stock balances, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances))

- **AC-6** [decided] Given partners with negative balances, when a member with `stock_balance:read` opens "Dívidas de grão", then each negative balance is listed with the partner, product, harvest, quantity in kg and sacas, and status "Em aberto", with totals per product; the history below lists the charges ("Cobrada") and waivers ("Perdoada") already made, with who, when, the quantity and, for a charge, the price and the receivable.
- **AC-7** [proposal] Given a product, then the list shows "Estoque total no sistema" = the sum of every balance of the product in the company (the company's own, partners' positive and negative). When that sum is below zero, it warns: "O total de {produto} no sistema está negativo ({x} sc). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de cobrar ou perdoar dívidas." (finding F1)
- **AC-8** [decided: typed price, lousa as suggestion] Given an open debt of a producer who is not a sócio of 300,00 sc of corn [illustrative], when a member [pending Q-8: the permission] chooses "Cobrar", types 100,00 sc and R$ 60,00 per saca (the field shows the lousa in effect today as "Lousa de hoje: R$ {preço}" and an action "Usar a lousa"; never prefilled into a charge without the user's choice), and confirms, then one `Sale` transfer of 100,00 sc from the company's own stock to the producer in the debt's harvest is registered, priced at R$ 60,00 per saca with **no** withdrawal markup, its receivable is R$ 6.000,00, the debt shows 200,00 sc "Em aberto", and the history shows the charge. A sócio's debt is charged as AC-15 says. ([stock and pricing, Pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#pricing): a sale with a typed `price_per_sack`)
- **AC-9** Given a charge, then the quantity is above 0 and at most the open quantity ("A quantidade passa da dívida em aberto: {x} sc."), the price is above 0 ("Informe o preço por saca."); without a lousa in effect the charge is still allowed, the suggestion shows "Sem lousa para hoje".
- **AC-10** [pending Q-6, option (a)] Given the company's own stock of the product in that harvest below the charged quantity, then the charge is refused, nothing is written: "O estoque da companhia não tem {x} sc de {produto} em {safra} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar." (`insufficient_stock`, [inventory index](../../../backend/crates/inventory/CLAUDE.md), Stock and owners).
- **AC-11** Given a charge registered, then it is audited (the debt, quantity, price, the lousa shown, the receivable), and it is undone only by reversing its transfer ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)), which removes the unsettled receivable as any sale reversal ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5); the debt is open again for that quantity.
- **AC-12** [pending Q-4 (a), Q-5 (a)] Given an open debt, when the company's owner chooses "Deixar de cobrar", types the quantity (at most the open quantity) and a reason (required, 1 to 500 characters: "Informe o motivo para deixar de cobrar."), and confirms, then one transfer of that quantity from the company's own stock to the partner, with a new purpose "Dívida perdoada" (a `TransferPurpose` value added, which `finance` turns into no sale and no title), is registered; the debt shows the waiver with who authorized it, when, the reason, and the lousa of the day as reference value; the company's own stock goes down by that quantity (the company's loss). A member who isn't the owner doesn't see the action; through the API, 403 `forbidden`. The own-stock check of AC-10 applies.
- **AC-13** Given a waiver, then it is audited with the reason in `personal_fields`, and it is undone only by reversing its transfer, by the owner.
- **AC-14** [pending Q-3 (a)] Given a partner with an open debt in harvest H1 and a positive balance of the same product in another harvest H2 or sem safra (for example after a delivery), when the clerk chooses "Abater com o saldo de {safra}", types the quantity (at most both) and confirms, then one `Correction` transfer of the same owner moves it from H2 to H1 ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), `Correction`), and the history shows "Quitada com grão". A delivery into the same harvest as the debt already nets the balance with no action, and the history shows "Quitada com grão" for the part it covered.
- **AC-15** [Q-7 answered by the user's decision D-7 of 2026-12-10 in [partner-current-account](partner-current-account.md) (#128, on `agent/po-socio`)] Given the sócio S1, then his debts are listed and waived as AC-6, AC-7 and AC-12 to AC-14 say ("Deixar de cobrar" applies to a sócio too, #128 Q-21), but a charge is **not** a `Sale` transfer with a receivable: it is #128's conversion, a debit in his current account that closes the debt as `charged` (#128 AC-15 to AC-19; posted in production only after #128 P-1). Until then #128's position screen shows his debt at a reference price, posting nothing. Whether the conversion moves the company's own stock, and so meets AC-10 (S1's debt is above the company's own corn), is for the Architect (#128 C-6).

### 3. Residue from cleaning (S5)

- **AC-16** [pending Q-9] Given a discount code of a scale, when a member with `discount_alias:update` marks it "Impureza", then it is kept on the `DiscountAlias` beside the `moisture` mark ([weighing, linking](../../../backend/crates/weighing/docs/linking.md#discountalias)); a code is never both.
- **AC-17** [pending Q-11 (a)] Given a grain product (Milho, Soja), then its residue product is chosen once per company in its settings ("Produto do resíduo da limpeza": an existing product measured in kg); a grain product with no residue product generates no residue, and the ticket screen says "Resíduo não lançado: defina o produto do resíduo de {produto}."
- **AC-18** [pending Q-9, Q-10 (a)] Given an inbound ticket of corn with net weight 34.300 kg and a discount of 600,0 kg on a code marked "Impureza", when it is posted, then the depositor's balance gets the final weight (as today) and, in the same transaction, the company's own stock of the residue product gets 600,0 kg (origin the ticket); the ticket shows "Resíduo gerado: 600,0 kg de {resíduo}". A moisture discount, or any discount not marked "Impureza", generates no residue.
- **AC-19** [pending Q-12] Given an inbound ticket of a service client (Porto Cereais), then its impurity goes to the company's own stock as in AC-18 (option (a)).
- **AC-20** [pending Q-13 (a)] Given a posted inbound ticket whose residue was already sold, when it is reverted (to correct it, or by the scale's resend), then the residue entry is reversed with it, even if the company's residue balance goes below zero; that balance shows "Saldo negativo" and the notice of [negative-producer-balance](negative-producer-balance.md) AC-19 counts it, until the repost or an entry covers it.
- **AC-21** Given a ticket corrected at the scale or by hand with a different impurity discount, then after its repost the residue entry follows the new discount (the reverted one gone, the new one posted).
- **AC-22** [existing, with AC-3] Given an outbound residue ticket whose `Producer` alias is `own_stock` and a buyer, then it is a sale out of the company's residue balance; a residue ticket with a partner as `Producer` leaves that partner's balance, as any product (the data fixes correct the past ones, DF-7).
- **AC-23** Given residue entries, then they appear in the movements list as "Resíduo da limpeza", in the company export, and in the residue product's balance; they create no title in `finance`.

### 4. Split loads, over-delivery, per-branch invoicing (referenced)

- **AC-24** Given one outbound ticket delivered under several sale contracts, then it is split by quantity without repeating the ticket as [sale-allocations](sale-allocations.md) (#121) specifies (AC-1 to AC-33 there), and on the purchase side as [purchase-split](purchase-split.md) (#130) specifies; a ticket carrying grain of **several owners** is a separate backlog item, written only when a real case shows up (Q-15 (b), user 2026-12-11).
- **AC-25** [decided 2026-12-11, Q-14 (b)] Given an allocation that would take a sale contract above its quantity (CTR1251 at 117% in production), then #121 AC-11 applies as decided on 2026-12-01: the screen warns, saves only after the user confirms, and marks the contract "Acima do contrato"; the split screen also suggests sending the excess to the next contract in order (#121 AC-27a). Allocations already above their contract stay as they are. CTR2610 is no example here: it is the company's sale contract 006/2026 (Cevamix), whose deal belongs to Marco Filho, not the company (user, 2026-12-11; #121 AC-34), with 0 delivered on it in production.
- **AC-25a** Given Frangos Pioneiro with units in Ribeirão do Pinhal, Joaquim Távora and Cambará under one contract, then each load's NF-e goes to the unit chosen and the contract stays the partner's, as #124 specifies; how the payment follows the unit is [pending Q-16].

### 5. Service price table and charge per ticket (S6, S7)

- **AC-26** [pending Q-17 (a)] Given Porto Cereais, when the office registers its price table "Limpeza de soja: R$ 3,00 por saca" (a service contract of #84 with a `per_sack` cleaning line, an open-ended period and the mode "Cobrança automática por ticket"), then no price exists in code or seed ([service-contracts](service-contracts.md) AC-3) and every rule of #84 not changed here still holds.
- **AC-27** [pending Q-18 (a)] Given that table, when an inbound soy ticket of Porto Cereais is posted, then one receivable from Porto is created: "Limpeza de Soja · ticket {código} em {dd/mm/aaaa}", value = sacas of the billing basis [pending Q-19] × R$ 3,00, half up to the cent, due per the table's terms. With the user's totals, intake 27.490 sc gives R$ 82.470,00 (option (a)); charging on shipment, 24.694 sc, would give R$ 74.082,00 (option (b)).
- **AC-28** Given a charged ticket reverted, then its unsettled receivable is removed; a receivable with a settlement stays and the ticket is flagged "Ticket alterado depois da cobrança" for the office, as #84 AC-17 does for statements; the repost creates a new charge.
- **AC-29** [pending Q-21 (a)] Given a withdrawal of Porto Cereais of the serviced product, then the withdrawal fee follows #84 W1 (waived up to the measured quantity), unchanged.
- **AC-30** [pending Q-20 (a)] Given Porto Cereais with open charges R$ 300,00 (due 01/11), R$ 450,00 (due 08/11) and R$ 600,00 (due 15/11), when finance chooses "Receber do cliente" with R$ 900,00 and an account, then the preview shows R$ 300,00 and R$ 450,00 settled and R$ 150,00 on the third (R$ 450,00 still open), oldest due date first (then oldest ticket); on confirm, one settlement per installment is created in one transaction ([titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement)); an amount above everything open is refused: "O valor passa do total em aberto ({total})."
- **AC-31** Given such a receipt, then reversing any of its settlements reverses all of them together (one receipt, one undo), audited.

### 6. Data fixes (operational, DF)

Each fix is a separate, user-approved run, never a migration or SQL write.

- **AC-32** Given any data fix, then it runs only after (1) the scale import is fixed, (2) the user answered its question, (3) a read-only preview listing every ticket, movement and title it changes, with the balances before and after, was shown to the user, and (4) the user said OK for that fix. Nothing is deleted: a wrong movement is reversed and a new one registered, through the usecases, audited with the reason "Ajuste da conciliação com a planilha de {data}". ([production data](../../../backend/docs/production-data.md))
- **AC-33** Given a month the fix touches, then it runs before that month is closed (period close, spec in parallel), or through a reopen authorized by the user; a closed month is never changed silently.
- **AC-34** Given a fix run, then the preview's "after" equals the result: each affected balance and the per-product totals are compared with the spreadsheet figure the user gave, and differences are reported, not adjusted.
- **AC-35** Given a fix that reverts a ticket whose withdrawal or sale title has a settlement, then it stops for that ticket and lists it for the user (as [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5, marks it `Reverted`).

| # | Fix | How (after the user's answer and OK) | Question |
|---|---|---|---|
| DF-1 | ~549 sc of corn between the company's own stock and P1 (32.947,35 kg on the company's side, 32.939,76 kg on P1's: 7,59 kg apart, to explain in the preview) | revert, correct and repost the tickets or purchases under the wrong owner, or one `Correction` transfer, per the user's answer | Q-22 |
| DF-2 | P2's 2,85 sc | per the user's check | Q-22 |
| DF-3 | Porto's soy split between "sem safra" and "Soja verão 2026/27" | one `Correction` transfer of the same owner into one harvest | Q-24 |
| DF-4 | Porto's outbound loads under Modo Agrologística (−1.280.300 kg) | per ticket: revert, correct `Producer` to Porto (and `Carrier` to Modo), repost (AC-4); Modo's withdrawals cancel, Porto's are created with the W1 waiver | Q-1 |
| DF-5 | P3's −3 sc of soy (a seed sale) | revert, correct `Producer` to `own_stock` and `Customer` to P3, repost: a sale from the company's stock at the price the user gives | Q-25 |
| DF-6 | Leftovers of 0,1 to 10 kg | one `Correction` transfer per balance to the company's own stock, no money | Q-26 |
| DF-7 | Negative residue balances and residue tickets under partners | per Q-27 | Q-27 |
| ~~DF-8~~ | S1's −3.006 sc | **dropped** (Q-23 (b), user 2026-12-11): all of it is real debt; no `Entry`, no opening adjustment; it stays a grain debt as the system shows it | Q-23 |

## Out of scope

- The storage fee and the technical loss (quebra técnica) ([inventory Pending](../../../backend/crates/inventory/CLAUDE.md), item 1).
- NFS-e for the cleaning charge (#86).
- A credit limit or interest on grain debts; WhatsApp to the producer.
- Recording the cleaning operation itself (machine, hours, yield measured): residue comes from the scale's impurity discount only.
- The sócio current account: [partner-current-account](partner-current-account.md) (#128).
- One ticket with grain of several owners (Q-15 (b)): a separate item when a real case shows up.

## Open questions (Q-n: question | Recommended | Options)

1. **Q-1** Owner vs destination (rule 1): an outbound load of a depositor's grain leaves the depositor; buyer and carrier are destination and carrier, never owner? | Recommended: yes (it is what the scale's roles already mean; F6 is a wrong participant) | Options: yes / no.
2. **Q-2** How to stop a carrier or buyer becoming the owner at the scale | Recommended: (a) (deterministic, no guessing, the clerk fixes it before it reaches the stock) | Options: (a) mark the alias "Não é depositante", its outbound tickets wait for a correction (AC-3) / (b) post, then warn when the owner had no balance of the product / (c) no check, fix by correction.
3. **Q-3** Pay a debt with the next delivery (2b) | Recommended: (a) (the producer may want to sell that delivery) | Options: (a) an action the clerk confirms, any harvest (AC-14) / (b) automatic on every delivery / (c) not allowed.
4. **Q-4** Who may waive (2c) | Recommended: (a) | Options: (a) the company's owner only, reason mandatory / (b) a new permission any role may get.
5. **Q-5** How the waived loss is valued | Recommended: (a) (grain has no cost in `inventory`; no title is needed) | Options: (a) quantity plus the day's lousa recorded as reference value, in a report / (b) an expense entry in `finance` at the lousa.
6. **Q-6** Charging or waiving when the company's own stock lacks the grain (S1's 3.006 sc vs ~1.329 sc of own corn) | Recommended: (a) (keeps "physical stock adds up"; F1 shows missing history must be fixed first) | Options: (a) refuse (AC-10) / (b) let the company's own stock go negative for this action.
7. ~~**Q-7** The sócio S1 (2d)~~ Answered by the user's D-7 of 2026-12-10 in #128: (b), the sócio current account; see AC-15.
8. **Q-8** Permission to charge a debt | Recommended: (a) (a charge is a `Sale` transfer, already `movement:create`) | Options: (a) `movement:create` / (b) a new `grain_debt:charge` / (c) owner only.
9. **Q-9** Residue (rule 3): the impurity discount becomes residue in the company's stock? Note: the withdrawal fee (and #98's cleaning rate by impurity) already pays the cleaning, so the company would keep both | Recommended: yes | Options: yes / no.
10. **Q-10** How much residue | Recommended: (a), adjusted by a `Loss` at each physical count | Options: (a) 100% of the impurity weight / (b) a yield % per product.
11. **Q-11** Which product receives it | Recommended: (a) | Options: (a) one existing product per grain product, chosen in the settings (AC-17) / (b) a fixed "Resíduo de {cultura}" product the system creates.
12. **Q-12** A service client's impurity (Porto) | Recommended: (a) (matches #84: the client's balance already takes the final weight) | Options: (a) the company's / (b) the client's.
13. **Q-13** Reverting a ticket whose residue was already sold | Recommended: (a) (a correction usually reposts at once) | Options: (a) the residue balance may go negative on that reversal only (AC-20) / (b) refuse the revert until the residue is covered.
14. ~~**Q-14** Over-delivery (rule 4)~~ Decided by the user 2026-12-11: (b), keep #121 decision 4 (allowed with confirmation, "Acima do contrato"), and the split screen suggests the excess to the next contract (AC-25). Rejected: (a) refuse.
15. ~~**Q-15** One ticket with grain of several owners~~ Decided by the user 2026-12-11: (b), a separate backlog item, only when a real case shows up. Rejected: (a) in #121 part 2; (c).
16. **Q-16** "Payment per branch" (rule 5) | Recommended: (a) (one debtor per legal person, as #124 decided) | Options: (a) the debtor stays the partner; receivables show and filter by branch (#124 AC-28, AC-33) / (b) each branch is its own debtor.
17. **Q-17** "Service without contract" (rule 6) | Recommended: (a) (reuses statements, waiver, permissions and screens already built) | Options: (a) a #84 service contract as the price table, with an open-ended period and automatic billing per ticket / (b) a new price-table record per partner, apart from #84.
18. **Q-18** Charge Porto's cleaning on intake or on shipment | Recommended: (a) (cleaning happens at intake; the 2.796 sc still stored were already cleaned; #84 bills inbound tickets) | Options: (a) intake, R$ 82.470,00 / (b) shipment, R$ 74.082,00.
19. **Q-19** Weight billed per ticket | Recommended: (a) (#84's default, `net_before_discounts`) | Options: (a) net before discounts / (b) final weight.
20. **Q-20** Scope of "Receber do cliente" | Recommended: (a) | Options: (a) the client's open service charges / (b) every open receivable of the partner.
21. **Q-21** Porto's withdrawal fee with a charge per ticket | Recommended: (a) | Options: (a) keep #84 W1 (waived up to the measured quantity) / (b) always charged.
22. **Q-22** DF-1 and DF-2: who owns the ~549 sc (P1 or the company), and P2's 2,85 sc | Recommended: — (the user's data) | Options: the user's answer.
23. ~~**Q-23** S1's −3.006 sc~~ Decided by the user 2026-12-11: (b), all of it is real debt (he sold corn he didn't have and delivered the company's corn to fulfil that sale); the system's number is used as is, DF-8 drops. Rejected: (a) an opening quantity.
24. **Q-24** Porto's harvest | Recommended: (a) if all its tickets fall in that harvest's dates | Options: (a) everything into "Soja verão 2026/27" / (b) leave the split.
25. **Q-25** P3's seed sale | Recommended: (a) | Options: (a) a sale of the seed product (the user names the product and price) / (b) a sale of soy grain at the lousa.
26. **Q-26** Rounding leftovers | Recommended: (a) for balances up to 10 kg, listed in the preview | Options: (a) move them to the company's stock with no money / (b) leave them.
27. **Q-27** Past residue negatives | Recommended: (a) | Options: (a) one adjustment per residue balance to the physical count / (b) back-fill residue entries from past impurity discounts.

## Contradictions with existing docs

| # | Where | Today | This request |
|---|---|---|---|
| C-1 | [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 3; [negative-producer-balance](negative-producer-balance.md) AC-8 | covering a negative is priced automatically at the lousa plus `withdrawal_markup_per_sack` | the user types the price; lousa only a suggestion; no markup (AC-8) |
| C-2 | [inventory index](../../../backend/crates/inventory/CLAUDE.md), Stock and owners | the company's own stock never goes negative | a charge or waiver larger than own stock (Q-6); a residue reversal (Q-13) |
| C-3 | [service-contracts](service-contracts.md) (#84, built) | a contract with a period; billing by statements the clerk chooses; no multi-title payment | "without contract", a charge per ticket, payments oldest first (Q-17, Q-20) |
| C-4 | [sale-allocations](sale-allocations.md) AC-11 (decision 4) | above the contract allowed with confirmation | settled 2026-12-11: AC-11 kept, the excess suggested to the next contract (Q-14 (b)) |
| C-5 | #124 spec AC-28, AC-33 | the debtor is the partner | "payment per branch" (Q-16) |
| C-6 | every doc | no sócio current account | settled: #128 specifies it (D-7); the charge mechanism of AC-8 vs #128's conversion is for the Architect (AC-15, #128 C-6) |
| C-7 | [drying-cleaning-fee-table](drying-cleaning-fee-table.md) (#98) and the withdrawal fee | cleaning is paid by a fee | the company would also keep the residue (Q-9 note) |
| C-8 | [negative-producer-balance](negative-producer-balance.md) AC-10 | "a producer with a negative balance cannot sell, be bought from or withdraw more" | contradicts that spec's own AC-1 and ADR 0013 as built (tickets always post); grain debts follow what is built |
| C-9 | [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md) AC-2 | a negative lands in the current harvest | a delivery in a newer harvest doesn't net it; AC-14 needs a transfer |
| C-10 | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock); `TicketStockRequested` | one ticket posts one line of one owner | residue adds a second line (the company's own stock, another product): an event and movement change for the Architect |
| C-11 | the task | "#121 part 2" | no part 2 is written in #121's spec or the backlog |

## Ready for

Blocked by the questions. After the answers: the PO writes the rules into the `inventory`, `weighing` and `finance` docs; the Software Architect for C-10 (the residue line), the debt waiver's `TransferPurpose`, and the per-ticket service charge; `ux-ui-designer` for "Dívidas de grão", the charge and waiver dialogs, the "Não é depositante" mark, and "Receber do cliente"; then `backend-dev` per slice. The data fixes run only with the user's OK per fix.
