# The company's own grain stock may go negative, with confirmation

**Status:** **ready 2026-12-17** (S1, S2): the user answered Q-1 to Q-4 (negco) on 2026-12-17 and the rules are in the module docs. The pt-BR texts below are proposals until the Product Designer drafts them and the user sees them. S3 (scale loads) is a later backlog idea. Q-5 and Q-6 (negco) concern only the real case's transfer, done by the user after the deploy; they block nothing here.
**Backlog:** #145 (confirmed by the Maestro).
**Modules:** `inventory` (the balance rule, the `CHECK`, the balance list, the closing's adjustment), `mcp` (`preview_write` text and confirmation), `finance` (harvest position totals, harvest closing's sobra and `HarvestClosed`; receiving capacity read only), `weighing` (only: the repost of a sobra's tickets accepts an empty list), frontend (`/estoque/movimentos/novo`, the reversal dialog, Saldos, harvest position, closing, home card).
**Company kinds:** `GrainMerchant` (the cerealista). The `inventory` rule depends on the product's category, not on the company kind, so a `Farm`'s own grain stock follows it too; a farm has no harvest closing, so its negative stays until an increase covers it (Q-7 (negco), non-blocking).
**Input:** the user's request of 2026-12-17 (Cerealista, Milho, safra "Milho safrinha 2026", Marco Filho, tickets 1044, 1085, 1093, 1129 to Cevamix) and the user's answers of 2026-12-17.
**Extends:** [negative-manual-movements](negative-manual-movements.md) (#82, ADR 0031) and [manual-movement-reversal](manual-movement-reversal.md) (ADR 0032) to the company's own grain stock; [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013).
**Rules linked, not copied:**
- [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md) (which balances may be negative)
- [inventory, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md#negative-balances), [Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes) and [Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)
- [inventory, movements Errors](../../../backend/crates/inventory/docs/movements.md#errors)
- [inventory, A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica)
- [inventory, Manual reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#manual-reversals-adr-0032)
- [finance, The position](../../../backend/crates/finance/docs/harvest-position.md#the-position) and [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica); [finance, Events](../../../backend/crates/finance/docs/integration.md) (`HarvestClosed`)
- [finance, Receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md)

**Labels:** **[request]** the user asked it on 2026-12-17 · **[decided]** the user's answer of 2026-12-17 · **[proposal]** my recommendation (texts: the designer drafts, the user approves when seen).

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
- **At the closing (Q-3 (negco) (a)).** A negative company balance is sobra técnica recorded early: it joins the closing's sobra, valued at the lousa of the closing date (or a typed price, never 0, #113), enters the harvest result, and the adjustment brings the balance back to 0. Reopening never records it twice.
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
| Harvest closing | the negative joins the sobra; its value enters `total_result`; `HarvestClosed` is published even with no tickets | [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica) |

**Non-grain (inputs, parts, fuel, residues) keeps refusing [decided, Q-1 (negco) (b)]:** each balance carries a weighted average cost, which has no meaning below zero. "Resíduo de Milho" (quirera) is category `animal_feed`, not `Grain` (production read of 2026-12-14), so it keeps refusing.

## User stories

- As the cerealista's owner, I want to move a load's corn from a producer to the company's own stock even when the company's book stock is short, so that the producer's balance is right and the sobra técnica shows as the company's.
- As the clerk, I want to see the company's current and resulting balance and confirm before it goes negative, so that a negative never happens by accident.
- As the owner, I want the assistant to show the same numbers and ask the same confirmation, so that I can fix it by chat too.
- As the owner, I want Saldos and the reports to show a negative company balance clearly, so that I know how much grain left beyond the book.
- As the owner, I want the harvest closing to turn that negative into sobra técnica at the lousa price, so that the harvest result carries it.

## Slices

| # | Slice | AC | State |
|---|---|---|---|
| **S1** | Confirmed manual movements (correction origin, manual exit, decrease adjustment, reversal of a manual increase adjustment) may take the company's own **grain** stock below zero, on the screen and in the assistant; Saldos, the filter, the home card and the reports show it; non-grain and every other flow keep refusing | AC-1 to AC-16 | **ready** (texts: designer) |
| **S2** | The harvest closing takes the company's negative balance into the sobra | AC-17, AC-18 | **ready**, after S1 (needs a negative to exist; may be built in parallel against the docs) |
| S3 | Own-stock outbound scale tickets post below zero; redesigns the closing, the refusal texts, #99 AC-4 and #101's alert; needs the Architect | — | idea (backlog row after #145) |

S1 is the thinnest slice that lets the user fix the real case after the deploy.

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

- **AC-11. The form.** [decided; texts proposal] Given `/estoque/movimentos/novo`, a correction, manual exit or decrease adjustment from the company's grain stock beyond its balance, then the form no longer blocks: next to "Disponível: {saldo}" it warns "O estoque da companhia vai ficar negativo." [proposal]. The 422 of AC-2 opens the shared confirmation dialog, with product, harvest or "sem safra", current balance, quantity, resulting balance, e.g. "Estoque da companhia em Milho, safra Milho safrinha 2026: hoje 112.498,31 kg; depois deste lançamento, −24.414,13 kg." [proposal]; for a transfer, also the destination and its resulting balance (Marco Filho: 0,00 kg). "Lançar assim" resends with the flag; "Voltar" keeps the form. The reversal dialog (AC-4) uses the same step (manual-movement-reversal AC-23). For non-grain the form blocks as today. The 422 message for the company is proposed in [movements, Errors](../../../backend/crates/inventory/docs/movements.md#errors). Words by the Product Designer; the user sees them before they count as approved.
- **AC-12. The assistant's preview.** [decided; texts proposal] Given a `preview_write` stock movement that takes the company's grain stock below zero, then the preview is ready, the item shows "Saldo negativo: este lançamento deixa o estoque da companhia em {produto}, safra {safra} (ou "sem safra"), em {resultante} (hoje: {atual}). Ao confirmar, ele é lançado mesmo assim." [proposal], and only then the body carries `confirm_negative_balance: true`, bound to the batch hash; the model's own flag is always dropped (as #82 AC-22). The tool description no longer says "O estoque da companhia nunca fica negativo." Non-grain keeps "Saldo insuficiente no estoque da companhia." and no token (#82 AC-23). A member without `stock_balance:read` gets #82 AC-24a: no numbers, no flag, so no negative. A direct `POST /movements` flag from an assistant or integration key keeps not being honoured.
- **AC-13. Who may confirm.** [decided, Q-4 (negco) (c)] Whoever may register the movement (`movement:create`, or the owner), the same as for a partner. Rule: Negative balances.
- **AC-14. Audit.** Given a movement that left the company below zero, then its audit record carries `after.negative_balance_confirmed`, the actor (which tells the screen from the assistant), and `after.negative_balances` with `owner_id` null (as #82 AC-13).

### S1. Balances and reports

- **AC-15. Saldos and the home card.** [decided, Q-4 (negco) (b)] Given the company negative, then Saldos shows the "Estoque da companhia" row with the negative quantity and the "Negativo" badge; `GET /stock-balances?negative=true` includes it, and `negative=true&company_stock=true` lists only it. The home card "Saldos negativos" counts it. Its wording, today about producers, is the designer's [proposal]. Rule: [stock-balances, Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes).
- **AC-16. Reports don't break or hide it.** [decided, Q-4 (negco) (a)]
  - Harvest position: "Estoque da companhia na safra: −406,90 sc", and "Descoberto" uses it (to deliver − (−406,90 + to receive)). In "Saldos por dono" the company's row shows −406,90 sc in the house group; "Da casa" = the sócios' positive balances − 406,90 sc; "Devendo" counts only partners and leaves the company out; "Total no silo" stays the net sum. The closing preview and a stored closing show it the same way. Rule: [The position](../../../backend/crates/finance/docs/harvest-position.md#the-position).
  - Receiving capacity: the figure is the same with the company at −406,90 sc as at +1.875 sc (the company's grain never counts); the screen loads with no error.
  - A test per report proves it answers with a negative company balance.

### S2. Harvest closing

- **AC-17. The negative joins the sobra.** [decided, Q-3 (negco) (a)] Given the company's balance of a product in the harvest at −406,90 sc and no refused own-stock tickets, when the owner closes, then the preview proposes a sobra of 406,90 sc valued at the price typed (the lousa of the closing date prefilled, #113: never 0); its value enters "Resultado total"; the closing publishes `HarvestClosed` (with empty `ticket_ids`); `inventory` records the increase adjustment, which brings the company to 0; nothing is reposted in `weighing`. With refused tickets too, the sobra = their weight + 406,90 sc (the formula tickets − balance). Rule: [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica); [A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica).
- **AC-18. Reopening.** [decided] Given a closing whose sobra covered a negative, when reopened and closed again, then that sobra is "Sobra já lançada" and never recorded twice: the new closing sees only a negative left by movements since.

### Tests the request names [request]

- grain correction leaving the company negative: succeeds with the flag, refused without it (AC-1, AC-2);
- non-grain from the company: still refused, with the flag (AC-5);
- reports with a negative company balance (AC-16);
- the assistant's preview and apply (AC-12).

## Rules this reverses (written 2026-12-17)

Each is marked "reversed 2026-12-17 for manual grain movements, see #145" where it stood, or replaced in the module doc.

| Where | Before | Now |
|---|---|---|
| `backend/crates/inventory/CLAUDE.md`, Stock and owners | "A balance is never negative, except a partner's… (the company's own stock…) is rejected" | the company's own `Grain` balance also may, on confirmation, by the four manual movements |
| `backend/crates/inventory/docs/stock-balances.md` (quantity row, Negative balances, `CHECK`, rollback, Routes, Tables) | company `Never`; `negative=true&company_stock=true` empty | company grain `OnConfirmation`; listed and counted; `CHECK` to widen |
| `backend/crates/inventory/docs/movements.md`, Errors | `negative_balance_unconfirmed` only for partners | also the company's grain (text proposed) |
| `backend/crates/inventory/docs/tickets-and-purchases.md`, Tickets and A harvest's sobra técnica | "because the company's own stock is never negative" | tickets still refused; the sobra also covers a negative balance |
| `backend/crates/inventory/docs/transfers-and-reversals.md`, Manual reversals | "The company's own stock is never below zero…, flag or not" | outside `Grain` only |
| `backend/crates/finance/docs/harvest-position.md` (position totals, The sobra técnica, close) | never negative; sobra only from tickets; `HarvestClosed` only with tickets | negative joins the sobra; "Da casa"/"Devendo" rule; event with a sobra above 0 |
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
| Q-3 (negco) | (a) at the closing the negative joins the sobra técnica, at the lousa of the date, into the harvest result; reopening never records it twice |
| Q-4 (negco) | (a) the position shows it on "Estoque da companhia", discounted from "Da casa", not in "Devendo"; (b) the home "Saldos negativos" card counts it; (c) whoever registers movements may confirm |
| Contract | the same as the producer's negative balance: `confirm_negative_balance`, preview with current → resulting, no silent negative; the MCP line "O estoque da companhia nunca fica negativo." goes |

### Still open (non-blocking)

- **Q-5 (negco)**, the real case only: transfer 136.912,44 kg (Marco Filho at 0, the company absorbs 76,54 sc more) or 132.320 kg (the tickets; Marco Filho stays at −76,54 sc)? And are these tickets CTR2610 (the `finance` side of the Cevamix sale)? Decided by the user when doing the transfer.
- **Q-6 (negco)**, the real case only: use today's workaround (increase adjustment "Sobra técnica", then the correction) before the deploy? Moot once S1 ships.
- **Q-7 (negco)**, new: a farm (`Farm`) has no harvest closing, so its negative own grain stock is never absorbed as sobra. Recommended: same rule as the cerealista; the farm covers it by hand with an increase adjustment. Default until the user says otherwise.
