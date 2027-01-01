# Cadastrar ou editar contrato

**Routes:** `/comercial/contratos/novo` (register; optional `tipo`, `parceiro`, `produto`, `safra` in the URL) and `/comercial/contratos/{id}/editar` (edit) · **Layout:** App · **Users:** the grain buyer and the office clerk, the owner · **Permission to open:** owner or `contract:create` (new); owner or `contract:read` (edit), where the page is read-only without `contract:update` and for a closed contract; choosing partners, products, and harvests needs `partner:read`, `product:read`, and `harvest:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Value objects: Pricing and PaymentModality, Contract usecases), `docs/product/features/contract-payment-modalities.md` (How each combination works; AC-1 to AC-3, AC-11), `backend/crates/finance/docs/stock-and-pricing.md` (Titles). Contract: `src/infra/http/contract.rs` (`finance_contract_register`, `finance_contract_update`). Patterns: `design-system.md` 6.3, 6.12, 7.1, 7.2, 7.5, 8, 9.

## Purpose

Register a contract of purchase (with a producer) or of sale (with a buyer) for one harvest, with what was agreed: the quantity, the price, how the price is set, when it is paid or charged, and the delivery period. The two hard parts are separate on screen, as they are in the business: **how the price is set** (fixed, or "a fixar") and **how it is paid** (a prazo, por fixação, or sobre rodas). A sentence at the end of the form tells, in plain words, what the contract will do to each delivery, so the clerk can check it against the paper before saving.

Only "por fixação" depends on the price: it exists only for a price a fixar. The form does not let the person build the other invalid mix.

Two optional parts come after the agreement itself and never change how the contract is priced or paid: **the broker** (who earns a commission on the contract, how it is worked out, and when he is paid) and, on a sale contract, **the classification standard** (the limits of quality the grain must respect). Both start closed or empty. The broker's rules are `backend/crates/finance/docs/brokerage.md` and `docs/product/features/contract-broker.md`; the standard's, `backend/crates/finance/docs/quality-standards.md` and `docs/product/features/sale-contract-quality-standard.md`.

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

**Contract by value (#149):** "O contrato é por" and "Preço de cada carga" are in `contract-by-value.md`, section 1.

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
| Número do contrato                                               |
| [ 004/2026 ]                                                     |
| Sugerido pelo sistema. Você pode trocar, por exemplo pelo número |
| do comprador.                                                    |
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
| Corretor                                                         |
| v Corretor (opcional)                                            |
|   Corretor                         Como a comissão é calculada   |
|   [ Valdemar                v ]    (•) Por saca ( ) Percentual ( ) Valor fixo |
|   Comissão por saca                                              |
|   [ R$ 0,10 ] por saca                                           |
|   Data de pagamento ao corretor (opcional)                       |
|   [ 30/06/2026 ] [cal]                                           |
|   O corretor Valdemar ganha R$ 0,10 por saca de cada venda. A    |
|   companhia paga em 30/06/2026.                                  |
|                                                                  |
| Padrão de classificação          (only a sale contract)          |
| 1  Umidade: até 14,00 %                         [^] [v] [lixeira]|
| 2  Insetos vivos: não permitido                 [^] [v] [lixeira]|
| [ + Adicionar item ] [ Adicionar do laudo ]                      |
|                                                                  |
| (i) Cada venda é cobrada 30 dias depois dela.                    |
|                                                                  |
|                         [ Cancelar ] [ Cadastrar contrato ]      |
+------------------------------------------------------------------+
```

`max-w-2xl`. Four sections divided by `h2` and a `Separator`: "O contrato", "Preço", "Pagamento", "Entrega". Below them, two more: "Corretor", a `Collapsible` "Corretor (opcional)" that starts closed (and opens by itself on a contract that has a broker, or when a field of it has an error), and, **only for a sale contract**, "Padrão de classificação" (6.21). The kind is two large bordered options (a `RadioGroup`, 44 px rows on phones), each with its one-line explanation. The last element before the footer is the **sentence of the payment** (an `Alert`, info, `role="status"`), which changes with every choice above it. In edit mode the title is "Contrato de {compra|venda} · {parceiro}" and the breadcrumb "Contratos / {parceiro} / Editar".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet`, `RadioGroup` (kind, pricing, modality, term, and the commission's kind, bordered options), `PartnerCombobox` (with the brokers first, 6.12), `ProductCombobox` (grain), `HarvestSelect`, `QuantityInput`, `MoneyInput`, `PercentInput` (7.3), `Input` (days), `DateInput`, `Textarea`, `Collapsible`, `QualityItemsField` (6.21), `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `LabeledValue` (locked parts), `Skeleton`, `Spinner`.

## Fields

