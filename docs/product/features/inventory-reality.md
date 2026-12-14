# Inventory matches reality (owner vs destination, grain debts, cleaning residue, split loads, per-branch invoicing, service price tables)

**Status:** specified, revision 2 (2026-12-14, America/Sao_Paulo): the user's answers of 2026-12-14 (evening; `docs/delivery/decisions.md`, groups G and E) are in; every slice is decided except S6 (Q-18, asked again); the data fixes wait for the user's figures (Q-22, Q-25, Q-27) and a read-only check (Q-24, Q-28) · **Backlog:** #127 · **Track:** Full (money, stock ledger, events, production data) · **Modules:** `inventory` (owners, grain debts, residue, corrections), `weighing` (owner of an outbound ticket, the impurity mark, the residue line of a ticket), `finance` (the debt's charge and waiver, service charges per ticket, a payment spread over open charges, over-delivery), `party` (only through #124), frontend · **Company kinds:** `GrainMerchant` for the service price table and the residue; both kinds for grain debts and owner vs destination (any company that stores partners' grain) · **Input:** the read-only comparison of production with the user's control spreadsheet (2026-12-10) and the user's target model of the same day, relayed by the Maestro.

**Rules linked, not copied:** [inventory index](../../../backend/crates/inventory/CLAUDE.md) (Stock and owners), [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (Negative balances), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [weighing, tickets](../../../backend/crates/weighing/docs/tickets.md) (Discount), [weighing, linking](../../../backend/crates/weighing/docs/linking.md) (DiscountAlias), [weighing, corrections](../../../backend/crates/weighing/docs/corrections.md), [finance, stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), [finance, titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md), [finance, withdrawal and the fee table](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal). Related specs: [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013), [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md) (#99), [sale-allocations](sale-allocations.md) (#121), [service-contracts](service-contracts.md) (#84), [drying-cleaning-fee-table](drying-cleaning-fee-table.md) (#98), partner establishments (#124, spec in progress), the period close (spec in progress in parallel).

Labels: **[decided]** the user said it (date in the Decisions table) · **[pending Q-n]** recommended, waits for the user · **[proposal]** the PO's, to confirm · **[existing]** already the rule.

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
| F6 | Porto Cereais soy (cleaning service): inbound under Porto, split between "sem safra" and "Soja verão 2026/27" (both wrong: soy received in November 2026 is Soja verão 2025/26, user 2026-12-14, Q-24); outbound loads recorded with Modo Agrologística LTDA as the **owner** (−1.280.300 kg), so Porto's balance never goes down. Real totals: 27.490 sc in, 24.694 sc out, 2.796 sc balance | the scale's `Producer` participant was the carrier, and the owner is always the `Producer` participant ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock)) |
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
| 1 | Owner vs destination: an outbound load of third-party grain leaves the **depositor's** balance; the buyer and the carrier (Granosul, Induspar, Modo) are its destination and carrier, never its owner. A sale leaves the company's stock with the buyer as destination | [decided 2026-12-14: Q-1 yes, Q-2 (a)] |
| 2 | A negative balance is acceptable: it is a **grain debt** not yet charged, with status open, charged or waived ("deixar de cobrar"). Waiving turns the difference into a company loss, with a mandatory reason and who authorized it. Physical stock must still add up. When charging, the user sets the price per saca (S1: R$ 60,00/sc); the day's lousa may be shown as a suggestion. **"Não cobrar" at launch** (user, 2026-12-11): every charge or debt (quirera, fees, grain debt) offers "Não cobrar" when it is launched, recorded with who decided and the reason, the same mechanism as "Deixar de cobrar" ([partner-current-account](partner-current-account.md) E-12 and C-11, on `agent/po-socio`). **And on the charge itself after it is created** (user, 2026-12-11, note for the Architect): the withdrawal fee and the grain debt are created automatically, so "Não cobrar" is always available on the existing charge or debt, otherwise an automatic charge could never be waived. **The general "Não cobrar" (waive) on any charge or debt** (quirera, producers' grain debts, a bill one company pays for another; the Cerealista ↔ Fazenda case urgent; user 2026-12-14) is specified apart, on `agent/po-waive` (in progress): this spec references it and does not specify it | [decided]; (b) pay with a later delivery, an action the clerk confirms [decided 2026-12-14, Q-3 (a)]; (c) only the owner waives [decided 2026-12-14, Q-4 (a)]; (d) the sócio S1 settled through a sócio current account [Q-7 answered by #128 D-7, see AC-15; his debt priced at R$ 60,00/sc, user 2026-12-14] |
| 3 | Cleaning generates product: the impurity discount at intake becomes residue in the company's stock; residue sales leave from that balance | [decided 2026-12-14: Q-9 yes, Q-10 to Q-13 (a)] |
| 4 | One ticket split across contracts or owners without repeating the ticket: #121 part 2 (queued), the purchase side #130 ([purchase-split](purchase-split.md), on `agent/po-socio`). Over-delivery (CTR1251 at 117%): the split rule: fill contracts in sequence, close one and the rest goes to the next; with no next contract, allowed with a warning | [decided 2026-12-14: Q-14; Q-15 (b) of 2026-12-11; "close one" to confirm, Q-29] |
| 5 | Contract per partner; invoice and payment per branch (Frangos Pioneiro: Ribeirão do Pinhal, Joaquim Távora, Cambará) | #124; [decided 2026-12-14: Q-16 (a)] |
| 6 | Service without contract: a price table per partner (Porto Cereais R$ 3,00 per saca, soy cleaning); each ticket generates its charge; partial payments settle the oldest open charges first | [decided 2026-12-14: Q-17, Q-19 to Q-21 (a)]; intake or shipment [pending Q-18] |
| 7 | Sócios pay no storage, cleaning or drying fees; quirera may be charged to sócios (user 2026-12-14, group E; canonical in #128 [partner-current-account](partner-current-account.md), on `agent/po-socio`, and #123's fee-free withdrawals) | [decided]; here only AC-23a |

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
| S1 | **Owner vs destination**: destination and carrier shown on outbound tickets and withdrawals; the guard against a carrier or buyer as owner | AC-1 to AC-5 | — | ready (decided 2026-12-14) |
| S2 | **Grain debts: list and charge** at a typed price | AC-6 to AC-11 | — | ready; the first to build |
| S3 | **Waive a grain debt** | AC-12, AC-13 | S2; the general "Não cobrar" (`agent/po-waive`) for its record and screen | ready, aligned with the waive spec before design |
| S4 | **Pay a debt with a delivery** | AC-14, AC-15 | S2; #128 for the sócio | ready |
| S5 | **Residue from cleaning** | AC-16 to AC-23a | the Architect (C-10) | ready |
| S6 | **Service price table and a charge per ticket** | AC-26 to AC-29 | Q-18 | **blocked by Q-18** |
| S7 | **A payment spread over open charges, oldest first** | AC-30, AC-31 | S6 | ready, built after S6 |
| — | Split loads and over-delivery | AC-24, AC-25 | #121 (part 2), #130 | referenced (Q-14 decided 2026-12-14, Q-15 2026-12-11; Q-29) |
| — | Per-branch invoicing and payment | AC-25a | #124 | referenced (Q-16 (a)) |
| DF | **Data fixes** (operational) | AC-32 to AC-35, DF-1 to DF-8 | the scale import fixed; the user's figures (Q-22, Q-25, Q-27); the read-only check (Q-24, Q-28); per fix, a dry run and the user's "pode aplicar" | specified, **[blocker]** never run without the user's "pode aplicar" |

## Acceptance criteria

Quantities in the API are grams; screens show kg with the sacas of 60 kg beside. Texts users read are pt-BR.

### 1. Owner vs destination (S1)

- **AC-1** [decided Q-1] Given an outbound ticket of soy whose `Producer` participant is linked to Porto Cereais, whose `Customer` is Granosul and whose `Carrier` is Modo Agrologística, when it is posted, then Porto's balance goes down by the final weight, and Granosul's and Modo's balances don't change; the ticket and Porto's withdrawal show "Destino: Granosul" and "Transportadora: Modo Agrologística". ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock): `owner_id`, `counterparty_id`)
- **AC-2** [existing] Given an outbound ticket whose `Producer` alias is `own_stock` and whose `Customer` is a buyer, then it leaves the company's own stock and `finance` records a sale to that buyer ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 3). The same for an outbound ticket without a producer and with a buyer once #100 is built.
- **AC-3** [decided Q-2 (a)] Given a participant alias marked "Não é depositante" (a carrier's or buyer's code) by a member with `participant_alias:update` ([weighing, linking](../../../backend/crates/weighing/docs/linking.md#participantalias), `not_depositor`), when an outbound ticket arrives with that alias as its `Producer`, then it does not go to the stock: it waits in `AwaitingLinks` with the reason "Dono a confirmar" and the text "O produtor desta carga ({nome}) está marcado como transportadora ou comprador, não como dono do grão. Corrija o produtor do ticket para o depositante." until a person corrects the `Producer` participant ([weighing, corrections](../../../backend/crates/weighing/docs/corrections.md)). An inbound ticket is not affected.
- **AC-4** [existing] Given a posted outbound ticket with the wrong owner, when the clerk reverts it, corrects its `Producer` participant to the depositor, and reposts it, then the exit moves to the depositor; `finance` cancels the wrong owner's withdrawal (or marks it `Reverted` when its title has settlements) and creates the depositor's, with the service-contract waiver (#84 W1) or the fee as for any withdrawal. ([weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock); [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), steps 4 and 5)
- **AC-5** [decided Q-1, texts proposed] Given the depositor's withdrawals list and the movement's detail, then each shows its destination (the `Customer`'s name) and carrier; a withdrawal with no buyer shows "Destino: —".

### 2. Grain debts (S2 to S4)

A grain debt is a partner's balance below zero (owner × product × harvest). Its **open quantity** is the negative quantity; each charge or waiver of part of it is recorded with its status. ([stock balances, Grain debts](../../../backend/crates/inventory/docs/stock-balances.md#grain-debts-dívidas-de-grão))

- **AC-6** [decided] Given partners with negative balances, when a member with `stock_balance:read` opens "Dívidas de grão", then each negative balance is listed with the partner, product, harvest, quantity in kg and sacas, and status "Em aberto", with totals per product; the history below lists the charges ("Cobrada") and waivers ("Perdoada") already made, with who, when, the quantity and, for a charge, the price and the receivable.
- **AC-7** [proposal] Given a product, then the list shows "Estoque total no sistema" = the sum of every balance of the product in the company (the company's own, partners' positive and negative). When that sum is below zero, it warns: "O total de {produto} no sistema está negativo ({x} sc). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de cobrar ou perdoar dívidas." (finding F1)
- **AC-8** [decided: typed price, lousa as suggestion] Given an open debt of a producer who is not a sócio of 300,00 sc of corn [illustrative], when the owner or a member with `movement:create` [decided Q-8 (a)] chooses "Cobrar", types 100,00 sc and R$ 60,00 per saca (the field shows the lousa in effect today as "Lousa de hoje: R$ {preço}" and an action "Usar a lousa"; never prefilled into a charge without the user's choice), and confirms, then one `Sale` transfer of 100,00 sc from the company's own stock to the producer in the debt's harvest is registered, priced at R$ 60,00 per saca with **no** withdrawal markup, its receivable is R$ 6.000,00, the debt shows 200,00 sc "Em aberto", and the history shows the charge. A sócio's debt is charged as AC-15 says. ([stock and pricing, Pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#pricing): a sale with a typed `price_per_sack`)
- **AC-9** Given a charge, then the quantity is above 0 and at most the open quantity ("A quantidade passa da dívida em aberto: {x} sc."), the price is above 0 ("Informe o preço por saca."); without a lousa in effect the charge is still allowed, the suggestion shows "Sem lousa para hoje".
- **AC-10** [decided Q-6 (a)] Given the company's own stock of the product in that harvest below the charged quantity, then the charge is refused, nothing is written: "O estoque da companhia não tem {x} sc de {produto} em {safra} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar." (`insufficient_stock`, [inventory index](../../../backend/crates/inventory/CLAUDE.md), Stock and owners).
- **AC-11** Given a charge registered, then it is audited (the debt, quantity, price, the lousa shown, the receivable), and it is undone only by reversing its transfer ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)), which removes the unsettled receivable as any sale reversal ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5); the debt is open again for that quantity.
- **AC-12** [decided Q-4 (a), Q-5 (a)] Given an open debt, when the company's owner chooses "Deixar de cobrar", types the quantity (at most the open quantity) and a reason (required, 1 to 500 characters: "Informe o motivo para deixar de cobrar."), and confirms, then one transfer of that quantity from the company's own stock to the partner, with a new purpose "Dívida perdoada" (`DebtWaived`, [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes), which `finance` turns into no sale and no title), is registered; the debt shows the waiver with who authorized it, when, the reason, and the lousa of the day as reference value (no expense entry in `finance`); the company's own stock goes down by that quantity (the company's loss). A member who isn't the owner doesn't see the action; through the API, 403 `forbidden`. The own-stock check of AC-10 applies. The record and the dialog follow the general "Não cobrar" being specified on `agent/po-waive`; if that spec lets a role other than the owner waive, the difference goes back to the user (C-15).
- **AC-13** Given a waiver, then it is audited with the reason in `personal_fields`, and it is undone only by reversing its transfer, by the owner.
- **AC-14** [decided Q-3 (a)] Given a partner with an open debt in harvest H1 and a positive balance of the same product in another harvest H2 or sem safra (for example after a delivery), when the clerk chooses "Abater com o saldo de {safra}", types the quantity (at most both) and confirms, then one `Correction` transfer of the same owner moves it from H2 to H1 ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), `Correction`), and the history shows "Quitada com grão". A delivery into the same harvest as the debt already nets the balance with no action, and the history shows "Quitada com grão" for the part it covered.
- **AC-15** [Q-7 answered by the user's decision D-7 of 2026-12-10 in [partner-current-account](partner-current-account.md) (#128, on `agent/po-socio`)] Given the sócio S1, then his debts are listed and waived as AC-6, AC-7 and AC-12 to AC-14 say ("Deixar de cobrar" applies to a sócio too, #128 Q-21), but a charge is **not** a `Sale` transfer with a receivable: it is #128's conversion, a debit in his current account that closes the debt as `charged` (#128 AC-15 to AC-19; posted in production only after #128 P-1). Until then #128's position screen shows his debt at a reference price, posting nothing. Whether the conversion moves the company's own stock, and so meets AC-10 (S1's debt is above the company's own corn), is for the Architect (#128 C-6). His debt is priced at R$ 60,00 per saca (user, 2026-12-14, group E), the price typed at the conversion.

### 3. Residue from cleaning (S5)

Rules: [Residue from cleaning](../../../backend/crates/inventory/docs/tickets-and-purchases.md#residue-from-cleaning-resíduo-da-limpeza-quirera).

- **AC-16** [decided Q-9] Given a discount code of a scale, when a member with `discount_alias:update` marks it "Impureza", then it is kept on the `DiscountAlias` beside the `moisture` mark ([weighing, linking](../../../backend/crates/weighing/docs/linking.md#discountalias), `impurity`); a code is never both.
- **AC-17** [decided Q-11 (a)] Given a grain product (Milho, Soja), then its residue product is chosen once per company in its settings ("Produto do resíduo da limpeza": an existing product measured in kg); a grain product with no residue product generates no residue, and the ticket screen says "Resíduo não lançado: defina o produto do resíduo de {produto}."
- **AC-18** [decided Q-9, Q-10 (a)] Given an inbound ticket of corn with net weight 34.300 kg and a discount of 600,0 kg on a code marked "Impureza", when it is posted, then the depositor's balance gets the final weight (as today) and, in the same transaction, the company's own stock of the residue product gets 600,0 kg (origin the ticket); the ticket shows "Resíduo gerado: 600,0 kg de {resíduo}". A moisture discount, or any discount not marked "Impureza", generates no residue. Each physical count corrects the residue balance with a `Loss` (Q-10 (a)).
- **AC-19** [decided Q-12 (a)] Given an inbound ticket of a service client (Porto Cereais), or of a sócio, then its impurity goes to the company's own stock as in AC-18.
- **AC-20** [decided Q-13 (a)] Given a posted inbound ticket whose residue was already sold, when it is reverted (to correct it, or by the scale's resend), then the residue entry is reversed with it, even if the company's residue balance goes below zero; that balance shows "Saldo negativo" and the notice of [negative-producer-balance](negative-producer-balance.md) AC-19 counts it, until the repost or an entry covers it.
- **AC-21** Given a ticket corrected at the scale or by hand with a different impurity discount, then after its repost the residue entry follows the new discount (the reverted one gone, the new one posted).
- **AC-22** [existing, with AC-3] Given an outbound residue ticket whose `Producer` alias is `own_stock` and a buyer, then it is a sale out of the company's residue balance; a residue ticket with a partner as `Producer` leaves that partner's balance, as any product (the data fixes correct the past ones, DF-7).
- **AC-23** Given residue entries, then they appear in the movements list as "Resíduo da limpeza", in the company export, and in the residue product's balance; they create no title in `finance`.
- **AC-23a** [decided 2026-12-14, group E] Given a sócio who takes residue (quirera), then it is a sale from the company's residue balance, charged as any sale (it may be waived with the general "Não cobrar", `agent/po-waive`); the sócios' exemption covers only storage, cleaning and drying fees ([withdrawal, Sócios fee-free](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal); #128).

### 4. Split loads, over-delivery, per-branch invoicing (referenced)

- **AC-24** Given one outbound ticket delivered under several sale contracts, then it is split by quantity without repeating the ticket as [sale-allocations](sale-allocations.md) (#121) specifies (AC-1 to AC-33 there), and on the purchase side as [purchase-split](purchase-split.md) (#130) specifies; a ticket carrying grain of **several owners** is a separate backlog item, written only when a real case shows up (Q-15 (b), user 2026-12-11).
- **AC-25** [decided 2026-12-14, Q-14; replaces the 2026-12-11 wording] Given a delivery larger than what its sale contract still has (CTR1251 at 117% in production), then the split rule applies: the contracts are filled in sequence (#121's order, AC-27a: `delivery_from`, then registration), one up to its quantity, and the rest goes to the next; only when there is no next contract is the excess saved above the last one, with #121 AC-11's warning, the user's confirmation and the mark "Acima do contrato". Allocations already above their contract stay as they are. Whether the filled contract is closed by the system or flagged "Contrato completo" for the user to close (#121 Q-18, 2026-12-11) is [pending Q-29]. ([finance, Allocations of a sale](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#allocations-of-a-sale)) CTR2610 is no example here: it is the company's sale contract 006/2026 (Cevamix), whose deal belongs to Marco Filho, not the company (user, 2026-12-11; #121 AC-34), with 0 delivered on it in production.
- **AC-25a** Given Frangos Pioneiro with units in Ribeirão do Pinhal, Joaquim Távora and Cambará under one contract, then each load's NF-e goes to the unit chosen and the contract stays the partner's, as #124 specifies; the debtor stays the partner, and receivables show and filter by unit (#124 AC-28, AC-33) [decided Q-16 (a)].

### 5. Service price table and charge per ticket (S6, S7)

Rules: [service contracts, Rules](../../../backend/crates/finance/docs/service-contracts.md#rules) (automatic billing per ticket); S6 is blocked by Q-18 ([finance Pending](../../../backend/crates/finance/CLAUDE.md), item 3).

- **AC-26** [decided Q-17 (a)] Given Porto Cereais, when the office registers its price table "Limpeza de soja: R$ 3,00 por saca" (a service contract of #84 with a `per_sack` cleaning line, an open-ended period and the mode "Cobrança automática por ticket"), then no price exists in code or seed ([service-contracts](service-contracts.md) AC-3) and every rule of #84 not changed here still holds.
- **AC-27** [pending Q-18; Q-19 (a) decided] Given that table, when an inbound soy ticket of Porto Cereais is posted (if Q-18 is (a); an outbound one if (b)), then one receivable from Porto is created: "Limpeza de Soja · ticket {código} em {dd/mm/aaaa}", value = sacas of the net weight before discounts × R$ 3,00, half up to the cent, due per the table's terms. With the user's totals, intake 27.490 sc gives R$ 82.470,00 (option (a)); charging on shipment, 24.694 sc, would give R$ 74.082,00 (option (b)).
- **AC-28** Given a charged ticket reverted, then its unsettled receivable is removed; a receivable with a settlement stays and the ticket is flagged "Ticket alterado depois da cobrança" for the office, as #84 AC-17 does for statements; the repost creates a new charge.
- **AC-29** [decided Q-21 (a)] Given a withdrawal of Porto Cereais of the serviced product, then the withdrawal fee follows #84 W1 (waived up to the measured quantity), unchanged.
- **AC-30** [decided Q-20 (a); the permission, owner or `settlement:create`, is a proposal] Given Porto Cereais with open charges R$ 300,00 (due 01/11), R$ 450,00 (due 08/11) and R$ 600,00 (due 15/11), when finance chooses "Receber do cliente" with R$ 900,00 and an account, then the preview shows R$ 300,00 and R$ 450,00 settled and R$ 150,00 on the third (R$ 450,00 still open), oldest due date first (then oldest ticket); on confirm, one settlement per installment is created in one transaction ([titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement)); an amount above everything open is refused: "O valor passa do total em aberto ({total})."
- **AC-31** Given such a receipt, then reversing any of its settlements reverses all of them together (one receipt, one undo), audited.

### 6. Data fixes (operational, DF)

Each fix is a separate, user-approved run, never a migration or SQL write.

- **AC-32** Given any data fix, then it runs only after (1) the scale import is fixed, (2) the user answered its question and gave its figures, (3) a read-only dry run listing every ticket, movement and title it changes, with the balances before and after, was shown to the user, and (4) the user said "pode aplicar" for that fix. Nothing is deleted: a wrong movement is reversed and a new one registered, through the usecases, audited with the reason "Ajuste da conciliação com a planilha de {data}". ([production data](../../../backend/docs/production-data.md))
- **AC-33** Given a month the fix touches, then it runs before that month is closed (period close, spec in parallel), or through a reopen authorized by the user; a closed month is never changed silently.
- **AC-34** Given a fix run, then the preview's "after" equals the result: each affected balance and the per-product totals are compared with the spreadsheet figure the user gave, and differences are reported, not adjusted.
- **AC-35** Given a fix that reverts a ticket whose withdrawal or sale title has a settlement, then it stops for that ticket and lists it for the user (as [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5, marks it `Reverted`).

| # | Fix | How (after the user's answer and OK) | Question |
|---|---|---|---|
| DF-1 | ~549 sc of corn between the company's own stock and P1 (32.947,35 kg on the company's side, 32.939,76 kg on P1's: 7,59 kg apart, to explain in the dry run) | revert, correct and repost the tickets or purchases under the wrong owner, or one `Correction` transfer, per the user's answer | **waits for the user:** Q-22 |
| DF-2 | P2's 2,85 sc | per the user's check | **waits for the user:** Q-22 |
| DF-3 | Porto's soy split between "sem safra" and "Soja verão 2026/27" | after the read-only check of Q-24 (each ticket's date and harvest; the periods of Soja verão 2025/26 and 2026/27 in production): one `Correction` transfer of the same owner per balance into **Soja verão 2025/26** (user, 2026-12-14: soy received in November 2026 is 2025/26; 2026/27 isn't harvested yet). Other owners' soy posted to 2026/27 after its start is listed in the same check, for the user (Q-28) | Q-24 decided; Q-28 |
| DF-4 | Porto's outbound loads under Modo Agrologística (−1.280.300 kg) | per ticket: revert, correct `Producer` to Porto (and `Carrier` to Modo), repost (AC-4); Modo's withdrawals cancel, Porto's are created with the W1 waiver | Q-1 decided |
| DF-5 | P3's −3 sc of soy (a seed sale) | revert, correct `Producer` to `own_stock` and `Customer` to P3, repost: a sale of the seed product (not soy grain) at the price the user gives | Q-25 (a) decided; **waits for the user:** the product and the price |
| DF-6 | Leftovers up to 10 kg | one `Correction` transfer per balance to the company's own stock, no money, each listed in the dry run; above 10 kg nothing moves | Q-26 (a) decided |
| DF-7 | Negative residue balances and residue tickets under partners | one adjustment per residue balance to the physical count; no back-fill of past residue entries | Q-27 (a) decided; **waits for the user:** the physical count per residue product |
| ~~DF-8~~ | S1's −3.006 sc | **dropped** (Q-23 (b), user 2026-12-11): all of it is real debt; no `Entry`, no opening adjustment; it stays a grain debt as the system shows it (to reconfirm: C-12) | Q-23 |

## Out of scope

- The storage fee and the technical loss (quebra técnica) ([inventory Pending](../../../backend/crates/inventory/CLAUDE.md), item 1).
- NFS-e for the cleaning charge (#86).
- A credit limit or interest on grain debts; WhatsApp to the producer.
- Recording the cleaning operation itself (machine, hours, yield measured): residue comes from the scale's impurity discount only.
- The sócio current account: [partner-current-account](partner-current-account.md) (#128).
- One ticket with grain of several owners (Q-15 (b)): a separate item when a real case shows up.

## Decisions

The user's answers of 2026-12-14 (evening; `docs/delivery/decisions.md`, group G = this spec's Q-n, and group E), earlier ones kept.

| # | Question | Decision | Date | Rejected | Written in |
|---|---|---|---|---|---|
| Q-1 | Owner vs destination | yes: the depositor's balance goes down; buyer and carrier are destination and carrier, never owner | 2026-12-14 | no | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock) |
| Q-2 | Guard at the scale | (a) the alias mark "Não é depositante"; its outbound tickets wait in `AwaitingLinks` for a correction (AC-3) | 2026-12-14 | (b) post and warn; (c) no check | [weighing, linking](../../../backend/crates/weighing/docs/linking.md#participantalias) |
| Q-3 | Pay a debt with a delivery | (a) an action the clerk confirms, any harvest (AC-14) | 2026-12-14 | (b) automatic; (c) not allowed | [stock balances, Grain debts](../../../backend/crates/inventory/docs/stock-balances.md#grain-debts-dívidas-de-grão) |
| Q-4 | Who waives | (a) the company's owner only, reason mandatory | 2026-12-14 | (b) a new permission | same |
| Q-5 | Value of the waived loss | (a) quantity plus the day's lousa as reference value, in a report; no expense entry | 2026-12-14 | (b) an expense in `finance` | same; [transfers](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes) |
| Q-6 | Own stock short | (a) refuse (AC-10) | 2026-12-14 | (b) own stock negative | same |
| Q-7 | The sócio S1 | the sócio current account (#128 D-7); debt priced at R$ 60,00/sc | 2026-12-10, 2026-12-14 | a common receivable | #128 |
| Q-8 | Permission to charge | (a) owner or `movement:create` | 2026-12-14 | (b) new permission; (c) owner only | same |
| Q-9 | Residue | yes: the impurity discount becomes residue in the company's stock (the company keeps both the fee and the residue) | 2026-12-14 | no | [Residue from cleaning](../../../backend/crates/inventory/docs/tickets-and-purchases.md#residue-from-cleaning-resíduo-da-limpeza-quirera); [linking](../../../backend/crates/weighing/docs/linking.md#discountalias) |
| Q-10 | How much | (a) 100% of the impurity weight, corrected by a `Loss` at each physical count | 2026-12-14 | (b) a yield % | same |
| Q-11 | Which product | (a) an existing product per grain product, chosen in the settings | 2026-12-14 | (b) a product the system creates | same |
| Q-12 | A service client's impurity | (a) the company's | 2026-12-14 | (b) the client's | same |
| Q-13 | Reverting a ticket whose residue was sold | (a) the company's residue balance may go negative on that reversal only | 2026-12-14 | (b) refuse the revert | same; [inventory index](../../../backend/crates/inventory/CLAUDE.md) |
| Q-14 | Over-delivery | the split rule: fill contracts in sequence, close one and the rest goes to the next; with no next contract, allow with a warning (AC-25). Replaces the 2026-12-11 wording ("suggest the excess") | 2026-12-14 | refuse over-delivery | [finance, Allocations of a sale](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#allocations-of-a-sale) |
| Q-15 | Several owners in one ticket | (b) a separate item when a real case shows up | 2026-12-11 | (a) in #121 part 2; (c) | — |
| Q-16 | Payment per branch | (a) the debtor stays the partner; receivables show and filter by unit (#124) | 2026-12-14 | (b) each unit a debtor | #124 |
| Q-17 | Service without contract | (a) a #84 service contract as the price table, open-ended, automatic billing per ticket | 2026-12-14 | (b) a new price-table record | [service contracts, Rules](../../../backend/crates/finance/docs/service-contracts.md#rules) |
| Q-19 | Weight billed | (a) net before discounts | 2026-12-14 | (b) final weight | same |
| Q-20 | "Receber do cliente" | (a) the client's open service charges, oldest first | 2026-12-14 | (b) every open receivable | [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement-1) |
| Q-21 | Porto's withdrawal fee | (a) keep #84 W1 | 2026-12-14 | (b) always charged | [service contracts](../../../backend/crates/finance/docs/service-contracts.md#rules) |
| Q-23 | S1's −3.006 sc | (b) all real debt; DF-8 dropped (see C-12) | 2026-12-11 | (a) an opening quantity | — |
| Q-24 | Porto's harvest | **Soja verão 2025/26**, not 2026/27 (soy received in November 2026; 2026/27 not harvested yet); confirm the harvest in the data (DF-3) | 2026-12-14 | everything into 2026/27; leave the split | DF-3 |
| Q-25 | P3's seed sale | (a) a sale of the seed product; the user names product and price | 2026-12-14 | (b) soy grain at the lousa | DF-5 |
| Q-26 | Rounding leftovers | (a) up to 10 kg to the company's stock, no money, listed in the dry run | 2026-12-14 | (b) leave them | DF-6 |
| Q-27 | Past residue negatives | (a) one adjustment per residue balance to the physical count | 2026-12-14 | (b) back-fill | DF-7 |
| E | Sócios and fees | sócios pay no storage, cleaning or drying fees; quirera may be charged to sócios (AC-23a) | 2026-12-14 | — | #128, #123 (canonical); [Residue from cleaning](../../../backend/crates/inventory/docs/tickets-and-purchases.md#residue-from-cleaning-resíduo-da-limpeza-quirera) |
| new | "Não cobrar" on every charge or debt | specified apart on `agent/po-waive`; referenced here (rule 2, AC-12, AC-23a) | 2026-12-14 | — | the waive spec |

## Open questions (Q-n: question | Recommended | Options)

1. **Q-18** (asked again 2026-12-14, not answered) Charge Porto's cleaning on intake or on shipment | Recommended: (a) (cleaning happens at intake; the 2.796 sc still stored were already cleaned; #84 bills inbound tickets) | Options: (a) intake, 27.490 sc, R$ 82.470,00 / (b) shipment, 24.694 sc, R$ 74.082,00. Blocks S6 and S7 ([finance Pending](../../../backend/crates/finance/CLAUDE.md), item 3).
2. **Q-22** (the user's data) DF-1 and DF-2: who owns the ~549 sc (P1 or the company), and P2's 2,85 sc | Options: the user's answer.
3. **Q-25 data** The seed product and its price for P3's −3 sc (DF-5).
4. **Q-27 data** The physical count of each residue product (DF-7).
5. **Q-28** (new, from Q-24) Why soy received in November 2026 fell into "Soja verão 2026/27": an inbound ticket goes to the harvest whose period contains its date ([products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md#harvests)), so if 2026/27's period starts before its harvest, every old-crop soy received now lands there | Recommended: (a) (the cause, not the symptom; the clerk already can pick another harvest for an exception) | Options: (a) set Soja verão 2026/27's start to when its harvest begins (the user gives the date; changing dates moves no stock, DF-3 moves what is already there) / (b) keep the dates and pick 2025/26 by hand on each ticket / (c) leave it to #99's FIFO (outbound only, does not fix inbound).
6. **Q-29** (from Q-14) "Close one and the rest goes to the next": does the system close the filled contract, or flag it "Contrato completo" for the user to close (#121 Q-18, decided 2026-12-11), and is the excess moved to the next contract automatically or proposed in the split editor for the user to confirm (#121 AC-27a) | Recommended: keep #121's: flag and user closes; the editor fills in sequence and the user confirms (a closed contract can't take a correction without a reopen) | Options: as recommended / close automatically and move automatically.

## Contradictions with existing docs

| # | Where | Today | This request |
|---|---|---|---|
| C-1 | [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 3; [negative-producer-balance](negative-producer-balance.md) AC-8 | covering a negative is priced automatically at the lousa plus `withdrawal_markup_per_sack` | settled: a "Cobrar" carries the typed price, no markup (step 3 updated); the automatic markup sale stays for the other `Sale` transfers |
| C-2 | [inventory index](../../../backend/crates/inventory/CLAUDE.md), Stock and owners | the company's own stock never goes negative | settled: charges and waivers refused when short (Q-6 (a)); the residue reversal is the one exception (Q-13 (a), index updated) |
| C-3 | [service-contracts](service-contracts.md) (#84, built) | a contract with a period; billing by statements the clerk chooses; no multi-title payment | settled: the per-ticket mode is a #84 contract (Q-17 (a)); "Receber do cliente" added (Q-20 (a)); the mode waits for Q-18 |
| C-4 | [sale-allocations](sale-allocations.md) AC-11, AC-27a, Q-18 (on `agent/po-socio`) | above the contract allowed with confirmation; the editor suggests filling in order; a filled contract flagged, closed by the user | the 2026-12-14 split rule (Q-14) matches it except, possibly, "close one" (Q-29); #121's owner updates its spec once Q-29 is answered |
| C-5 | #124 spec AC-28, AC-33 | the debtor is the partner | settled: Q-16 (a) |
| C-6 | every doc | no sócio current account | settled: #128 specifies it (D-7); the charge mechanism of AC-8 vs #128's conversion is for the Architect (AC-15, #128 C-6) |
| C-7 | [drying-cleaning-fee-table](drying-cleaning-fee-table.md) (#98) and the withdrawal fee | cleaning is paid by a fee | settled: the user accepted that the company keeps both (Q-9 yes) |
| C-8 | [negative-producer-balance](negative-producer-balance.md) AC-10 | "a producer with a negative balance cannot sell, be bought from or withdraw more" | contradicts that spec's own AC-1 and ADR 0013 as built (tickets always post); grain debts follow what is built |
| C-9 | [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md) AC-2 | a negative lands in the current harvest | a delivery in a newer harvest doesn't net it; AC-14 needs a transfer |
| C-10 | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock); `TicketStockRequested` | one ticket posts one line of one owner | residue adds a second line (the company's own stock, another product): an event and movement change for the Architect |
| C-11 | the task | "#121 part 2" | no part 2 is written in #121's spec or the backlog |
| C-12 | Q-23 here (decided (b) 2026-12-11, all real debt) | the 2026-12-10 question list recommended (a), "you inform the initial quantity"; the 2026-12-14 "as recommended" could be read as (a) | kept (b), the user's explicit later answer; to reconfirm with the user (no fix runs either way: DF-8 stays dropped) |
| C-13 | [products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md#harvests) | an inbound ticket takes the harvest whose period contains its date | soy received in November 2026 is 2025/26 (Q-24); Q-28 |
| C-14 | [service-contracts](service-contracts.md) Q-6/W1 and #123 fee-free | a sócio's withdrawal fee-free only while `shareholder_withdrawals_fee_free` is on (a setting the owner turns on) | "sócios pay no storage, cleaning or drying fees" (group E) reads as always; canonical owner #128 (`agent/po-socio`) checks it |
| C-15 | the general "Não cobrar" (`agent/po-waive`, in progress) | not yet written | AC-12 keeps "owner only" (Q-4 (a)) and a stock movement; if the waive spec sets another role or no stock movement for grain debts, the PO of `agent/po-waive` and this one align before design |

## Ready for

- **Software Architect** now: C-10 (the residue line on a ticket's movement and `TicketStockRequested`), the `DebtWaived` purpose and its reversal, the `not_depositor` and `impurity` marks, the residue-product setting, the typed-price `Sale` transfer of a charge, and "Receber do cliente" (one receipt, many settlements).
- **ux-ui-designer** in parallel: "Dívidas de grão" with the charge, waiver and "Abater com o saldo" dialogs (S2 to S4, aligned with the waive spec's "Não cobrar"), the "Não é depositante" and "Impureza" marks, "Destino"/"Transportadora" on tickets and withdrawals, the residue product setting.
- **backend-dev** per slice after the Architect: S2 first, then S1, S3, S4, S5; S6 and S7 wait for Q-18.
- **Data fixes:** a read-only check first (Q-24/Q-28: Porto's tickets, the soy harvest periods; DF-1/DF-2 figures for the user); each fix only after its dry run and the user's "pode aplicar"; DF-1, DF-2, DF-5, DF-7 wait for the user's figures.
