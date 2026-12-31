# Quirera owed is charged in money or recorded as "Doação" (backlog #160)

**Status:** slice 1 built (2026-12-30): `finance` reads the charge and its undo, and nothing changes for people; the "Doação" names of slice 3 built (2026-12-30), and `is_residue` in the history, which shows them there too (2026-12-31); the charge of slice 2 and the "Cobrar" of slice 3 built (2026-12-31), both closed by the server's `RESIDUE_DEBT_CHARGE_ACTIVE`, off: it is turned on one release after slice 1, and not before `GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE` (server and screen), or a wrong charge could not be undone; Q1 open, built as (a) until the answer · **Track:** Full (money, stock) · **Modules:** `finance` (reads first), `inventory` (owner), frontend (`inventory`) · **Company kinds:** those of the grain debts today · **Input:** user, 2026-12-29 (SOC-09; SOC-05 to SOC-08, SOC-10) · **Replaces:** quirera "never in money" (user, 2026-12-14: [ADR 0046](../../adr/0046-inventory-reality.md) R2.4 and D3.3, [inventory-reality](inventory-reality.md) AC-23a, [waive-charges](waive-charges.md)) · **Rules:** [Grain debts](../../../backend/crates/inventory/docs/stock-balances.md), [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md)

All names and figures here are invented.

## Problem

João took 1.200 kg of quirera more than he had. The server refuses to charge it (`grain_debt/charge.rs:183`, 422 `residue_debt_grain_only`), and where a grain debt has "Cobrar" the screen says "A quirera é cobrada em grão, nunca em dinheiro.". The owner can only wait for quirera back, or use "Não cobrar".

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Quirera owed | charged in money, or a donation | SOC-09 ("pode sim ser cobrada em dinheiro ou ser considerada (Doação)") |
| Who and at what price | only the owner, who types the price | SOC-05 |
| How much, and when due | all or a part; today, or up to a year | SOC-06 |
| Undoing a charge | must be possible | SOC-08 |
| A sócio | charged like anyone | SOC-10 |

**Reading taken:** "Doação" is what "Não cobrar" already does with a quirera debt, under his name. There is no second action.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The price is per saca of 60 kg, as in every grain debt. Nothing is suggested: the lousa has no price of quirera.
- The sale and the bill are the ones every charge makes, in the category that exists, "Venda de grão". No new category.
- Both take the quirera out of the company's own stock of it, as he chose for "Não cobrar" (2026-12-15). With less there than the debt: Q1.
- Any other product that isn't grain (a fertilizer) is still refused in money.

## What each one does

João's debt is 1.200 kg (20,00 sc); the company has 3.000 kg of quirera.

| | "Cobrar" | "Registrar doação" |
|---|---|---|
| Who | the owner, in person | the owner, in person |
| Types | quantity, price per saca, due date | quantity, reason (at least 10 characters) |
| Stock | 1.200 kg go from the company to João; the debt ends | the same |
| Money | sale of R$ 600,00 (20,00 sc × R$ 30,00) and one bill to receive from João, "Venda de Quirera em 10/01/2027", category "Venda de grão" | none: no sale, no bill, no expense, no value |
| Nota fiscal | none by itself, as in every charge | none |
| Histórico | "Cobrada", with price and bill | "Doação", with quantity, who, when and reason; the filter's option becomes "Não cobrado ou doação" |
| Undone by | "Estornar", with a reason: the bill becomes "Estornada", the quirera comes back, the debt opens again; a receipt is reversed first | "Estornar", with a reason: the quirera comes back and the debt opens again |
| Closed month | refused, nothing written (`period_closed`) | the same |

## User stories

- **US-1** As the owner, I want to charge quirera in money, so that this debt ends like any other.
- **US-2** As the owner, I want to record that it was a donation, so that nobody charges João later.

## Acceptance criteria

