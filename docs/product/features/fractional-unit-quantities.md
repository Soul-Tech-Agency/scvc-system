# Fractional quantities for products counted in units (sacos de semente)

**Status:** **specified**, blocked by the questions (frac). Nothing is built until the user picks the storage option (Q-1 (frac)) and resends the end of the request (Q-0 (frac)).
**Backlog:** #144 (number proposed; the Maestro confirms).
**Origin:** user request of 2026-12-17 (it arrived cut off; see Q-0 (frac)).
**Modules:** `inventory` (unit, quantities, average cost, balances, harvest costs, export), `farming` (applications, doses, costs), `finance` (input purchases), `mcp` (the assistant's previews and tool descriptions), `data_export` (CSV format), frontend (inputs and display, design system 7.2); read-only: `procurement` (already decimal), #107 (input conferência, same subject).

## The user's words [confirmed, cut off]

> Support fractional quantities for count-based products (e.g., seed bags). [...] Products with unit 'unit' (e.g. soybean seed bags, 1 bag = 5 million seeds) are stored as whole integers, so only whole bags are accepted. Real field records show fractional usage: Talhão BC used 4.57 bags, Talhão D used 6.43 bags (11 bags purchased). Today they round to 5 and 6, which distorts cost per talhão.
> Goal: allow fractional quantities (at least 2 decimals, ideally 3) for 'unit' products everywhere a quantity is entered, stored, valued or displayed [...]. Keep integer storage, storing count-based quantities in thousandths (1 bag = 1000 milli-units, 4.57 = 4570). The ledger is append-only, so do NOT rewrite historical movements in place. Options: (a) a per-unit scale in the unit table with a one-time controlled migration outside the normal app role; or (b) a new unit type [...] for new products, old products unchanged, with a way to migrate a product's open balance by reversal + re-entry. [...] Average cost must stay correct, with no precision loss [...]. API: quantities for count-based products accepted in the new [message cut off here]

## The problem and who has it

- **Who:** the farm (`Farm`) that buys seed in sacos and plants each talhão with part of a saco; whoever reads the cost per talhão and per saca colhida (the owner, the agronomist).
- **Today:** a product measured in `Unit` keeps whole units only ([inventory, Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities)); the screens accept whole numbers only for "un" ([design system 7.2](../../../frontend/docs/design/system/inputs-numbers-dates.md)). The 11 sacos bought go out as 5 + 6.
- **The harm (their numbers):** 11 sacos for R$ 4.400,00 (R$ 400,00 each). Real use: BC 4,57, D 6,43. Rounded, BC is charged R$ 2.000,00 instead of R$ 1.828,00 and D R$ 2.400,00 instead of R$ 2.572,00: R$ 172,00 moved from one talhão to the other, and the cost per saca colhida of both is wrong ([farming, The figures](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures)).

## What the docs say (fact check of the request)

| The request says | The docs say | Consequence |
|---|---|---|
| "a per-unit scale in the unit table" | There is **no unit table**. `MeasurementUnit` is a fixed enum (`kilogram` / `liter` / `unit`) stored as text on `inventory.products.unit`, and a product's unit **cannot change after creation** ([products-and-harvests, Value objects](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects)). | Option (a) is "the meaning of `unit` changes from units to thousandths", for every product measured in units, by rescaling the stored numbers. |
| "count-based products (e.g., seed bags)" | `Unit` is allowed for `Seed` (`Kilogram` or `Unit`) and for every category with "any" unit: fertilizers, agrochemicals, parts, EPI, packaging, others ([same table](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects)). | Option (a) gives decimals to parts and EPI too (0,5 luva). Q-3 (frac). |
| "the ledger is append-only" | Correct: movements are never edited or deleted; a mistake is a new movement; only the company purge deletes ([movements, Movement](../../../backend/crates/inventory/docs/movements.md#movement)). Balances are kept by the lines, in the same transaction ([stock-balances](../../../backend/crates/inventory/docs/stock-balances.md#stockbalance)). | Rescaling the lines ×1000 (option a) rewrites the ledger. |
| "a one-time controlled migration outside the normal app role" | `app` runs every migration at startup ([production-data](../../../backend/docs/production-data.md)); a separate database role for migrations is an open follow-up (L-2 in `docs/delivery/log/2026-10-27-deploy-template.md`), not built. The rules forbid a migration that changes a quantity's meaning: "Business data is corrected through usecases [...] so the correction is audited", and changing past records is the user's explicit decision, through usecases, never by recomputing. | Option (a) needs the user's explicit approval as an exception to [production-data](../../../backend/docs/production-data.md), and a migration path that does not exist today. |
| "migrate a product's open balance by reversal + re-entry" | `POST /movements/{id}/reverse` reverses only `Purchase`/`Sale` transfers, input-purchase entries, and manual exits, losses and adjustments ([transfers-and-reversals, Reversing a movement](../../../backend/crates/inventory/docs/transfers-and-reversals.md#reversing-a-movement)); a field application's exits only through `farming`. No movement moves stock between two products. | The open balance can't be moved by reversals. It is moved by a decrease on the old product and an increase on the new one, carrying the value (a new usecase with its own origin, see Option (b)). |
| "average cost must stay correct, no precision loss" | Each balance keeps `value` (cents) and `quantity`; an exit takes `round(value × moved / quantity)`, half up, in `i128`; a balance reaching 0 takes its whole remaining value; average shown in cents per kg, L or unit, half up ([stock-balances, Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)). | The rule already works for thousandths: no change to the formula. Only the shown average needs a rule (per saco, not per thousandth): AC-9. |
| "where 'unit' quantities appear" | `inventory` movement lines, balances, harvest costs, export; `finance` input purchase items; `farming` application items (`quantity`, `dose_per_area`, computed `dose_per_pump`); events `InputPurchaseRegistered`, `FieldApplicationStockRequested`; audit records (`after` with lines); the assistant's stock preview lines; the data export (`quantity(value, 0)` for units). `procurement`'s request quantity is already a `Decimal` with 3 places ([requests-and-quotes](../../../backend/crates/procurement/docs/requests-and-quotes.md)). | All are in the stories below. In-flight events and the audit JSON are the risk of option (a). |

## The two options, from the user's point of view

| | (a) Rescale every "unidade" product | (b) A new unit for new products, old ones unchanged |
|---|---|---|
| What happens to existing products | Every product in "un" (seeds, parts, EPI, packaging) starts accepting up to 3 decimals the day of the release. | Nothing. An old product keeps whole units. A new product can be created in the new unit. |
| Existing balances | Same balance, now shown with decimals ("11 un" still "11 un"). | Same. The owner may move an old product's balance into a new product with "Migrar para unidade fracionada" (one action, audited): the old product goes to 0 and is removed, the new one receives the same quantity and the same value (same average cost). |
| History (movements, applications, purchases, reports) | Unchanged on screen, but every stored number of those products was multiplied by 1000 in the database. | Untouched. In the harvest where the migration happens, the costs report shows the seed twice (the old product, then the new one); the plantio's costs stay right. |
| Risk to production data | **High.** One migration rewrites the ledger (`inventory.movement_lines`, `stock_balances`), `finance.input_purchase_items`, `farming.application_items` (quantity and dose). It cannot rewrite the audit records nor the events waiting in the outbox (an input purchase or an application in flight would land 1000× too small) nor .zip exports already downloaded. It breaks the rule "a migration never changes a quantity's meaning" and the request's own "do NOT rewrite historical movements in place". It needs the user's explicit approval, a stop of the writes during the release, and the counts and sums checked in the same migration. No rollback once new data is written. | **Low.** Additive: a new enum value, its `CHECK`, a new movement origin. Nothing existing is rewritten; the migration of a balance is a usecase, audited, done by the owner product by product, when he wants. |
| Work | Smaller in the code that reads quantities (one scale), larger and riskier in the release. | Two scales live side by side forever (every screen and report picks the decimals from the product's unit), plus the migration action. |
| Edge cases | None after the release. | An old application canceled after the migration returns whole sacos to the old (removed) product, and an input purchase registered for the old product after it lands there too ([tickets-and-purchases, Input purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md#input-purchases)); the migration must refuse while one is pending, and a later return needs a second migration (Q-6 (frac)). |

**Recommendation: (b).** It respects the ledger and [production-data](../../../backend/docs/production-data.md) without exceptions, puts nothing that exists at risk, and the farm gets the fraction on the next seed it registers. Option (a) is only worth it if the read-only check (Q-2 (frac)) shows that production has almost no "un" product with movements; even then it is a ledger rewrite the user must approve explicitly.

## User stories

1. As the farm's owner, I want to register a seed in sacos that accepts fractions, so that each talhão is charged what it really used.
2. As the clerk, I want to type "4,57" sacos in an input purchase, a manual movement, and an application, so that the stock and the cost follow the field record.
3. As the owner, I want the average cost and each talhão's cost exact to the centavo, so that the R$ 4.400,00 of 11 sacos split into R$ 1.828,00 and R$ 2.572,00.
4. As the owner, I want the balances, the movements, the harvest costs and the export to show the fraction in Brazilian format, so that the numbers match my sheet.
5. As the owner (option b), I want to move the open balance of an old whole-unit seed into a fractional one, so that the seed I already have can be split too.
6. As a member using the assistant, I want it to read and register fractional sacos and show them in the preview as the screen does, so that I can trust its confirmation.

## Acceptance criteria

The rules below go into the module docs once Q-1 (frac) is answered; each AC names the section that will hold its rule. "Fractional product" = a product of the new unit (option b) or any "un" product (option a). Texts users read are in pt-BR.

### Unit and storage

- **AC-1** Given a fractional product, when any quantity of it is stored (movement line, balance, input purchase item, application item, dose), then it is an integer in thousandths of the unit (4,57 sacos = `4570`), and the API receives and returns that integer, as grams for kg ([inventory, Quantities](../../../backend/crates/inventory/CLAUDE.md#quantities); depends on Q-0 (frac), the cut-off API sentence).
- **AC-2** (option b) Given the product form, when the owner creates a product of a category that allows units, then the unit list offers the new unit with the label of Q-4 (frac); the old "un" stays per Q-3 (frac); a product's unit still never changes after creation ([products-and-harvests, Value objects](../../../backend/crates/inventory/docs/products-and-harvests.md#value-objects)).
- **AC-3** (option b) Given an existing "un" product, when the release runs, then none of its movements, balances, purchases or applications changes, and it keeps accepting whole numbers only ([production-data](../../../backend/docs/production-data.md)).

### Entry and validation (every input of a fractional product)

- **AC-4** Given a quantity field of a fractional product (input purchase item, manual entry, exit, loss, adjustment, transfer, application "Quantidade usada"), when the user types "4,57" or "0,125", then it is accepted; "4,5701" is refused with "Use até 3 casas decimais."; 0 or less with the field's existing message ([design system 7.2](../../../frontend/docs/design/system/inputs-numbers-dates.md)).
- **AC-5** Given an application item of a fractional product, when the user types the dose "0,11" per alqueire, then it is accepted with up to 3 decimals, the suggested quantity is `dose × área aplicada / área da unidade` rounded half up to the thousandth, and `dose_per_pump` likewise ([farming, ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem)).
- **AC-6** Given a request to the API with a quantity of a fractional product that is not a positive integer (thousandths), when it arrives, then it answers 422 `invalid` on the field (`lines.<n>.quantity`, `items.<n>.quantity`), as today ([movements, Errors](../../../backend/crates/inventory/docs/movements.md#errors)).
- **AC-7** Given an old whole-unit product (option b), when a quantity with decimals is typed, then it is refused with "Use um número inteiro." as today.

### Valuation (average cost, no loss)

- **AC-8** Given 11 sacos bought for R$ 4.400,00 (`11000`, 440000 cents), when BC applies 4,57 and D 6,43, then BC's exit costs R$ 1.828,00, D's R$ 2.572,00, the balance ends at 0 with value 0, and the two costs add up to R$ 4.400,00 exactly (rule unchanged: half up in `i128`, the last exit takes the whole remaining value; [stock-balances, Average cost](../../../backend/crates/inventory/docs/stock-balances.md#average-cost)).
- **AC-9** Given a balance of a fractional product, when its average cost is shown or answered, then it is in cents **per whole unit** (per saco, not per thousandth): `round(value × 1000 / quantity)`, half up, computed in `i128`; `null` for an empty or negative balance, as today ([stock-balances, Routes](../../../backend/crates/inventory/docs/stock-balances.md#routes)). Example: 3 sacos for R$ 1.000,00 → R$ 333,33 por saco.
- **AC-10** Given a reversal of an exit of a fractional product (an application canceled), when it is registered, then it puts back exactly the quantity and the cost the exit took ([transfers-and-reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md#reversing-a-movement)).

### Display (screens)

- **AC-11** Given a quantity of a fractional product on any screen (balances, movements, purchases, applications, plantio costs, harvest costs, dashboard cards), then it shows up to 3 decimals without trailing zeros, decimal comma, thousands dot, and the unit after it: "4,57 un", "11 un", "1.250,125 un" (label per Q-4 (frac)); signed movements keep "+"/"−" ([design system 7.2](../../../frontend/docs/design/system/inputs-numbers-dates.md); depends on Q-5 (frac)).
- **AC-12** Given a seed product, then its quantity is never shown as "sc": `sc` stays the 60 kg saca of grain ([design system 7.2](../../../frontend/docs/design/system/inputs-numbers-dates.md)).

### Reports and export

- **AC-13** Given the harvest costs (`GET /harvests/{id}/costs`), when a fractional product was applied, then its item's quantity is the sum in thousandths, shown per AC-11, and its cost the exact sum of the exits' costs ([products-and-harvests, Usecases](../../../backend/crates/inventory/docs/products-and-harvests.md#harvest)).
- **AC-14** Given the plantio costs and the safra's comparison, when BC used 4,57 sacos, then the application line shows "4,57 un" and R$ 1.828,00, and the talhão's total, cost per hectare/alqueire and cost per saca colhida use it ([farming, costs-and-yield](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures)).
- **AC-15** Given the company's data export, when it holds a fractional product, then `linhas_dos_movimentos.csv`, `saldos.csv` and `itens_das_aplicacoes.csv` write its quantities with `quantity(value, 3)` ("4,57"), and old whole-unit products keep `quantity(value, 0)` ([shared_kernel, data export](../../../backend/crates/shared_kernel/docs/data-export.md); [inventory, export_company](../../../backend/crates/inventory/docs/integration.md#public-queries)).

### Assistant (MCP)

- **AC-16** Given a member's assistant, when it reads balances, movements or applications of a fractional product, then the answer carries the API's integers and the product's unit, and the operation descriptions say the quantity is in thousandths for that unit ([mcp, Rules](../../../backend/mcp/CLAUDE.md)).
- **AC-17** Given a stock-batch or `farming_application_register` preview with 4,57 sacos, then the preview line shows "4,57 un" (pt-BR, AC-11), and the confirmation sends `4570` ([mcp, Stock batches](../../../backend/mcp/CLAUDE.md)).

### Migration of an open balance (option b only)

- **AC-18** Given an old "un" product with balances, when the owner chooses "Migrar para unidade fracionada" and confirms, then, in one transaction and audited: a new product of the new unit is created (name per Q-7 (frac)); each balance of the old product (company's own and each partner's) goes to 0 by a decrease, and the new product receives the same quantity ×1000 with the same value; both movements carry a new origin (e.g. `UnitMigration`), are ignored by `finance` and are not harvest costs; the old product is removed ([movements, Value objects](../../../backend/crates/inventory/docs/movements.md#value-objects)).
- **AC-19** Given the migration, when the old product has an application awaiting the stock (`Requested` or `ReversalRequested`) or a negative partner balance, then it is refused with a message per Q-6 (frac), and nothing changes.
- **AC-20** Given the migration, then the average cost of the new product equals the old one's (per saco) and the totals of quantity and value before and after are equal (checked in the usecase; refused otherwise).

## Slices

1. **S1 (the value):** the fractional unit (or the rescale) in `inventory`, input purchases, manual movements, balances, average cost, display rule (AC-1 to AC-13 except AC-5, AC-15 to AC-17). Usable at once by a new seed product.
2. **S2:** applications with fractional doses and quantities, plantio costs (AC-5, AC-14).
3. **S3:** export and assistant descriptions (AC-15 to AC-17), if not done in S1.
4. **S4 (option b):** "Migrar para unidade fracionada" (AC-18 to AC-20).

## Out of scope

- Grain quantities (already in grams) and fuel/liquids (already in mL).
- Buying in sacos with a conversion to another stock unit (seeds stored in kg or in mil sementes): that is #107's directive item ("Seeds: allow buying in sacas/bags with a conversion to the stock unit, defined per product"); it must be aligned with this feature (Q-8 (frac)).
- Recomputing past applications or costs that were rounded to whole sacos: a past rounding is fixed, if the user wants, by canceling and re-registering the application ([farming, The stock](../../../backend/crates/farming/docs/applications.md#the-stock)), never by a migration.
- The fiscal side (NF-e item quantities).

## Open questions

Each with the options, the trade-offs and the recommendation; the questions for the user are in pt-BR, as he reads them.

- **Q-0 (frac)** A mensagem chegou cortada em "API: quantities for count-based products accepted in the new [...]". Pode reenviar o final? Provavelmente diz como a API recebe a quantidade (em milésimos, como gramas, ou com casas decimais) e talvez outras exigências. **Sem ele não fecho os critérios da API (AC-1, AC-6).**
- **Q-1 (frac)** Como guardar a fração?
  - (a) Converter de uma vez todos os produtos em "un" para milésimos (multiplica por 1000 tudo o que já está gravado). Prós: todo produto em unidade ganha casas decimais no mesmo dia, um só jeito de contar. Contras: reescreve o histórico do estoque, das compras de insumos e das aplicações, contra a regra de não mexer em dados de produção; eventos em andamento e registros de auditoria ficam na escala antiga; sem volta depois de novos lançamentos; exige sua aprovação explícita.
  - (b) Nova unidade fracionada para produtos novos; os antigos ficam como estão, e o dono migra o saldo de um produto antigo quando quiser ("Migrar para unidade fracionada"). Prós: nada do que existe muda; risco quase zero. Contras: duas formas de unidade convivem; no ano da migração o relatório de custos mostra a semente duas vezes (antigo e novo).
  - **Recomendação: (b).**
- **Q-2 (frac)** Posso pedir uma consulta somente-leitura em produção: quantos produtos em "un" existem, quantos têm movimentos e saldo, por empresa? (a) sim, antes de decidir Q-1; (b) não precisa. **Recomendação: (a)**; se quase nada tiver movimento, a opção (a) fica menos arriscada.
- **Q-3 (frac)** Quem aceita fração?
  - (a) Só sementes (categoria Sementes). Prós: peças e EPI continuam inteiros, sem "0,5 luva". Contras: um adubo ou defensivo em embalagem (bag, galão) contado em unidade fica inteiro.
  - (b) Qualquer produto que hoje pode ser "un", escolhendo na criação entre "un" inteira e a fracionada. Prós: flexível. Contras: o usuário precisa escolher certo na criação (não muda depois).
  - (c) Todo produto novo em unidade passa a ser fracionado; a "un" inteira some da criação. Prós: uma escolha a menos. Contras: peças e EPI aceitam fração.
  - **Recomendação: (b).**
- **Q-4 (frac)** Como a unidade fracionada aparece na tela? (a) "un" (igual à de hoje, diferença só nas casas decimais); (b) "saco" para sementes e "un" para o resto; (c) "un" com o nome "Unidade (aceita decimais)" só no cadastro. Nunca "sc", que é a saca de 60 kg de grão. **Recomendação: (c)**: mesma leitura nos relatórios, escolha clara no cadastro.
- **Q-5 (frac)** Quantas casas mostrar? (a) até 3, sem zeros à direita ("4,57 un", "11 un", "0,125 un"), como kg e L; (b) sempre 2 ("4,57 un", "11,00 un"), arredondando a 3ª na tela; (c) sempre 3. O cadastro aceita até 3 em todos. **Recomendação: (a)**: nunca esconde o que foi digitado.
- **Q-6 (frac)** (opção b) A migração de saldo, quando houver uma aplicação esperando o estoque ou um saldo negativo de terceiro do produto antigo: (a) recusa com "Este produto tem aplicação aguardando o estoque ou saldo negativo de terceiro. Resolva antes de migrar."; (b) migra mesmo assim o que for possível. E se depois uma aplicação antiga for cancelada e devolver sacos inteiros ao produto antigo: (c) o dono migra de novo (a ação fica disponível enquanto o antigo tiver saldo); (d) a devolução vai direto ao produto novo (exige regra nova na devolução). **Recomendação: (a) e (c).**
- **Q-7 (frac)** (opção b) Nome do produto novo na migração: (a) o mesmo nome, e o antigo vira "{nome} (unidade inteira)" e é removido; (b) o dono digita o nome novo. **Recomendação: (a)**: os relatórios seguem com o nome que ele conhece.
- **Q-8 (frac)** O #107 (conferência de insumos) prevê "comprar sementes em sacos com conversão para a unidade do estoque, definida por produto". Com a fração em sacos, essa conversão: (a) continua no #107 só para quem guarda semente em kg ou em mil sementes; (b) sai do #107, porque a fração resolve; (c) decidir no #107. **Recomendação: (a)**.
- **Q-9 (frac)** As aplicações já lançadas com sacos arredondados (5 e 6): (a) ficam como estão; quem quiser corrige cancelando e lançando de novo; (b) uma lista para revisar. **Recomendação: (a)**: regra de dados que já existem não muda sozinha.

## Contradictions found

1. The request's "unit table" doesn't exist: `MeasurementUnit` is an enum on the product, fixed at creation.
2. Option (a) as written rewrites the ledger, which the request itself forbids and [production-data](../../../backend/docs/production-data.md) forbids for quantities; "outside the normal app role" has no mechanism today (migrations run in `app` at startup; the separate role is follow-up L-2).
3. "Reversal + re-entry" can't move a balance: reversals cover only some movements, and no movement crosses products.
4. "Unit" is not only seeds: parts, EPI and packaging use it too.
5. `procurement` already takes request quantities with 3 decimals ("2,5 Saco"), while the input purchase it feeds takes whole units: the clerk retypes a rounded number today.
6. #107's directive already plans seeds bought in sacos with a per-product conversion: overlap to align (Q-8 (frac)).
7. Design system 7.2 says "`un` is a whole number", and the application form refuses decimals in un doses: both change with this feature (designer).
8. Pre-existing: `farming`'s export says `itens_das_aplicacoes.csv` carries "the quantity in the product's smallest unit", while the export format says quantities go in the product's unit ([farming integration](../../../backend/crates/farming/docs/integration.md#public-queries) vs [data_export format](../../../backend/crates/data_export/docs/contents-and-format.md)).
9. "Saca" in the system is 60 kg of grain; the seed bag must not use "sc".
