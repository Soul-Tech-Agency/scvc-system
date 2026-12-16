# Fractional quantities for products counted in units (sacos de semente)

**Status:** **specified**. Decided by the user on 2026-12-17 (Q-1 to Q-11 (frac); `docs/delivery/decisions.md`, "2026-12-17, #144 fractional quantities"). S1 and S2 are ready from the product side **except the API's representation**, which waits for Q-0 (frac), the cut-off end of the request. S3 (the balance's migration) waits for the read-only production count (Q-2 (frac)) and Q-12 to Q-14 (frac).
**Backlog:** #144 (number proposed; the Maestro confirms).
**Origin:** user request of 2026-12-17 (it arrived cut off; see Q-0 (frac)).
**Modules:** `inventory` (unit, quantities, average cost, balances, harvest costs, export), `farming` (applications, doses, costs), `finance` (input purchases, unchanged rules), `mcp` (the assistant's previews and descriptions), `shared_kernel` (the export's `quantity` format), frontend (inputs and display, design system 7.2); read-only: `procurement` (already decimal), #107 (unchanged, Q-11 (frac)).

## The user's words [confirmed, cut off]

> Support fractional quantities for count-based products (e.g., seed bags). [...] Products with unit 'unit' (e.g. soybean seed bags, 1 bag = 5 million seeds) are stored as whole integers, so only whole bags are accepted. Real field records show fractional usage: Talhão BC used 4.57 bags, Talhão D used 6.43 bags (11 bags purchased). Today they round to 5 and 6, which distorts cost per talhão.
> Goal: allow fractional quantities (at least 2 decimals, ideally 3) for 'unit' products everywhere a quantity is entered, stored, valued or displayed [...]. Keep integer storage, storing count-based quantities in thousandths (1 bag = 1000 milli-units, 4.57 = 4570). The ledger is append-only, so do NOT rewrite historical movements in place. [...] Average cost must stay correct, with no precision loss [...]. API: quantities for count-based products accepted in the new [message cut off here]

## The problem and who has it

- **Who:** the farm (`Farm`) that buys seed in sacos and plants each talhão with part of a saco; whoever reads the cost per talhão and per saca colhida (the owner, the agronomist).
- **Today:** a product measured in `Unit` keeps whole units only; the screens accept whole numbers only for "un". The 11 sacos bought go out as 5 + 6.
- **The harm (their numbers):** 11 sacos for R$ 4.400,00 (R$ 400,00 each). Real use: BC 4,57, D 6,43. Rounded, BC is charged R$ 2.000,00 instead of R$ 1.828,00 and D R$ 2.400,00 instead of R$ 2.572,00: R$ 172,00 moved from one talhão to the other, and the cost per saca colhida of both is wrong ([farming, The figures](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures)).

## Decisions (user, 2026-12-17)

