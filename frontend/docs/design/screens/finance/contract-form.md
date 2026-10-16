# Cadastrar ou editar contrato

**Routes:** `/comercial/contratos/novo` (register; optional `tipo`, `parceiro`, `produto`, `safra` in the URL) and `/comercial/contratos/{id}/editar` (edit) · **Layout:** App · **Users:** the grain buyer and the office clerk, the owner · **Permission to open:** owner or `contract:create` (new); owner or `contract:read` (edit), where the page is read-only without `contract:update` and for a closed contract; choosing partners, products, and harvests needs `partner:read`, `product:read`, and `harvest:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Value objects: Pricing and PaymentModality, Contract usecases), `docs/product/features/contract-payment-modalities.md` (How each combination works; AC-1 to AC-3, AC-11), `backend/crates/finance/docs/stock-and-pricing.md` (Titles). Contract: `src/infra/http/contract.rs` (`finance_contract_register`, `finance_contract_update`). Patterns: `design-system.md` 6.3, 6.12, 7.1, 7.2, 7.5, 8, 9.

## Purpose

Register a contract of purchase (with a producer) or of sale (with a buyer) for one harvest, with what was agreed: the quantity, the price, how the price is set, when it is paid or charged, and the delivery period. The two hard parts are separate on screen, as they are in the business: **how the price is set** (fixed, or "a fixar") and **how it is paid** (a prazo, por fixação, or sobre rodas). A sentence at the end of the form tells, in plain words, what the contract will do to each delivery, so the clerk can check it against the paper before saving.

Only "por fixação" depends on the price: it exists only for a price a fixar. The form does not let the person build the other invalid mix.

```mermaid
flowchart TD
    A["Tipo: Compra ou Venda"] --> B["Preço"]
    B -->|"Preço fixo"| C["Preço por saca"]
    B -->|"A fixar (compra)"| D["Adicional sobre a lousa"]
    B -->|"A fixar (venda)"| E["sem campo: o preço vem das fixações, digitado pelo comprador"]
    C --> F["Pagamento: A prazo ou Sobre rodas"]
    D --> G["Pagamento: A prazo, Por fixação ou Sobre rodas"]
    E --> G
    F --> H{"A prazo?"}
    G --> H
    H -->|"sim"| I["Dias depois de cada operação, ou uma data fixa (só um dos dois)"]
    H -->|"Por fixação"| J["Dias depois de cada fixação (0 = no dia)"]
    H -->|"Sobre rodas"| K["sem prazo: no dia"]
    I --> L["Entrega, observações e a frase do pagamento"]
    J --> L
    K --> L
    L --> M["POST /contracts"]
```

## Layout

A new contract of sale a fixar, desktop:

```
+------------------------------------------------------------------+
| Contratos / Novo contrato                                        |
|                                                                  |
| Novo contrato                                                    |
|                                                                  |
| O contrato                                                       |
| Tipo de contrato                                                 |
| (•) Venda  Você vende o grão a um comprador.                     |
| ( ) Compra Você compra o grão de um produtor.                    |
| Comprador                          Produto                       |
| [ Empresa B               v ]      [ Soja                  v ]   |
| Safra                              Quantidade                    |
| [ Soja 2025/26            v ]      [ 10.000,00 ] [ sc v ]        |
|                                                                  |
| Preço                                                            |
| (•) Preço fixo   ( ) A fixar                                     |
| Preço por saca                                                   |
| [ R$ 65,00 ] por saca                                            |
|                                                                  |
| Pagamento                                                        |
| (•) A prazo        ( ) Por fixação   ( ) Sobre rodas             |
| Paga depois da entrega, em dias ou numa data.                    |
| (•) Dias depois de cada venda   [ 30 ] dias                      |
| ( ) Numa data fixa                                               |
|                                                                  |
| Entrega                                                          |
| De                                 Até                           |
| [ 01/03/2026 ] [cal]               [ 30/04/2026 ] [cal]          |
| Observações (opcional)                                           |
| [____________________________________________]                  |
|                                                                  |
| (i) Cada venda é cobrada 30 dias depois dela.                    |
|                                                                  |
|                         [ Cancelar ] [ Cadastrar contrato ]      |
+------------------------------------------------------------------+
```

`max-w-2xl`. Four sections divided by `h2` and a `Separator`: "O contrato", "Preço", "Pagamento", "Entrega". The kind is two large bordered options (a `RadioGroup`, 44 px rows on phones), each with its one-line explanation. The last element before the footer is the **sentence of the payment** (an `Alert`, info, `role="status"`), which changes with every choice above it. In edit mode the title is "Contrato de {compra|venda} · {parceiro}" and the breadcrumb "Contratos / {parceiro} / Editar".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet`, `RadioGroup` (kind, pricing, modality, and term, bordered options), `PartnerCombobox`, `ProductCombobox` (grain), `HarvestSelect`, `QuantityInput`, `MoneyInput`, `Input` (days), `DateInput`, `Textarea`, `Alert`, `FormActions`, `LabeledValue` (locked parts), `Skeleton`, `Spinner`.

