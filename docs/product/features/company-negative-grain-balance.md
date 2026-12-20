# The company's own grain stock may go negative, with confirmation

**Status:** S1 **ready** (2026-12-17; texts N1 to N38 approved by the user 2026-12-18 with his changes, except the closing ones on hold; Saldos unit order decided 2026-12-19). S2 **specified** (2026-12-19; AC-23 closed 2026-12-20): the user answered Q-8 to Q-14 (negco) on 2026-12-19; AC-23's mechanism is decided ([ADR 0052](../../adr/0052-company-negative-grain-balance.md) Amendment 1, A7/A7.1) and Q-16 (negco) is decided (a) (Maestro, 2026-12-20, under the user's delegation), so nothing in S2 waits any more. The S2 backend and S5 screens built on the 2026-12-17 rule are reworked to AC-17 to AC-23; the designer redrafts N27 to N35 and applies N9, N19, N25 and N39. S3 (scale loads) is a later backlog idea. Q-5 and Q-6 (negco) concern only the real case's transfer, done by the user after the deploy; they block nothing here.
**Backlog:** #145 (confirmed by the Maestro).
**Modules:** `inventory` (the balance rule, the `CHECK`, the balance list, the closing's adjustment), `mcp` (`preview_write` text and confirmation), `finance` (harvest position totals, harvest closing's sobra and `HarvestClosed`; receiving capacity read only), `weighing` (the repost of a sobra's tickets accepts an empty list; and, by Q-13 (negco), the repost of the loads when the negative is kept), frontend (`/estoque/movimentos/novo`, the reversal dialog, Saldos, harvest position, closing, home card).
**Company kinds:** `GrainMerchant` (the cerealista). The `inventory` rule depends on the product's category, not on the company kind, so a `Farm`'s own grain stock follows it too; a farm has no harvest closing, so its negative stays until an increase covers it (Q-7 (negco), non-blocking).
**Input:** the user's request of 2026-12-17 (Cerealista, Milho, safra "Milho safrinha 2026", Marco Filho, tickets 1044, 1085, 1093, 1129 to Cevamix), the user's answers of 2026-12-17, his change of 2026-12-18 (the closing's choice; B1 to B4), and his answers of 2026-12-19 (Q-8 to Q-14 (negco), the Saldos unit order, the entry into the closed harvest).
**Extends:** [negative-manual-movements](negative-manual-movements.md) (#82, ADR 0031) and [manual-movement-reversal](manual-movement-reversal.md) (ADR 0032) to the company's own grain stock; [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013).
**Rules linked, not copied:**
- [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md) (which balances may be negative)
- [inventory, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances), [Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes) and [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)
- [inventory, movements Errors](../../../backend/crates/inventory/docs/movements.md#errors)
- [inventory, A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica)
- [inventory, Manual reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#manual-reversals-adr-0032)
- [finance, The position](../../../backend/crates/finance/docs/harvest-position.md#the-position) and [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica); [finance, Events](../../../backend/crates/finance/docs/integration.md) (`HarvestClosed`)
- [finance, Receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md)

**Labels:** **[request]** the user asked it on 2026-12-17 · **[decided]** the user's answer of 2026-12-17, 2026-12-18 or 2026-12-19 · **[proposal]** my recommendation (texts: the designer drafts, the user approves when seen) · **[pending]** waits for the user's answer to the question named.

**Texts.** The pt-BR texts are the designer's, numbered N1 to N38 in `frontend/docs/design/screens/inventory/negative-balance.md` section 7 and in `frontend/docs/design/screens/finance/harvest-position.md`, `harvest-closing-form.md`, `harvest-closing.md` (branch `agent/ux-negco`). Approved by the user 2026-12-18 with his changes, **except** N27 to N35 and the closing clauses of N9, N19 and N25, held for the closing's new rule. 2026-12-19: N9's wording decided by the user (Q-14 (negco) (a)); N19 and N25 proposed the same way and N39 (the disabled "Sobra técnica" reason) proposed, all below, for the user to see; N27 to N35 redrafted by the designer to AC-17 to AC-23. Where an AC below quotes a text, the design spec's approved text wins.

No production data is changed by this feature. The Marco Filho transfer is done by the user (or the Maestro's assistant session with the user) in the app after the deploy, never by an agent.

## Problem [request]

- In corn, a cerealista ships out more than its book stock: the scale's moisture and impurity discounts at receiving take more than the grain really loses (the sobra técnica). Today any movement that would leave the company's own stock ("Estoque da companhia") below zero is refused:
  - the form, "Transferência → Correção de dono ou safra": "Saldo insuficiente no estoque da companhia.";
  - the assistant's preview: "O estoque da companhia nunca fica negativo." (`backend/mcp/src/tools.rs:166`).
- Who has it: the cerealista's owner and the clerk who fixes owners and harvests of loads already shipped.
- **Real case.** Tickets 1044, 1085, 1093 and 1129 (outbound to Cevamix, 132.320 kg = 2.205,33 sc) went out under the producer Marco Filho. 1.800 sc (108.000 kg) were his, bought by the Cerealista on 10/11/2026 (NF 4943749, R$ 64,00/sc, Funrural withheld; the purchase is registered). The rest was the Cerealista's own corn. Balances now: Marco Filho −136.912,44 kg (−2.281,87 sc); Estoque da companhia +112.498,31 kg. The correction the user wants: 136.912,44 kg from Estoque da companhia to Marco Filho, same safra, leaving Marco Filho at 0 and the company at −24.414,13 kg (−406,90 sc). Refused today.

### The real case's arithmetic (does not add up; Q-5 (negco))

| Figure | kg | sc |
|---|---|---|
| The 4 tickets | 132.320,00 | 2.205,33 |
| Bought from Marco Filho | 108.000,00 | 1.800,00 |
| Own corn in the tickets (tickets − bought) | 24.320,00 | 405,33 |
| "1.800 + 481,87" as stated | 136.912,44 | 2.281,87 |
| **Difference: the transfer moves more than the tickets** | **4.592,44** | **76,54** |
| Company after the transfer: 112.498,31 − 136.912,44 | −24.414,13 | −406,90 (correct) |

- The 481,87 sc is Marco Filho's whole negative minus 1.800, not the own corn in the tickets (405,33 sc).
- If nothing else moved Marco Filho's balance, he had +1.723,46 sc before; the tickets took 2.205,33 and the purchase took 1.800, so the purchase bought 76,54 sc more than he had left. Transferring 136.912,44 kg makes the company absorb those 76,54 sc; transferring 132.320 kg (the tickets) leaves Marco Filho at −76,54 sc and the company at −19.821,69 kg (−330,36 sc).
- In `finance`, these four tickets are Marco Filho's withdrawals (an exit of a producer's balance is a `Withdrawal`, never a sale; [finance, The position](../../../backend/crates/finance/docs/harvest-position.md#the-position)). A `Correction` transfer is ignored by `finance` ([transfer purposes](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes)): it fixes the balances, not the sale to Cevamix, its receivable, or a drying and cleaning fee charged on those withdrawals. The user decided on 2026-12-14 (A-18) that the Cevamix CTR2610 loads are Marco Filho's, not the Cerealista's sales; whether these four tickets are CTR2610 is not in the docs.

## The sobra técnica, decided [decided]

- **Side by side (Q-2 (negco) (a)).** Own-stock scale tickets keep being refused beyond the balance and keep feeding the closing as today. Only confirmed manual movements take the company's own grain stock below zero.
- ~~**At the closing (Q-3 (negco) (a)).** A negative company balance is sobra técnica recorded early: it joins the closing's sobra, valued at the lousa of the closing date (or a typed price, never 0, #113), enters the harvest result, and the adjustment brings the balance back to 0. Reopening never records it twice.~~ **Reversed by the user 2026-12-18.**
- **At the closing (user, 2026-12-18).** The closing never turns the negative into sobra técnica by itself. It shows the company's negative balance apart, and the owner chooses per line:
  - **"Sobra técnica"**: it enters the harvest result at the lousa (the sobra's price; #113, never 0) and the adjustment brings the balance to 0 (the 2026-12-17 behaviour, now only on this choice);
  - **"Cobrir com entrada"**: it is not profit; it stays out of the sobra and the result.
  - Why: the negative may be a missing entry (an entry never registered, "EST-01" in the user's words; the code is not in the docs), and then it is not profit.
  - **Decided 2026-12-19 (Q-8 to Q-13 (negco), all (a) except Q-10, the user's own rule):** "Cobrir com entrada" closes the harvest, the negative kept in stock, out of the sobra and the result, the line and the choice kept in the closing as history, shown again on a reopening if still negative; one line per product, one choice for its whole negative; whoever may close may choose "Cobrir com entrada", only the owner "Sobra técnica" (it creates result with no cash or grain coming in, the same reasoning as R2-Q1 and R2-Q4); nothing preselected; no close until every line has a choice (422); refused loads keep becoming sales at the closing and the company keeps the same negative.
  - **Added 2026-12-19:** after the close, the missing entry may still be posted into that closed harvest, for that product, up to the remaining negative; the closed-harvest lock never blocks it (AC-23; mechanism: ADR 0052 Amendment 1, A7/A7.1). **Decided 2026-12-20 (Q-16 (negco) (a)):** an entry above the remaining negative is refused whole, nothing written; the limit applies only to this entry, every other movement of a closed harvest stays as today.
- **Later (S3, backlog idea):** own-stock scale tickets posting below zero.

## Value, cost and money

| Area | Effect of a negative company **grain** balance | Source |
|---|---|---|
| Inventory value / average cost | none: grain has `value` 0 always; its prices live in `finance` | [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost) |
| Database | the `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` widens (sketch `quantity >= 0 OR value = 0`, ADR 0013:311; exact form by the Architect): no row rewritten; once a company balance is negative, the release rolls forward only | [Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances), [Release rollback](../../../backend/crates/inventory/docs/stock-balances.md#release-rollback) |
| `Correction` transfer | no purchase, sale, payable, receivable or Funrural | [Transfer purposes](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes) |
| Manual `Exit` of the company's stock | a `Sale` to the buyer with its receivable, as today, whatever the balance | finance stock-and-pricing.md, Applying a movement |
| Decrease adjustment | ignored by `finance` | tickets-and-purchases.md, A harvest's sobra técnica |
| Funrural | only on purchases with the producer's note (A-7); a negative company balance creates none and changes none | decisions 2026-12-14 (evening) A-7 |
| Harvest position | `company_stock` negative raises `uncovered`; it is discounted from "Da casa", never in "Devendo" | [The position](../../../backend/crates/finance/docs/harvest-position.md#the-position) |
| Receiving capacity | unchanged: the company's own grain is never counted | [receiving-capacity.md](../../../backend/crates/finance/docs/receiving-capacity.md) |
| Harvest closing | shown apart; only on the owner's choice "Sobra técnica" it joins the sobra, its value enters `total_result`, and `HarvestClosed` is published even with no tickets; on "Cobrir com entrada" it enters nothing and the harvest closes with the negative kept (2026-12-18; Q-8 (negco) (a), 2026-12-19) | [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica) |
| Closing's data and API | the choice is part of the close request and of the stored closing (history); this implies new fields in `POST /harvest-closings` and the closing/preview responses, and an **additive** `finance` migration (new columns on `finance.harvest_closing_products`, existing rows untouched; exact form by the Architect). Nothing dropped or narrowed; no production row changes (S2 never reached production) | ADR 0052 D4, D5 (to amend) |

**Non-grain (inputs, parts, fuel, residues) keeps refusing [decided, Q-1 (negco) (b)]:** each balance carries a weighted average cost, which has no meaning below zero. "Resíduo de Milho" (quirera) is category `animal_feed`, not `Grain` (production read of 2026-12-14), so it keeps refusing.

## User stories

- As the cerealista's owner, I want to move a load's corn from a producer to the company's own stock even when the company's book stock is short, so that the producer's balance is right and the sobra técnica shows as the company's.
- As the clerk, I want to see the company's current and resulting balance and confirm before it goes negative, so that a negative never happens by accident.
- As the owner, I want the assistant to show the same numbers and ask the same confirmation, so that I can fix it by chat too.
- As the owner, I want Saldos and the reports to show a negative company balance clearly, so that I know how much grain left beyond the book.
- ~~As the owner, I want the harvest closing to turn that negative into sobra técnica at the lousa price, so that the harvest result carries it.~~ (reversed 2026-12-18)
- As the owner, I want the harvest closing to show the company's negative balance apart and let me choose, per line, "sobra técnica" or "cobrir com entrada", so that a missing entry never shows as profit in the harvest result.
- As the owner, I want only me to be able to turn a negative into sobra técnica, so that no member creates harvest result with no cash or grain coming in.
- As the clerk, I want to post the missing entry into the closed harvest after the close, so that the negative is covered in the harvest it belongs to without reopening the closing.

## Slices

| # | Slice | AC | State |
|---|---|---|---|
| **S1** | Confirmed manual movements (correction origin, manual exit, decrease adjustment, reversal of a manual increase adjustment) may take the company's own **grain** stock below zero, on the screen and in the assistant; Saldos, the filter, the home card and the reports show it; non-grain and every other flow keep refusing | AC-1 to AC-16 | **ready** (texts: designer) |
| **S2** | The harvest closing shows the company's negative balance apart; the owner chooses per line "Sobra técnica" (into the sobra and the result) or "Cobrir com entrada" (not profit). Changed 2026-12-18: the backend and screens built on the automatic absorption are reworked | AC-17 to AC-23 | **specified** (Q-8 to Q-14 (negco) decided 2026-12-19; AC-23 decided 2026-12-20: mechanism ADR 0052 Amendment 1 A7/A7.1, Q-16 (negco) (a), refusal texts approved); nothing waits; texts N27 to N35 redrafted by the designer; N9 decided, N19, N25, N39 proposed |
| S3 | Own-stock outbound scale tickets post below zero; redesigns the closing, the refusal texts, #99 AC-4 and #101's alert; needs the Architect | — | idea (backlog row after #145) |

S1 is the thinnest slice that lets the user fix the real case after the deploy. S1 and S2 still go out in one release (ADR 0052 D7): until S2 is reworked, the old S2 (automatic absorption) must not reach production, since it contradicts the user's 2026-12-18 rule.

## Acceptance criteria

Example: Cerealista, product Milho (`Grain`), safra "Milho safrinha 2026", company balance +112.498,31 kg, Marco Filho −136.912,44 kg. Quantities in kg in the form (as today), sacas of 60 kg in the reports.

### S1. Which movements may take the company's own stock below zero

- **AC-1. Correction from the company's grain stock, confirmed.** [decided] Given a `Transfer` purpose `Correction` whose origin is the company's own balance of a `Grain` product (any crop: milho, soja, trigo, sorgo…) and a quantity above that balance, when it is sent with `confirm_negative_balance: true`, then it is registered in full: the company goes to −24.414,13 kg and Marco Filho to 0. Rule: [Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances).
- **AC-2. Without the confirmation, refused with the numbers.** [decided] Given the same transfer without the flag, then nothing is written and it answers 422 `negative_balance_unconfirmed` with `error.balance` (`owner_id` null, product, harvest or sem safra), `current` 112.498,31 kg and `resulting` −24.414,13 kg, as for a partner; never a silent negative. This replaces `insufficient_stock` for this case. Rule: [movements, Errors](../../../backend/crates/inventory/docs/movements.md#errors).
- **AC-3. Manual exit and decrease adjustment.** [decided] Given a manual `Exit` or a decrease `Adjustment` of the company's own grain stock beyond its balance, then AC-1 and AC-2 apply the same way. The manual exit is still a `Sale` to its buyer in `finance`, with its receivable. Rule: Negative balances; finance stock-and-pricing.md, Applying a movement.
- **AC-4. Reversal of a manual increase adjustment.** [decided] Given the reversal (`POST /movements/{id}/reverse`) of a manual increase adjustment of the company's grain stock that the balance no longer has, with `confirm_negative_balance`, then it is written below zero and `negative_balances` lists the company's balance; without it, `negative_balance_unconfirmed`. The harvest-closing guard (`harvest_closing_in_force`) is unchanged. Rule: [Manual reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#manual-reversals-adr-0032).
- **AC-5. Non-grain keeps refusing.** [decided, Q-1 (negco) (b)] Given any of AC-1 to AC-4 on a company balance of a product outside `Grain` (inputs, parts, fuel, quirera and other residues), then it is refused with `insufficient_stock` "Saldo insuficiente no estoque da companhia.", with or without the flag, and nothing is written.
- **AC-6. Still refused, flag or not.** [decided, Q-2 (negco) (a)] On the company's own stock, any product: an outbound scale ticket (refused, `Rejected` in `weighing`, the sobra técnica at the closing, as today); a loss; the origin of a `Sale` ("Venda") transfer to a producer; the conversion of a sócio's grain debt into reais (#127/#128; P-1 (estoque/sócio) (a), 2026-12-17); a transfer to another company; a field application; the reversal of an inbound ticket, a purchase, a sale or an input purchase: `insufficient_stock` as today, nothing written.
- **AC-7. Flag where not needed.** Given the flag on a movement that leaves every balance at 0 or above, then it is registered normally and the audit marks no confirmation (as #82 AC-6).
- **AC-8. Harvest and sem safra are separate balances.** Given the company negative in "Milho safrinha 2026" and positive sem safra, then the confirmation names only the harvest balance and never nets the two (as #82 AC-8).
- **AC-9. Already negative.** Given the company's balance already negative, then a further decrease asks the confirmation again, and the dialog says it "fica mais negativo" [proposal: text].
- **AC-10. Covering it.** Given a negative company balance, then any increase (a purchase, an inbound own-stock ticket, a correction from a partner, an increase adjustment, the closing's sobra) brings it toward 0; nothing else changes. "Negative" is the predicate `quantity < 0`. Rule: Negative balances.

### S1. Screen and assistant

- **AC-11. The form.** [decided; texts proposal] Given `/estoque/movimentos/novo`, a correction, manual exit or decrease adjustment from the company's grain stock beyond its balance, then the form no longer blocks: next to "Disponível: {saldo}" it warns "O estoque da companhia vai ficar negativo." [proposal]. The 422 of AC-2 opens the shared confirmation dialog, with product, harvest or "sem safra", current balance, quantity, resulting balance, e.g. "Estoque da companhia em Milho, safra Milho safrinha 2026: hoje 112.498,31 kg; depois deste lançamento, −24.414,13 kg." [proposal]; for a transfer, also the destination and its resulting balance (Marco Filho: 0,00 kg). "Lançar assim" resends with the flag; "Voltar" keeps the form. The reversal dialog (AC-4) uses the same step (manual-movement-reversal AC-23). For non-grain the form blocks as today. The 422 message for the company is proposed in [movements, Errors](../../../backend/crates/inventory/docs/movements.md#errors). **Texts (2026-12-18):** the approved ones are N1 to N8 and N10 to N16 of the design spec (the quotes above were proposals; the design spec wins). N9 (the closing question, with harvest) keeps "Lançar assim?"; its clause "O saldo negativo vira sobra técnica quando a safra for fechada…" is **withdrawn** (it contradicts the 2026-12-18 closing rule). **N9 (decided 2026-12-19, Q-14 (negco) (a)):** "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." (for a `Farm`, see Q-15 (negco)).
- **AC-12. The assistant's preview.** [decided; texts approved 2026-12-18: N36 to N38] Given a `preview_write` stock movement that takes the company's grain stock below zero, then the preview is ready, the item shows N37 (harvest) or N38 (sem safra), e.g. "Saldo negativo: este lançamento deixa o estoque da companhia em Milho, safra Milho safrinha 2026, em -406,90 sc (hoje: 1.874,97 sc). Ao confirmar, ele é lançado mesmo assim." — the minus is a **plain hyphen** "-" in the assistant's texts (user, 2026-12-18, B3; the screens keep U+2212) — and only then the body carries `confirm_negative_balance: true`, bound to the batch hash; the model's own flag is always dropped (as #82 AC-22). The tool description no longer says "O estoque da companhia nunca fica negativo." and says N36 instead. Non-grain keeps "Saldo insuficiente no estoque da companhia." and no token (#82 AC-23). A member without `stock_balance:read` gets #82 AC-24a: no numbers, no flag, so no negative. A direct `POST /movements` flag from an assistant or integration key keeps not being honoured.
- **AC-13. Who may confirm.** [decided, Q-4 (negco) (c); B4 2026-12-18] Whoever may register the movement (`movement:create`, or the owner), the same as for a partner. **The assistant** may leave the company's stock negative only with the user's confirmation on its preview (AC-12's token); **an integration key never**: its `confirm_negative_balance` on any movement that takes from the company's own stock is not honoured, so it gets `negative_balance_unconfirmed` (or `insufficient_stock` outside `Grain`) and nothing is written; the same for an assistant connection's direct flag on `POST /movements`. Rule: Negative balances.
- **AC-14. Audit.** Given a movement that left the company below zero, then its audit record carries `after.negative_balance_confirmed`, the actor (which tells the screen from the assistant), and `after.negative_balances` with `owner_id` null (as #82 AC-13).

### S1. Balances and reports

- **AC-15. Saldos and the home card.** [decided, Q-4 (negco) (b); B1, B2 2026-12-18] Given the company negative, then Saldos shows the "Estoque da companhia" row with the negative quantity and the badge **"Saldo negativo"** (the partner's badge; user, B1; before: "Negativo"); the row has **no "Registrar transferência"**, only "Registrar movimento" (user, B2); `GET /stock-balances?negative=true` includes it, and `negative=true&company_stock=true` lists only it. The home card "Saldos negativos" counts it (N23, no text change). The notice N19 is approved up to "…um ajuste de «Aumentar o saldo»"; its closing clause "no fechamento da safra, ele vira sobra técnica" is **withdrawn** (contradicts the 2026-12-18 rule). **N19 (proposed 2026-12-19, as Q-14 (negco) (a)):** "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." (for a `Farm`, see Q-15 (negco)). **Units (user, 2026-12-19):** every grain row of the Saldos table, the company's and the partners' alike, shows the sacas of 60 kg on top and the kg below (e.g. "−406,90 sc" over "−24.414,13 kg"); this reverses the current Saldos design (kg on top, sacas under; `frontend/docs/design/screens/inventory/stock-balances.md`, quantity column), which the designer changes; the API keeps answering in grams. Non-grain rows keep their unit only. Rule: [stock-balances, Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes).
- **AC-16. Reports don't break or hide it.** [decided, Q-4 (negco) (a)]
  - Harvest position: "Estoque da companhia na safra: −406,90 sc", and "Descoberto" uses it (to deliver − (−406,90 + to receive)). In "Saldos por dono" the company's row shows −406,90 sc in the house group; "Da casa" = the sócios' positive balances − 406,90 sc; "Devendo" counts only partners and leaves the company out; "Total no silo" stays the net sum. The closing preview and a stored closing show it the same way. Unchanged by 2026-12-18. The line N25 under "Cobertura das vendas" keeps its first part; its clause "no fechamento da safra, ele vira sobra técnica" is **withdrawn**. **N25 (proposed 2026-12-19, as Q-14 (negco) (a)):** "O estoque da companhia está negativo: saiu mais grão do que o estoque tinha. A conta acima já desconta isso. No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." In the closing form's preview, where the choice is on the same screen, the designer may drop the last sentence. N26 is approved. Rule: [The position](../../../backend/crates/finance/docs/harvest-position.md#the-position).
  - Receiving capacity: the figure is the same with the company at −406,90 sc as at +1.875 sc (the company's grain never counts); the screen loads with no error.
  - A test per report proves it answers with a negative company balance.

### S2. Harvest closing (changed 2026-12-18)

**Reversed 2026-12-18:** the AC-17 of 2026-12-17 ("The negative joins the sobra": the preview proposes the negative as sobra, with no choice) and the formula "sobra = tickets − balance, a negative balance adding to it". The S2 backend (`ClosingSurplus::quantity_of`, `surplus_event`) and the S5 closing screens built on it are reworked to the ACs below.

Example: Milho, company at −406,90 sc in "Milho safrinha 2026", lousa of the closing date R$ 120,00/sc; with refused loads, 100,00 sc of them.

- **AC-17. The negative is shown apart, never absorbed by itself.** [decided 2026-12-18] Given the company's balance of a product in the harvest below zero, when the owner opens the closing (preview), then the product shows the negative on a line of its own (406,90 sc), apart from the loads' sobra, with the two choices "Sobra técnica" and "Cobrir com entrada" (labels: the user's words; final texts by the designer); the loads' sobra is the refused loads' weight minus the company's balance only when that balance is positive (with a negative, the loads' sobra is the loads' weight: 100,00 sc; with no loads, 0); nothing of the negative is in "Sobra técnica", "Valor da sobra" or "Resultado total" until the owner chooses "Sobra técnica". Rule: [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica).
- **AC-18. Reopening.** [decided 2026-12-17, kept for the "Sobra técnica" choice] Given a closing in which the owner chose "Sobra técnica" for a negative and its sobra was recorded, when reopened and closed again, then that sobra is "Sobra já lançada" and never recorded twice: the new closing sees only a negative left by movements since. [decided 2026-12-19, Q-8 (negco) (a)] Given a closing whose line was "Cobrir com entrada", when it is reopened and the company's balance of that product in the harvest is still below zero, then the new closing shows the line again, with the current negative and no choice preselected (AC-21); if an entry brought it to 0 or above, no line.
- **AC-19. "Sobra técnica".** [decided 2026-12-18] Given the line, when the owner chooses "Sobra técnica" and closes, then the 406,90 sc join the product's sobra (with loads: 100,00 + 406,90 = 506,90 sc), valued at the product's sobra price (the lousa of the closing date prefilled; a typed price above 0; never 0, #113): R$ 48.828,00 for the negative's part; the value enters "Resultado total"; the closing publishes `HarvestClosed` with the product's quantity (`ticket_ids` empty when there are no loads); `inventory` records the increase adjustment ("Sobra técnica do fechamento da safra …"), which brings the company to 0 (to 0 after the loads' repost, with loads); nothing is reposted in `weighing` when there are no loads. Rule: [A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica).
- **AC-20. "Cobrir com entrada".** [decided 2026-12-18: the choice and "not profit"; 2026-12-19: Q-8 (negco) (a)] Given the line, when the user chooses "Cobrir com entrada" and closes, then the harvest is closed; nothing of the negative enters the sobra, "Valor da sobra" or "Resultado total", and the closing records no adjustment for it; the company's balance stays −406,90 sc until an entry covers it (a purchase, an inbound own-stock ticket, a `Correction` from a partner, an increase adjustment; AC-10, AC-23); the stored closing keeps the line and the choice ("A cobrir com entrada: 406,90 sc"; final text by the designer) as history; a later entry changes nothing in the stored closing.
- **AC-21. Every negative line needs a choice.** [decided 2026-12-19, Q-9, Q-11, Q-12 (negco) (a)] Given a product whose company balance in the harvest is negative, then it has exactly one line for its whole negative (no split; sem safra is never in a closing), with no choice preselected. When the user closes without a choice for every such line, then the screen keeps "Fechar safra" disabled, and the server refuses the close with 422 (`invalid` on that product's choice field; name by the Architect) and saves nothing. A product with no negative needs no choice.
- **AC-21a. Who chooses what.** [decided 2026-12-19, Q-10 (negco), the user's rule] Given a user who may close (the owner, or a member with `harvest_closing:create`), then he may choose "Cobrir com entrada" for any line and close. Only the owner may choose "Sobra técnica", because it creates harvest result with no cash or grain coming in (same reasoning as R2-Q1 and R2-Q4). Given a member who is not the owner, then "Sobra técnica" is shown disabled with the reason N39 [proposal]: "Só o dono da empresa pode escolher sobra técnica, porque ela entra no resultado da safra sem entrada de dinheiro nem de grão."; and a close request from him with "Sobra técnica" on any line is refused (403, code by the Architect), nothing saved. No new permission. The loads' sobra (refused tickets) is not this choice and is unchanged.
- **AC-22. Refused loads with "Cobrir com entrada".** [decided 2026-12-19, Q-13 (negco) (a)] Given refused loads of 100,00 sc and the line "Cobrir com entrada", when the closing is recorded, then the loads' sobra (100,00 sc) is still recorded, the loads are reposted as sales to their buyers, and the company stays at the same negative, −406,90 sc. Today's rules would refuse the repost (the adjustment takes the company to −306,90 sc and each reposted load's exit would take it below zero again, which a ticket never may, AC-6); the Architect makes the repost net against the closing's adjustment (ADR 0052 D4 amendment). AC-6 (a ticket never takes the company below zero) is unchanged outside this repost.
- **AC-23. The missing entry into the closed harvest.** [decided 2026-12-19, the user's added requirement; **decided 2026-12-20**: mechanism [ADR 0052](../../adr/0052-company-negative-grain-balance.md) Amendment 1, A7/A7.1; Q-16 (negco) (a); texts approved] Rule: ADR 0052 Amendment 1, A7 and A7.1.
  - **AC-23a. The cover entry.** Given the harvest "Milho safrinha 2026" closed with the Milho line "Cobrir com entrada" and the company still at −406,90 sc in it, when the clerk posts the missing entry for Milho into that closed harvest from the closing's line, then it is an increase adjustment of the company's stock in the closing's harvest, tied to the closing by `covers_closing_id`; it is registered in that harvest and brings the company's balance toward 0, and no closed-harvest guard (e.g. `harvest_closing_in_force`) refuses it; the closing is not reopened and its stored line does not change (AC-20).
  - **AC-23b. The remaining negative.** The remaining negative is `min(N − covered, max(−live, 0))`, where N is the closing line's negative, `covered` what this closing's cover entries for the product already put in, and `live` the company's current balance of the product in the harvest. Given the company at −406,90 sc and nothing covered, an entry of 406,90 sc is accepted and leaves 0; an entry of 200,00 sc is accepted and leaves 206,90 sc to cover.
  - **AC-23c. Above the remaining negative, refused whole.** [Q-16 (negco) (a)] Given a remaining negative of 406,90 sc, when the clerk posts 500,00 sc, then nothing is written (no part goes into the closed harvest nor elsewhere) and it answers 422 `negative_cover_exceeds` with "A entrada de 500,00 sc passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026: 406,90 sc. Lance no máximo 406,90 sc." (template: "A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}: {restante} sc. Lance no máximo {restante} sc."). Given a user without `stock_balance:read`, then the message has no remaining figure, always in sc: "A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}."
  - **AC-23d. Nothing left to cover.** Given the closing's line already covered (remaining 0), when an entry is posted by that closing, then nothing is written and it answers 422 `negative_cover_settled` with "O saldo negativo de {produto} na safra {safra} já foi coberto. Não há mais entrada a lançar por este fechamento." A product of that harvest with no "Cobrir com entrada" line gets no exception (ADR 0052 A7.1 R4: `negative_cover_not_chosen`).
  - **AC-23e. Only this entry is limited.** The limit applies only to this cover entry into a closed harvest. Purchases, tickets and every other movement of a closed harvest stay as today.

### Tests the request names [request]

- grain correction leaving the company negative: succeeds with the flag, refused without it (AC-1, AC-2);
- non-grain from the company: still refused, with the flag (AC-5);
- reports with a negative company balance (AC-16);
- the assistant's preview and apply (AC-12).
- added 2026-12-18: the closing with a negative and no choice, with "Sobra técnica", with "Cobrir com entrada", each with and without refused loads; reopening after each (AC-17 to AC-22); an integration key's flag on a company movement (AC-13).
- added 2026-12-19: a `harvest_closing:create` member closing with "Cobrir com entrada" (accepted) and with "Sobra técnica" (403) (AC-21a); the missing entry into the closed harvest, up to and beyond the remaining negative (AC-23).

## Rules this changes (2026-12-18)

| Where | Before (2026-12-17) | Now |
|---|---|---|
| this spec: Q-3 (negco) (a), AC-17, the S2 story | the negative joins the sobra by itself | shown apart; the owner chooses "Sobra técnica" or "Cobrir com entrada" (marked reversed above) |
| `backend/crates/finance/docs/harvest-position.md`, The sobra técnica | negative is "sobra recorded early"; sobra = tickets − balance, a negative adding | sobra from a negative only on the choice; the formula with a negative depends on the choice |
| `backend/crates/finance/docs/glossary.md` (Sobra técnica), `integration.md` (`HarvestClosed`) | the negative always in `surplus_quantity` | only when chosen |
| `backend/crates/inventory/docs/stock-balances.md`, Negative balances | "at the closing it joins the sobra" | the owner chooses at the closing; B4 (integration keys never) written |
| `backend/crates/inventory/docs/tickets-and-purchases.md`, A harvest's sobra técnica | the negative always part of the sobra | only when the owner chose "Sobra técnica" |
| `docs/product/features/harvest-close.md`, the chosen way | "that negative joins the sobra at the closing" | on the owner's choice |
| ADR 0052 D4, D5, D8, D9, Consequences | automatic absorption, no API shape change | **the Architect amends them** (not the PO) |
| design texts N9, N19, N25 (closing clauses), N27 to N35 | "vira sobra técnica" | N9 decided, N19 and N25 proposed (2026-12-19, "você escolhe… no fechamento da safra"); N27 to N35 redrafted by the designer to AC-17 to AC-23 |
| `frontend/docs/design/screens/inventory/stock-balances.md`, quantity column (2026-12-19) | grain "12.500 kg" with "208,33 sc" under it | sacas on top, kg below, every row (AC-15); the designer changes it |

## Rules this reverses (written 2026-12-17)

Each is marked "reversed 2026-12-17 for manual grain movements, see #145" where it stood, or replaced in the module doc.

| Where | Before | Now |
|---|---|---|
| `backend/crates/inventory/CLAUDE.md`, Stock and owners | "A balance is never negative, except a partner's… (the company's own stock…) is rejected" | the company's own `Grain` balance also may, on confirmation, by the four manual movements |
| `backend/crates/inventory/docs/stock-balances.md` (quantity row, Negative balances, `CHECK`, rollback, Routes, Tables) | company `Never`; `negative=true&company_stock=true` empty | company grain `OnConfirmation`; listed and counted; `CHECK` to widen |
| `backend/crates/inventory/docs/movements.md`, Errors | `negative_balance_unconfirmed` only for partners | also the company's grain (text proposed) |
| `backend/crates/inventory/docs/tickets-and-purchases.md`, Tickets and A harvest's sobra técnica | "because the company's own stock is never negative" | tickets still refused; the sobra also covers a negative balance |
| `backend/crates/inventory/docs/transfers-and-reversals.md`, Manual reversals | "The company's own stock is never below zero…, flag or not" | outside `Grain` only |
| `backend/crates/finance/docs/harvest-position.md` (position totals, The sobra técnica, close) | never negative; sobra only from tickets; `HarvestClosed` only with tickets | negative joins the sobra (changed 2026-12-18: only on the owner's choice); "Da casa"/"Devendo" rule; event with a sobra above 0 |
| `backend/crates/finance/docs/integration.md` (`HarvestClosed`), `glossary.md` (Sobra técnica) | only with tickets | also a negative balance |
| `docs/product/features/negative-manual-movements.md` (principle 1, AC-4, AC-11, AC-23) | "never negative" | marked reversed |
| `docs/product/features/negative-producer-balance.md` (intro, AC-4b, q1, Q-A, AC-11) | company keeps refusing | marked reversed; AC-2 (tickets) holds |
| `docs/product/features/manual-movement-reversal.md` (rule 10, AC-7, AC-23, Q-2) | company never | marked reversed |
| `docs/product/features/reverse-manual-adjustment.md`, `harvest-close.md`, `sale-grain-source.md` | never negative | marked reversed |
| `docs/adr/0013`, `0031`, `0032` D4, `0046` | "rejected" | **the Architect amends them** (not the PO) |
| `backend/mcp/src/tools.rs:166` | "O estoque da companhia nunca fica negativo." | removed by `backend-dev` (AC-12) |

Not reversed: `docs/product/features/outbound-fifo-by-harvest.md` AC-4 and backlog #101 (scale tickets keep refusing; they change only with S3); the sócio grain-debt conversion's refusal (P-1 (estoque/sócio) (a), 2026-12-17).

## Out of scope

- The Marco Filho transfer itself (the user does it in the app after the deploy).
- The sale to Cevamix, its receivable, and any fee on Marco Filho's withdrawals: a `finance` fix, separate (Q-5 (negco)).
- Non-grain products below zero (Q-1 (negco) (b)).
- Own-stock scale tickets posting below zero (S3, backlog idea).
- Valuing a negative company balance in inventory (grain has no value there).

## Questions

### Answered by the user, 2026-12-17

| # | Answer |
|---|---|
| Q-1 (negco) | (b) every `Grain` product (milho, soja, trigo, sorgo…); quirera, residues and non-grain keep refusing |
| Q-2 (negco) | (a) only confirmed manual movements (correção de dono/safra, saída manual, ajuste para menos, estorno de ajuste); scale loads keep refusing and stay the sobra técnica; the "Venda" transfer, the other AC-6 cases and the sócio grain-debt conversion keep refusing |
| Q-3 (negco) | ~~(a) at the closing the negative joins the sobra técnica, at the lousa of the date, into the harvest result~~ **reversed 2026-12-18** (see below); reopening never records a recorded sobra twice (kept) |
| Q-4 (negco) | (a) the position shows it on "Estoque da companhia", discounted from "Da casa", not in "Devendo"; (b) the home "Saldos negativos" card counts it; (c) whoever registers movements may confirm |
| Contract | the same as the producer's negative balance: `confirm_negative_balance`, preview with current → resulting, no silent negative; the MCP line "O estoque da companhia nunca fica negativo." goes |

### Answered by the user, 2026-12-18

| # | Answer |
|---|---|
| Closing | the closing does **not** turn the company's negative into sobra técnica by itself; it shows it apart and the owner chooses per line "sobra técnica" (into the result at the lousa) or "cobrir com entrada" (the negative may be a missing entry, EST-01, and then it is not profit). Reverses Q-3 (negco) (a) |
| Texts | N1 to N38 approved with his changes (the designer applies them), except the closing ones held (N27 to N35; the closing clauses of N9, N19, N25) |
| B1 | the badge is "Saldo negativo" (AC-15) |
| B2 | a negative company row has no "Registrar transferência", only "Registrar movimento" (AC-15) |
| B3 | the assistant writes the minus as a plain hyphen (AC-12) |
| B4 | the assistant may leave the company stock negative only with the user's confirmation on its preview; integrations never (AC-13) |
| Everything else | as decided 2026-12-17 |

### Answered by the user, 2026-12-19

| # | Answer |
|---|---|
| Saldos units | sacas on top and kg below on every grain row, partners included (AC-15) |
| Q-8 (negco) | (a) "Cobrir com entrada" closes the harvest; the negative stays in stock, out of the sobra and the result; the closing keeps the line and the choice as history; a reopening shows the line again if still negative (AC-18, AC-20). **Added:** after the close, the missing entry may be posted into that closed harvest, for that product, up to the remaining negative; the closed-harvest lock never blocks it (AC-23; mechanism: ADR 0052 Amendment 1, A7/A7.1) |
| Q-9 (negco) | (a) one line per product, one choice for its whole negative (AC-21) |
| Q-10 (negco) | the user's own rule: whoever may close (owner or `harvest_closing:create`) may choose "Cobrir com entrada" and close; only the owner may choose "Sobra técnica" (result with no cash or grain in; as R2-Q1, R2-Q4); a non-owner sees it disabled with a short reason (AC-21a, N39 proposed) |
| Q-11 (negco) | (a) nothing preselected (AC-21) |
| Q-12 (negco) | (a) "Fechar safra" disabled until every line has a choice; the server refuses with 422 (AC-21) |
| Q-13 (negco) | (a) refused loads keep becoming sales at the closing; the company keeps the same negative (AC-22) |
| Q-14 (negco) | (a) N9: "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada."; N19 and N25 adjusted the same way (proposed in AC-15, AC-16) |

### Decided 2026-12-20 (Maestro, under the user's delegation of 2026-12-19)

| # | Answer |
|---|---|
| Q-16 (negco) | (a) an entry into the closed harvest above the remaining negative is refused whole, nothing written; the limit applies only to this entry, purchases, tickets and other movements of a closed harvest stay as today; texts `negative_cover_exceeds` (with and without `stock_balance:read`) and `negative_cover_settled` approved (AC-23c, AC-23d) |
| AC-23 mechanism | the Architect's, [ADR 0052](../../adr/0052-company-negative-grain-balance.md) Amendment 1, A7/A7.1: an increase adjustment of the company's stock in the closing's harvest, tied by `covers_closing_id`; remaining = min(N − covered, max(−live, 0)) (AC-23a, AC-23b) |

### Open (asked 2026-12-19)

- **Q-15 (negco). N9, N19 and N25 for a farm** (non-blocking; default (a)). A `Farm` has no harvest closing (Q-7 (negco)), so "No fechamento da safra, você escolhe…" would promise a choice a farm never gets. N19 is one text for any company. (a) **[recommended]** a `GrainMerchant` sees the "no fechamento da safra" sentence; a `Farm` sees the cover advice only: N9 as N10 ("Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»."), N19 ending after «Aumentar o saldo». (The position page with N25 is the cerealista's only.) Cheap: the screen knows the company kind. (b) The same text for both: simpler, but wrong for the farm.
- **Q-16 (negco). The entry into the closed harvest beyond the remaining negative.** **Decided 2026-12-20: (a)**, recorded by the Maestro under the user's delegation (on 2026-12-19 the user accepted the capped cover entry "capped at the remaining negative, for that product only, with nothing else unlocked", and the rest "as you recommended"); the limit applies only to this entry; refusal texts approved (AC-23c, AC-23d). Options as asked: the company is at −406,90 sc in the closed harvest and the clerk posts an entry of 500,00 sc there. (a) **[recommended]** refused with the numbers ("Esta safra está fechada: a entrada pode cobrir só o saldo negativo de 406,90 sc." [proposal]), nothing written; the clerk posts 406,90 sc into the closed harvest and the rest into the open one. Plain and auditable; matches "limited to the remaining negative". (b) Capped: 406,90 sc go into the closed harvest and 93,10 sc into another harvest the clerk picks; one action, but one movement in two harvests, more mechanism. (c) Accepted in full, the company ending at +93,10 sc in the closed harvest: drops the limit the user set. Also to confirm with (a): the limit applies only to this entry into a closed harvest; purchases, tickets and other movements of a closed harvest stay accepted as today ("the closing never blocks anything", finance `harvest-position.md`).
- **Q-17 (negco). Unit order outside Saldos** (non-blocking; default (a)). The 2026-12-19 decision names the Saldos table. The movement detail and the confirmation dialog show grain "kg with the sacas under it"; the harvest position shows "sc (kg)". (a) **[recommended]** only Saldos changes now; the rest stays until the user asks. (b) Sacas first on every grain quantity on every screen: consistent, but a wider change outside #145.

### Asked 2026-12-18, answered 2026-12-19 (kept for the options)

- **Q-8 (negco). What "Cobrir com entrada" does to the closing.** (a) **[recommended]** the closing closes; the negative stays in the stock, out of the sobra and the result; the stored closing keeps the line and the choice as history; the clerk registers the missing entry later; a reopening shows the line again if still negative. Fits "the closing never blocks anything". (b) The closing waits: saved but "aguardando entrada", finished by itself when the balance reaches 0 (a new state and a subscriber; heavier; the result is unknown until then). (c) The closing is refused while any line is "cobrir com entrada" (the owner registers the entry first, then closes; then the choice is pointless: he could just register the entry before closing).
- **Q-9 (negco). What a "line" is.** (a) **[recommended]** one per product of the harvest (the company has one balance per product per harvest; sem safra is never in a closing), the whole negative one choice. (b) The owner may split a line (part sobra, part to cover, typed in sacas): more flexible, adds a typed quantity and its checks; the same can be reached by registering the known entry before closing.
- **Q-10 (negco). Who chooses.** (a) **[recommended]** whoever may close (owner or `harvest_closing:create`), no new permission. (b) Owner only (a member with `harvest_closing:create` could then not close a harvest with a negative).
- **Q-11 (negco). The default.** (a) **[recommended]** none: each line must be chosen. (b) "Cobrir com entrada" preselected (safe for the result; a careless close leaves the negative). (c) "Sobra técnica" preselected (the old behaviour; the risk the user wants to avoid).
- **Q-12 (negco). Nothing chosen.** (a) **[recommended]** the close is refused (422 on the line), nothing saved; the screen keeps "Fechar safra" disabled. (b) Treated as "Cobrir com entrada". Goes with Q-11.
- **Q-13 (negco). Refused loads with "Cobrir com entrada" (AC-22).** The loads' repost would be refused (a ticket never takes the company below zero). (a) **[recommended]** the loads are still the sobra and are reposted as sales; the company stays at the same negative (the Architect makes the repost net against the closing's adjustment). (b) The loads of that product wait (stay refused) until the negative is covered; the closing records no sobra for that product. (c) A product with refused loads may only choose "Sobra técnica".
- **Q-14 (negco). The withdrawn clauses of N9, N19, N25.** (a) **[recommended]** say the choice comes at the closing, e.g. N9: "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." (b) Drop the closing and keep only the cover advice, as N10: "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»." Final words by the designer; the user sees them.

### Still open (non-blocking)

- **Q-5 (negco)**, the real case only: transfer 136.912,44 kg (Marco Filho at 0, the company absorbs 76,54 sc more) or 132.320 kg (the tickets; Marco Filho stays at −76,54 sc)? And are these tickets CTR2610 (the `finance` side of the Cevamix sale)? Decided by the user when doing the transfer.
- **Q-6 (negco)**, the real case only: use today's workaround (increase adjustment "Sobra técnica", then the correction) before the deploy? Moot once S1 ships.
- **Q-7 (negco)**, new: a farm (`Farm`) has no harvest closing, so its negative own grain stock is never absorbed as sobra. Recommended: same rule as the cerealista; the farm covers it by hand with an increase adjustment. Default until the user says otherwise.
