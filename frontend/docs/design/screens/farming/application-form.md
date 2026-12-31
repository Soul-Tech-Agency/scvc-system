# Registrar aplicação

**Route:** `/lavoura/aplicacoes/nova` (optional `?plantio={id}`) · **Layout:** App · **Users:** the farm manager on the phone, in the field or at the end of the day; the office clerk typing from a sheet; the owner · **Permission to open:** owner or `field_application:create`; the pickers need `harvest:read`, `field:read`, and `product:read`; the stock lines ("Disponível", "Custo estimado") need `stock_balance:read` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/applications.md` (The stock, Application, ApplicationItem, Routes, Errors), `backend/crates/farming/docs/fields-and-plantings.md` (Area), `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/tickets-and-purchases.md` (Field applications). Feature: `docs/product/features/fields.md` (F2, F3, F6, F7; slice 2: AC-10 to AC-15). Contract: `POST /field-applications` (`farming_application_register`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3, 6.12, 6.13, 6.20 (steps), 7.2, 7.5, 8, 9. The area field is 7.13.

## Purpose

Record what was applied in a talhão: where, when, and which products, with the dose of each. When it is saved, the products **leave the farm's own stock at their average cost** and that cost becomes the talhão's. The person types the application once and the stock stays right.

The form asks for what the person knows, in the order they know it: which talhão and which day, then which products and how much of each. A dose is typed per area, and the system suggests the quantity that follows from it (dose × area), which the person changes to what was really used: the total is what leaves the stock, and the dose stays as typed (AC-12).

An application is never edited. Fixing one means canceling it and registering again (`application.md`), so the form says that before the person saves.

## Flow

```mermaid
flowchart TD
    A["Abre o formulário (com ou sem ?plantio)"] --> B["Etapa 1: O talhão e a data"]
    B -->|"Continuar"| C["Etapa 2: Produtos"]
    C -->|"Registrar aplicação"| D["POST /field-applications"]
    D -->|"201, Aguardando o estoque"| E["Página da aplicação"]
    E -->|"estoque lança"| F["Lançada no estoque"]
    E -->|"estoque recusa"| G["Recusada: Lançar de novo ou Cancelar"]
    D -->|"422 insufficient_stock"| H["Volta à etapa 2, erro na quantidade do produto"]
    D -->|"422 invalid com campo"| I["Volta à etapa do campo"]
    C -->|"Registrar e repetir em outro talhão"| D
    D -->|"201 e repetir"| B
```

## Layout: the steps

The form has more than 5 questions (the largest regular branch: safra, talhão, início, the closed details, the unit of the doses, and a list of products), so it is a step form (6.20) with **two steps and no review**: the second step already holds what the form works out (the quantities and the cost), in its own words, and a form with two data steps has no `Conferir`.

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | O talhão e a data | Safra · Talhão · Início · Mais detalhes (opcional): Fim, Área aplicada, Operação, Máquina, Área por bomba, Observações | always | `planting_id`, `started_on`, `ended_on`, `applied_area_m2`, `operation`, `machine_id`, `area_per_pump_m2`, `notes` |
| 2 | Produtos | As doses são por · the list of products (each: Produto, Dose, Quantidade usada) | always | `items[].product_id`, `items[].dose_per_area`, `items[].dose_area_unit`, `items[].quantity` |

- **No `Conferir`.** The consequence is a sentence at the end of step 2, above the buttons (see "The consequence").
- **`formId`** `aplicacao`, **`draftVersion`** 1. No field is `sensitive`: the notes are free text kept in the draft like every note (6.20).
- **`hasPreset`** is true when the URL has `plantio`. The link from a plantio's page (`planting.md`, "Registrar aplicação") answers the whole of step 1 (the safra and the talhão come from the plantio, the date is today, the area is the whole plantio), so the form **opens on step 2, "Produtos"**: the farm manager finds the products, not the talhão he just came from.
- **"Registrar e repetir em outro talhão"** (`another`): the same mixture is often sprayed on the next talhão. It registers, shows the toast, and resets the form to: the safra, "Início", "Fim", "Operação", "Máquina", "Área por bomba", "As doses são por", and **the products with their doses kept**; it clears the talhão, "Área aplicada" (it will start as the next plantio's), "Observações", and every "Quantidade usada" (they are suggestions again, from the new area). The form reopens on step 1 (the talhão is empty), with focus on "Talhão". The `announcement` is "Aplicação registrada. Escolha o próximo talhão." Because the quantities of one talhão never carry to another, nothing the person adjusted by hand is repeated.
- **Edit page:** none. An application is not edited.

Step 1, desktop:

```
+------------------------------------------------------------------+
| Aplicações / Registrar aplicação                                 |
|                                                                  |
| Registrar aplicação                                              |
|                                                                  |
| Etapa 1 de 2                                      [ X Cancelar ] |
| O talhão e a data                                                |
|                                                                  |
| Safra                                                            |
| [ Soja 2025/26                                            v ]    |
| Talhão                                                           |
| [ Talhão A  Paraúna · 242,00 ha plantados                 v ]    |
| Início                                                           |
| [ 10/11/2025 ] [cal]                                             |
| Os produtos saem do estoque no começo deste dia.                 |
|                                                                  |
| > Mais detalhes (opcional)                                       |
|   Fim · área aplicada · operação · máquina · área por bomba ·    |
|   observações                                                    |
|                                                                  |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