## Fields

"Grain" below is a product of the `grain` category. The unit of the quantity is `sc` by default, with `kg` in the `Select` (7.2, finance).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo de contrato | `RadioGroup`: "Venda" ("Você vende o grão a um comprador.", `sale`), "Compra" ("Você compra o grão de um produtor.", `purchase`) | yes | the URL's `tipo`, else none | "Escolha o tipo de contrato." | `kind` |
| Produtor (compra) or Comprador (venda); "Parceiro" while no kind is chosen | `PartnerCombobox` (every partner, Q31) | yes | the URL's `parceiro`; an id the registry does not find clears the field | "Escolha o produtor." · "Escolha o comprador." · "Escolha o parceiro." (no kind chosen yet) | `partner_id` |
| Produto | `ProductCombobox` limited to grain | yes | the URL's `produto`; an id the registry does not find clears the field (and the harvest with it) | "Escolha o produto." · from the API: `product_not_grain` ("Escolha um produto do tipo grão.") | `product_id` |
| Safra | `HarvestSelect` of the product's crop, no "Sem safra" (every contract is for one safra). Disabled until a product is chosen, with the helper "Escolha o produto primeiro." | yes | the URL's `safra` (it counts only together with `produto`; an id the registry does not find clears the field); else the only harvest of that crop in progress today, marked "Sugerida"; else empty | "Escolha a safra do contrato." · from the API: `harvest_crop_mismatch` (its message, then "Escolha uma safra de {cultura}.") | `harvest_id` |
| Quantidade | `QuantityInput` (7.2), `sc` by default | yes | empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." · on edit: "Use pelo menos {x} sc: é o que já foi entregue, fixado ou ligado." | `quantity` (grams) |
| Preço | `RadioGroup`: "Preço fixo" ("O contrato tem um preço por saca."), "A fixar" ("O preço será definido depois, em cada fixação.") | yes | Preço fixo | "Escolha como o preço será definido." | `pricing` (`fixed`, `to_be_fixed`) |
| Preço por saca | `MoneyInput` with the addon "por saca" | when Preço fixo | empty | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Adicional sobre a lousa | `MoneyInput` with the addon "por saca", zero allowed; only for a compra a fixar. Helper: "Somado à lousa do momento de cada fixação. Pode ser R$ 0,00." | when A fixar and Compra | R$ 0,00 | "Informe o adicional. Use R$ 0,00 se não houver." | `premium` (cents) |
| Modalidade de pagamento | `RadioGroup` of three bordered options (below) | yes | none | "Escolha como será o pagamento." | `payment_modality` (`term`, `on_fixation`, `on_delivery`) |
| Prazo | `RadioGroup`: "Dias depois de cada {compra\|venda\|fixação}" ("operação" while no kind is chosen) or "Numa data fixa"; only for A prazo | yes (A prazo) | "Dias depois…" | "Escolha o prazo: dias ou uma data." | exactly one of `payment_term_days` and `payment_due_on` |
| Dias | `Input`, text, `inputMode="numeric"`, integer, with the suffix "dias". Letters are dropped as the person types; the characters `,` `.` and `-` are kept so the message below can answer a "-1" or a "1,5" (Q105) | when "Dias depois" or Por fixação | empty for A prazo; 0 for Por fixação | "Informe os dias. Use 0 para o mesmo dia." · "Use um número inteiro, de 0 em diante." (for "-1", "1,5", or a number too large) | `payment_term_days` |
| Data de vencimento | `DateInput` | when "Numa data fixa" | empty | "Informe a data de vencimento." · "Data inválida. Use dd/mm/aaaa." | `payment_due_on` |
| Entrega, de | `DateInput` | yes | today | "Informe o início da entrega." | `delivery_from` |
| Entrega, até | `DateInput` | yes | the end of the harvest's period, when a harvest is chosen | "Informe o fim da entrega." · "A data final não pode ser antes da inicial." | `delivery_until` |
| Observações (opcional) | `Textarea`, 3 rows | no | empty | — | `notes` |

**The three modalities** (large rows from 768 px, 44 px rows on phones), each with one line:

| Option | Line | Available |
|---|---|---|
| A prazo | "Paga depois da entrega, em dias ou numa data." | always |
| Por fixação | "Paga depois de cada fixação do preço." | only with "A fixar". With "Preço fixo" the option is disabled and says "Só vale para preço a fixar." |
| Sobre rodas | "Paga no dia da entrega." | always |

