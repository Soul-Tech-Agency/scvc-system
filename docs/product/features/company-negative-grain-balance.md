# The company's own grain stock may go negative, with confirmation

**Status:** **specified 2026-12-17**, blocked by Q-1 to Q-6 (negco). It reverses rules the user confirmed (see [Rules this reverses](#rules-this-reverses)), so nothing goes into the module docs until the user answers.
**Backlog:** #145 (number proposed; the Maestro confirms).
**Modules:** `inventory` (the balance rule, the `CHECK`, the balance list), `mcp` (`preview_write` text and confirmation), `finance` (harvest position, harvest closing, receiving capacity: reads only), frontend (`/estoque/movimentos/novo`, Saldos, harvest position, closing, home card), `weighing` (only if Q-2 (negco) is (b)).
**Company kinds:** `GrainMerchant` (the cerealista). A `Farm` has own-stock grain too (its own silo); the rule applies to it the same way unless the user says otherwise.
**Input:** the user's request of 2026-12-17 (Cerealista, Milho, safra "Milho safrinha 2026", Marco Filho, tickets 1044, 1085, 1093, 1129 to Cevamix).
**Extends:** [negative-manual-movements](negative-manual-movements.md) (#82, ADR 0031) and [manual-movement-reversal](manual-movement-reversal.md) (ADR 0032) to the company's own stock; [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013).
**Rules linked, not copied** (to be changed after the answers):
- [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md) (the "never negative" rule)
- [inventory, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances) and [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)
- [inventory, A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica)
- [inventory, Manual reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#manual-reversals-adr-0032)
- [finance, The position](../../../backend/crates/finance/docs/harvest-position.md#the-position) and [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica)
- [finance, Receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md)

**Labels:** **[request]** the user asked it on 2026-12-17 · **[proposal]** my recommendation, waiting for the user · **[blocker]** waits for a numbered question.

No production data is changed by this feature. The Marco Filho transfer is done by the user (or the Maestro's assistant session with the user) in the app after the deploy, never by an agent.

## Problem [request]

- In corn, a cerealista ships out more than its book stock: the scale's moisture and impurity discounts at receiving take more than the grain really loses (the sobra técnica). Today any movement that would leave the company's own stock ("Estoque da companhia") below zero is refused:
  - the form, "Transferência → Correção de dono ou safra": "Saldo insuficiente no estoque da companhia.";
  - the assistant's preview: "O estoque da companhia nunca fica negativo." (`backend/mcp/src/tools.rs:166`).
- Who has it: the cerealista's owner and the clerk who fixes owners and harvests of loads already shipped.
- **Real case.** Tickets 1044, 1085, 1093 and 1129 (outbound to Cevamix, 132.320 kg = 2.205,33 sc) went out under the producer Marco Filho. 1.800 sc (108.000 kg) were his, bought by the Cerealista on 10/11/2026 (NF 4943749, R$ 64,00/sc, Funrural withheld; the purchase is registered). The rest was the Cerealista's own corn. Balances now: Marco Filho −136.912,44 kg (−2.281,87 sc); Estoque da companhia +112.498,31 kg. The correction the user wants: 136.912,44 kg from Estoque da companhia to Marco Filho, same safra, leaving Marco Filho at 0 and the company at −24.414,13 kg (−406,90 sc). Refused today.

### The real case's arithmetic (does not add up)

| Figure | kg | sc |
|---|---|---|
| The 4 tickets | 132.320,00 | 2.205,33 |
| Bought from Marco Filho | 108.000,00 | 1.800,00 |
| Own corn in the tickets (tickets − bought) | 24.320,00 | 405,33 |
| "1.800 + 481,87" as stated | 136.912,44 | 2.281,87 |
| **Difference: the transfer moves more than the tickets** | **4.592,44** | **76,54** |
| Company after the transfer: 112.498,31 − 136.912,44 | −24.414,13 | −406,90 (correct) |

- The 481,87 sc is Marco Filho's whole negative minus 1.800, not the own corn in the tickets (405,33 sc).
- If nothing else moved Marco Filho's balance, he had +1.723,46 sc before; the tickets took 2.205,33 and the purchase took 1.800, so the purchase bought 76,54 sc more than he had left. Transferring 136.912,44 kg makes the company absorb those 76,54 sc; transferring 132.320 kg (the tickets) leaves Marco Filho at −76,54 sc and the company at −19.821,69 kg (−330,36 sc). See Q-5 (negco).
- In `finance`, these four tickets are Marco Filho's withdrawals (an exit of a producer's balance is a `Withdrawal`, never a sale; [finance, The position](../../../backend/crates/finance/docs/harvest-position.md#the-position)). A `Correction` transfer is ignored by `finance` ([transfer purposes](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes)): it fixes the balances, not the sale to Cevamix, its receivable, or a drying and cleaning fee charged on those withdrawals. The user decided on 2026-12-14 (A-18) that the Cevamix CTR2610 loads are Marco Filho's, not the Cerealista's sales; whether these four tickets are CTR2610 is not in the docs (Q-5 (negco)).

## How the sobra técnica works today, and what this changes

- Today the sobra técnica **is** the set of own-stock outbound tickets refused for lack of balance ([tickets-and-purchases.md:38](../../../backend/crates/inventory/docs/tickets-and-purchases.md); [harvest-close.md:40](harvest-close.md), "chosen"). They wait in `weighing` as "Recusado pelo estoque", with no sale and no receivable from the buyer. At the closing, `finance` proposes them, the sobra = their weight − the company's balance (when positive), `inventory` records an increase adjustment, and `weighing` reposts the tickets, which become sales.
- The request's case is different: the grain left under a producer's name (posted, his balance negative), so it never became a refused own-stock ticket and the closing will never find it. The user's fix (move the negative to the company) puts the sobra where it belongs, as a negative company balance.
- So a negative company balance **is** sobra técnica recorded early. Three ways to relate them (Q-2 and Q-3 (negco)):
  - **Kept side by side (recommended for slice 1):** own-stock tickets keep being refused and keep feeding the closing as today; only manual movements, confirmed, take the company below zero. At the closing, the negative balance joins the sobra (Q-3 (negco)).
  - **Replaced:** own-stock tickets also post below zero, at once, as sales with their receivables; the closing's sobra becomes "the company's negative balance at the closing", brought to 0 by the adjustment. This redesigns the closing, the ticket refusal texts, the outbound FIFO (#99 AC-4) and #101's alert; a slice of its own, with the Architect.
  - **Untouched:** the negative stays until someone fixes it by hand; the closing ignores it. Not recommended: the harvest result would never carry that sobra's value.
- **What already works today, without this feature:** a manual increase adjustment of the company's own stock of 24.414,13 kg, reason "Sobra técnica", then the correction transfer of 136.912,44 kg (or 132.320 kg). The docs already fix a sobra this way ("A wrong sobra is fixed with a manual adjustment", [tickets-and-purchases.md:46](../../../backend/crates/inventory/docs/tickets-and-purchases.md); "An exit refused after the closing… the owner records it by hand with an adjustment", [harvest-position.md:64](../../../backend/crates/finance/docs/harvest-position.md)). It is the user's call whether to use it now (Q-6 (negco)).

## Value, cost and money

| Area | Effect of a negative company **grain** balance | Source |
|---|---|---|
| Inventory value / average cost | none: grain has `value` 0 always; its prices live in `finance` | [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost), stock-balances.md:14 |
| Database | the `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` must widen to `quantity >= 0 OR value = 0` (ADR 0013:311): a widening, no row rewritten; once a company balance is negative, releases roll forward only | stock-balances.md:26, 29–33, 74 |
| `Correction` transfer | no purchase, sale, payable, receivable or Funrural | [Transfer purposes](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes) |
| Manual `Exit` of the company's stock | a `Sale` to the buyer with its receivable, as today, whatever the balance | finance stock-and-pricing.md:34 |
| Decrease adjustment | ignored by `finance` | tickets-and-purchases.md:44 |
| Funrural | only on purchases with the producer's note (A-7); a negative company balance creates none and changes none | decisions 2026-12-14 (evening) A-7 |
| Harvest position | `company_stock` negative raises `uncovered` (correct: the company has less to deliver against its sale contracts); the company's row is negative in `owners`, and today `owing_total` ("Devendo") would count it as owing (Q-4 (negco)) | harvest-position.md:27–30 |
| Receiving capacity | unchanged: the company's own grain is never counted (`third_party` = other owners' balances above 0) | receiving-capacity.md:22 |
| Harvest closing | `owners` already stores negatives as history; the sobra formula and the event fire only with refused tickets today (Q-3 (negco)) | harvest-position.md:61, 63, 85 |

**Non-grain (inputs, parts, fuel, residues):** each balance carries a weighted average cost. Below zero its value is forced to 0, so the units beyond the balance leave at cost 0, and a field application or a harvest's costs would be understated; the next purchase entry would only partly restore the value. That is why the request keeps them refusing (Q-1 (negco)). Note: "Resíduo de Milho" (quirera) is category `animal_feed`, not `Grain` (production read of 2026-12-14), so a grain-only rule keeps it refusing.

## User stories

- As the cerealista's owner, I want to move a load's corn from a producer to the company's own stock even when the company's book stock is short, so that the producer's balance is right and the sobra técnica shows as the company's.
- As the clerk, I want to see the company's current and resulting balance and confirm before it goes negative, so that a negative never happens by accident.
- As the owner, I want the assistant to show the same numbers and ask the same confirmation, so that I can fix it by chat too.
- As the owner, I want Saldos and the reports to show a negative company balance clearly, so that I know how much grain left beyond the book.

## Slices

| # | Slice | AC | State |
|---|---|---|---|
| **S1** | Manual movements (correction transfer origin, manual exit, decrease adjustment, reversal of a manual increase adjustment) may take the company's own **grain** stock below zero, with confirmation, on the screen and in the assistant; Saldos, the filter and the reports show it; non-grain keeps refusing | AC-1 to AC-16 | **blocked** by Q-1, Q-2, Q-4 (negco) |
| S2 | The harvest closing takes the company's negative balance into the sobra | AC-17, AC-18 | **blocked** by Q-3 (negco) |
| S3 | Own-stock outbound tickets post below zero (only if Q-2 (negco) is (b)); needs the Architect | — (spec after the answer) | idea |

S1 is the thinnest slice that lets the user fix the real case after the deploy.

## Acceptance criteria

Example: Cerealista, product Milho (`Grain`), safra "Milho safrinha 2026", company balance +112.498,31 kg, Marco Filho −136.912,44 kg. Quantities in kg in the form (as today), sacas of 60 kg in the reports.

### S1. Which movements may take the company's own stock below zero

- **AC-1. Correction from the company's grain stock, confirmed.** [request] Given a `Transfer` purpose `Correction` whose origin is the company's own balance of a grain product (scope by Q-1 (negco)) and a quantity above that balance, when it is sent with `confirm_negative_balance: true`, then it is registered in full: the company goes to −24.414,13 kg and Marco Filho to 0. Rule: [Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances) (to change).
- **AC-2. Without the confirmation, refused with the numbers.** [request] Given the same transfer without the flag, then nothing is written and it answers 422 `negative_balance_unconfirmed` with the balance key (company, product, harvest or sem safra), `current` 112.498,31 kg and `resulting` −24.414,13 kg, as for a partner. This replaces `insufficient_stock` for this case. Rule: [movements, Errors](../../../backend/crates/inventory/docs/movements.md).
- **AC-3. Manual exit and decrease adjustment.** [request] Given a manual `Exit` or a decrease `Adjustment` of the company's own grain stock beyond its balance, then AC-1 and AC-2 apply the same way. The manual exit is still a `Sale` to its buyer in `finance`, with its receivable. Rule: Negative balances; finance stock-and-pricing.md, Applying a movement.
- **AC-4. Reversal of a manual increase adjustment.** [proposal, follows ADR 0032 for partners] Given the reversal of a manual increase adjustment of the company's grain stock that the balance no longer has, with `confirm_negative_balance`, then it is written below zero; without it, `negative_balance_unconfirmed`. Rule: [Manual reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#manual-reversals-adr-0032) (to change).
- **AC-5. Non-grain keeps refusing.** [request; Q-1 (negco)] Given any of AC-1 to AC-4 on a company balance of a product outside `Grain` (inputs, parts, fuel, residues), then it is refused with `insufficient_stock` "Saldo insuficiente no estoque da companhia.", with or without the flag, and nothing is written.
- **AC-6. Still refused, flag or not.** [proposal; Q-2 (negco)] On the company's own stock: a loss, the origin of a `Sale` transfer to a producer, a transfer to another company, a field application, a ticket exit (until S3), the reversal of an inbound ticket, a purchase or sale reversal, an input-purchase reversal, and the conversion of a sócio's grain debt into reais (#127/#128; the user kept its refusal on 2026-12-17, P-1 (estoque/sócio) (a)): `insufficient_stock` as today.
- **AC-7. Flag where not needed.** Given the flag on a movement that leaves every balance at 0 or above, then it is registered normally and the audit marks no confirmation (as #82 AC-6).
- **AC-8. Harvest and sem safra are separate balances.** Given the company negative in "Milho safrinha 2026" and positive sem safra, then the confirmation names only the harvest balance and never nets the two (as #82 AC-8).
- **AC-9. Already negative.** Given the company's balance already negative, then a further decrease asks the confirmation again, and the dialog says it "fica mais negativo".
- **AC-10. Covering it.** Given a negative company balance, then any increase (a purchase, an inbound own-stock ticket, a correction from a partner, an increase adjustment, the closing's sobra) brings it toward 0; nothing else changes. Rule: Negative balances ("Negative" is the predicate `quantity < 0`).

### S1. Screen and assistant

- **AC-11. The form.** [request] Given `/estoque/movimentos/novo`, a correction, manual exit or decrease adjustment from the company's grain stock beyond its balance, then the form no longer blocks: next to "Disponível: {saldo}" it warns "O estoque da companhia vai ficar negativo." [proposal: text]. The 422 of AC-2 opens the shared confirmation dialog, with product, harvest or "sem safra", current balance, quantity, resulting balance, e.g. "Estoque da companhia em Milho, safra Milho safrinha 2026: hoje 112.498,31 kg; depois deste lançamento, −24.414,13 kg." [proposal: text]; for a transfer, also the destination and its resulting balance (Marco Filho: 0,00 kg). "Lançar assim" resends with the flag; "Voltar" keeps the form. For non-grain the form blocks as today. Words by the Product Designer; the user sees them before they count as approved.
- **AC-12. The assistant's preview.** [request] Given a `preview_write` stock movement that takes the company's grain stock below zero, then the preview is ready, the item shows "Saldo negativo: este lançamento deixa o estoque da companhia em {produto}, safra {safra} (ou "sem safra"), em {resultante} (hoje: {atual}). Ao confirmar, ele é lançado mesmo assim." [proposal: text], and only then the body carries `confirm_negative_balance: true`, bound to the batch hash; the model's own flag is always dropped (as #82 AC-22). The tool description no longer says "O estoque da companhia nunca fica negativo." Non-grain keeps "Saldo insuficiente no estoque da companhia." and no token (#82 AC-23). A member without `stock_balance:read` gets #82 AC-24a: no numbers, no flag, so no negative. A direct `POST /movements` flag from an assistant or integration key keeps not being honoured (stock-balances.md:22).
- **AC-13. Who may confirm.** [blocker: Q-4 (negco), part c] Whoever may register the movement (`movement:create` or owner), as for a partner, unless the user chooses owner only.
- **AC-14. Audit.** Given a movement that left the company below zero, then its audit record carries the confirmation, the actor, the channel, and `after.negative_balances` with `owner_id` null (as #82 AC-13).

### S1. Balances and reports

- **AC-15. Saldos.** [request] Given the company negative, then Saldos shows the "Estoque da companhia" row with the negative quantity and the "Negativo" badge; `GET /stock-balances?negative=true` includes it (today empty with `company_stock=true`, stock-balances.md:57), and `negative=true&company_stock=true` lists only it. The home card's count includes it or not by Q-4 (negco), part b.
- **AC-16. Reports don't break or hide it.** [request]
  - Harvest position: "Estoque da companhia na safra: −406,90 sc", and "Descoberto" uses it (to deliver − (−406,90 + to receive)); the company's row shows −406,90 sc in "Saldos por dono"; which total it falls in is Q-4 (negco), part a. The closing preview and a stored closing show it the same way.
  - Receiving capacity: the figure is the same with the company at −406,90 sc as at +1.875 sc (the company's grain never counts); the screen loads with no error.
  - A test per report proves it answers with a negative company balance.

### S2. Harvest closing

- **AC-17. The negative joins the sobra.** [blocker: Q-3 (negco)] Given the company's balance of a product in the harvest at −406,90 sc and no refused own-stock tickets, when the owner closes, then the preview proposes a sobra of 406,90 sc valued at the price typed (the lousa of the closing date prefilled, #113: never 0), and the closing publishes `HarvestClosed`; `inventory` records the increase adjustment, which brings the company to 0. With refused tickets too, the sobra = their weight + the negative.
- **AC-18. Reopening.** Given a closing whose sobra covered a negative, when reopened and closed again, then that sobra is "Sobra já lançada" and never recorded twice (as today).

### Tests the request names [request]

- grain correction leaving the company negative: succeeds with the flag, refused without it (AC-1, AC-2);
- non-grain from the company: still refused, with the flag (AC-5);
- reports with a negative company balance (AC-16);
- the assistant's preview and apply (AC-12).

## Rules this reverses

Each needs the user's answer before the module docs change. The PO writes them after the answers.

| Where | Today | Decided by |
|---|---|---|
| `backend/crates/inventory/CLAUDE.md:66` | "A balance is never negative, except a partner's balance… Any other movement (the company's own stock…) is rejected with `insufficient_stock`" | ADR 0013, ADR 0031 |
| `backend/crates/inventory/docs/stock-balances.md:13`, `:23`, `:26`, `:33`, `:57`, `:74` | quantity ≥ 0 except a partner; `Never` for the company "with or without the flag (the sobra técnica is the set of own-stock exits refused…)"; the `CHECK` with `owner_id IS NOT NULL`; rollback covers only partners; `negative=true` with `company_stock=true` is empty | ADR 0013, ADR 0031, ADR 0032 D4 |
| `backend/crates/inventory/docs/tickets-and-purchases.md:11`, `:38` | own-stock ticket exits refused = the sobra; "because the company's own stock is never negative" | #32 harvest closing |
| `backend/crates/inventory/docs/transfers-and-reversals.md:26` | manual reversal: "The company's own stock is never below zero…, flag or not" | ADR 0032 D4 |
| `backend/crates/finance/docs/harvest-position.md:58`, `:61`, `:63` | "The company's own stock never goes negative"; sobra = tickets − own balance; `HarvestClosed` only with tickets | #32 |
| `backend/crates/finance/docs/glossary.md:82` | "Sobra técnica (o grão que sai além do que o razão tinha)": only a closing's quantity | #32 |
| `docs/product/features/negative-manual-movements.md:53` (principle 1, **[confirmed]**), `:97` (AC-4), `:136` (AC-11), `:202` (AC-23) | "The company's own stock is never negative. No flag, screen or assistant changes this." | user, 2026-11-19 |
| `docs/product/features/negative-producer-balance.md:24`, `:44` (AC-4b), `:90` (q1), `:118` (Q-A), `:137` (AC-2) | company stock keeps refusing | user, 2026-11-04 (Q-A, Q-B) |
| `docs/product/features/manual-movement-reversal.md:80`, `:118` (AC-7) | the reversal never takes the company below zero | user (decisions 2026-11-19, Q-2: "company stock never") |
| `docs/product/features/reverse-manual-adjustment.md:25` | "the company's own stock is never negative" | #83 |
| `docs/product/features/harvest-close.md:40` | the sobra from refused exits "chosen" because "The stock never goes negative" | #32 |
| `docs/product/features/outbound-fifo-by-harvest.md:31` (AC-4) | beyond the whole own balance, refused (the sobra) | user, 2026-11-27 Q-H3 (only if Q-2 (negco) is (b)) |
| `docs/product/features/sale-grain-source.md:15` | "a company's own stock may not" go negative | spec |
| `docs/adr/0013-negative-producer-balance.md:20`, `:39`, `:182`, `:311`; `docs/adr/0031-negative-manual-atomic-batch.md:36`, `:55` | allowing the company negative "rejected" (breaks the sobra and the average cost); `:311` already sketches the widened `CHECK` | Architect, accepted by the user |
| `backend/mcp/src/tools.rs:166` | "O estoque da companhia nunca fica negativo." | #82 S2 |
| backlog #101 | WhatsApp alert for refused tickets "except the sobra técnica" | user, 2026-11-27 B16 (only if Q-2 (negco) is (b)) |

Kept, not reversed: decisions 2026-12-17, P-1 (estoque/sócio) (a): "the conversion of S1's grain debt into reais keeps the refusal while the company's stock lacks the corn; the missing entries are posted first" (it replaced the conditional P-1 of 2026-12-15). AC-6 keeps that refusal; if the user wants the new rule to reach it, that is a new decision.

## Out of scope

- The Marco Filho transfer itself (the user does it in the app after the deploy).
- The sale to Cevamix, its receivable, and any fee on Marco Filho's withdrawals: a `finance` fix, separate (Q-5 (negco)).
- Non-grain products below zero (Q-1 (negco), recommended no).
- Own-stock tickets posting below zero (S3, only if Q-2 (negco) is (b)).
- Valuing a negative company balance in inventory (grain has no value there).

## Open questions

Q-1 to Q-6 (negco), in the report to the Maestro, in pt-BR for the user. Their answers update this spec and the docs listed in [Rules this reverses](#rules-this-reverses).
