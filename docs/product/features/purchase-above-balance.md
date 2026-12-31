# A purchase never passes what the producer has (backlog #157, number proposed)

**Status:** slices 1 to 3 built in code, not verified (2026-12-30); Q1 and Q2 open, built on their defaults, (a) in both, and slice 4 waits for Q2 · **Track:** Full (money, stock) · **Modules:** `finance` (owner), `mcp`, frontend (`finance`) · **Company kinds:** grain merchant, the only one that buys grain · **Input:** user, 2026-12-29 (CVR-13) and 2026-12-30 (question 3) · **Replaces:** for purchases only, the confirmation of 2026-11-04 ([ADR 0013](../../adr/0013-negative-producer-balance.md), D1.3 and D7; [negative-producer-balance](negative-producer-balance.md), AC-3 and AC-3a) · **Rules:** [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md), [Negative balances](../../../backend/crates/inventory/docs/stock-balances.md)

All names and figures here are invented.

## Problem

João has 100 sacas in the warehouse and the company registers a purchase of 150. The system asks "O saldo do produtor vai ficar negativo", someone clicks "Lançar assim", and João is owed money for 50 sacas that never existed.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Buying more than he has | refused; no confirmation gets past it | CVR-13 ("não faz sentido eu poder comprar do produtor, um milho que ele não tem"); question 3, "Sim" |
| Going below zero | only a withdrawal may do it ("ele ficar negativo por que retirou a mais") | the same |
| The company's own grain | may go below zero (EST-10, the same day); it is another balance and changes nothing here | 2026-12-30 |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- "What he has" is his balance now, of that product and that harvest, as the form already shows it.
- A withdrawal by the scale or by hand, and its confirmation, stay as they are.
- What is already below zero stays, and nothing registered before is recalculated.

## Which purchases are refused and which are not

A purchase always takes grain that is already in the warehouse, so the check is one: the quantity against the balance. The cases that could be caught by mistake:

| Case | Result | Why |
|---|---|---|
| Registering a **purchase contract**, of any size | accepted | it moves no grain and reads no balance |
| A purchase **under a contract**, or a **fixação** (each fixação is a purchase) | refused above the balance; the contract stays open with what is left | the producer fixes grain that he delivered |
| The **ticket has not arrived** yet | refused; the ticket first, or a contract when only the price is being agreed | with no ticket there is nothing to buy |
| His grain is in **another harvest** or in "**Sem safra**" | refused for the harvest chosen; the screen shows his other balances, one purchase for each | the balance is per harvest |
| He **owes grain** in the same harvest | refused until the debt is settled | he has zero or less |
| He owes in another harvest | accepted, up to the balance of the harvest chosen | the balance is per harvest |
| **Settling a grain debt** ("Cobrar", "Abater com o saldo", "Não cobrar" in "Dívidas de grão") | not affected | none is a purchase: they are a sale to him, a correction and a waiver |
| **Barter** and supplies' purchases | not affected | they don't take a producer's grain |
| Price, contract or taxes of a purchase **already registered** | not affected | its quantity never changes |
| The **same request again** (`Idempotency-Key`) | answers the purchase already saved, even with the balance now at zero | the retry is read before the balance |
| A **withdrawal that enters in between** | the purchase stays and the balance goes below zero | it was the withdrawal that took it there |
| Undoing a purchase | not affected | it returns grain to him |

## User stories

- **US-1** As the grain buyer, I want a purchase above the balance refused, so that we never pay for grain that isn't here.
- **US-2** As the grain buyer, I want the refusal to say what to do, so that I don't get stuck with the producer at the counter.
- **US-3** As the owner, I want a balance below zero to mean only that he took out too much.

## Acceptance criteria

João has 100,00 sc (6.000 kg) of Milho in Milho 2026 and 50,00 sc without harvest.

- **AC-1** Given a purchase of 150,00 sc from Milho 2026, then it is 422 `purchase_above_balance` on `quantity`, "O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso." ("sem safra" in place of "nesta safra" when none was chosen), and nothing is written: no purchase, bill, commission, guide or movement.
- **AC-2** Given `confirm_negative_balance: true` in the request, then the answer is the same. The field is still accepted, so older screens don't break, and does nothing.
- **AC-3** Given a purchase of exactly 100,00 sc, then it is accepted and the balance is zero.
- **AC-4** Given who registers has no `stock_balance:read`, then the message has no figure: "O produtor não tem essa quantidade nesta safra. Confira o saldo dele com quem cuida do estoque.".
- **AC-5** Given the refusal, then the form keeps everything typed, marks "Quantidade", and shows only what fits:

  | When | The form offers |
  |---|---|
  | he has some in this harvest | "Comprar 100,00 sc", which fills the exact balance |
  | he has the same product elsewhere | "Ele também tem 50,00 sc sem safra. Faça uma compra para cada saldo." |
  | always | "Falta entrar algum ticket dele?" with "Ver tickets", and "O grão ainda vai chegar? Registre um contrato de compra." (not in a purchase already under a contract) |
  | he has less than zero | "Ele deve 20,00 sc nesta safra." with "Ver dívidas de grão" |