- **AC-1** Given the debt above, when the owner charges all of it at R$ 30,00 due on 10/02/2027, then the debt is zero, the company has 1.800 kg, and there is one bill of R$ 600,00 due that day.
- **AC-2** Given he charges 600 kg, then the bill is R$ 300,00 and 600 kg stay owed.
- **AC-3** The dialog shows "1.200 kg (20,00 sc)", the price empty with "A lousa não tem preço de quirera. Digite o preço.", and the total before "Cobrar".
- **AC-4** No price, a value below R$ 0,01, a due date before today or after a year, or more than the debt: today's refusals of a charge, with the quantity in kg.
- **AC-5** Given a debt of fertilizer, then 422 `grain_debt_charge_not_grain`, "Só dívidas de grão ou de quirera são cobradas em dinheiro.".
- **AC-6** Given the company has 300 kg of quirera, then both are refused, 422 `insufficient_stock`, and nothing is written. The donation says "A companhia só tem 300 kg de Quirera. Registre a entrada que falta ou doe até 300 kg." (built; with nothing in stock, "O estoque da companhia não tem 1.200 kg de Quirera para esta doação. Registre a entrada que falta ou doe uma quantidade menor."); the charge, "A companhia só tem 300 kg de Quirera. Registre a entrada que falta ou faça só uma parte." (with nothing in stock, "O estoque da companhia não tem 1.200 kg de Quirera para esta cobrança. Registre a entrada que falta antes de cobrar.").
- **AC-7** Given a member with every permission, an integration key or the assistant, then 403 `forbidden` and no button, as in every charge. Another company's debt answers 404.
- **AC-8** Given a donation with "Usou na ração, combinado comigo", then the debt is zero, there is no bill, and the history shows "Doação", 1.200 kg, Maria, 10/01/2027 and the reason. A short reason: "Escreva o motivo da doação (pelo menos 10 caracteres).".
- **AC-9** Undoing a charge follows the switch, the proof and the refusals of a grain charge. While that switch is off, the dialog keeps "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço.".
- **AC-10** Given João brings quirera before anything is decided, then it pays the debt by itself, as today.
- **AC-11** The sale has no harvest and is of the product Quirera: no harvest closing and no total of corn or soy counts it. The bill counts in "a receber" and in the sócio's position. The quirera report (EST-30) counts a charge as sold and a donation apart.
- **AC-12** Audit `inventory.grain_debt.charge` and `inventory.grain_debt.waive`, as today. When João is erased at his request, the reason becomes "Removido a pedido do titular".

## Data that exists and older versions

Nothing is rewritten and there is no migration. An old "Não cobrar" of quirera shows as "Doação", because the name comes from the product when it is read. **Two releases:** today's `finance` ignores a movement whose product isn't grain, so the debt would end without a bill. `finance` learns to read it one release before `inventory` writes it.

## Notes for the Architect

- `finance`, `movement/apply.rs:178`: a non-grain `Transfer` with purpose `Sale` is accepted only when it carries a grain-debt charge, and a non-grain `Reversal` only when it undoes one. Everything else stays ignored.
- `inventory` (built): `charge.rs` and `list.rs` accept a residue product while the switch is on, and `grain_debt_repository.rs` no longer refuses one; the history entry has `is_residue`, derived. The refusals in sacas use kg for it.
- Docs in the same change: `stock-balances.md`, `products-and-harvests.md`, `stock-and-pricing.md`, `titles-and-settlements.md` (the row "Quirera is charged in grain, never in money"), ADR 0046, AC-23a, `waive-charges.md`, the screens of the grain debts.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 (built) | Reading the charge and its undo; nothing changes for people | `finance` | nothing; one release before the switch of 2 |
| 2 (built) | The charge accepted, behind `RESIDUE_DEBT_CHARGE_ACTIVE`, off; `is_residue` in the history, on | `inventory` | 1 |
| 3 (built) | The "Doação" names, on, and "Cobrar", which shows once the switch of 2 is on | frontend | 2 |
| 4 | Only if Q1 is (b) | `inventory` | 2, Q1 |

**Out of scope:** the bill of quirera sold at the scale; a lousa for quirera; whether a donation needs a nota (the accountant's question).

## Open question

- **Q1 (stock). May the company's quirera go below zero?** João owes 1.200 kg and the company has 300 kg on the books. (a) Refuse until the missing entry is registered, or do only a part, as he chose on 2026-12-15. (b) Accept and leave the company at 900 kg below zero, as he decided for grain (SOC-07, "Não pode ser recusada"); it needs his yes to widen the database rule that lets only grain go below zero (`stock_balances_company_negative_check`). **Recommended: (a)**: a number below zero would hide the entry of quirera that nobody registered. Until the answer it is (a).