"Grain" below is a product of the `grain` category. The unit of the quantity is `sc` by default, with `kg` in the `Select` (7.2, finance).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo de contrato | `RadioGroup`: "Venda" ("Você vende o grão a um comprador.", `sale`), "Compra" ("Você compra o grão de um produtor.", `purchase`) | yes | the URL's `tipo`, else none | "Escolha o tipo de contrato." | `kind` |
| Número do contrato | `Input`, text, max 30 characters, `autocomplete="off"`, `tabular-nums`; starts with the system's suggestion for the kind (below) | no on a new contract (an empty field means "let the system choose" when it saves); **yes** on an edit, once the contract has a number | the suggestion for the chosen kind (`GET /contracts/next-number?kind=`); empty while no kind is chosen | "Informe o número do contrato." (edit, a contract that has one) · "Use no máximo 30 caracteres." · from the API (409 `contract_number_in_use`, no `field`) under the field: "Já existe um contrato de {compra\|venda} com o número {número}." | `number` |
| Produtor (compra) or Comprador (venda); "Parceiro" while no kind is chosen | `PartnerCombobox` (every partner, Q31) | yes | the URL's `parceiro`; an id the registry does not find clears the field | "Escolha o produtor." · "Escolha o comprador." · "Escolha o parceiro." (no kind chosen yet) | `partner_id` |
| Produto | `ProductCombobox` limited to grain | yes | the URL's `produto`; an id the registry does not find clears the field (and the harvest with it) | "Escolha o produto." · from the API: `product_not_grain` ("Escolha um produto do tipo grão.") | `product_id` |
| Safra | `HarvestSelect` of the product's crop, no "Sem safra" (every contract is for one safra). Disabled until a product is chosen, with the helper "Escolha o produto primeiro." | yes | the URL's `safra` (it counts only together with `produto`; an id the registry does not find clears the field); else the only harvest of that crop in progress today, marked "Sugerida"; else empty | "Escolha a safra do contrato." · from the API: `harvest_crop_mismatch` (its message, then "Escolha uma safra de {cultura}.") | `harvest_id` |
| Quantidade | `QuantityInput` (7.2), `sc` by default; on edit, the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | yes | empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." · on edit: "Use pelo menos {x} sc: é o que já foi entregue, fixado ou ligado." | `quantity` (grams) |
| Preço | `RadioGroup`: "Preço fixo" ("O contrato tem um preço por saca."), "A fixar" ("O preço será definido depois, em cada fixação.") | yes | Preço fixo | "Escolha como o preço será definido." | `pricing` (`fixed`, `to_be_fixed`) |
| Preço por saca | `MoneyInput` with the addon "por saca"; on edit, the saved price is selected on the first click or tap, so what is typed replaces it (2026-12-24) | when Preço fixo | empty | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Adicional sobre a lousa | `MoneyInput` with the addon "por saca", zero allowed; on edit, the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24); only for a compra a fixar. Helper: "Somado à lousa do momento de cada fixação. Pode ser R$ 0,00." | when A fixar and Compra | R$ 0,00 | "Informe o adicional. Use R$ 0,00 se não houver." | `premium` (cents) |
| Modalidade de pagamento | `RadioGroup` of three bordered options (below) | yes | none | "Escolha como será o pagamento." | `payment_modality` (`term`, `on_fixation`, `on_delivery`) |
| Prazo | `RadioGroup`: "Dias depois de cada {compra\|venda\|fixação}" ("operação" while no kind is chosen) or "Numa data fixa"; only for A prazo | yes (A prazo) | "Dias depois…" | "Escolha o prazo: dias ou uma data." | exactly one of `payment_term_days` and `payment_due_on` |
| Dias | `Input`, text, `inputMode="numeric"`, integer, with the suffix "dias". Letters are dropped as the person types; the characters `,` `.` and `-` are kept so the message below can answer a "-1" or a "1,5" (Q105) | when "Dias depois" or Por fixação | empty for A prazo; 0 for Por fixação | "Informe os dias. Use 0 para o mesmo dia." · "Use um número inteiro, de 0 em diante." (for "-1", "1,5", or a number too large) | `payment_term_days` |
| Data de vencimento | `DateInput` | when "Numa data fixa" | empty | "Informe a data de vencimento." · "Data inválida. Use dd/mm/aaaa." | `payment_due_on` |
| Entrega, de | `DateInput` | yes | today | "Informe o início da entrega." | `delivery_from` |
| Entrega, até | `DateInput` | yes | the end of the harvest's period, when a harvest is chosen; empty when the harvest ended before the start of the delivery | "Informe o fim da entrega." · "A data final não pode ser antes da inicial." | `delivery_until` |
| Observações (opcional) | `Textarea`, 3 rows | no | empty | — | `notes` |
| Corretor (opcional) | `PartnerCombobox` with the brokers first (6.12); a clear button; inside the `Collapsible` "Corretor (opcional)" | no | empty | "Escolha o corretor." (when another field of the group has a value) · 404 `not_found` (the broker is not a partner of the company) | `brokerage.broker_id` |
| Como a comissão é calculada | `RadioGroup` of three bordered options: "Por saca" ("Um valor em reais por saca entregue."), "Percentual" ("Uma parte do valor de cada entrega."), "Valor fixo" ("Um valor só, para o contrato todo."). **Slice 1 has only "Por saca" and shows no group**; slice 2 adds the other two | when a broker is chosen | "Por saca" | "Escolha como a comissão é calculada." | `brokerage.rate.kind` (`per_sack`, `percentage`, `fixed`) |
| Comissão por saca | `MoneyInput` with the addon "por saca" (7.1) | when "Por saca" | empty | "Informe a comissão do corretor." · "Informe um valor maior que zero." | `brokerage.rate.value` (cents) |
| Percentual da comissão | `PercentInput` (7.3): decimal comma, up to 2 places, suffix "%" | when "Percentual" | empty | "Informe a comissão do corretor." · "Informe um percentual maior que 0 e até 100, com até 2 casas decimais." | `brokerage.rate.value` (a decimal string, `"0.50"`) |
| Valor da comissão | `MoneyInput` (7.1): the amount for the whole contract | when "Valor fixo" | empty | "Informe a comissão do corretor." · "Informe um valor maior que zero." · from the API: `commission_below_paid` ("O valor da comissão não pode ficar abaixo do que já foi pago ao corretor.") | `brokerage.rate.value` (cents) |
| Data de pagamento ao corretor (opcional) | `DateInput`; helper "Deixe em branco se o corretor vai receber depois, por exemplo no fim da safra. Sem data, as comissões ficam “a pagar, sem data” e a conta a pagar só nasce quando você definir a data." | no | empty | "Data inválida. Use dd/mm/aaaa." | `brokerage.due_on` (`yyyy-MM-dd`; `null` clears it on edit) |
| Padrão de classificação (a sale contract only) | `QualityItemsField` (6.21): up to 50 rows | no | the product's standard, when the member can read it (below); else none | the messages of 6.21 | `quality_items[]` (`name`, `limit: { kind, value, unit, allowed, text }`) |

**The three modalities** (large rows from 768 px, 44 px rows on phones), each with one line:

| Option | Line | Available |
|---|---|---|
| A prazo | "Paga depois da entrega, em dias ou numa data." | always |
| Por fixação | "Paga depois de cada fixação do preço." | only with "A fixar". With "Preço fixo" the option is disabled and says "Só vale para preço a fixar." |
| Sobre rodas | "Paga no dia da entrega." | always |