**Things the form keeps consistent by itself:**

- Changing the price from "A fixar" to "Preço fixo" while "Por fixação" is chosen clears the modality and says, politely, "A modalidade «Por fixação» só vale para preço a fixar. Escolha outra." (AC-3).
- A prazo takes exactly one of days and date (AC-3); choosing one clears the other. Por fixação takes only days (default 0). Sobre rodas takes neither, and its fields are not shown.
- Changing the kind clears the partner (a producer and a buyer are different people) and the fields that belong to only one kind (the adicional).
- Changing the product clears the harvest, since a harvest is of one crop.

## How the payment is told

One function builds the sentence of the form's last alert, the line on the contract's page, and the short text of the lists. The words follow the table of the feature ("How each combination works"). `{N} dias depois dela` is the days written out: with 0 the phrase is "no mesmo dia" (so "Cada compra é paga no mesmo dia.", "Cada fixação gera uma cobrança, no mesmo dia."), and with 1 it is "1 dia depois dela" (singular, no "dias"). The sentence waits until the days (or the fixed date) are valid.

| Kind | Price | Modality | Sentence |
|---|---|---|---|
| Compra | Fixo | A prazo, dias | "Cada compra é paga {N} dias depois dela." |
| Compra | Fixo | A prazo, data | "Cada compra é paga em {data}." |
| Compra | Fixo | Sobre rodas | "Cada compra é paga no dia dela." |
| Compra | A fixar | Por fixação | "Cada fixação é uma compra, ao preço da lousa do momento mais {adicional} por saca, paga {N} dias depois dela." |
| Compra | A fixar | Sobre rodas | "Cada compra é feita ao preço da lousa do momento mais {adicional} por saca e paga no dia dela." |
| Compra | A fixar | A prazo | "Cada compra é feita ao preço da lousa do momento mais {adicional} por saca e paga {N} dias depois dela" (data: "paga em {data}") |
| Venda | Fixo | A prazo, dias | "Cada venda é cobrada {N} dias depois dela." |
| Venda | Fixo | A prazo, data | "Cada venda é cobrada em {data}." |
| Venda | Fixo | Sobre rodas | "Cada venda é cobrada no dia dela." |
| Venda | A fixar | Por fixação | "Cada fixação gera uma cobrança, {N} dias depois dela." |
| Venda | A fixar | Sobre rodas | "Cada fixação gera uma cobrança que vence no dia da fixação." |
| Venda | A fixar | A prazo, dias | "Cada fixação gera uma cobrança que vence {N} dias depois dela." |
| Venda | A fixar | A prazo, data | "Cada fixação gera uma cobrança que vence em {data}, nunca antes da fixação." |

A sentence with a fixed date adds, in `text-muted-foreground`, "Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega." as the preview of Q40 (the default A of that question; the line is removed if the answer is B).

The **short form** for the lists: "A prazo · {N} dias", "A prazo · em {data}", "Por fixação · {N} dias", "Sobre rodas". The days are written the same way for both modalities: "· 1 dia" for 1 and "· no dia" for 0 ("A prazo · no dia", "Por fixação · no dia").

## Editing a contract

The API lets some things change only while nothing happened to the contract. The form knows it from the contract's own figures and shows the locked parts as `LabeledValue`s with the reason in plain text.

| Part | Editable when | Locked text |
|---|---|---|
| Tipo, parceiro, produto | never | "Não podem mudar depois do cadastro." |
| Preço, adicional, modalidade | no delivery and no fixation yet (`delivered` and `fixed` are zero); the API refuses otherwise with `contract_in_use` | "Já há entregas ou fixações neste contrato." |
| Safra | no delivery and no fixation (as above) **and no link** (`covered` is zero); the API refuses a link with `contract_linked` ("A safra não pode mudar enquanto o contrato tem ligações com outros contratos.") | "Já há entregas, fixações ou ligações neste contrato." |
| Quantidade | always, not below the largest of delivered, fixed, and covered (the API: `contract_quantity_below_used`) | the helper under the field: "Pelo menos {x} sc." |
| Prazo (dias ou data) | always; it applies to the compras and vendas from then on | the helper: "Vale para as compras e vendas daqui em diante. As que já existem mantêm o vencimento." |
| Entrega, observações | always | — |

