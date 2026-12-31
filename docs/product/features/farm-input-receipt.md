# Receive and check a farm input ("Receber e conferir o insumo")

**Status:** specified; slices 0 (the messages), 2 (the stock knows the receipt; nothing shows) and 12 (the seed's package on the product) built on 2026-12-31, and of 13 the typing by the package on the purchase form, the package kept in each purchase and its column in the export; parts 1a (the tables and reading what is missing), 1b (the export, the purges and the permission), 3a (the bill's side of an undo) and 3b (the undo with nothing received, and a receipt the stock refused), 2026-12-31, and 4 (the register's "Ainda não chegou", refused while `INPUT_RECEIPT_ACTIVE` is off), 5a (the list and the purchase without values, for who only receives; the screens come in 7b), 5b (receiving, with the excess and its reason of part 6; [ADR 0061](../../adr/0061-farm-input-receipt.md)) and 6 (closing and reopening what is missing), with no purchase that waits until the switch is on, 7a (the page of a purchase that waits), and 8a (the undo with a reason; who, when, and why) on the screens, off until 3a and 3b; 7b ("Receber", the receipts, their undo and the screens without values), 8b (closing and reopening what is missing) and 9 (the question on the form, and the delivery on the list), hidden until the server's `input_receipts_active`; 10 (the assistant: the undo of an entry says that the whole purchase goes and asks for the reason; the register's question, hidden until the same); [Q1 to Q3](#open-questions) are still the user's, and the recommended answer to each is built until he decides · **Track:** Full (money, stock, migration, permission) · **Modules:** `finance` (the purchase, its receipts, the bill), `inventory` (the entries, their undo, the seed's package), `shared_kernel` (the events between them), `mcp` and `app` (assistant, wiring), frontend; `farming` only in part 14 · **Company kinds:** farm and grain merchant · **Input:** user, 2026-12-29 and 2026-12-30; replaces the text of #107 (directive of 2026-11-26) · **Rules:** [Input purchases](../../../backend/crates/finance/docs/input-purchases.md), [the stock's entries](../../../backend/crates/inventory/docs/tickets-and-purchases.md#input-purchases), [Reversing a movement](../../../backend/crates/inventory/docs/transfers-and-reversals.md#reversing-a-movement), [Period close](../../../backend/crates/finance/docs/period-close.md), [Products](../../../backend/crates/inventory/docs/products-and-harvests.md) · Related: [period-close](period-close.md), [purchase-requests-and-quotes](purchase-requests-and-quotes.md), [reverse-manual-adjustment](reverse-manual-adjustment.md)

All names and figures here are invented. "The bill" is the conta a pagar.

## Problem

Inputs are bought months before they come. Today the whole purchase enters the stock when it is registered, with the date of the purchase. The stock shows fertilizer that is still at the supplier, an application can take it, and a load that comes short is written down nowhere.

- The **owner** pays for goods without seeing what is still to come.
- Who **receives** in the shed has no place to write what came.
- Who **controls the accounts** can't show the supplier what was missing.

A **receipt** ("recebimento") is one arrival of a purchase: a date and, for each item, how much came.

## Decisions

### By the user (2026-12-29 and 2026-12-30)

| Topic | Decision |
|---|---|
| Buying and receiving | the goods enter the stock at the delivery, not at the purchase; buying ahead is common; the purchase is checked against the nota |
| The bill | created at the purchase, as today; only the stock waits; a difference changes no bill by itself |
| Rule 1, less came | each part received takes only its share of the cost; the rest stays as "falta receber" until someone closes it with a reason |
| Rule 2, more came | the system warns and asks for a reason; the excess enters at zero cost, because it wasn't charged |
| Rule 3, who receives | a permission of its own, apart from the one to buy |
| Rule 4, the form | no option comes marked: the person chooses "já chegou" or "ainda não chegou" |
| Rule 5, seed in bags or big bags | whoever registers the product says how many kilos each package has |
| Rule 6, closed month | a receipt dated in a closed month is refused |
| Cents | the last receipt takes what is left |
| The same receipt twice | enters once |
| Older screens | a register without the new field enters the stock at once, as today |
| Purchases that already exist | read as fully received; no row is rewritten |
| Undo | asks for a reason; nothing is deleted, it becomes "Estornada" |
| Fertilizers and pesticides | leave the stock only through an application |
| Release | production data is never lost or changed; migrations only add |

### What follows from rules that already exist

| Situation | Result | Rule |
|---|---|---|
| Checked against the nota | the purchase is typed from the nota, so a person compares what came with the purchase, item by item. A nota that comes with a load is attached to the purchase in "Notas fiscais", as today | [Input purchases](../../../backend/crates/finance/docs/input-purchases.md#input-purchases-1), [Keeping a note](../../../backend/crates/fiscal/docs/invoices.md#keeping-a-note-issued-elsewhere) |
| Freight | it is already part of each item's cost in the stock, so each part received takes its share of price and freight together | [Input purchases](../../../backend/crates/finance/docs/input-purchases.md#input-purchases-1) |
| What never came | its cost never enters the stock (rule 1) and the bill stays whole; a person settles it with the supplier on the bill, with today's tools | [Settlement](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement), [Waiving a debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140) |
| Undoing the purchase | all its receipts at once, only while the stock still has them all and none of its bills has a payment | [Reversing a movement](../../../backend/crates/inventory/docs/transfers-and-reversals.md#reversing-a-movement) |
| Undoing one receipt | changes no bill, so a payment doesn't hold it | the same (Money) |
| Wrong price or quantity | there is no edit: undone and registered again | [InputPurchase usecases](../../../backend/crates/finance/docs/input-purchases.md#inputpurchase-1) |
| Dates | nothing is dated in the future; in the stock, an undo takes the date of what it undoes, so a closed month refuses it | [Movement](../../../backend/crates/inventory/docs/movements.md#movement), [closed month](../../../backend/crates/inventory/docs/period-close.md) |
| Who undoes | `movement:create`, as for any movement | [Who registers what](../../../backend/crates/inventory/docs/movements.md#who-registers-what) |
| Seed in kilos | stays in kilos, because a product's unit never changes; the package only helps typing | [Product](../../../backend/crates/inventory/docs/products-and-harvests.md#product) |
| Farm's general expenses | leave out the bill of a purchase still to come, as of every input purchase | [General expenses](../../../backend/crates/finance/docs/planting-expenses.md#general-expenses-user-2026-12-29) |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- "Já chegou" is today's register: whole, dated the day of the purchase. Goods that came on another day, in parts, or with a difference go through "Ainda não chegou" and "Receber".
- "Já chegou" asks only for `input_purchase:create`, as older screens do. So whoever buys can still put a purchase in the stock alone. Asking for the new permission there would take away what they do today.
- What passes an item's missing quantity is excess. One receipt has one reason, for all its excess.
- Who receives also closes what never came, item by item, and reopens it. A closing is dated the day it is made and moves no stock and no money, so no closed month refuses it.
- An item with its rest closed takes no receipt until it is reopened; otherwise the goods would enter at zero cost.
- "Falta receber" shows on the list and on the purchase only. A bell would stay lit for months for who buys ahead.
- One package weight per product. The same seed in bags and in big bags is two products, or is typed in kilos.
- Only people receive, close, and reopen. The assistant only reads the receipts in the first version, and an integration key can't hold the new permission, as it can't hold others that need a person ([keys](../../../backend/crates/auth/docs/integration-keys.md)).
- The screens say "Comprado", not "Na nota", because a purchase may have no nota.

## User stories

- **US-1** As who buys, I want to say whether the goods already came, so that the stock shows only what is in the shed.
- **US-2** As who receives, I want to write down what came in each load, so that the stock goes up by what really arrived, with its cost.
- **US-3** As who receives, I want a warning when more came than was bought, so that it isn't valued as if it had been paid.
- **US-4** As the owner, I want to see what is still to come, and close with a reason what never will, so that nothing is forgotten with the supplier.
- **US-5** As who controls the accounts, I want the bill to stay as it was bought, so that a short delivery is settled by a person and never by the system alone.
- **US-6** As who controls the stock, I want to undo one wrong receipt without undoing the purchase, so that the rest stays right and nothing is erased.
- **US-7** As the owner, I want receiving to be a permission of its own, so that somebody in the shed can receive without being able to buy.
- **US-8** As who buys seed, I want to type bags or big bags, so that I don't do the kilos by hand.

## Acceptance criteria

Examples:

- **A** = NF 1234, bought on 10/02/2027 from Fornecedor Exemplo: 3.000 kg of Adubo Exemplo for R$ 10.000,00, one bill due on 10/05/2027.
- **B** = NF 2345, bought on 10/02/2027: 3.000 kg of Adubo Exemplo for R$ 6.000,00 and 800 kg of Semente Exemplo for R$ 4.000,00, with R$ 1.000,00 of a carrier's freight. Shared by value as today, the cost in the stock is R$ 6.600,00 for the adubo and R$ 4.400,00 for the seed.
- **C** = NF 3456, bought on 10/02/2027: 2.000 kg of Adubo Exemplo for R$ 4.000,00.

Unless an AC says otherwise, each was registered as "Ainda não chegou", nothing came yet, nothing was paid, and every month is open.

### Register

Rules: rule 4; [Input purchases](../../../backend/crates/finance/docs/input-purchases.md#input-purchases-1), [its register](../../../backend/crates/finance/docs/input-purchases.md#inputpurchase-1), [the stock of an application](../../../backend/crates/farming/docs/applications.md#the-stock).

- **AC-1** Given the form, when it opens (also after "Registrar e adicionar outra" and from a pedido de compra), then "O insumo já chegou?" has no option marked. Saved without an answer, it reads "Informe se o insumo já chegou." and nothing is saved.
- **AC-2** Given A, when it is saved as "Já chegou", then everything is as today: the 3.000 kg enter the stock dated 10/02/2027, worth R$ 10.000,00. The purchase reads "Recebida", takes no receipt, and is undone only whole.
- **AC-3** Given A, when it is saved as "Ainda não chegou", then the bill of R$ 10.000,00 is created as today, nothing enters the stock, and the purchase reads "Falta receber: 3.000 kg". With no other Adubo Exemplo in the stock, an application of it is refused (`insufficient_stock`), as today.
- **AC-4** Given B, when it is saved as "Ainda não chegou", then the carrier's freight and its own bill are created at the purchase too. Each bill may be paid at any time, the supplier's also in the register itself, whatever has arrived.
- **AC-5** Given a register without the new field (a screen opened before the release, an integration key), then it works as "Já chegou".
- **AC-6** Given a purchase registered before this feature, then it reads "Recebida" and is undone whole, as today, now with a reason (AC-34). The release changes none of its rows.
- **AC-7** Given a purchase still to come, then nothing else waits for it: the cash forecast, the dashboard, the warning of the same expense twice, the troca with a contract, the pedido de compra, and the attached nota read it as any registered purchase.

### Receive in parts

Rules: rule 1; [the stock's entries](../../../backend/crates/inventory/docs/tickets-and-purchases.md#input-purchases), [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost), [Retries of a register](../../../backend/crates/shared_kernel/docs/register-retries.md#rules).

- **AC-8** Given A, when 1.000 kg come on 05/03, on 12/03, and on 20/03/2027, then the stock gains 1.000 kg on each day, worth R$ 3.333,33, R$ 3.333,33, and R$ 3.333,34. Each part is rounded down to the cent, and the one that completes the item takes what is left. The purchase goes from "Falta receber" to "Recebida em parte" and, with the third, to "Recebida".
- **AC-9** Given those three receipts, then A's bill stays at R$ 10.000,00, due on 10/05/2027, from the first to the last: a receipt never creates, changes, or pays a bill.
- **AC-10** Given B, when 1.500 kg of the adubo come, then they are worth R$ 3.300,00: R$ 3.000,00 of the price and R$ 300,00 of the freight. The other 1.500 kg will bring the other R$ 3.300,00. The carrier's bill stays at R$ 1.000,00.
- **AC-11** Given B, then one receipt may bring one item or both. An item left empty didn't come, and a receipt with nothing typed is refused. Given the same product on two lines of a purchase, then each line has its own quantity, cost, and "Falta".
- **AC-12** Given the dialog "Receber", then each item shows "Comprado", "Recebido", and "Falta", the quantities start empty, "Chegou tudo o que falta" fills them in, and the date starts as today. The earlier receipts are in sight (date, quantity, who), so that nobody writes the same load twice.
- **AC-13** Given the same receipt sent twice (a double click, a connection that dropped), then one is saved and the stock enters once.
- **AC-14** Given two people receiving the same purchase at the same time, then one is saved and the other reads "Esta compra mudou desde que você abriu. Atualize e tente de novo." (409). Given a purchase undone meanwhile, then no receipt is accepted.
- **AC-15** Given a product removed after the purchase, then the purchase still shows its name and unit, and it can be received. Given one deleted for good, then the receipt is refused and nothing is saved; the purchase can still be closed or undone. Given one deleted for good after the receipt and before its entry in the stock, then nothing of that receipt enters: the system marks it "Estornado", "O estoque não pôde dar entrada neste recebimento.", and its goods are missing again.

### More than was bought

Rules: rule 2; a cost of zero is valid ([the stock's entries](../../../backend/crates/inventory/docs/tickets-and-purchases.md#input-purchases)).

- **AC-16** Given C and none of that adubo in the stock, when 2.100 kg come at once, then the dialog warns that 100 kg weren't charged and asks for the reason. Once saved, the stock has 2.100 kg worth R$ 4.000,00 (about R$ 1,90 a kilo instead of R$ 2,00), because the 100 kg enter at R$ 0,00. The bill stays at R$ 4.000,00 and the purchase reads "Recebida com diferença".
- **AC-17** Given the same receipt without a reason, then the screen and the API refuse it on the reason, and nothing enters.
- **AC-18** Given C with its 2.000 kg received, when 100 kg more come another day, then that whole receipt is excess: a reason, and R$ 0,00.
- **AC-19** Given B, when 3.100 kg of the adubo and 700 kg of the seed come together, then one item never makes up for the other: the adubo enters worth R$ 6.600,00, with 100 kg at R$ 0,00; the seed enters worth R$ 3.850,00, and 100 kg of it (R$ 550,00) are still missing.

### Close what never came

Rules: rule 1; [Settlement](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement), [Waiving a debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140).

- **AC-20** Given C with 1.800 kg received (R$ 3.600,00), when what is missing is closed with the reason "O fornecedor não tem mais", then no stock moves, no cost is spread over the 1.800 kg, and the purchase shows "Não veio: 200 kg, R$ 400,00", with the reason, who, and when. It leaves "Falta receber" and reads "Recebida com diferença". Without a reason it is refused.
- **AC-21** Given that closing, then C's bill stays at R$ 4.000,00. The dialog says so and links to the bill: when the supplier gives up the R$ 400,00, a person records it there, as a discount in the baixa or as "Perdoado pelo credor", as today.
- **AC-22** Given B with nothing received and a supplier who won't send the seed, when only the seed is closed, then it shows "Não veio: 800 kg, R$ 4.400,00 (com o frete)" and the adubo stays "Falta receber: 3.000 kg".
- **AC-23** Given A with nothing received, when all of it is closed, then nothing enters the stock, the bill stays, and the purchase reads "Não recebida".
- **AC-24** Given AC-20, when it is reopened with a reason, then the 200 kg are missing again, with their R$ 400,00, and the closing stays in the history as "Estornado".
- **AC-25** Given AC-20, when the 200 kg come after all, then the item takes no receipt until it is reopened, so that they enter worth R$ 400,00 and not at zero. The same when the receipt of the 1.800 kg is undone after the closing: they are missing again, and are either closed too or received after the reopening.

### Undo

Rules: [Reversing a movement](../../../backend/crates/inventory/docs/transfers-and-reversals.md#reversing-a-movement), [the order of an undo](../../../backend/crates/finance/docs/period-close.md#what-the-closed-month-locks-today), [a canceled purchase and its pedido](../../../backend/crates/finance/docs/purchase-request-expenses.md#the-event), [the stock of an application](../../../backend/crates/farming/docs/applications.md#the-stock).

- **AC-26** Given C received in two parts of 1.000 kg (R$ 2.000,00 each), when the second receipt is undone with a reason, then only what it brought leaves the stock, dated the day it came. The purchase reads "Falta receber: 1.000 kg", and the receipt stays in the list as "Estornado", with who, when, and why.
- **AC-27** Given the same, with C's bill paid, then the receipt is undone all the same, and the bill and its payment stay.
- **AC-28** Given A received in three parts, when the second is undone, then 1.000 kg and R$ 3.333,33 are missing again, exactly what it had taken, and no other receipt changes. Received again, the three add up to R$ 10.000,00. Given AC-18, when the receipt of the 2.000 kg is undone, then the other 100 kg stay in the stock at R$ 0,00 until their own receipt is undone too.
- **AC-29** Given every receipt of C undone, then it reads "Falta receber: 2.000 kg" again. The purchase isn't canceled and its bill stays.
- **AC-30** Given C received in two parts and not paid, when the purchase is undone with a reason, then both receipts leave the stock together, or none does; the bill becomes "Estornada", dated the day of the purchase whichever receipt came first (with a carrier, the freight is removed and its bill becomes "Estornada" too); the purchase reads "Cancelada" and shows who undid it, when, and why; and its pedido de compra goes back to "Falta lançar", as today. When a receipt of it is being saved at the same moment, one of the two is refused: the stock never keeps goods of a canceled purchase. While an entry of the purchase is still on its way to the stock, the undo is refused, nothing changes, and the text asks to try again in a moment (`input_purchase_awaiting_stock`).
- **AC-31** Given a payment on the purchase's bill or on its carrier's, then undoing the purchase is refused, with nothing changed, until the payment is undone (`title_has_settlements`), as today.
- **AC-32** Given C received whole in two parts, and 800 kg already applied on a talhão, so that 1.200 kg are left, then one receipt of 1.000 kg may be undone (200 kg stay), and the purchase may not (`insufficient_stock`), with nothing changed. The application is canceled first, in "Lavoura", because an adubo leaves the stock only through it.
- **AC-33** Given A with nothing received, when it is undone with a reason, then no stock moves and the rest is as in AC-30: bill "Estornada", purchase "Cancelada", pedido back to "Falta lançar". Only the date of the bill's estorno differs: the day of the undo.
- **AC-34** Given the undo of a receipt or of a purchase, or a reopening, without a reason, then the screen and the API refuse it: "Informe o motivo do estorno.". In the reading release one request is still accepted without it, because the screens of today send none: the undo of a whole purchase that doesn't say which of the two it is (AC-36). The release that turns the switch on refuses that one too.
- **AC-35** Given A typed with R$ 10.000,00 when the nota says R$ 12.000,00, and 1.000 kg already received (R$ 3.333,33), then there is no edit, before or after a receipt: the purchase is undone with a reason (AC-30 to AC-33), registered again with R$ 12.000,00, and the 1.000 kg are received again, now worth R$ 4.000,00. Given C typed with 20.000 kg instead of 2.000 kg, then the way is the same: the 2.000 kg that came would be worth only R$ 400,00, and closing the other 18.000 kg wouldn't fix it. The warning of an excess and the closing both say that they don't fix a wrong purchase.
- **AC-36** Given the stock's page of an entry that came from a receipt, when "Estornar" is used there, then only that receipt is undone, and the dialog says so. Given a request that doesn't say which of the two (a screen opened before the release, an integration key), then the whole purchase is undone, as today.

### Dates and closed month

Rules: rule 6; [What the rule locks](../../../backend/crates/finance/docs/period-close.md#what-the-rule-locks), [the stock's closed month](../../../backend/crates/inventory/docs/period-close.md).

- **AC-37** Given today is 12/04/2027, when a receipt is dated 13/04/2027, then it is refused on the date, "A data não pode ser no futuro.", and nothing is saved.
- **AC-38** Given 03/2027 closed, when a receipt is dated 31/03/2027, then it is refused (`period_closed`, with the month's text) and nothing is saved. Dated 01/04/2027 it is accepted, even when the month of the purchase, 02/2027, is closed too. The purchase itself is refused with a date in a closed month, whatever the answer on the arrival, as today.
- **AC-39** Given a receipt of 20/03/2027 and 03/2027 closed, then neither it nor its purchase is undone until the owner reopens the month.
- **AC-40** Given 02/2027 closed and C received on 05/04/2027, then that receipt may be undone and the purchase may not, because it is a purchase of February. Nor may A, with nothing received.
- **AC-41** Given a month closed between a receipt and its entry in the stock, then the entry is made once, with the receipt's date, as a purchase's is today.

**Until the user answers Q2:** a receipt dated before the purchase is accepted, and the dialog warns. Given a purchase of 03/03/2027 whose goods came on 28/02/2027, the stock gains them on 28/02/2027, while that month is open.

### Seed by the package

Rules: rule 5; [Product](../../../backend/crates/inventory/docs/products-and-harvests.md#product), [the categories and their units](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects).

- **AC-42** Given a product of the category Sementes measured in kilos, then its form has "Quilos por embalagem (saco ou big bag)", optional and above zero. No other category has it, nor a seed counted in "un".
- **AC-43** Given Semente Exemplo with 20 kg per package, when 40 packages are typed in B, then the item has 800 kg and reads "800 kg (40 embalagens de 20 kg)"; typing 800 kg gives the same. When 25 packages come, the stock gains 500 kg worth R$ 2.750,00, and the item reads "Falta receber: 300 kg (15 embalagens de 20 kg)".
- **AC-44** Given 310 kg of it, which isn't a whole number of packages, then only the kilos are shown. The stock, the costs, and the applications are always in kilos.
- **AC-45** Given a seed registered before this feature, then the field is empty, and it is bought and received by the kilo, as today. Whoever has `product:update` may fill it in or change it later. No saved balance, purchase, or receipt changes with it: each purchase keeps the package it was typed with.

### Who can, and who sees

Rules: rule 3; [Authorization](../../../backend/docs/authorization.md#authorization), [Permission notes](../../../backend/crates/finance/docs/routes-and-permissions.md#permission-notes), [Who registers what](../../../backend/crates/inventory/docs/movements.md#who-registers-what).

| Act | Permission |
|---|---|
| Register a purchase, with either answer | `input_purchase:create`, and `freight:create` with a carrier, as today |
| See purchases, receipts, what is missing, and the values | `input_purchase:read`, as today |
| Receive, also more than was bought; close what never came, and reopen it | **`input_receipt:create`**, new, "Receber insumos". On its own it opens the purchases without any price (AC-46, until the user answers Q3) |
| Undo a receipt or a purchase | `movement:create`, as today; with nothing received, `input_purchase:read` too |
| The package of a seed | `product:create` and `product:update`, as today |

- **AC-46** Given a member with `input_receipt:create` and without `input_purchase:create`, then he receives, closes, and reopens, and registers no purchase. Given a member with only the purchase's two, then he registers purchases and receives none: no button on the screen, and 403 from the API. Neither permission gives the other, and an integration key can't be given the new one. **Until the user answers Q3:** given a member with `input_receipt:create` and without `input_purchase:read`, then the list and the purchase open for him with the supplier, the date, the nota's number, the products, the quantities, the receipts, and the closings, and with no cost, freight, total, or bill, neither on the screen nor in the API's answer.
- **AC-47** Given the day of the release, then no saved permission changes. The owner has the new one, and gives it on the permissions screen; nobody else gets it by itself. Nobody loses what they do today: registering a purchase that enters the stock at once still needs only `input_purchase:create`.
- **AC-48** Given a purchase, receipt, or closing of another company, then every route answers 404.

### The list, and what is missing

Rules: the notice of a missing expense stays inside the system ([procurement, The expense](../../../backend/crates/procurement/docs/choosing-and-buying.md#the-expense)).

- **AC-49** Given the list, then each purchase in force shows its delivery beside its situation: "Falta receber", "Recebida em parte", "Recebida", "Recebida com diferença", or "Não recebida". While anything is missing it reads one of the first two, whatever excess or closing another item has, and the filter "Falta receber" brings these two.
- **AC-50** Given 3 purchases with something missing, bought on any date, then the list shows "Falta receber em 3 compras", which opens that filter with "Todo o período": the list opens on the last 30 days, and inputs are bought months ahead. With none, nothing is shown.
- **AC-51** Given something missing, then there is no bell, e-mail, or WhatsApp.

### Export, audit, and the assistant

Rules: [the export's format](../../../backend/crates/data_export/docs/contents-and-format.md#format), [finance's files](../../../backend/crates/finance/docs/integration.md#public-queries) and [audit](../../../backend/crates/finance/docs/integration.md#audit), [mcp](../../../backend/mcp/CLAUDE.md#rules).

- **AC-52** Given the company's export, then `compras_de_insumos.csv` gains four columns at the end, in this order: "Estornada em", "Estornada por", and "Motivo do estorno" (when a purchase was undone, by whom, and why; empty in one that wasn't, or that was before this feature), and "Entrada no estoque" ("Na compra" or "Na chegada"). Three new files have the receipts (`recebimentos_de_insumos.csv`), their items (`itens_dos_recebimentos_de_insumos.csv`; in grams, as in the purchases' items: AC-16 has quantity `2100000`, excess `100000`, cost `4000,00`), and the closings (`encerramentos_das_compras_de_insumos.csv`), with who, when, and why, the undone ones included. "Quilos por embalagem" is the last column of the purchases' items and of `estoque/produtos.csv`.
- **AC-53** Given the company purge, then the receipts and closings go with the purchases. Given a supplier's purge, then every reason typed in his purchases becomes "Removido a pedido do titular", and nothing else in them changes ([Events](../../../backend/crates/finance/docs/integration.md#events)). Every act is audited, the reasons as personal data, the supplier as the subject.
- **AC-54** Given the assistant, then it reads the receipts and what is missing. When it registers a purchase, the preview says "O insumo entra no estoque ao confirmar." or "O insumo não entra no estoque agora: fica como “Falta receber”.". Without the answer it asks, and never picks one.
- **AC-55** Given the assistant, then it doesn't receive, close, reopen, or undo a receipt in this version. When it reverses an entry of an input purchase, the preview says that the whole purchase is undone, with its bill, and it asks for the reason.

### The release and the way back

Rules: [production data](../../../backend/docs/production-data.md), [Release rollback](../../../backend/crates/inventory/docs/stock-balances.md#release-rollback).

- **AC-56** Given the reading release, with `INPUT_RECEIPT_ACTIVE` off, then the form and the assistant don't ask whether the goods came, and a purchase enters the stock at once, as today; a register that says they didn't come yet is refused (`input_receipt_unavailable`), and nothing is saved. A server from **before** the reading release doesn't refuse it: it ignores the new field, and the goods enter the stock at once, in silence. So the server goes out before the screens, and the form asks only when the server says that the switch is on. When the answer to "Ainda não chegou" doesn't confirm that the purchase waits, the page says that the goods entered the stock, in place of the success text.
- **AC-57** Given the switch on, A waiting for 2.000 of its 3.000 kg, and a return to the reading release, then A still reads "Falta receber: 2.000 kg" and can be received, closed, and undone there; only a new purchase can't wait.
- **AC-58** Given the migrations, then they only add columns and tables. No saved row is written: an older purchase is read as received with no row of its own.

## Texts (pt-BR)

The designer may change the words, not what they say.

| Where | Text |
|---|---|
| The question | "O insumo já chegou?" · "Já chegou" · "Ainda não chegou" |
| Under "Já chegou" | "Tudo o que está na compra entra no estoque agora, com a data da compra. Se chegou em outro dia, em partes ou com diferença, escolha “Ainda não chegou” e use “Receber”." |
| Under "Ainda não chegou" | "A conta a pagar é criada agora. O estoque só aumenta quando a chegada for registrada em “Receber”." |
| No answer | "Informe se o insumo já chegou." |
| "Ainda não chegou", and the goods entered the stock (AC-56) | "Esta compra entrou no estoque agora. Se o insumo ainda não chegou, estorne a compra e registre de novo depois." |
| Delivery | "Falta receber" · "Recebida em parte" · "Recebida" · "Recebida com diferença" · "Não recebida" |
| On the purchase | "Falta receber: 1.000 kg" · "Não veio: 200 kg, R$ 400,00" (for who sees no price, "Não veio: 200 kg") |
| Above the list | "Falta receber em 3 compras" (one: "Falta receber em 1 compra") |
| Buttons | "Receber" · "Chegou tudo o que falta" · "Encerrar o que falta" · "Reabrir o que falta" · "Estornar recebimento" · "Estornar compra" |
| Dialog "Receber" | "Data do recebimento" · "Comprado" · "Recebido" · "Falta" · "Chegou agora" |
| Dated before the purchase (Q2) | "A data é antes da compra (03/03/2027). Confira." |
| Nothing typed | "Informe a quantidade de pelo menos um item." |
| More than was bought | "A mais do que foi comprado: 100 kg. Entra no estoque sem custo, porque não foi cobrado. Se a quantidade da compra foi digitada errada, estorne a compra e registre de novo." · "Motivo" · without it, "Informe o motivo do que veio a mais." |
| Closing | "O que falta não vai mais chegar? A conta a pagar não muda. Se o fornecedor vai descontar, registre o desconto na conta. Encerrar não corrige compra digitada errada." · "Motivo" · without it, "Informe o motivo." |
| A closed item | "O que faltava deste item foi encerrado em 12/04/2027. Se ele chegou, reabra antes, para entrar com o custo." |
| Undoing a receipt | "Só o que chegou neste recebimento sai do estoque. A compra e a conta a pagar continuam, e a quantidade volta para “Falta receber”." · "Motivo do estorno" |
| Undoing the purchase | "Tudo o que esta compra trouxe sai do estoque, e a conta a pagar fica “Estornada”." · "Motivo do estorno" |
| Not enough in the stock | "O estoque já não tem tudo o que chegou neste recebimento. Se parte já foi aplicada, cancele a aplicação em Lavoura antes." |
| The stock hasn't entered it yet | "O estoque ainda não deu entrada no recebimento de 05/03/2027. Tente de novo em instantes; se continuar assim, fale com o suporte." · without a receipt, it starts "O estoque ainda não deu entrada nesta compra." |
| A receipt the stock refused | "O estoque não pôde dar entrada neste recebimento." |
| Permission | "Receber insumos": "Registra o que chegou das compras de insumos e encerra o que não vem mais. Sozinha, não mostra os preços." · to an integration key, "Chaves de integração não registram recebimento de insumos." |
| Product | "Quilos por embalagem (saco ou big bag)" · "800 kg (40 embalagens de 20 kg)" |
| Switch off, only in the API | "Ainda não é possível registrar uma compra que não chegou." |

The texts of today that say a purchase enters the stock (the list's description and empty state, the form's review, the purchase's page waiting for the stock) follow the answer too.

## Notes for the Architect

This feature's ADR settles how it is built; where it differs from these notes, the ADR wins.

- **No new `status`.** A waiting purchase is `Registered`, so today's readers stay right. The delivery is computed from the receipts and the closings, never stored as a second truth.
- **What each act keeps.** A receipt points to the purchase's line, not to the product (two lines may have the same one), and keeps the quantity, how much of it is excess, and the cost. A closing keeps its quantity and cost. What is missing is what was bought less the live ones; an undo only marks who, when, and why.
- **Cost of a part:** `floor(cost in the stock × quantity ÷ bought)`, never above what is left; the part that takes all the missing quantity takes all that is left. The limit is needed after an undo: the last part had taken more cents than its share.
- **Known limit:** undoing a receipt never changes another. With 10 bought and received, 2 more received at no cost, and the 10 undone, 10 are still missing, with 2 in the stock at no cost. The way out is undoing the excess too and registering the receipt again.
- **The stock must know the receipt already in the reading release.** Today `movement/reverse.rs` (`inventory`) reverses every live entry of the purchase, `movement/apply.rs` (`finance`) cancels the purchase on any of those reversals, and `check_undo` refuses while the bill has a payment. So undoing one receipt would cancel the purchase and its bill. The entry, and the event that asks for it, need the receipt, optional so that older events are still read; the request of an undo must say which of the two it is. The event of the undo needs no new field: for one receipt it leaves the purchase's id empty, and every version ignores it. Only the undo of the whole purchase asks about money.
- **A receipt against an undo.** A receipt reaches the stock by an event, so a purchase may be undone while a receipt is being saved, or while its entry is still on its way. The purchase's version decides: `finance` marks the undo in the stock's own transaction, so there is no moment in which it hasn't heard of it, and an entry still on its way holds the undo (AC-30).
- **Months.** The stock doesn't check what `finance` accepted (`AcceptedByFinance`), so the receipt checks its month in its own transaction, under the period key, and enters `period_lock_tests.rs`. `check_undo` has to check the purchase's own month (AC-40): today it is covered only because the entries carry the purchase's date.
- **The date of the bill's estorno.** Today it is the date of the first entry undone, which with several receipts would depend on which one came first. It becomes the date of the purchase (AC-30).
- **A purchase with nothing received** has no entry to reverse, so its undo lives in `finance`, with the same permission and the same result but that date (AC-33). One whose entry the stock still owes is not such a purchase.
- **A product removed:** `ProductCatalog` leaves it out today, so it would show no name and no unit; the purchase needs a reading that finds it too (AC-15). **One deleted for good:** the purge is allowed while no movement line has the product, and one that is only in a waiting purchase is in none.
- **Reasons:** no limit on the screen, 10,000 on the server (2026-12-29), line breaks accepted. The reason of a stock movement takes 200 characters and no line break, and a supplier's purge doesn't reach it. So the text stays only in `finance`, and is read on the purchase, in the audit, and in the export.
- **The permission** uses an action every version knows (`create`): an older version still reads the member who has it, which it wouldn't with a new action.
- **Order:** the server before the screens. An older server doesn't refuse the new field: the body of the register ignores what it doesn't know, and the goods enter the stock at once (AC-56). The screens learn from the server whether the switch is on, and check what it answered.
- **The package** is a nullable number of grams on the product, brought to `finance` by `ProductCatalog`. The product's `update` accepts only the name today.

## Parts

Each is one branch of at most one day, in this order (12 and 13 are two: the server, then the screen). The numbers are those of the ADR's tasks, which add the steps that join them. Parts 0 to 10 are the **reading release**: the switch closes a single door, registering a purchase that waits, so nothing can wait. Until it opens, only this shows: the permission on its screen and the new columns and files of the export (part 1b), the reason asked by "Estornar compra" (part 8), and the delivery on the list, where every purchase in force reads "Recebida" (part 9). Part 11 opens it **one release later**. From the first purchase that waits, the system never goes back past the reading release: an older version shows a waiting purchase as an ordinary one, forever waiting for the stock, with no way to receive it.

| # | What | Modules | AC | Needs | Goes live alone |
|---|---|---|---|---|---|
| 0 | The messages between `finance` and the stock; no integration key can hold the new permission | `shared_kernel` | — | the ADR | yes, nothing shows |
| 1a | Tables; reading the delivery of old and new purchases | `finance` | 6, 48, 49, 58 | 0 | yes, nothing shows |
| 1b | Export, purges; the permission in the catalog and on its screen, so that the owner can give it before part 11 | `finance`, `app`, frontend | 47, 52, 53 | 1a | yes, nothing else shows |
| 2 | The stock knows the receipt: the entry carries it, and an undo says one receipt or the whole purchase | `inventory` | 15, 26, 30, 32, 34, 36, 39, 41 | 0 | yes, nothing shows |
| 3 | The bill's side of an undo: one receipt touches no bill; a purchase with several receipts, or with none; the purchase's own month | `finance` | 6, 15, 26–34, 40 | 1a | yes, nothing shows |
| 4 | Register "Ainda não chegou", refused while the switch is off | `finance` | 2–5, 7, 56 | 1a | yes, off |
| 5 | Receive: parts, cents, freight, dates, closed month, sent twice, two people; the purchases without prices for who only receives | `finance` | 8–11, 13–15, 35, 37, 38, 41, 46, 48 | 1b, 3 | yes, off |
| 6 | More than was bought; close what never came; reopen | `finance` | 16–25 | 5 | yes, off |
| 7a | Screen of a purchase that waits, while nothing was received | frontend | 2, 3 | 1a | yes, hidden |
| 8 | Screens to undo, close, and reopen, with the reason | frontend | 20–26, 29–36 | 3, 6, 7a | **yes, useful:** "Estornar compra" asks for the reason |
| 9 | The question on the form; delivery, filter, and count on the list | frontend | 1–3, 49–51, 56 | 4, 7a, 8 | **only after 7a:** without it, the page of a purchase that waits would say "Aguardando o estoque" forever. The question stays hidden |
| 7b | Screen of the purchase: the receipts, "Receber" with the excess; the list and the page without prices for who only receives | frontend | 8, 11, 12, 14, 16–19, 46 | 5, 6, 8 | yes, hidden |
| 10 | Assistant: the reading, the lines of the previews, the classes of the new operations | `mcp`, `app` | 54–56 | 3 to 6 | yes |
| 11 | The switch on; the API refuses the undo of a whole purchase without a reason | `finance`, `inventory` | 34, 57 | 0 to 10 live in the release before | **no;** with it, everything above is in use |
| 12 | The package on the product, and its column in the export | `inventory`, frontend | 42, 45, 52 | 2, in the same module | yes, in any release |
| 13 | Typing by the package in the purchase and in "Receber", and its column in the export | `finance`, frontend | 43, 44, 52 | 7b, 12; the designer | yes; on the purchase form it is useful before part 11 |
| 14 | What was paid and never came, in the farm's general expenses (until the user answers Q1) | `finance`, `farming` | the example of Q1 | 11 | yes |

Part 2 may run beside 1a, 1b, and 3; until 3 is in the same version, the stock refuses the undo of one receipt (`input_receipt_reversal_unavailable`), going back to an older version included. Part 12 may run beside any but 2: both change `inventory`. `shared_kernel`, `app`, `openapi.json`, `schema.ts`, and `src/lib/permissions.ts` are shared files: one integration task at a time.

## Out of scope

- A separate approval step, and a request for adjustment sent to the supplier (directive of 2026-11-26).
- Comparing with the nota's XML by itself: what comes is compared with the purchase as it was typed.
- A nota number on the receipt: the nota of a load is attached to the purchase, as today.
- Another product coming in place of the one bought: the purchase is undone and registered as it came.
- Goods sent back after they entered: today's exit with the supplier as the buyer ([Errors](../../../backend/crates/inventory/docs/movements.md#errors), `application_required`).
- A second freight for a second trip: today's rule (a bill linked to the talhão).
- An expected delivery date, and notices by it.
- Tying a receipt to a scale ticket: an input weighed and also received enters twice, as today with a purchase.
- "Há 1.000 kg a receber" on the form of an application.
- A package for other categories, or two package weights in one product.
- Receiving, closing, and undoing a receipt by the assistant; receiving and closing by an integration key.
- The proof of the refund ("comprovante") when a paid purchase of inputs is undone: not asked for inputs yet. The payment is undone first, as today (AC-31).
- Registering the purchase by itself when a pedido de compra is bought, which the user asked for on 2026-12-29: another feature, after this one, because somebody has to answer "O insumo já chegou?".
- The remessa notes of a venda futura (#109).

## Open questions

The three are still the user's, and none stops the work: until he answers, the recommended option of each is what is built. Another answer later changes the code named below and no saved row.

**Q1. The farm paid for what never came. Is that money a cost of the farm?** Until he answers: (b), in part 14, the last one. It only reads, so with (a) its line is taken out. Before part 14, only the purchase shows it (AC-20).

Example: 2.000 kg were bought for R$ 4.000,00, 1.800 kg came, the rest was closed, and the supplier kept the whole R$ 4.000,00. The stock has R$ 3.600,00. Where do the other R$ 400,00 show?

| Option | Effect |
|---|---|
| (a) Only on the purchase | the money left the bank, and no cost of the farm shows it |
| **(b) In "Despesas gerais", recommended** | counts only what was really paid above what entered the stock, once the rest is closed: R$ 400,00 here, and nothing when the supplier discounted it or the bill isn't paid. An undone purchase already works so ([General expenses](../../../backend/crates/finance/docs/planting-expenses.md#general-expenses-user-2026-12-29)) |

**Q2. The goods came before the date of the purchase. Accept?** Until he answers: (a), in parts 5 and 7b ([Dates](#dates-and-closed-month)). With (b), the server refuses the next ones, and the receipts already saved stay.

Example: the truck brought the adubo on 28/02, and the supplier's nota is of 03/03.

| Option | Effect |
|---|---|
| **(a) Accept, with a warning, recommended** | the stock keeps the true day; the warning, "A data é antes da compra (03/03/2027). Confira.", catches a typing mistake |
| (b) Refuse | the person has to type 03/03, and the stock shows the adubo three days late |

**Q3. Does somebody who only receives see the prices?** Until he answers: (a), in parts 5, 6, and 7b (AC-46). It is also the safe start, because nobody sees a price before he decides. With (b), the routes of the receipt ask for `input_purchase:read` too.

Example: the shed worker writes that 1.000 kg came. Does he see that the purchase cost R$ 10.000,00?

| Option | Effect |
|---|---|
| **(a) No, recommended** | "Receber insumos" alone opens the purchases with products and quantities, without costs, freight, and bill, as a pedido de compra hides the prices from who only asks |
| (b) Yes | he also needs "Ver" in "Compras de insumos" and sees every value; less to build, and the owner can't give one without the other |

## What must change in the docs when this is accepted

| Doc | Change |
|---|---|
| [finance, input-purchases](../../../backend/crates/finance/docs/input-purchases.md) | the stock waits for the delivery; the receipt and the closing (fields, usecases, errors, tables); the undo of a purchase with receipts or with none |
| [finance, integration](../../../backend/crates/finance/docs/integration.md) | the event, `check_undo`, the export's files, the audit |
| [finance, period-close](../../../backend/crates/finance/docs/period-close.md) | "What the rule locks": a receipt by its own date, and the undo of a purchase by the purchase's month; the date of its bill's estorno |
| [finance, purchase-request-expenses](../../../backend/crates/finance/docs/purchase-request-expenses.md) | "Release order": it says that an older server answers 400 to a new field; on the register of an input purchase, it ignores the field |
| [finance, routes-and-permissions](../../../backend/crates/finance/docs/routes-and-permissions.md), its `CLAUDE.md` and `glossary.md`; [auth, integration-keys](../../../backend/crates/auth/docs/integration-keys.md) | the routes, `input_receipt:create` and that no key can hold it, "recebimento", "falta receber", "não veio" |
| [finance, planting-expenses](../../../backend/crates/finance/docs/planting-expenses.md) | with part 14 |
| [inventory, tickets-and-purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [transfers-and-reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), [integration](../../../backend/crates/inventory/docs/integration.md) | the entry of a receipt; undoing one receipt or the whole purchase; the event |
| [inventory, products-and-harvests](../../../backend/crates/inventory/docs/products-and-harvests.md) | the package of a seed, and `update` accepting it |
| [shared_kernel, events](../../../backend/crates/shared_kernel/docs/events.md), [mcp](../../../backend/mcp/CLAUDE.md) | the event's new field, and the new event of a receipt the stock refused; the lines of the previews |
| [decisions](../../delivery/decisions.md), [directive-tracker, 3.4](../../delivery/directive-tracker.md) | the decisions of 2026-12-29 and 2026-12-30, which replace item 3.4: no separate approval step and no adjustment request to the supplier |
| Screens: [the form](../../../frontend/docs/design/screens/finance/input-purchase-form.md), [the purchase](../../../frontend/docs/design/screens/finance/input-purchase.md), [the list](../../../frontend/docs/design/screens/finance/input-purchases.md), [the movement](../../../frontend/docs/design/screens/inventory/movement.md), [the product](../../../frontend/docs/design/screens/inventory/product-form.md), and the [confirmations](../../../frontend/docs/design/system/patterns-dialogs.md) of the design system | by the designer, from the ACs named in parts 7a, 7b, 8, 9, 12, and 13. The estorno of a purchase of inputs now has a field, the reason; the bill isn't "removed", it becomes "Estornada"; the purchase shows who undid it, when, and why (AC-30) |