**Things the form keeps consistent by itself:**

- Changing the price from "A fixar" to "Preço fixo" while "Por fixação" is chosen clears the modality and says, politely, "A modalidade “Por fixação” só vale para preço a fixar. Escolha outra." (AC-3).
- A prazo takes exactly one of days and date (AC-3); choosing one clears the other. Por fixação takes only days (default 0). Sobre rodas takes neither, and its fields are not shown.
- Changing the kind clears the partner (a producer and a buyer are different people) and the fields that belong to only one kind (the adicional). It does **not** clear the broker: both kinds of contract take one. The standard of classification belongs to a sale only: choosing "Compra" hides it ("Campos do padrão de classificação ocultos"), keeps the items in the form's state, and does not send them.
- Changing the product clears the harvest, since a harvest is of one crop. It also changes the standard (below) while the person has not touched it.
- **The broker group** is all or nothing. With no broker chosen the group sends nothing and its other fields are not asked. Choosing a broker asks for the commission; a commission with no broker is not possible. Clearing the broker clears the group.
- **The commission is told in a sentence** under the group (below), so the person checks it against what was agreed.

**Troca por insumos (barter, #60 slice 1):** the section "Troca por insumos" (between "Pagamento" and "Entrega"), its fields, the payment sentence's prefix, and its row in "Editing a contract" is specified in `contract-barter.md`.

## Other buyers on a sale (#71)

A sale contract can list up to 9 other buyers besides the principal: the `Collapsible` "Outros compradores (opcional)" after "Comprador", the editor, the cases in which it is not offered (a fixar, troca) and the errors are in `contract-buyers.md`. Editing the list after the contract is closed is the dialog "Mudar os compradores" of the contract page.

## The number on the form

The number is the contract's name in the office (`004/2026`; `contract.md`, "How a contract is named"), so it sits right after the kind, before the partner. The sequence is **per kind and per year** (a company's purchase `004/2026` and sale `004/2026` are two contracts), which is why the suggestion waits for the kind.

- **The suggestion.** When a kind is chosen and the field is untouched, the form asks `GET /contracts/next-number?kind=` (needs `contract:create`, which the form needs anyway). While it answers, the field is editable and empty with the placeholder "Buscando o próximo número…"; when it answers, the number fills in and the line under the field says "Sugerido pelo sistema. Você pode trocar, por exemplo pelo número do comprador." The line becomes only "Você pode trocar, por exemplo pelo número do comprador." as soon as the person types. Changing the kind asks again and replaces the number **while the person has not touched the field**; a number the person typed stays. **What the person types always wins** (2026-12-24): a suggestion that arrives with the field in focus fills in selected, and the first focus, click or tap selects it, so the first key replaces it and the two never join; a second click places the caret. A typed number equal to the suggestion is not sent: the server chooses. If the call fails: the field stays empty and the line says "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar."
- **What is sent.** `number` goes in the request **only when the person typed one** (a different number from the suggestion, or one typed into an empty field). An untouched suggestion, and an emptied field, send nothing: the API gives the contract the next number when it saves, under a lock per company, kind, and year, so two contracts registered at once get consecutive numbers (AC-6) and the suggestion another contract took meanwhile never becomes a 409. The number saved can therefore be a later one than the form showed: the toast says which ("Contrato 005/2026 cadastrado.") and the contract's page shows it.
- **A typed number that is already used** by another contract of the same kind, not removed, is a 409 `contract_number_in_use` ("Já existe um contrato de venda com o número 004/2026."), compared trimmed and without case. It is shown under the field with the focus on it, and nothing is renumbered by itself; a contract of the other kind may have the same number. Any other text is accepted: the format `NNN/AAAA` is the system's suggestion, not a rule (`CT-7781` is valid).
- **On edit** the field starts with the contract's number and is **required**: a contract that has a number never goes back to none (the API takes no `null`), and the helper says "Não pode ficar em branco depois de definido." A contract registered before numbers existed has **no number**: the field is empty with no suggestion ("Digite o número que ele tem no papel."), because the real ones are on paper, and leaving it empty sends nothing (AC-9). A **closed** contract's page is read-only, so its number changes in `contract-number-dialog.md`.
- It is a document's number, not personal data.

## How the payment is told

One function builds the sentence of the form's last alert, the line on the contract's page, and the short text of the lists. The words follow the table of the feature ("How each combination works"). `{N} dias depois dela` is the days written out: with 0 the phrase is "no mesmo dia" (so "Cada compra é paga no mesmo dia.", "Cada fixação gera uma cobrança, no mesmo dia."), and with 1 it is "1 dia depois dela" (singular, no "dias"). The sentence waits until the days (or the fixed date) are valid.

| Kind | Price | Modality | Sentence |
|---|---|---|---|
| Compra | Fixo | A prazo, dias | "Cada compra é paga {N} dias depois dela." |
| Compra | Fixo | A prazo, data | "Cada compra é paga em {data}." |
| Compra | Fixo | Sobre rodas | "Cada compra é paga no dia dela." |
| Compra | A fixar | Por fixação | "Cada fixação é uma compra, ao preço da última lousa lançada mais {adicional} por saca, paga {N} dias depois dela." |
| Compra | A fixar | Sobre rodas | "Cada compra é feita ao preço da última lousa lançada mais {adicional} por saca e paga no dia dela." |
| Compra | A fixar | A prazo | "Cada compra é feita ao preço da última lousa lançada mais {adicional} por saca e paga {N} dias depois dela" (data: "paga em {data}") |
| Venda | Fixo | A prazo, dias | "Cada venda é cobrada {N} dias depois dela." |
| Venda | Fixo | A prazo, data | "Cada venda é cobrada em {data}." |
| Venda | Fixo | Sobre rodas | "Cada venda é cobrada no dia dela." |
| Venda | A fixar | Por fixação | "Cada fixação gera uma cobrança, {N} dias depois dela." |
| Venda | A fixar | Sobre rodas | "Cada fixação gera uma cobrança que vence no dia da fixação." |
| Venda | A fixar | A prazo, dias | "Cada fixação gera uma cobrança que vence {N} dias depois dela." |
| Venda | A fixar | A prazo, data | "Cada fixação gera uma cobrança que vence em {data}, nunca antes da fixação." |