| Q | Decision | Where the rule lives |
|---|---|---|
| Q-1 (frac) | (b) a new unit, `FractionalUnit` (name in code proposed; the Architect confirms), stored in thousandths, for new products. Nothing stored is rescaled. Rejected: (a) rescaling every "un" product (a ledger rewrite). | [inventory, Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities), [products-and-harvests, Value objects](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects) |
| Q-2 (frac) | Yes: a read-only count in production of "un" products with movements and balances, before the migration's tool is chosen (Q-6). The Architect writes the SQL; the user runs it. | [inventory, Pending](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |
| Q-3 (frac) | (b) any product whose category allows units, chosen whole or fractional at creation. **Condition:** the choice can't change once the product has movements; changing it then is only by migration. | [products-and-harvests, Product](../../../backend/crates/inventory/docs/products-and-harvests.md#product) |
| Q-4 (frac) | (c) "un" on screens; "Unidade (aceita decimais)" in the product form; never "sc". | [products-and-harvests, Value objects](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects); design system 7.2 (designer) |
| Q-5 (frac) | (a) up to 3 decimals, no trailing zeros. | design system 7.2 (designer); [shared_kernel, data export](../../../backend/crates/shared_kernel/docs/data-export.md) |
| Q-6 (frac) | (b) for now: the balance moves by a manual pair of adjustments (out of the old product, into the new). (a) a dedicated action, if the count shows many products. **Condition:** that pair of adjustments is the owner's. | [products-and-harvests, Changing whole to fractional](../../../backend/crates/inventory/docs/products-and-harvests.md#changing-whole-to-fractional-migration) |
| Q-7 (frac) | (a) the new product keeps the name; the old one becomes "{nome} (unidade inteira)". **Condition:** the old product, once zeroed, is deactivated for new entries. | same section |
| Q-8 (frac) | Yes: integrations and the assistant can still create whole "un" products. | [products-and-harvests, Usecases](../../../backend/crates/inventory/docs/products-and-harvests.md#product-1) |
| Q-9 (frac) | Yes: fractional doses in applications. | [farming, ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem) |
| Q-10 (frac) | (a) existing applications stay as they are; a correction is a cancel and a new register. | [farming, The stock](../../../backend/crates/farming/docs/applications.md#the-stock) (unchanged rule) |
| Q-11 (frac) | Yes: #107 keeps buying seeds in bags with a per-product conversion, unchanged. | backlog #107 |
| Q-0 (frac) | **Open:** the end of the request ("API: quantities for count-based products accepted in the new …"). | [inventory, Pending](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined) |

The Maestro renumbered the questions when asking the user (Q-1 to Q-11 (frac), above). That numbering replaces the one in this spec's first version.

## User stories

1. As the farm's owner, I want to register a seed in sacos that accepts fractions, so that each talhão is charged what it really used.
2. As the clerk, I want to type "4,57" sacos in an input purchase, a manual movement, and an application (quantity and dose), so that the stock and the cost follow the field record.
3. As the owner, I want the average cost and each talhão's cost exact to the centavo, so that the R$ 4.400,00 of 11 sacos split into R$ 1.828,00 and R$ 2.572,00.
4. As the owner, I want the balances, the movements, the harvest costs and the export to show the fraction in Brazilian format, so that the numbers match my sheet.
5. As the owner, I want to move the balance of an old whole-unit seed into a fractional one, so that the seed I already have can be split too.
6. As a member using the assistant, I want it to read and register fractional sacos and show them in the preview as the screen does, so that I can trust its confirmation.

## Acceptance criteria

"Fractional product" = a product whose unit is `FractionalUnit`. Texts users read are in pt-BR.

### Unit and storage

- **AC-1** Given a fractional product, when any quantity of it is stored (movement line, balance, input purchase item, application item quantity and dose), then it is an integer in thousandths of the unit (4,57 sacos = `4570`) ([inventory, Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities)). **How the API receives and returns it waits for Q-0 (frac).**
- **AC-2** Given the product form, when the owner creates a product whose category allows units, then the unit list offers "un" and "Unidade (aceita decimais)". On screens, the fractional product's quantities read "un", never "sc" ([products-and-harvests, Value objects](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects)).
- **AC-3** Given an existing "un" product, when the release runs, then none of its movements, balances, purchases or applications changes, and it keeps accepting whole numbers only.
- **AC-4** Given a product in "un" or "Unidade (aceita decimais)" with no movement line, when its unit is changed to the other one, then the change is saved. Given one that is in a movement line, then it is refused with `product_unit_locked` "O produto já tem movimentos: a unidade não muda mais. Para passar a aceitar decimais, crie um produto novo e migre o saldo." (proposed text). A change to or from kg or L stays refused ([products-and-harvests, Product](../../../backend/crates/inventory/docs/products-and-harvests.md#product)).
- **AC-5** Given an integration key or the assistant, when it registers a product in `unit` (whole), then it is accepted, as from the screen ([products-and-harvests, Usecases](../../../backend/crates/inventory/docs/products-and-harvests.md#product-1)).

### Entry and validation

- **AC-6** Given a quantity field of a fractional product (input purchase item, manual entry, exit, loss, adjustment, transfer, application "Quantidade usada" and "Dose"), when the user types "4,57" or "0,125", then it is accepted; "4,5701" is refused with "Use até 3 casas decimais."; 0 or less with the field's existing message.
- **AC-7** Given an application item of a fractional product, when the dose is "0,11" per alqueire, then the suggested quantity is `dose × área aplicada / área da unidade` in thousandths, rounded half up, and `dose_per_pump` likewise ([farming, ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem)).
- **AC-8** Given a whole "un" product, when a quantity or dose with decimals is typed, then it is refused with "Use um número inteiro." as today.

### Valuation

- **AC-9** Given 11 sacos bought for R$ 4.400,00 (`11000`, 440000 cents), when BC applies 4,57 and D 6,43, then BC's exit costs R$ 1.828,00, D's R$ 2.572,00, the balance ends at 0 with value 0, and the two add up to R$ 4.400,00 exactly (rule unchanged; [stock-balances, Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)).
- **AC-10** Given a balance of a fractional product, when its average cost is answered, then it is in cents per whole unit (per saco, as kg is per kilogram, not per gram), rounded half up; 3 sacos for R$ 1.000,00 → R$ 333,33 ([stock-balances, Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes)).
- **AC-11** Given an application of a fractional product canceled, when its exit is reversed, then exactly the quantity and the cost it took return.

### Display

- **AC-12** Given a quantity of a fractional product on any screen (balances, movements, purchases, applications, plantio costs, harvest costs, dashboard cards, assistant previews), then it shows up to 3 decimals without trailing zeros, decimal comma, thousands dot, followed by "un": "4,57 un", "11 un", "1.250,125 un"; signed movements keep "+"/"−".

### Reports and export

- **AC-13** Given the harvest costs (`GET /harvests/{id}/costs`), when a fractional product was applied, then its quantity is the sum in thousandths, shown per AC-12, and its cost the exact sum of the exits' costs.
- **AC-14** Given the plantio costs and the safra's comparison, when BC used 4,57 sacos, then the application line shows "4,57 un" and R$ 1.828,00, and the talhão's totals and cost per saca colhida use it ([farming, The figures](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures)).
- **AC-15** Given the data export, when it holds a fractional product, then its quantities are written with `quantity(value, 3)` ("4,57"); whole "un" products keep `quantity(value, 0)` ([shared_kernel, data export](../../../backend/crates/shared_kernel/docs/data-export.md)).

### Assistant

- **AC-16** Given the assistant, when it reads or previews quantities of a fractional product, then the preview shows them per AC-12, and the operation descriptions say they are in thousandths for that unit (the API's form per Q-0 (frac)).

### Migration of a balance (Q-6 (b), Q-7 (a))

- **AC-17** Given an old "un" product "Semente Soja X", when the owner migrates it, then he renames it "Semente Soja X (unidade inteira)" and creates "Semente Soja X" in "Unidade (aceita decimais)" ([products-and-harvests, Changing whole to fractional](../../../backend/crates/inventory/docs/products-and-harvests.md#changing-whole-to-fractional-migration)).
- **AC-18** Given the two products, when the owner registers a decrease adjustment of each balance of the old product (to 0) and an increase of the same quantity ×1000 in the new one, with the value the decrease took as its cost, then the new balance has the same total value and the same average cost per saco as the old one had. Neither adjustment counts as a harvest cost.
- **AC-19** Given a member who is not the owner, when he registers a migration adjustment, then it is refused (how a migration adjustment is told from an ordinary one: Q-14 (frac)).
- **AC-20** Given the old product with all its balances at 0, then it accepts no new entry (what that covers: Q-12 (frac)).

## Slices

1. **S1:** the fractional unit in `inventory` and input purchases, manual movements, balances, average cost, display, export (AC-1 to AC-6, AC-8 to AC-13, AC-15). Needs Q-0 (frac) for the API's form.
2. **S2:** applications with fractional doses and quantities, plantio costs, assistant descriptions (AC-7, AC-14, AC-16).
3. **S3:** the migration (AC-17 to AC-20), after the production count (Q-2 (frac)) and Q-12 to Q-14 (frac). If the count shows many products, a dedicated action replaces the manual pair (Q-6 (a)).

## Out of scope

- Grain (grams) and liquids (mL).
- Buying in sacos with a conversion to another stock unit: #107, unchanged (Q-11 (frac)).
- Recomputing past applications rounded to whole sacos (Q-10 (frac)).
- The fiscal side (NF-e item quantities).

## Open questions

- **Q-0 (frac)** A mensagem chegou cortada em "API: quantities for count-based products accepted in the new [...]". Pode reenviar o final? Ele define como a API recebe a quantidade fracionada (AC-1, AC-16).
- **Q-12 (frac)** "Desativado para novas entradas" (Q-7): o produto antigo zerado:
  - (a) é removido como hoje: some das listas e da escolha em compras, movimentos e aplicações. Mas, como hoje, ainda recebe o estorno de uma aplicação antiga cancelada e a entrada de uma compra de insumos registrada antes. Prós: nada novo. Contras: sacos inteiros podem voltar a ele.
  - (b) ganha uma situação nova, "Desativado", que recusa toda entrada, até as devoluções; o cancelamento de uma aplicação antiga dele fica bloqueado com uma mensagem. Prós: o antigo fica zerado de verdade. Contras: regra nova no estoque e na lavoura.
  - E quando: (c) automático, quando todos os saldos chegam a 0 por um ajuste de migração; (d) o dono desativa.
  - **Recomendação: (a) e (d)**: usa a remoção que já existe; uma devolução tardia é migrada de novo pelo mesmo par de ajustes.
- **Q-13 (frac)** Se o produto antigo tiver uma aplicação aguardando o estoque, ou saldo negativo de um terceiro, na hora da migração: (a) a tela avisa e o dono resolve antes; (b) não bloqueia nada. **Recomendação: (a)**, só um aviso: com ajustes manuais, o sistema só sabe que é uma migração depois da Q-14.
- **Q-14 (frac)** (o Arquiteto opina antes, depois o usuário) Como o sistema reconhece um ajuste de migração, para exigir o dono (Q-6)? (a) um campo próprio no ajuste ("Migração de unidade"), só para o dono, que também liga o produto antigo ao novo; (b) todo ajuste em produto "un" inteiro passa a ser só do dono. **Recomendação: (a)**: (b) tiraria o ajuste comum de quem hoje tem `movement:create`.

## Proposed texts (to approve)

| Where | Text |
|---|---|
| Product form, unit option | Unidade (aceita decimais) |
| `product_unit_locked` (AC-4) | O produto já tem movimentos: a unidade não muda mais. Para passar a aceitar decimais, crie um produto novo e migre o saldo. |
| Old product's new name (Q-7) | {nome} (unidade inteira) |
| Adjustment reason suggested for the pair | Migração para unidade com decimais: {nome} |

## Contradictions found

1. The request's "unit table" doesn't exist: `MeasurementUnit` is an enum on the product. Resolved by Q-1 (b).
2. Option (a) rewrote the ledger; rejected (Q-1 (b)).
3. "Reversal + re-entry" can't move a balance between products; resolved by Q-6 (b), the manual pair of adjustments.
4. Q-3's condition loosens an existing rule: a product's unit "cannot change after creation" becomes "whole ↔ fractional may change while the product has no movement line". It is written that way in [products-and-harvests](../../../backend/crates/inventory/docs/products-and-harvests.md); the Maestro should confirm this reading with the user.
5. Q-6's condition (the migration adjustments are the owner's) needs a way to tell those adjustments apart (Q-14 (frac)).
6. Q-7's "deactivated for new entries" vs today's removal, which still takes reversals and late input-purchase entries (Q-12 (frac)).
7. Design system 7.2 says "`un` is a whole number", and the application form refuses decimals in "un" doses: the designer updates both.
8. Already in the docs before this feature: `farming`'s export says `itens_das_aplicacoes.csv` carries the quantity "in the product's smallest unit", while the export format says quantities go in the product's unit.
