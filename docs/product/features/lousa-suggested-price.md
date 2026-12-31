# The lousa as the suggested price, and "Negociar preço" (backlog #97)

**Status:** ready to build, except turning on the refusal (Q1) · **Track:** Full (money, permission, migration) · **Modules:** `finance`, `app` (catalog), `party` (export label), `mcp`, frontend · **Company kinds:** `GrainMerchant` · **Rules:** [finance, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica), [Contract](../../../backend/crates/finance/docs/contracts.md#contract) · **After:** [backdated-purchase-moment](backdated-purchase-moment.md) (#96), which says which lousa a purchase is compared with

## Problem

Today whoever registers a purchase pays any adicional above the lousa, and nobody sees it later. Decided by the user (A-1, PRICE-A, PRICE-B; 2026-11-26 and 27): the lousa is the suggestion, another price needs one permission, with no approval per case and an optional reason, and the difference is always kept.

## What happens today

Paths under `backend/crates/finance/src/` and `frontend/src/features/finance/`.

| Where | Today |
|---|---|
| Spot purchase: `SpotPrice::new`, `enterprise/entities/purchase.rs` | lousa + a typed adicional ≥ 0, with only `purchase:create`; negative is refused, "O adicional não pode ser negativo." |
| Fixação of a purchase contract: `price_purchase`, `application/usecases/commercial.rs` | lousa + the contract's `premium`; no way to use another price |
| Harvest closing: `prepare`, `application/usecases/harvest_closing/mod.rs` | the preview reads the lousa; **the close doesn't**: it takes any price above 0 and keeps neither the lousa nor the difference |
| Stored: `purchase_spot_prices` | lousa, adicional ≥ 0 (`CHECK`); a fixação keeps only `board_price_id` |
| Screens: `purchase-form.tsx`, `purchase-price-dialog.tsx`, `harvest-closing-form-page.tsx` | lousa prefilled; the closing's price is free |
| Permission | `price:negotiate` is in the catalog and can be given (slice 1); nothing checks it |

## The rule in one table

Difference = price used − suggested price, in cents per saca. **0: no permission, no label.** Other than 0: `price:negotiate`.

| Operation | Suggested price | Lousa of |
|---|---|---|
| Spot purchase | the lousa | the purchase's moment (#96); without a time, today's rule |
| Fixação of a purchase contract a fixar | lousa + the contract's `premium` | the same |
| Sobra of a harvest closing | the lousa | the moment of the closing |

Outside: the sacks inside a contract with a fixed price (above it, see AC-6), sales, sale contracts' fixações (PRICE-B), sales to a producer at lousa + markup, grain-debt charges, the sócio's reference price.

**Changes a habit:** an adicional above 0 on a spot purchase, free today, now needs the permission.

## User stories

- As the owner, I want only who I choose to pay off the lousa, so that a purchase price doesn't slip.
- As whoever negotiates, I want to pay above or below the lousa without waiting for approval, so that I close the deal on the spot.
- As the owner, I want to see each purchase above or below the lousa, and by how much, so that I can check it later.

## Acceptance criteria

Example: lousa R$ 120,00; contract a fixar with adicional R$ 1,00; Ana has `purchase:create` only, Bruno also has `price:negotiate`.

- **AC-1** Given Ana at the suggested price (spot R$ 120,00; fixação R$ 121,00), then it registers, with the difference stored as 0.
- **AC-2** Given Ana with an adicional of R$ 2,00 or of −R$ 1,50, or a fixação at R$ 122,00, then 403 `forbidden` with the refusal text, and nothing is saved: no purchase, title, commission, event.
- **AC-3** Given Bruno with the same prices, then it registers; stored: lousa 12000, price used, difference 200 / −150 / 100, and the reason when given.
- **AC-4** Given any price of 0 or less after the difference, then 422 `invalid`, for everyone.
- **AC-5** "Definir preço" (`purchase:update`) follows AC-1 to AC-4.
- **AC-6** (built in code, server and screens, 2026-12-30; replaces "another price is always refused", CVR-08 and CVR-P1, user, 2026-12-29) Given a contract with a fixed price, then another price is accepted only for the sacks above its quantity, with the contract's price as the reference, and it needs `price:negotiate` once that is turned on. With no sack above it, another price is 422 `invalid` on `price_per_sack`, also for the owner. Rules: [Above a fixed-price contract](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#above-a-fixed-price-contract-cvr-08-cvr-p1-user-2026-12-29-and-2026-12-30).
- **AC-7** Given a closing's sobra at the lousa in effect at the close, then no permission beyond `harvest_closing:create`; at another price, AC-2 and AC-3 per product. If one product is refused, the closing isn't saved.
- **AC-8** Given no lousa of the product, then the typed price of [#113](harvest-closing-surplus-price.md) AC-6 is accepted without `price:negotiate`: there is nothing to be above or below. Lousa and difference stay empty. (Purchases without a lousa stay refused: `board_price_missing`.)
- **AC-9** Given the lousa changed between the closing's preview and the close, then the close compares with the new one; on the refusal the screen reads the preview again and shows it.
- **AC-10** The owner always has it. A member gives it only if he holds it. The permissions screen shows it to grain merchants only.
- **AC-11** Every such record is audited with lousa, suggested price, price used, difference, and reason. The reason isn't shown in lists.
- **AC-12** Given records from before the release, then no figure changes, the new fields are `null`, and they show no "acima/abaixo" label. They are never computed afterwards.
- **AC-13** The same request again (`Idempotency-Key`) answers the saved purchase, also if the permission was removed since.
- **AC-14** The purchases list, the purchase page, the contract's purchases, and the closing page show "R$ 2,00 acima da lousa" or "R$ 1,50 abaixo da lousa"; for a fixação, the comparison is with lousa + adicional do contrato. Never by colour alone.
- **AC-15** The purchases' and closings' CSVs gain "Preço da lousa", "Preço sugerido", "Diferença por saca", "Motivo"; empty for old rows. No new report.
- **AC-16** Given Ana's screen, then the price is read-only, with the hint below; Bruno sees it editable, with "Voltar para a lousa" and "Motivo (opcional)".

Assistant and keys:

- **AC-17** The assistant with full access follows the member: for Ana, the preview can be made, but the write answers 403 and nothing is saved; with read-only access it never writes. The preview shows "Preço R$ 122,00: R$ 2,00 acima da lousa (R$ 120,00)".
- **AC-18** A key works off the lousa only if `price:negotiate` was given to it. **An existing key that sends an adicional starts to get 403**: list those keys for the owner before the refusal is turned on.

## Texts (pt-BR)

| Where | Text |
|---|---|
| Permission | "Negociar preço" · "Usar um preço acima ou abaixo da lousa nas compras, nas fixações de compra e no fechamento de safra." |
| Permission, until the refusal is turned on (slice 1; slices 3 and 4 replace it with the line above) | "Negociar preço" · "Dê a quem vai poder usar um preço diferente do sugerido nas compras, nas fixações de compra, nas sacas acima de um contrato de compra e na venda de grão a produtor. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão." |
| Refusal | "Você não pode usar um preço diferente do sugerido pela lousa. Peça ao dono a permissão Negociar preço." (no value in it: the caller may lack `board_price:read`) |
| Read-only price | "Preço da lousa. Para mudar, é preciso a permissão Negociar preço." |

## Data model (for the Architect; additive only, nullable, no backfill)

- `finance.purchase_items`: the lousa's price (today a fixação keeps only its id), the suggested price, the difference, the reason. The price used is the existing `price_per_sack`.
- `finance.harvest_closing_products`: `board_price_id`, the lousa's price, the difference, the reason.
- **Obstacle:** `purchase_spot_prices` has `CHECK (premium >= 0)`, and `SpotPrice::new` also refuses a negative one when reading. Recommended: leave the `CHECK`; keep the negative part only in the new difference. Decide with it how `spot_price.premium` answers, and what the previous version reads if the release is rolled back.
- Requests: spot, the existing `premium` accepts negatives; fixação, a new optional `contract.price_per_sack`; closing, the existing `surplus_price_per_sack`; the reason optional in each.
- The refusal uses `UseCaseError::ForbiddenBecause`. The 403 text in OpenAPI must keep starting with "Missing `purchase:create`" (the assistant's requirements are read from it).

## Compatibility

| Pair | Result |
|---|---|
| Old screen, new API | at the lousa, as today; an adicional without the permission shows the refusal in the form's alert |
| New screen, old API | negative adicional: 422, nothing saved. **`contract.price_per_sack` is silently ignored and the purchase is saved at the suggested price**: the API must be out before the screen |

## Slices

| # | What | Files | Needs | Can run beside |
|---|---|---|---|---|
| 1 | The permission, released alone so the owner can give it (AC-10) | `finance/src/lib.rs`, `app/src/router.rs`, `party/.../export/labels.rs`, `frontend/src/lib/permissions.ts` (`EXTRA_PERMISSIONS`), finance's `CLAUDE.md` and `routes-and-permissions.md` | nothing | the Architect, the designer, #96 slice 4 |
| 2 | Migration, entities, repositories (AC-3, AC-12) | `purchase.rs`, `harvest_closing.rs` (entities and repositories), `unit_of_work.rs` | the Architect; #96 slice 2 | #96 slices 4 and 5 |
| 3 | Purchases' rule and API (AC-1 to AC-6, AC-11, AC-13) | `commercial.rs`, `usecases/purchase/*`, `infra/http/purchase.rs` | 2; **release: Q1** | the same |
| 4 | Closing's rule and API (AC-7 to AC-9) | `usecases/harvest_closing/*`, `infra/http/harvest_closing.rs` | 2, #113 slice 1; **release: Q1** | — |
| 5 | Preview line, CSVs; integration (AC-15, AC-17, AC-18) | `mcp/src/enrichers.rs`, `infra/database/export/mod.rs`, `openapi.json`, `schema.ts` | 3, 4 | — |
| 6 | Purchase form and "Definir preço" (AC-16); `MoneyInput` has no minus sign: the designer chooses the final price or a sign | `purchase-form.tsx`, `purchase-price-fields.tsx`, `purchase-price-dialog.tsx`, `purchase-schema.ts` | 5, #96 slice 4 | 7, 8 |
| 7 | Closing form (AC-9, AC-16) | `harvest-closing-form-page.tsx` | 5, #113 slice 2 | 6, 8 |
| 8 | "Acima/abaixo da lousa" (AC-14) | `purchases-page.tsx`, `purchase-page.tsx`, `contract-sections.tsx`, `harvest-closing-page.tsx`, `lib/commercial.ts`, `audit-labels.ts` | 5 | 6, 7 |

## Out of scope

Approval per case; a limit on the difference; a new report; sales.

## Open questions

- **Q1 (blocks only releasing slices 3 and 4).** The system has no "vendedor" role, only "dono" and "restrito" with a list of permissions. Who starts with "Negociar preço"? **(a, recommended)** only the owner, who gives it person by person before the refusal is turned on; whoever is left out buys only at the lousa price. **(b)** everyone who registers purchases or closes harvests today gets it automatically; nobody stops, but the control starts with everyone allowed.