A sentence with a fixed date adds, in `text-muted-foreground`, "Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega." as the preview of Q40 (the default A of that question; the line is removed if the answer is B).

The **short form** for the lists: "A prazo · {N} dias", "A prazo · em {data}", "Por fixação · {N} dias", "Sobre rodas". The days are written the same way for both modalities: "· 1 dia" for 1 and "· no dia" for 0 ("A prazo · no dia", "Por fixação · no dia").

## How the commission is told

One function builds the sentence under the broker group and the line on the contract's page (`contract.md`). It is plain text in `text-muted-foreground`, tied to the group by `aria-describedby`, updated politely at most once per second, and it waits until the broker and a valid commission are chosen. `{entrega}` is "compra" or "venda" by the contract's kind.

| Commission | Date | Sentence |
|---|---|---|
| Por saca | set | "O corretor {nome} ganha {R$ 0,10} por saca de cada {entrega}. A companhia paga em {data}." |
| Por saca | none | "O corretor {nome} ganha {R$ 0,10} por saca de cada {entrega}. Ainda não há data de pagamento: as comissões ficam a pagar, sem data." |
| Percentual | set | "O corretor {nome} ganha {0,50%} do valor de cada {entrega}. A companhia paga em {data}." |
| Percentual | none | "O corretor {nome} ganha {0,50%} do valor de cada {entrega}. Ainda não há data de pagamento: as comissões ficam a pagar, sem data." |
| Valor fixo | set | "O corretor {nome} ganha {R$ 500,00} por este contrato. A companhia paga em {data}." |
| Valor fixo | none | "O corretor {nome} ganha {R$ 500,00} por este contrato. Ainda não há data de pagamento: a comissão fica a pagar, sem data." |

The company pays every commission, on a purchase contract and on a sale contract.

## The classification standard on the form