"Mais detalhes (opcional)" open:

```
| v Mais detalhes (opcional)                                       |
|   Fim (opcional)                                                 |
|   [ 11/11/2025 ] [cal]                                           |
|   Área aplicada                                                  |
|   [ 100 ] [ alq. paulista v ]                                    |
|   = 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro        |
|   Começa com a área plantada do talhão. Mude se aplicou em só    |
|   uma parte.                                                     |
|   Operação (opcional)                                            |
|   [ Pulverização                                          v ]    |
|   Área por bomba (opcional)                                      |
|   [ 10 ] [ alq. paulista v ]                                     |
|   Quanto uma bomba do pulverizador cobre. Com isso a tela mostra |
|   a dose por bomba e quantas bombas foram.                       |
|   Observações (opcional)                                         |
|   [____________________________________________]                |
```

Step 2, desktop (the sheet's example: Talhão A with 100 alqueires paulistas, 10 alqueires por bomba, Disperse at 100 ml):

```
+------------------------------------------------------------------+
| Etapa 2 de 2                                      [ X Cancelar ] |
| Produtos                                                         |
|                                                                  |
| Talhão A · Soja 2025/26 · área aplicada: o talhão inteiro,       |
| 242,00 ha                                          [ Mudar área ]|
| Bombas: 10,00 (cada uma cobre 24,20 ha)                          |
|                                                                  |
| As doses são por                                                 |
| [ alqueire paulista v ]                                          |
|                                                                  |
| Item 1                                                [ Remover ]|
| Produto                                                          |
| [ Disperse   Defensivos agrícolas · Herbicida · L          v ]   |
| Dose                              Quantidade usada               |
| [ 100 ] [ ml v ] por alq. paulista [ 10 ] L      Disponível: 30 L |
| Dose por bomba: 1 L        Sugerida pela dose: 10 L              |
|                            Custo estimado: R$ 500,00             |
|                                                                  |
| Item 2                                                [ Remover ]|
| ...                                                              |
| [ + Adicionar produto ]                                          |
|                                                                  |
| (i) Ao registrar, os produtos saem do estoque da fazenda ao custo|
|     médio de cada um e o custo vai para o Talhão A em Soja       |
|     2025/26. Para corrigir depois, cancele a aplicação e         |
|     registre outra.                                              |
|                                                                  |
| [ Voltar ]        [ Registrar e repetir em outro talhão ] [ Registrar aplicação ] |
+------------------------------------------------------------------+
```

Phone (360 px), step 2: the context line (talhão and safra, and the area with "Mudar área" as a `link` button 44 px high) at the top; "As doses são por" full width; each item is a block headed "Item {n}" with "Remover" at its right (44 px): the product (the picker opens as a bottom sheet, 6.12), then the dose with its unit and "por alq. paulista" on the next line, then the quantity with its unit, then the small lines ("Disponível: 30 L", "Sugerida pela dose: 10 L", "Dose por bomba: 1 L", "Custo estimado: R$ 500,00") one per line in `text-muted-foreground`. "Adicionar produto" is full width at 44 px; "Registrar e repetir em outro talhão" is an `outline` button full width as the last element of the content, above the sticky bar with "Voltar" and "Registrar aplicação" (6.20).

## Components

`StepForm` (shared, 6.20), `PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `PlantingPicker` (a `HarvestSelect` and, below it, a `PlantingCombobox` over the plantios of the chosen safra: `components/shared`, 6.12), `DateInput`, `Collapsible`, `AreaInput`, `Select`, `Textarea`, `ProductCombobox` (with the Grãos left out), `QuantityInput` (with the unit sets below), `Button` (`outline`, `link`), `Alert`, `Spinner`, `Skeleton`, `Money`, `Quantity`.

## Fields

### Step 1: O talhão e a data

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Safra | `HarvestSelect` of any crop (needs `harvest:read`) | yes | the safra in progress that started last, else the latest; the plantio's safra when `?plantio=` | "Escolha a safra." | (filters the talhões; not sent) |
| Talhão | `PlantingCombobox`: the plantios of the chosen safra (`GET /plantings?harvest_id=&per_page=100`), filtered on the screen by the talhão's or the propriedade's name; each option shows the talhão's name and below it "{propriedade} · {área plantada} plantados". Changing the safra clears it (polite status "Talhão limpo: a safra mudou.") | yes | empty; autofocus on a mouse or a keyboard (6.20); the plantio when `?plantio=` | "Escolha o talhão." · from the API: `field_removed` | `planting_id` |
| Início | `DateInput`; helper "Os produtos saem do estoque no começo deste dia." | yes | today (Brasília) | "Informe a data de início." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `started_on` (`yyyy-MM-dd`) |
| Mais detalhes (opcional) | `Collapsible`, closed. It opens by itself when one of its fields has an error or differs from its default (a different area, a date, an operation, a bomba, a note) | no | closed | — | — |
| Fim (opcional) | `DateInput` | no | empty | "Data inválida. Use dd/mm/aaaa." · "A data final não pode ser antes da inicial." · "A data não pode ser no futuro." | `ended_on` |
| Área aplicada | `AreaInput` (alq. paulista by default) | yes | the plantio's `planted_area_m2`, shown in alq. paulista (in ha when it is not a whole number of hundredths of an alqueire); it follows the talhão until the person types in it | "Informe a área aplicada." · "A área deve ser maior que zero." · "A área aplicada não pode passar da área plantada." · the decimal messages of `field-form.md` | `applied_area_m2` |
| Operação (opcional) | `Select`: "Não informar", Plantio, Adubação, Pulverização, Abastecimento, Outra | no | "Não informar" | none | `operation` (`planting`, `fertilizing`, `spraying`, `fueling`, `other`) |
| Máquina (opcional) | `Select`: "Não informar" and the active machines by name, hidden while the farm has none. Help: "Só para consulta. O custo do talhão não muda." | no | "Não informar" | from the API, for one deactivated meanwhile | `machine_id` |
| Área por bomba (opcional) | `AreaInput` | no | empty | "A área deve ser maior que zero." · the decimal messages | `area_per_pump_m2` |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) | no | empty | "Use no máximo 10.000 caracteres." | `notes` |

- "Área por bomba" is the sheet's "Q/bomba" ("alqueires por bomba"): the area one load of the sprayer covers. It is optional and only informs: with it, step 2 shows the dose per bomba and the number of bombas.
- Before sending, the notes' runs of line breaks or other control characters become one space, repeated spaces collapse, the text is trimmed, and an empty text is not sent (the same as the reason of `movement-form.md`).
- The plantio is chosen in two steps of the same field (safra, then talhão) because a farm has one plantio per talhão per safra, and the safra is almost always the one in progress: the person usually touches only the talhão.

### Step 2: Produtos

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| As doses são por | `Select`: "alqueire paulista", "hectare", "alqueire mineiro" | yes | "alqueire paulista" (first, as the feature decides) | none | `items[].dose_area_unit` (`alqueire_paulista`, `hectare`, `alqueire_mineiro`); the same value goes on every item |
| Produto (each item) | `ProductCombobox` with the **Grãos left out** (the picker asks for 100 and drops the grain on the screen, listing up to 20; "Digite para encontrar outros." when more remain); a product already on the list is shown disabled with "Já está na aplicação" | yes | empty; autofocus on the new item | "Escolha o produto." · from the API: "Escolha um insumo do estoque da fazenda." (grain), "Este produto já está na aplicação." | `items[].product_id` |
| Dose (each item) | `QuantityInput` with the unit set of the product (below) and the suffix "por {unidade da área}"; decimal comma | yes | empty | "Informe a dose." · "A dose deve ser maior que zero." · "Use um número inteiro." (ml, g, un) · "Use até 3 casas decimais." (L, kg) · "Quantidade grande demais. Confira o número." | `items[].dose_per_area` (integer in the product's smallest unit) |
| Quantidade usada (each item) | `QuantityInput` in the product's unit (L, kg, or un; 7.2), prefilled with the suggestion below | yes | the suggestion | "Informe a quantidade usada." · "A quantidade deve ser maior que zero." · "Use até 3 casas decimais." · "Use um número inteiro." (un) · from the API: `insufficient_stock` | `items[].quantity` |

**The unit sets of a dose** (`QuantityInput`, 7.2): a product measured in liters offers "ml" and "L"; in kilograms, "g" and "kg"; in units, "un" only. The default is the small unit ("ml", "g") for products of the categories Defensivos agrícolas and Biológicos e inoculantes, whose doses are small (Disperse 100 ml, Paxeo 130 g), and the large one ("L", "kg") for the others (a fertilizer or a seed is dosed in kilos). The quantity of an item is always in the product's own unit (7.2), never in ml or g.

**The line that protects the person from a thousandfold slip.** Under a dose typed in a unit other than the one the screens use to show it (below 1 L a dose is shown in ml, from 1 L in L; the same for g and kg), the screen writes what it understood: typing "0,1" with "L" shows "= 100 ml por alq. paulista"; typing "2500" with "ml" shows "= 2,5 L por alq. paulista". When the typed unit is already the display unit, there is no line.

**The suggested quantity.** `dose × applied area ÷ area of one unit`, in the product's smallest unit, with integer math and rounded half up: 100 ml × 2.420.000 m² ÷ 24.200 m² = 10.000 ml, shown "10 L". The area of one unit is 10.000 m² for hectare, 24.200 for alqueire paulista, 48.400 for alqueire mineiro (`lib/units.ts`; the products can exceed 2^53 before the division, so the screen uses `BigInt` for it). The suggestion fills "Quantidade usada" **until the person types in it**; from then on it stays as typed (9,5 L stays 9,5 L, AC-12) and a line says "Sugerida pela dose: 10 L" with the `link` button "Usar 10 L". It follows the dose, the unit of the doses, and the applied area while the field is the suggestion. A suggestion that rounds to zero leaves the field empty with its own message.

**The dose per bomba and the bombas.** With "Área por bomba" filled: each item shows "Dose por bomba: {dose}" = `dose × area per bomba ÷ area of one unit`, rounded half up, in the display unit of doses (100 ml per alqueire paulista with 10 alqueires per bomba gives "1 L"); and the step shows "Bombas: {n} (cada uma cobre {área})" with `n` = `applied area × 100 ÷ area per bomba` in hundredths, half up ("10,00"). Both are text, never fields, and the API computes them again when it answers (`dose_per_pump`, `pumps`).

**The stock lines.** With `stock_balance:read`: when a product is chosen, "Disponível: 30 L" is the farm's own balance (`GET /stock-balances?product_id=&company_stock=true`, no row means 0); a quantity above it adds, in `text-warning` with `AlertCircle`, "Passa do saldo: faltam 5 L." (a warning, not an error: the API checks again and answers with the error); and "Custo estimado: R$ 500,00" = the quantity × the product's average cost, rounded half up to the cent, with a total line "Custo estimado da aplicação: R$ 2.500,00" under the last item. A product with an average cost of R$ 0,00 shows "Sem custo no estoque" there (AC-19). Without the permission these lines do not exist.

**The list.** It starts with one empty item; "Adicionar produto" (`outline`, `Plus`) adds one and puts focus on its product; "Remover" (a `ghost` `sm` button named "Remover o item 2") exists while there is more than one; at 50 items "Adicionar produto" is disabled and the text beside it says "No máximo 50 produtos." The same product twice is refused on the screen with "Este produto já está na aplicação."

**Expenses already on the talhão** (2026-12-29; `components/planting-expenses-warning.tsx`). With `field_cost:read`, when the plantio has linked expenses, an `Alert` (`warning`, `role="status"`) after the products: "Este talhão já tem despesas ligadas a ele", then "Se uma delas pagou os produtos desta aplicação, o gasto conta duas vezes no custo do talhão. Você pode registrar mesmo assim." and "Os valores abaixo já estão sem os descontos das contas." (the conta itself shows the full value), and the list "{data} · {descrição} · {categoria} · {valor}" (`GET /plantings/{id}/costs`), which scrolls inside when long. It never blocks. Without the permission nothing is shown.

**The consequence** (an `Alert` `info`, `role="status"`, above the buttons): "Ao registrar, os produtos saem do estoque da fazenda ao custo médio de cada um e o custo vai para {talhão} em {safra}. Para corrigir depois, cancele a aplicação e registre outra." (without `field_application:delete`: "Para corrigir depois, peça a quem pode cancelar a aplicação e registre outra.") With the estimate it adds "Custo estimado: R$ 2.500,00."

## Actions

| Action | What it does | Call |
|---|---|---|
| Continuar | checks step 1 and goes to step 2 (6.20) | none |
| Registrar aplicação (submit; Enter, not in the notes) | on 201: toast "Aplicação registrada.", goes to `/lavoura/aplicacoes/{id}`, where the page waits for the stock (6.13) | `POST /field-applications` (`farming_application_register`) |
| Registrar e repetir em outro talhão | registers, shows the toast "Aplicação registrada.", resets as said above and reopens on step 1 | `POST /field-applications` |
| Usar {n} (link under a quantity) | puts the suggestion back in "Quantidade usada" | none |
| Mudar área (step 2) | goes back to step 1 with "Mais detalhes" open and focus on "Área aplicada" | none |
| Cancelar | `ConfirmDialog` "Descartar as alterações?" when the form is dirty (6.20); a new one without `field_application:read` goes to `/`, and the list in the breadcrumb is not a link | none |

**The request.** `planting_id`, `started_on`, `ended_on` (only when filled), `applied_area_m2` (always sent, in square meters), `area_per_pump_m2` (only when filled), `operation` and `machine_id` (only when chosen), `notes` (only when filled), and `items`: one per product with `product_id`, `dose_per_area` (integer, product's smallest unit per area unit), `dose_area_unit`, and `quantity` (integer, product's smallest unit). The answer (201) is the application as `Requested`, with its names (`field_name`, `property_name`, `harvest_name`, `stock_status`, `pumps`, and each item's `product_name`, `product_unit`, `dose_per_pump`).

**Errors and where they go** (the `apiErrors` map of 6.20):

| Answer | Where it shows |
|---|---|
| 422 `invalid` with `field` `planting_id`, `started_on`, `ended_on`, `applied_area_m2`, `area_per_pump_m2`, `operation`, `machine_id`, `notes` | the person goes back to step 1 and the message is under that field (the closed "Mais detalhes" opens) |
| 422 `invalid` with `field` `items.<i>.product_id`, `.dose_per_area`, `.quantity` | step 2, under that item's field. "Escolha um insumo do estoque da fazenda." (a grain) and "Este produto já está na aplicação." go under the product |
| 422 `invalid` with `field` `items` (no products) | `Alert` destructive at the top of step 2: the API's message, "Informe ao menos um produto." |
| 422 `insufficient_stock` (`field` `items.<i>.quantity`) | step 2, under that item's quantity: the API's message, "Saldo insuficiente de Disperse no estoque.", then "Disponível: 5 L." when the balance is known; nothing was written |
| 422 `field_removed` | step 1, under "Talhão": the API's message, "Este talhão foi removido." |
| 404 `not_found` with **no `field`** (the plantio, a product, or the safra was removed meanwhile) | `"none"`: an `Alert` destructive at the top of step 2 with the API's message and the button "Atualizar listas" (the pickers are read again and a choice that no longer exists is cleared); focus goes to the `Alert` (section 9) |
| 403 `forbidden` | `"alert"`: destructive `Alert` at the top of step 2 with the API's message |
| 409 `conflict` | toast with the API's message; the form keeps what was typed |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; everything typed stays |

## States and texts

| State | What the user sees |
|---|---|
| Opening | step 1, or step 2 with a plantio in the URL |
| The plantio of `?plantio=` loading | step 1, with a `Skeleton` in the talhão's field, "Safra" with no default yet, and `Continuar` disabled. When it arrives: nothing typed, the form opens on step 2; something typed, it stays on step 1 with the focus and everything typed, and only the safra, the talhão, and an "Área aplicada" not typed are filled. A safra or a talhão chosen by hand is never replaced |
| The plantio of `?plantio=` could not be read | an `Alert` destructive with the API's message and "Tentar de novo" above the form, which stays with what was typed; a later load, by the button or by coming back to the window, erases nothing. A 404 shows no alert: the safra goes back to the default and the talhão is chosen by hand |
| Loading the balance | "Disponível:" with a short `Skeleton`; the form is usable meanwhile |
| No safra registered | the safra field says "Nenhuma safra encontrada." with the link "Cadastrar safra" (owner or `harvest:create`), and `Continuar` stays disabled with an `Alert` info |
| No talhão in the safra | the talhão field says "Nenhum talhão nesta safra." with the button "Adicionar plantio" (owner or `field:create`), which opens `PlantingDialog` with the safra chosen and selects the plantio on success |
| A picker without permission | "Você não tem permissão para ver as safras." / "…os talhões." / "…os produtos."; a required one keeps `Continuar` disabled, with an `Alert` info (6.12) |
| Submitting | "Registrando…" with `Spinner` on the button; the step disabled |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver aplicações", in another tab (only with `field_application:read`), and the button "Registrar outro"; what was typed stays |
| Restored draft | the notice of 6.20 |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toast above and the page of the application; a member without `field_application:read` goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/field-applications`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- "Registrar outro" after "Registrar e repetir em outro talhão" clears the form for another, opened on the first step with a required question empty; otherwise it goes to the page of the application.
- A repeated one after "Registrar e repetir em outro talhão" says "Este registro já tinha sido salvo. Nada foi duplicado. Escolha o próximo talhão."
- After a lost answer or an earlier record the applications are read again.

## Responsive

As described under Layout. 360 px: one column, every field at 44 px, the dose and its unit on one line and "por alq. paulista" under it, the sticky bar with "Voltar" and "Registrar aplicação", the repeat button as the last element of the content. The product picker opens as a bottom sheet with the search at the top (6.12). The numeric fields use `inputMode="decimal"` (`numeric` for a product measured in units and for ml and g).

## Accessibility

- Every field has a visible label; the fields of an item have hidden labels that name the row ("Produto do item 2", "Dose do item 2", "Unidade da dose do item 2", "Quantidade usada do item 2"); "Remover o item 2" and "Adicionar produto" are real buttons.
- "Disponível", "Sugerida pela dose", "Dose por bomba", "Custo estimado", the echo of a dose, and the echo of an area are plain text tied to their field by `aria-describedby`; the lines that change update politely, at most once per second.
- The step changes announce "Etapa 2 de 2: Produtos" (6.20). A product added or removed is announced ("Item 2 adicionado." / "Item 2 removido. 1 item.").
- After "Registrar e repetir em outro talhão" focus lands on "Talhão" and a polite status says "Aplicação registrada. Escolha o próximo talhão. Etapa 1 de 2."
- "ml", "g", "L", "kg" are read as the units they are; "alq." has `title`/`abbr` (section 10).
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver aplicações" says that it opens in another tab.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-10** (10 alqueires por bomba, Disperse at 100 ml per alqueire paulista on 100,00 alq. paulista: the form suggests 10 L, shows 1 L per bomba and 10,00 bombas; the application is Requested and then Posted), **AC-11** (five products in one application: one request, all leave together or none does), **AC-12** (9,5 L typed over the suggestion of 10 L: 9,5 L is sent and the dose stays as typed), **AC-13** (only 5 L in stock: `insufficient_stock` under the quantity, nothing written; the refused-after-saving case is `application.md`), **AC-14** (a grain, a product twice: the messages under the product), **AC-15** (a start in the future, an end before the start: the messages under the dates), **AC-19** ("Sem custo no estoque" in the estimate), **AC-29** (`field_application:create`).

## Open points

- "Área por bomba" also opens in alqueire paulista (the sheet writes "Q/bomba 10" in alqueires), as every `AreaInput` does (decided by the user).
- The Grãos left out of the product picker is done on the screen: `GET /products` filters by one `category` and cannot exclude one. If it should be done by the API, that is a new parameter in `inventory`, not asked for now (decided, Q137, 14.1).
- The product's balance and average cost come from `GET /stock-balances` (`stock_balance:read`); the form works without them.
- The apiErrors map for `items.<i>.dose_per_area` is a field the API names; the dose's own refusal ("A dose deve ser maior que zero.") is not in the docs' list of `invalid` messages, so the screen writes it itself.