A closed contract opens read-only with an `Alert` (info): "Este contrato foi encerrado em {data}. Ele não pode mais ser alterado." (the module allows `update` on it, but the screen offers nothing on a closed contract: it takes no new allocations, fixations, or links, and its notes are read-only too, Q103). A member without `contract:update` sees the same read-only page with the standard `Alert` of 6.3, "Você pode ver estes dados, mas não pode alterá-los."

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar contrato (submit; Enter) | on 201: toast "Contrato cadastrado.", goes to the contract's page | `POST /contracts` (`finance_contract_register`) |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the contract's page | `PATCH /contracts/{id}` (`finance_contract_update`) |
| Cancelar | back to `/comercial/contratos` (new) or to the contract (edit); with unsaved changes, asks "Descartar as alterações?" | none |

The register body is `kind` (`purchase`, `sale`), `partner_id`, `product_id`, `harvest_id` (optional in the schema, required by the rules: a missing one is a 422 `invalid`), `quantity` (grams), `pricing` (`fixed`, `to_be_fixed`), `price_per_sack` (only for `fixed`), `premium` (only for a compra a fixar), `payment_modality`, `payment_term_days` or `payment_due_on` (exactly one for `term`; `payment_term_days` alone for `on_fixation`; neither for `on_delivery`), `delivery_from` and `delivery_until` (`yyyy-MM-dd`), and `notes`. The update body carries only what changes, and `null` clears `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, or `premium`; the form sends `null` for the days when the person switches "A prazo" from days to a date (and the other way), and for the notes when the field is emptied. An unknown field is a 400.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`payment_modality` under the modality; a combination the form lets through goes there); a field not in the form goes to an `Alert` at the top (the form has more than 8 fields, so the top summary of 6.3 also shows: "Corrija os campos marcados para continuar.") |
| 422 `harvest_crop_mismatch`, `product_not_grain` | under "Safra" and "Produto": the API's message with the line given above; the pickers are refreshed |
| 404 `not_found` (partner, product, or harvest removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 422 `contract_in_use`, `contract_linked`, `contract_quantity_below_used` (the contract got an entrega, a fixação, or a link meanwhile) | `Alert` destructive at the top with the API's message, then "Ao atualizar, o que você digitou se perde." (editing only), and "Atualizar", which reloads the contract; `contract_quantity_below_used` goes under "Quantidade" |
| 409 `conflict` (the contract changed or got an allocation at the same time) | the same `Alert` with "Atualizar" |
| Not found (edit) | the not-found state (6.7), "Voltar para contratos" |
| Read-only (edit with only `contract:read`, or a closed contract) | the fields as `LabeledValue`s (the adicional of a purchase contract a fixar as its own row), no buttons except an `outline` "Voltar" to the contract (full width on a phone), and the `Alert` above |
| A picker without permission | "Você não tem permissão para ver os produtos." (or "os parceiros", "as safras"); a required one keeps the button disabled with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the kind and the modality options stacked as 44 px rows; the days field and its suffix on one line; the two delivery dates stacked; `FormActions` is a sticky bottom bar. The sentence of the payment sits above the bar, not hidden behind it (`scroll-margin`).

## Accessibility

- The kind, the pricing, the modality, and the term are `fieldset`s with legends and real radios; each option's one-line explanation is tied by `aria-describedby`. A disabled option ("Por fixação" with a fixed price) keeps its reason as visible text.
- When a choice shows or hides fields, a polite status says it ("Campo do adicional mostrado"); focus stays on the radio the person used. The sentence of the payment is `role="status"` and updates politely, at most once per second.
- The suffixes ("por saca", "dias") are in the field's accessible name.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-1 (a contract needs a harvest of the product's crop; `harvest_crop_mismatch`) | "Safra" is required, offers only the product's crop, and shows the API's refusal |
| AC-3 (Fixed with "por fixação" is `invalid` on `payment_modality`; a `Term` contract has exactly one of days and date) | the disabled option and its clearing, and the "Prazo" choice |
| AC-11 (the due dates under a fixed contract: sobre rodas on the day, a prazo of 30 days, a fixed date) | the sentence of the payment, in the three cases |
| AC-2 (a purchase of another harvest is refused) | the harvest is chosen here and is what `purchase-form.md` and `sale.md` filter by |

Stories: "As a grain buyer, I want to register a purchase or sale contract with its harvest, its pricing, and its payment modality, so that the system prices and charges each delivery as agreed."

## Open points

- A contract number or reference (Q43), the due date when a fixed date has passed (Q40), and a quantity above the contract (Q45) are in `design-system.md`, 14.2.
- The harvest is locked while the contract has links: the API's rule (`contract_linked`), no longer a precaution of the screen. The price, the adicional, and the modality are **not** locked by a link, only by a delivery or a fixation.
- A closed contract's notes are read-only (decided, Q103). Reopening a contract is Q44 in `design-system.md`, 14.2.