- **It starts empty** (user, 2026-12-24): the company's standard per product has no screen any more, and a new contract never copies one. The line under the legend says "Os itens valem só para este contrato.", on a new contract and on an edit.
- **What is sent.** `quality_items` goes in the request **only when the person touched the list**, and then it is the whole list (`[]` when every item was removed, which means "none"). An untouched list sends nothing, and the contract has no items. On edit the list is sent only when it changed (it replaces the contract's whole list while the contract is open).
- A purchase contract has no standard, and the form never sends `quality_items` for one (AC-7); the API's refusal ("Só contratos de venda têm padrão de classificação.") would be a defect.
- A contract registered before this feature has no items; an edit can give it some (AC-9).

## Editing a contract

The API lets some things change only while nothing happened to the contract. The form knows it from the contract's own figures and shows the locked parts as `LabeledValue`s with the reason in plain text.

| Part | Editable when | Locked text |
|---|---|---|
| Outros compradores (sale, fixed price, no troca) | always, also on a closed contract (there, in the dialog of `contract-buyers.md`) | the group shows an `Alert` with the API's reason when it is not offered |
| Tipo, parceiro, produto | never | "Não podem mudar depois do cadastro." |
| Número do contrato | always, **also on a closed contract** (there, in `contract-number-dialog.md`); never empty once set | the helper under the field: "Pode ser o número do comprador. Não pode ficar em branco depois de definido." |
| Preço, adicional, modalidade | no delivery and no fixation yet (`delivered` and `fixed` are zero); the API refuses otherwise with `contract_in_use` | "Já há entregas ou fixações neste contrato." |
| Safra | no delivery and no fixation (as above) **and no link** (`covered` is zero); the API refuses a link with `contract_linked` ("A safra não pode mudar enquanto o contrato tem ligações com outros contratos.") | "Já há entregas, fixações ou ligações neste contrato." |
| Quantidade | always, not below the largest of delivered, fixed, and covered (the API: `contract_quantity_below_used`) | the helper under the field: "Pelo menos {x} sc." |
| Prazo (dias ou data) | always; it applies to the compras and vendas from then on | the helper: "Vale para as compras e vendas daqui em diante. As que já existem mantêm o vencimento." |
| Entrega, observações | always | — |
| Corretor, comissão, data de pagamento | always, while the contract is open (a closed one is read-only; its broker's date is the dialog of `broker-due-date-dialog.md`). **While the brokerage's conta a pagar has no baixa** a new broker or a new rate asks, on saving, whether it applies only to the new loads or also to the unpaid commissions (`broker-choice-dialog.tsx`; user, 2026-12-29); a new date moves the conta (or creates it) | the helper under the group: "Enquanto a conta do corretor não tem pagamento, você escolhe ao salvar se a mudança vale para as comissões que já existem." |
| Corretor, comissão, data, **after a baixa** (`brokerage.title_has_settlements`) | always, but a change **does not touch** what was already earned or paid: it ends the current brokerage, which keeps its commissions and its conta, and starts a new one for the deliveries from then on (AC-9) | an `Alert` (info) opens the group: "A comissão deste corretor já tem pagamento. Mudar o valor ou a data vale para as cargas com data a partir de hoje. Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta pagar a ele." (the choice: `contracts.md`, "A paid broker replaced or removed"). Without `title:read`: "A comissão deste corretor já tem pagamento. Mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje." |
| The amount of a **fixed** commission, after a baixa and with the same broker | always, never below what was paid (`commission_below_paid`): it changes the whole bill, not the next loads; the date is locked | the `Alert` says "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda. Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta." (without the last sentence for who can't choose); the date as a `LabeledValue` with "Não muda depois do pagamento." (the API refuses with `title_has_settlements`) |
| Corretor, comissão, data, **for a member without `commission:read`** (Q121, decided) | always, as above: the contract's terms (the broker, his rate, his date) are read with `contract:read`, but `brokerage.commissions_total` and `brokerage.title_has_settlements` are `null` for them. The form **does not know** whether there are commissions or whether a payment was made, and it never reads that `null` as "none" | an `Alert` (info) opens the group, in place of the two sentences above: "Você não vê as comissões nem os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje." With a fixed amount: "Você não vê os pagamentos do corretor. Se a comissão dele já tem pagamento, mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago, e a data não muda." The date is never shown locked, "Valor da comissão" shows no floor, and the API decides: its refusals (`title_has_settlements`, `commission_below_paid`) appear where the states table says |
| Tirar o corretor | always: clear the broker field. The group shows "O corretor sai deste contrato ao salvar." On save, **when the brokerage already has commissions** (`commissions_total` above 0; **a member without `commission:read` is always asked**, with the sentence "As comissões já ganhas neste contrato e a conta a pagar do corretor, se houver, saem junto. Se a conta já tem pagamento, o que foi pago e ganho fica. Esta ação não pode ser desfeita.") a `simple` `ConfirmDialog` asks: title "Tirar o corretor {nome}?", text "As comissões já ganhas neste contrato e a conta a pagar do corretor saem junto. Esta ação não pode ser desfeita." (after a baixa: "O que já foi pago e ganho fica. As cargas com data a partir de hoje não ganham comissão."), buttons "Cancelar" and "Tirar o corretor" | — |
| Padrão de classificação | always, while the contract is open (`contract_closed` otherwise); the whole list replaces the old one, whatever was delivered | the helper: "Os itens valem só para este contrato." |

A closed contract opens read-only with an `Alert` (info): "Este contrato foi encerrado em {data}. Ele não pode mais ser alterado." (the module allows `update` on it, but the screen offers nothing on a closed contract: it takes no new allocations, fixations, or links, and its notes are read-only too, Q103). A member without `contract:update` sees the same read-only page with the standard `Alert` of 6.3, "Você pode ver estes dados, mas não pode alterá-los."

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar contrato (submit; Enter) | on 201: toast "Contrato {número} cadastrado." with the number the API gave it ("Contrato cadastrado." if the response has none), goes to the contract's page | `POST /contracts` (`finance_contract_register`) |
| (the field "Número do contrato", on the form) | asks the suggestion when a kind is chosen | `GET /contracts/next-number?kind=purchase\|sale` (`finance_contract_next_number`; needs `contract:create`) |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the contract's page | `PATCH /contracts/{id}` (`finance_contract_update`) |
| Cancelar | back to `/comercial/contratos` (new) or to the contract (edit); with unsaved changes, asks "Descartar as alterações?"; a new one without `contract:read` goes to `/`, and the list in the breadcrumb is not a link | none |

The register body is `kind` (`purchase`, `sale`), `number` (only when the person typed one; the update takes it too, never `null`), `partner_id`, `product_id`, `harvest_id` (optional in the schema, required by the rules: a missing one is a 422 `invalid`), `quantity` (grams), `pricing` (`fixed`, `to_be_fixed`), `price_per_sack` (only for `fixed`), `premium` (only for a compra a fixar), `payment_modality`, `payment_term_days` or `payment_due_on` (exactly one for `term`; `payment_term_days` alone for `on_fixation`; neither for `on_delivery`), `delivery_from` and `delivery_until` (`yyyy-MM-dd`), `notes`, and, when the person chose a broker, `brokerage: { broker_id, rate: { kind, value }, due_on }` (`kind` is `per_sack`, `percentage`, or `fixed`; `value` is cents, or a decimal string for `percentage`; `due_on` is left out when empty), and `quality_items` (only for a sale contract, and only when the person touched the list). The update body carries only what changes, and `null` clears `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, `premium`, or `brokerage` (taking the broker off), and `brokerage.due_on` (clearing the date); `quality_items` replaces the whole list; the form sends `null` for the days when the person switches "A prazo" from days to a date (and the other way), and for the notes when the field is emptied. An unknown field is a 400.

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`payment_modality` under the modality; a combination the form lets through goes there); a field not in the form goes to an `Alert` at the top (the form has more than 8 fields, so the top summary of 6.3 also shows: "Corrija os campos marcados para continuar.") |
| 422 `harvest_crop_mismatch`, `product_not_grain` | under "Safra" and "Produto": the API's message with the line given above; the pickers are refreshed |
| 409 `contract_number_in_use` (register and update; the 409 has no `field`) | under "Número do contrato", with the focus on it: the API's message, "Já existe um contrato de venda com o número 004/2026."; on steps, the form goes to step 1 |
| 404 `not_found` (partner, product, harvest, or broker removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 422 `commission_below_paid` | under "Valor da comissão": the API's message; focus on the field |
| 422 `title_has_settlements` on the brokerage's date (a fixed commission after a baixa) | under the date: the API's message ("A conta já tem baixas. Estorne as baixas antes."); the date stays locked |
| 422 `invalid` on `rate` (a broker with no commission, a percentage above 100 or with more than 2 places) | under the commission's field: the API's message ("Informe a comissão do corretor.") |
| 422 `invalid` on `quality_items` | under the list or the row that the message names; the form never sends one for a purchase contract |
| 422 `contract_closed` on the standard (the contract was closed meanwhile) | `Alert` destructive at the top with the API's message and "Atualizar" |
| 422 `contract_in_use`, `contract_linked`, `contract_quantity_below_used` (the contract got an entrega, a fixação, or a link meanwhile) | `Alert` destructive at the top with the API's message, then "Ao atualizar, o que você digitou se perde." (editing only), and "Atualizar", which reloads the contract; `contract_quantity_below_used` goes under "Quantidade" |
| 409 `conflict` (the contract changed or got an allocation at the same time) | the same `Alert` with "Atualizar" |
| Not found (edit) | the not-found state (6.7), "Voltar para contratos" |
| Read-only (edit with only `contract:read`, or a closed contract) | the fields as `LabeledValue`s (the adicional of a purchase contract a fixar as its own row), no buttons except an `outline` "Voltar" to the contract (full width on a phone), and the `Alert` above |
| A picker without permission | "Você não tem permissão para ver os produtos." (or "os parceiros", "as safras"); a required one keeps the button disabled with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Network failure (edit) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Lost answer on a register (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver contratos", in another tab (only with `contract:read`), and the button "Registrar outro"; what was typed stays |
| Success | the toasts above |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/contracts`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- A repeated one doesn't open the contract of the answer: "Registrar outro" registers with a new key, and a contract already corrected answers `idempotency_key_reused`, with the message above. The key is never renewed without that button.
- After a lost answer or an earlier record the contracts are read again.
- With `contract:create` only: who can't read them gets no link, and goes to the home (`/`) instead of the list or the contract.

## Responsive

360 px: one column, every field full width at 44 px; the kind and the modality options stacked as 44 px rows; the days field and its suffix on one line; the two delivery dates stacked; `FormActions` is a sticky bottom bar. The sentence of the payment sits above the bar, not hidden behind it (`scroll-margin`).

## Accessibility

- The kind, the pricing, the modality, and the term are `fieldset`s with legends and real radios; each option's one-line explanation is tied by `aria-describedby`. A disabled option ("Por fixação" with a fixed price) keeps its reason as visible text.
- When a choice shows or hides fields, a polite status says it ("Campo do adicional mostrado"); focus stays on the radio the person used. The sentence of the payment is `role="status"` and updates politely, at most once per second.
- The suffixes ("por saca", "dias") are in the field's accessible name.
- "Número do contrato" has its visible label; the line "Sugerido pelo sistema." and the helper are tied to it by `aria-describedby` and are not announced as alerts; the placeholder "Buscando o próximo número…" is not its label. When the suggestion arrives, a polite status says "Número sugerido: 004/2026." (the number is not private).
- The `Collapsible` "Corretor (opcional)" is a button with `aria-expanded`; the kind of commission is a `fieldset` with real radios. Its fields appear and go away politely ("Campos da comissão por saca mostrados", "…do percentual mostrados", "…do valor fixo mostrados"), and choosing or clearing a broker says "Campos do corretor mostrados" or "Campos do corretor ocultos". The sentence of the commission is plain text tied to the group.
- "Padrão de classificação" is a `fieldset` (6.21) that appears and goes away with the kind ("Campos do padrão de classificação mostrados" / "…ocultos"); the notice that the standard of the company was applied is plain text under its legend.
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver contratos" says that it opens in another tab.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-1 (a contract needs a harvest of the product's crop; `harvest_crop_mismatch`) | "Safra" is required, offers only the product's crop, and shows the API's refusal |
| AC-3 (Fixed with "por fixação" is `invalid` on `payment_modality`; a `Term` contract has exactly one of days and date) | the disabled option and its clearing, and the "Prazo" choice |
| AC-11 (the due dates under a fixed contract: sobre rodas on the day, a prazo of 30 days, a fixed date) | the sentence of the payment, in the three cases |
| AC-2 (a purchase of another harvest is refused) | the harvest is chosen here and is what `purchase-form.md` and `sale.md` filter by |

Stories: "As a grain buyer, I want to register a purchase or sale contract with its harvest, its pricing, and its payment modality, so that the system prices and charges each delivery as agreed."

From `docs/product/features/contract-number.md`:

| AC | Where |
|---|---|
| AC-1 and AC-2 (a sale contract registered without `number` gets the next one, `001/2026`, then `002/2026`; the suggestion of each kind is its own) | "The number on the form": the suggestion per kind, and an untouched one is not sent, so the API gives it |
| AC-3 (a typed `CT-7781` is kept and the sequence does not move; `010/2026` moves it) | any text is accepted; nothing is checked on the screen |
| AC-4 (a repeated number of the same kind is 409 `contract_number_in_use`; the other kind accepts it) | the 409 under the field |
| AC-6 (two contracts registered at once get consecutive numbers) | the untouched suggestion is left to the API |
| AC-8 (the number changes at any time; empty, past 30 characters, or with a control character is `invalid`; never `null` once set) | the required field on edit and its messages; the dialog for a closed contract |
| AC-9 (a contract in production has none until the user types one) | the empty field on edit, with no suggestion |

AC-5 and AC-7 (the year and a removed number) are the API's.

From `docs/product/features/contract-broker.md`:

| AC | Where |
|---|---|
| AC-1 (a sale contract registered with the broker Valdemar at R$ 0,10 per saca and the date 30/06/2026 shows its brokerage) | the broker group, the commission's sentence, and the contract's page |
| AC-3 (a purchase contract takes a broker too, and the company pays him) | the group is the same on both kinds, and the sentence says "compra" or "venda" |
| AC-4 (a broker with no date: commissions with no payable, "a pagar, sem data"; setting the date generates one payable) | the date is optional, with its helper; `broker-due-date-dialog.md` sets it later |
| AC-5 (a contract without a broker earns nothing; the contracts in production have none) | the group starts closed and empty, and an untouched contract sends no `brokerage` |
| AC-6 (a broker who is not a partner is 404; a rate missing, 0 or less, above 100, or with more than 2 places is `invalid` on `rate`) | the group's required fields, the messages of the commission, and the 404 row |
| AC-8 (before a payment, a new rate values every commission again, a new broker takes them all, removing the broker removes the brokerage, its commissions, and its conta) | the first row of "Editing a contract" and the confirmation of "Tirar o corretor" |
| AC-9 (after a payment, a change starts a new brokerage for the next deliveries) | the `Alert` of "Editing a contract" |
| AC-10 (a percentage commission) and AC-11 (a fixed one, which can rise but not fall below what was paid: `commission_below_paid`) | the kinds, the fields, and the 422 row (slice 2) |
| AC-15 (a member without `contract:create` or `contract:update` cannot set or change a broker) | the form opens by those permissions; the group is part of the form |

From `docs/product/features/sale-contract-quality-standard.md`:

| AC | Where |
|---|---|
| AC-2 (a sale contract registered without `quality_items` has none; with them, it takes those) | "The classification standard on the form": what is sent |
| AC-3 (changing Umidade on the contract does not change the company's standard) | the form never reads or writes the company's standard |
| AC-5 (every sale contract starts without items, and items can be typed) | the empty list and its line |
| AC-6 (a closed sale contract refuses a change: `contract_closed`; an open one with deliveries can change) | the read-only closed contract; the editable open one |
| AC-7 (a purchase contract with `quality_items` is `invalid`) | the block exists only for a sale and the form never sends it for a purchase |
| AC-8 (item rules) | the messages of 6.21 |
| AC-9 (contracts in production have no items; an update may give them a standard) | the empty list on edit |
| AC-10 (a contract's items follow `contract:create`, `contract:update`, and `contract:read`) | no extra permission to type them |

## When the form is converted to steps (6.20)

The form is already above the threshold of 6.20 (14 questions before the broker and the standard, the number included), so the conversion task makes it a step form. The two new parts make a sixth step if the review stays, and a form has at most 5, so **the review is dropped** (6.20) and the consequence lines stay where they are decided: the payment sentence closes "Pagamento", and the commission sentence closes "Corretor". The number joins step 1, which would then have six questions, so the **quantity moves to step 2**, which becomes "Quantidade e preço" (the quantity belongs with the price: "500 sacas a R$ 60,00"). The steps:

| # | Etapa | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | O contrato | "Tipo de contrato", "Número do contrato", "Produtor" or "Comprador", "Produto", "Safra" | always | `kind`, `number`, `partner_id`, `product_id`, `harvest_id` |
| 2 | Quantidade e preço | "Quantidade", "Preço", "Preço por saca" or "Adicional sobre a lousa" | always | `quantity`, `pricing`, `price_per_sack`, `premium` |
| 3 | Pagamento | "Modalidade de pagamento", "Prazo", "Dias" or "Data de vencimento"; the sentence of the payment | always | `payment_modality`, `payment_term_days`, `payment_due_on` |
| 4 | Entrega | "Entrega, de", "Entrega, até", "Observações (opcional)" | always | `delivery_from`, `delivery_until`, `notes` |
| 5 | Corretor e classificação (opcional) · "Corretor (opcional)" for a purchase contract | the `Collapsible` "Corretor (opcional)" (the broker, the commission, the date, and its sentence) and, for a sale, the standard of classification | always | `brokerage.*`, `quality_items` |

Step 5 is entirely optional ("Estes dados são opcionais. Continue se não tiver agora."); its name follows the kind chosen in step 1 and says so with a hidden polite status when it changes. The edit page keeps the one-page form above, with the same sections. **Draft:** `formId` is `contrato`; nothing is `sensitive`. **Errors to steps:** `kind`, `number` (and the 409 `contract_number_in_use`), `harvest_*`, `product_*`, `partner_id` to 1; `quantity`, `price_per_sack`, `premium`, `pricing` to 2; `payment_*` to 3; `delivery_*`, `notes` to 4; `brokerage.*` and `quality_items` to 5. **Link parameters** (`tipo`, `parceiro`, `produto`, `safra`) answer step 1, so a form opened from a link opens on step 2.

## Open points

- The contract's number (Q43) is decided and designed above. The due date when a fixed date has passed (Q40), and a quantity above the contract (Q45), are in `design-system.md`, 14.2.
- The harvest is locked while the contract has links: the API's rule (`contract_linked`), no longer a precaution of the screen. The price, the adicional, and the modality are **not** locked by a link, only by a delivery or a fixation.
- A closed contract's notes are read-only (decided, Q103). Reopening a contract is Q44 in `design-system.md`, 14.2. The one thing a closed contract still lets a person do is set or change the broker's payment date, in `broker-due-date-dialog.md` (Q120, decided), and its number, in `contract-number-dialog.md`.
- Slice 1 of the broker (`contract-broker.md`) ships "Por saca" only, with no choice of kind; the percentage and the fixed amount are slice 2, designed here so the form does not change shape between slices.
- Whether a member without `quality_standard:read` should see an empty list or no list is not in the docs; the screen shows it empty with an explanation, because the API still copies the standard when the request carries no items.

## On a farm

Decided by the user, 2026-10-26 (AC-4). When the active company's kind is `farm`:

- The field "Tipo de contrato" is not drawn and `kind` is sent as `sale`; `tipo=compra` in the URL is ignored. In the stepped form (phones), step 1 starts at "Número do contrato" (the first field left once the kind is gone), followed by "Comprador", "Produto" and "Safra".
- Labels that vary by kind use the sale words only ("Comprador", "Dias depois de cada venda", "venda" in the sentences), and the number suggestion asks `GET /contracts/next-number?kind=sale`.
- "Padrão de classificação" and "Corretor (opcional)" stay.
- Editing a purchase contract by address shows `NotAvailableState` (6.7).

## Warnings before saving (AV-11)

Inline, warning color with the `TriangleAlert` icon and text (`components/shared/warning-note.tsx`); never blocks saving and takes no focus.

- Broker group: when the contract's broker has a payment (`brokerage.title_has_settlements`) and the person clears or changes him, "A comissão deste corretor já tem pagamento." under "Corretor", also announced politely. Not shown without `commission:read`, which does not get the field.

## Replacing or correcting the broker

Saving a change of broker, or of the commission other than a fixed amount's value, on a contract with commissions and nothing paid opens a dialog with no option chosen: "Trocar ou corrigir o corretor?" (replacement or correction of the record) or "A nova comissão vale para quais cargas?" (only new loads, or also earlier unpaid ones). "Continuar" stays disabled until one is chosen; closing it keeps the form and saves nothing. Sent as `brokerage.applies_to`. It also asks when the current commission is a percentage still adding up to R$ 0,00. The first option is "Só para as cargas com data a partir de hoje": a load's date decides, not the day it is entered. With a current fixed amount it says the amount stays owed in full. Choosing replacement when the current broker has no payment date shows "Data de pagamento a {corretor}" (`brokerage.previous_due_on`), required when he has earned something; with R$ 0,00 earned it may stay empty, and the API's refusal (loads waiting for a price) goes to the form's `Alert`.

## Opened from a note for future delivery (#184, slice 1)

`docs/product/features/note-to-stock-and-contracts.md`, AC-19 and AC-21 to AC-24. "Abrir contrato com os dados da nota" on the note's page (`screens/fiscal/invoice.md`) opens `/comercial/contratos/novo?nota={id}`. It needs `contract:create`, `purchase:create` and `invoice:read` (without one of them, `ForbiddenState` and no request). It reads `GET /invoices/{id}/purchase-draft` once, and not again after the contract is saved. Everything that isn't here is as in `purchase-form.md`, "Opened from a received note": the same words, lines and states. With `tipo`, `parceiro`, `produto` or `safra` in the same address, the note wins. On a farm `nota` is ignored and nothing is read.

```
| Novo contrato                                                    |
| (i) Preenchido pela nota 880. Confira antes de salvar:           |
|     nada foi salvo ainda.                                        |
|     Item: MILHO EM GRAOS · 60.000 KG a R$ 1,00                   |
|     Salvar cria só o contrato. A compra de cada carga é          |
|     registrada depois, quando ela chegar.                        |
| Etapa 1 de 5                                                     |
| Tipo de contrato      Compra                                     |
| Número do contrato    [ 007/2026 ]                               |
| Produtor              [ João Exemplo                         v ] |
| Produto               [ Milho                                v ] |
| /!\ João Exemplo já tem contrato aberto de Milho: 004/2026,      |
|     1.000,00 sc. Confira se não é o mesmo.                       |
| Safra                 [ Milho 2026                           v ] |
|                       Sugerida                                   |
```

| Field | Comes from |
|---|---|
| Tipo de contrato | "Compra", as text: a note from a producer is never a sale |
| Produtor, Produto | the draft's, as in the purchase |
| Quantidade | the draft's: 1.000,00 sc, or quilos when 2 decimals would round it |
| Preço, Preço por saca | "Preço fixo" and the draft's price per saca, R$ 60,00. Choosing "A fixar" and coming back brings the price again, typed or the note's |
| Number, harvest, payment, delivery, broker | the form's own, as on any new contract. The note's dates and duplicatas fill nothing |

- **The notice** is under the page header on every step. It has the item (or "Itens da nota:"), the natureza, the marks, and the last sentence of the drawing. Items that can't be read: as in the purchase.
- **Lines under a field**, as in the purchase: "Na nota: João Exemplo.", "O emitente da nota não está cadastrado: João Exemplo." with "Cadastrar parceiro" in another tab (it comes back to this form with `nota` and `parceiro`), "Na nota: MILHO EM GRAOS, NCM 1005.90.10.", "Na nota: 25 BAG a R$ 1.200,00."
- **The total**, at the end of step 2, when quantity × price isn't the note's total: "O total da nota é R$ 60.000,00: R$ 500,00 a mais que este contrato.", with `TriangleAlert`. It never blocks. Absent with "A fixar" and in a contract by value.
- **It opens on step 1**, not on step 2 as the other links: what came from the note is to be checked. The focus goes to the first empty required field of the step; with none, to the step's heading.
- **No draft** is offered, as in every form opened by a link. What the person changes is kept under a key of its own for each note, so it never comes back in a blank contract or in another note, and a blank contract half typed stays as it was. Leaving asks "Descartar as alterações?" only when the person changed something: what the note filled isn't a change.

**A contract that may be the same** (AC-23), for who has `contract:read`: once "Produtor" and "Produto" are chosen, by the note or by the person, the form reads the open purchase contracts of both (`GET /contracts`). `WarningNote` under "Produto", announced politely: "João Exemplo já tem contrato aberto de Milho: 004/2026, 1.000,00 sc. Confira se não é o mesmo." With more than one: "João Exemplo já tem contratos abertos de Milho:", a line for each, newest first, up to 3, then "e mais 2", and "Confira se não é um deles." The number is a link that opens in another tab; a contract with no number reads "sem número". The quantity is the whole contract's. It never blocks; while reading, without the permission, or when the reading fails, nothing shows. Its `role="status"` is on the page from the start, empty and never hidden, so that the warning is announced when it comes.

**Cancelar** goes back to the note. **Saved:** the usual toast, and the contract's page takes the place of the form in the history; without `contract:read`, the note's page does. The note's page doesn't change, because the contract keeps no tie with the note: pressed again there, the button opens another form, and the warning above shows the first contract.

| State | What the user sees |
|---|---|
| Reading the note | the page's skeleton; no field is drawn before the answer |
| The note isn't of a future delivery (an ordinary note or one of a trip, by an address typed by hand) | no form: "Esta nota não abre contrato: só a nota de venda para entrega futura abre. Se o grão já chegou, registre a compra." and "Voltar para a nota" |
| 422 on opening | no form: the API's message and "Voltar para a nota" |
| 422 `invoice_has_purchase` on opening | no form: "Esta nota já tem uma compra, por isso não preenche um contrato. Se ainda precisar do contrato, abra um em branco: a compra não muda.", "Voltar para a nota", "Ver a compra" (`purchase:read`) and "Abrir um contrato em branco". The API's message isn't shown: it asks to undo the purchase, which a contract doesn't need |
| 422 `invoice_has_title` on opening | no form: "Esta nota já gerou uma conta, por isso não preenche um contrato. Se ainda precisar do contrato, abra um em branco: a conta fica como está.", "Voltar para a nota" and "Abrir um contrato em branco". The API's message isn't shown: it asks to remove the bill, which a contract doesn't need |
| 422 `period_closed` on opening | the same, and "Abrir um contrato em branco" (this form without the note): a closed month stops the purchase, not a contract |
| 404 | "Nota não encontrada." and "Ver as notas" |
| The note can't be read | "Não foi possível carregar a nota." and "Tentar de novo"; never a half-filled form |
| Refused or unanswered on "Cadastrar contrato" | as in "States and texts": what was typed and what the note filled both stay. The note isn't read again and refuses nothing here |

**Phone:** one column; the notice comes first and is not sticky; the buttons of a refusal are full width, 44 px. **Keyboard:** Tab follows the drawing; the lines under a field are tied to it by `aria-describedby`; on a refusal the focus goes to its `Alert`.

**Proposed texts:** the last sentence of the notice, the plural of the warning, "sem número", "Esta nota não abre contrato…", "Esta nota já tem uma compra, por isso…", "Esta nota já gerou uma conta, por isso…", "Abrir um contrato em branco".