- **AC-6** Given a contract of 300,00 sc and a purchase of 150,00 sc under it, then it is refused as in AC-1, and the contract stays open and unchanged. One of 100,00 sc is accepted, and the contract shows 200,00 sc left.
- **AC-7** Given a balance of 33.442,5 kg, shown as "557,38 sc", then typing 557,38 sends the whole balance and is accepted. Typing 557,39 is refused.
- **AC-8** Given two people buy 80,00 sc each at the same time, then one purchase is saved and the other refused, also when the first one's grain has not left the balance yet.
- **AC-9** Given a closed month or harvest, a removed partner or a product that isn't grain, then that refusal comes first, as today. So does any other refusal of the purchase (its price, its taxes, its installments, its contract): the balance is checked last, so a request that could never be saved says nothing about it.
- **AC-10** Given the assistant's preview, then that item is not ready and carries the message of AC-1, never a confirmation. In a batch, the purchases before it count. An integration key gets AC-1.
- **AC-11** Given a producer's withdrawal above his balance, then nothing changes: the scale's enters, and one typed by hand asks "Lançar assim".
- **AC-12** The purchases started from a nota ([note-to-purchase](note-to-purchase.md)) follow this rule, which replaces its AC-31.

## What an older version does with the new data

There is no new data: no column, no migration. An older API asks for the confirmation again. An older screen with the new API shows the message of AC-1, because it already shows the text of a refusal it doesn't know.

## Notes for the Architect

- One place decides: `RegisterPurchaseUseCase`, which every path uses (form, contract, fixação, assistant, key); a purchase can't be typed as a stock movement. `stock_policy` keeps the `Purchase` transfer as it is: once accepted, the purchase always enters.
- AC-8: under a lock per producer, product and harvest, also count the purchases saved whose movement has not come back (`stock_movement_id` empty). One whose movement is already in the balance must not be counted twice.
- AC-7 is the screen's: the API compares grams.
- Docs in the same change: `stock-and-pricing.md`, `purchases-sales-withdrawals.md` (Errors), `stock-balances.md`, an amendment to ADR 0013, `negative-producer-balance.md`, `note-to-purchase.md` (AC-31), `backend/mcp/CLAUDE.md`, and the screens `purchase-form.md` and `negative-balance.md` (section 4 stays for withdrawals).

## Slices

Each is at most a day and can go live alone. None has a migration.

| # | What goes live | Module | Depends on | With the others |
|---|---|---|---|---|
| 1 | **Built.** The refusal, in the API and in the assistant's preview (AC-1 to AC-4, AC-6, AC-9 to AC-12) | `finance`, `mcp` | nothing | yes, except with `finance` |
| 2 | **Built.** The form: what to do, the exact balance; the dialog stays only for withdrawals (AC-5, AC-7) | frontend | 1 | yes |
| 3 | **Built.** Two purchases at once (AC-8) | `finance` | 1 | yes, except with `finance` |
| 4 | Only if Q2 is (b): what he took out since the day of the purchase counts as his | `finance`, `inventory` (one query) | 1 and Q2 | yes, except with these two |

## Out of scope

- Withdrawals, tickets, and the company's own grain below zero.
- Correcting purchases already registered above the balance: they are seen in "Dívidas de grão".
- Reserving grain for a contract.

## Open questions

- **Q1. A correction or an adjustment typed by hand may also leave a producer below zero, with a confirmation (user, 2026-11-19, [negative-manual-movements](negative-manual-movements.md)). Does "only the withdrawal" end that too?** (a) keep it: it only fixes mistakes, and without it a wrong entry of grain he already took out can't be fixed; (b) refuse it too. **Recommended: (a).** Until the answer it stays.
- **Q2. A purchase registered late.** João had 100 sacas on the 10th and sold them all; on the 20th he took out 30; the purchase of the 10th is typed on the 25th, when he has 70. (a) refuse: undo the withdrawal, register the purchase, and register the withdrawal again; (b) accept up to what he has now plus what he took out since the day of the purchase (70 + 30 = 100), because he had the grain when he sold it and the 30 below zero come from the withdrawal. **Recommended: (b)**, slice 4. Until the answer it is (a).
