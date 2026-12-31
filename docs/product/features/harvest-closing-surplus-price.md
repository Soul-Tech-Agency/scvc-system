# The sobra of a harvest closing is never worth 0 (backlog #113)

**Status:** slices 1 and 2 built (on `main`; the screen read against AC-8 to AC-10 on 2026-12-31, nothing missing); slice 3 is #97's · **Track:** Full (money) · **Modules:** `finance`, frontend (`/comercial/fechamentos-de-safra`, the closing form) · **Company kinds:** `GrainMerchant` (only it has a sobra) · **Rules:** [finance, The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica), [Routes](../../../backend/crates/finance/docs/harvest-position.md#routes); parent spec: [harvest-close](harvest-close.md)

**Changed on 2026-12-30:** the preview no longer assumes a sobra: the person says at the closing whether the grain beyond the stock is one ([harvest-close](harvest-close.md), AC-24 to AC-31). So AC-1, AC-2 and AC-4 below read: `surplus_quantity` is 0 and the total is `null` while a product has grain beyond the stock. The rule stays: a sobra is never worth 0 and an incomplete total is never shown.

## Problem

Whoever closes a harvest without a lousa in effect sees a result that silently counts the sobra técnica as R$ 0,00. Decided by the user (2026-11-27, row P-053): the lousa of the closing date or a typed price above 0 is required.

## What happened before slices 1 and 2

The closing itself is already protected; what remains is the preview, which shows a false 0.

| Where | Today |
|---|---|
| Close: `ClosingSurplus::new`, `backend/crates/finance/src/enterprise/entities/harvest_closing.rs` | a sobra without a price above 0 is refused, 422 `invalid`; **already right** |
| Database: `backend/crates/finance/migrations/20261026160044_add_harvest_closings.up.sql` | `CHECK`s refuse a sobra without a price, or a price of 0; **already right** |
| Lousa used: `prepare`, `.../usecases/harvest_closing/mod.rs` | the entry in effect at the moment of the closing, which is always now; that is the lousa of the closing date, also when posted on an earlier day; **already right** |
| Preview, the same `prepare` (`unwrap_or_else`) | without a lousa, the sobra gets price `None` and **value 0** |
| Answer: `ClosingProductData.surplus_value` (`i64`), `.../infra/http/harvest_closing.rs` | answers `0`, the same as "no sobra" |
| Total: `HarvestClosing::total_result`, answered in `total_result` and `totals.total_result` | adds that 0, so the total looks complete |
| Screen: `SurplusSection`, `frontend/src/features/finance/components/harvest-closing-form-page.tsx` | "Valor da sobra" shows "—" and the price is required; **already right** |
| Screen: `FormTotal`, same file | with the price empty, invalid, or 0, "Resultado total" is still shown, without the sobra and without saying so |

## User stories

- As the owner closing a harvest, I want the system to say that the sobra has no price yet, so that I don't read an incomplete result as the final one.
- As the owner, I want to type the sobra's price when there is no lousa, so that I can close anyway.

## Acceptance criteria

Example of [harvest-close](harvest-close.md): Soja 2025/26, gross result R$ 19.000,00, refused loads making a sobra of 346,65 sc.

Slice 1, `finance`:

- **AC-1** Given no lousa of Soja in effect, when the preview is read, then the product answers `surplus_quantity` 20799000, `surplus_price_per_sack` `null`, `price_per_sack` `null`, and `surplus_value` **`null`** (not 0); `total_result` and `totals.total_result` are `null`.
- **AC-2** Given a lousa of R$ 120,00 in effect, posted today or on an earlier day, then the preview answers as today: `surplus_value` 4159800 and `total_result` 6059800.
- **AC-3** Given a product without a sobra, with or without a lousa, then `surplus_value` is `0` and the total is computed as today.
- **AC-4** Given two products with a sobra and only one with a lousa, then only the one without has `surplus_value` `null`, and the harvest's total is `null`.
- **AC-5** Given a sobra, when the close is sent without a price, or with a price of 0 or below, then 422 `invalid` on `products.<index>.surplus_price_per_sack`, "Informe o preço por saca da sobra, maior que zero.", and nothing is saved, no event is published (regression test; exists today).
- **AC-6** Given no lousa and a typed price of R$ 118,00, then the harvest closes, with the sobra worth R$ 40.904,70.
- **AC-7** Given closings already kept, in force or reopened, then `get`, `list`, the export, and the carried sobra answer exactly what they answer today.

Slice 2, frontend:

- **AC-8** Given a sobra whose price is empty, invalid, or 0, then "Valor da sobra" and "Resultado total" show "—" (read as "não calculado"), and under the total the page says "Falta o preço da sobra de {produto}." (several: "Falta o preço da sobra de {produto A} e {produto B}."). Typing a price above 0 shows both values at once.
- **AC-9** Given every load of the product left out, then no price is asked and the total is shown.
- **AC-10** Given no lousa, then the price field is empty, with "Não há lousa de {produto} em vigor. Digite o preço da sobra." (exists today); "Fechar safra" without it focuses the field with "Informe o preço da sobra por saca.", and with 0, "Informe um valor maior que zero." (exist today). The confirmation doesn't open and no request is sent.

## Slices

| Slice | What | Needs |
|---|---|---|
| 1 | The preview answers "not set" (AC-1 to AC-7), then the integration task regenerates `openapi.json` and `schema.ts` | nothing |
| 2 | The screen's total (AC-8 to AC-10) | slice 1's `schema.ts` (`surplus_value` becomes `number \| null`; `harvest-closing-page.tsx` reads the same field) |
| 3 | "Negociar preço" for a price different from the lousa; the lousa, the price used, and the difference stored and shown | **[#97](lousa-suggested-price.md)**, and built there, not here |

**Without #97, slices 1 and 2 ship whole.** Until #97, whoever can close (`harvest_closing:create`) keeps typing any price above 0, as today.

## Existing production data

No migration, and nothing is changed or recomputed. The `CHECK`s above prove that no stored closing has a sobra without a price. The only visible change for an API consumer is `surplus_value` answering `null` in the preview.

## Out of scope

- The permission to negotiate the price, and the record of the difference (#97).
- Closing with a past date, or choosing another day's lousa.
- The price of the sales the sobra's tickets become (priced as any sale).
- Closed harvests: no figure of them is revisited.

## Open questions

None.
